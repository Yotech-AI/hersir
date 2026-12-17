// Linux and macOS only: the Chief's turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-11 QA: one long chat stays fast and cheap, end to end with the fake Claude Code.
//! - With 20,000 messages in the main chat, opening it and sending a message each read at most 600 message rows
//!   (`Db::message_rows_read`), also a message that starts a new session.
//! - A message 13 hours after the last answer starts a new session whose first message holds the hand-over (the last 20
//!   messages, what waits for you, the cards that run), and the chat gets one quiet line; one after 5 minutes resumes.
//! - An answer that filled more than 60% of the context makes the next turn start fresh; of a bigger window, it doesn't.
//! - Two turns with a Memory note written between them pass the same --append-system-prompt; the second message carries the
//!   changed Memory, and a turn with nothing changed is your message alone.
//! - A turn on a new day carries the date in its message; the system prompt has no date.
//! - A run keeps what of its input came from the prompt cache.
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::PathBuf;
use std::time::Duration;

use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{chat, ids, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::Value;

use crate::main_chat;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const HOUR: i64 = 60 * 60 * 1000;
const MIN: i64 = 60 * 1000;

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

struct T {
    st: AppState,
    /// The Chief's agent id.
    lead: String,
    /// The main chat.
    main: String,
    /// Project KADE.
    project: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, lead, main, project, _dir: dir, _server: server }
}

/// One call of the fake Claude Code: its flags and its message (stdin).
struct Call {
    argv: Vec<String>,
    prompt: String,
}

impl Call {
    fn system(&self) -> &str {
        &self.argv[self.argv.iter().position(|a| a == "--append-system-prompt").expect("a system prompt") + 1]
    }
    fn flag(&self, name: &str) -> Option<&str> {
        self.argv.iter().position(|a| a == name).map(|i| self.argv[i + 1].as_str())
    }
    fn resumed(&self) -> Option<&str> {
        self.flag("--resume")
    }
}

impl T {
    /// Your message in the main chat, and its answer, which succeeded.
    async fn turn(&self, text: &str) -> app_chat::TurnSummary {
        let (_, done) = app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        s
    }
    fn calls(&self) -> Vec<Call> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default().lines().map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            Call { argv: serde_json::from_value(v["argv"].clone()).unwrap(), prompt: v["prompt"].as_str().unwrap().to_string() }
        }).collect()
    }
    fn last(&self) -> Call {
        self.calls().pop().expect("a start of Claude Code")
    }
    /// The chat's session as recorded now.
    fn session(&self) -> Option<String> {
        chat::get_thread(&self.st.db, &self.main).unwrap().session_id
    }
    /// The chat's last answer ended `ago` ms before now, as if it had.
    fn answered_ago(&self, ago: i64) {
        let mut s = chat::session_state(&self.st.db, &self.main).unwrap();
        assert!(s.at.is_some(), "an answer was recorded: {s:?}");
        s.at = Some(ids::now_ms() - ago);
        chat::record_session_state(&self.st.db, &self.main, &s).unwrap();
    }
    /// The chat's notes that say the Chief started fresh.
    fn fresh_notes(&self) -> Vec<chat::ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter()
            .filter(|m| m.role == "system" && m.body_md.as_deref() == Some(app_chat::STARTED_FRESH)).collect()
    }
    fn you(&self) -> String {
        gizai_core::users::list(&self.st.db).unwrap().into_iter().find(|p| p.id == self.st.you_id).unwrap().name
    }
    fn chief_actor(&self) -> String {
        team::chat_agent(&self.st.db).unwrap().expect("a Chief").actor_id
    }
    /// `n` messages in the main chat at once (yours and the Chief's in turns, every 100th deleted), written straight to the
    /// database, as a chat that went on for months has them.
    fn fill(&self, n: i64) {
        let (you, chief) = (self.st.you_id.clone(), self.chief_actor());
        self.st.db.write(None, |w| {
            w.conn().execute(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?2)
                 INSERT INTO chat_messages(id, created_at, deleted_at, thread_id, role, author_actor_id, body_md)
                 SELECT printf('long-%06d', i), ?3 + i, CASE WHEN i % 100 = 0 THEN ?3 + i END, ?1,
                        CASE WHEN i % 2 = 0 THEN 'user' ELSE 'agent' END, CASE WHEN i % 2 = 0 THEN ?4 ELSE ?5 END,
                        printf('Message %d of a chat that went on for months.', i) FROM n",
                rusqlite::params![self.main, n, ids::now_ms() - 90 * 24 * HOUR, you, chief])?;
            Ok(())
        }).unwrap();
    }
}

fn today() -> String {
    tools::ymd(ids::now_ms())
}

#[tokio::test]
async fn with_20000_messages_opening_the_chat_and_sending_a_message_each_read_at_most_600_message_rows() {
    let t = setup().await;
    // the Chief links a card early on, then the chat goes on for 20,000 messages
    t.turn("create task Export invoices in KADE").await;
    chat::add_message(&t.st.db, chat::NewMessage { thread_id: t.main.clone(), role: "agent".into(), author_id: Some(t.chief_actor()),
        body_md: Some("Made [KADE-1 - Export invoices](hersir:task/KADE-1).".into()), ..Default::default() }).unwrap();
    t.fill(20_000);
    let total: i64 = t.st.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_messages WHERE thread_id=?1", [&t.main], |r| r.get(0))?)).unwrap();
    assert!(total > 20_000, "{total}");

    // opening it, as the Chat page does: the main chat, its first page, what waits for you
    let before = t.st.db.message_rows_read();
    let main = app_chat::main_chat(&t.st).unwrap();
    let page = chat::messages_page(&t.st.db, &main.id, None, None, None).unwrap();
    let _ = chat::waiting_items(&t.st.db).unwrap();
    let read = t.st.db.message_rows_read() - before;
    eprintln!("HT-11: opening a chat of {total} messages read {read} message rows");
    assert!(read <= 600, "opening the chat read {read} message rows");
    assert_eq!((page.messages.len(), page.has_earlier), (chat::PAGE, true), "its newest 100");
    assert_eq!(page.messages.last().unwrap().id, "long-019999", "the newest one (20,000 was deleted)");
    assert_eq!(page.linked_cards, ["KADE-1"], "a card the Chief linked 20,000 messages back still counts");

    // the counter does count: the whole chat is far more
    let before = t.st.db.message_rows_read();
    let all = chat::messages(&t.st.db, &t.main).unwrap();
    assert!(t.st.db.message_rows_read() - before >= all.len() as u64 && all.len() > 19_000, "the counter counts every row read");

    // sending a message: saved, the turn (a resumed session), the answer saved, the notifications, and the page after what
    // the window showed, as the Chat page loads it once the answer is done (useChat)
    let s0 = t.session();
    let shown = page.messages.last().unwrap().id.clone();
    let before = t.st.db.message_rows_read();
    t.turn("What runs now?").await;
    let later = chat::messages_page(&t.st.db, &t.main, None, None, Some(&shown)).unwrap();
    let read = t.st.db.message_rows_read() - before;
    eprintln!("HT-11: sending a message in it read {read} message rows");
    assert!(read <= 600, "sending a message read {read} message rows");
    assert!(later.messages.iter().any(|m| m.body_md.as_deref() == Some("What runs now?")), "the page after has it");
    let call = t.last();
    assert_eq!(call.resumed(), s0.as_deref(), "it resumed the session");
    assert_eq!(call.prompt, "What runs now?", "nothing else in the message");

    // a message that starts a new session (its hand-over) reads no more
    t.answered_ago(13 * HOUR);
    let before = t.st.db.message_rows_read();
    t.turn("Good morning").await;
    let read = t.st.db.message_rows_read() - before;
    eprintln!("HT-11: a message that renews the session read {read} message rows");
    assert!(read <= 600, "a renewed session's turn read {read} message rows");
    let call = t.last();
    assert!(call.resumed().is_none() && call.prompt.contains("(This chat goes on in a new session"), "{}", call.prompt);
    assert!(call.prompt.contains("Message 19999 of a chat that went on for months.") && !call.prompt.contains("Message 19979 "),
            "the hand-over has the last 20 messages: {}", call.prompt);
}

#[tokio::test]
async fn a_message_13_hours_after_the_last_answer_starts_a_new_session_with_the_hand_over_and_one_after_5_minutes_resumes() {
    let t = setup().await;
    // HT-46: the Chief's chat makes no card; KADE-1 is made outside the chat, the first turn only talks
    tools::call(&t.st, &t.chief_actor(), "create_task", serde_json::json!({"project": "KADE", "title": "Export invoices"})).await.unwrap();
    t.turn("Export invoices in KADE").await;
    let first = t.session().expect("a session");
    assert_eq!(t.last().flag("--session-id"), Some(first.as_str()));

    // 5 minutes later: it resumes, and the chat shows nothing new
    t.answered_ago(5 * MIN);
    t.turn("Still there?").await;
    let call = t.last();
    assert_eq!(call.resumed(), Some(first.as_str()), "after 5 minutes it resumes");
    assert_eq!(call.prompt, "Still there?");
    assert!(t.fresh_notes().is_empty());

    // 30 more messages, the Chief asks you something, and a card runs
    for i in 1..=30 {
        chat::add_message(&t.st.db, chat::NewMessage { thread_id: t.main.clone(), role: if i % 2 == 0 { "agent" } else { "user" }.into(),
            body_md: Some(format!("older-{i:02}.")), ..Default::default() }).unwrap();
    }
    let card = tasks::list(&t.st.db, &TaskFilter::default()).unwrap().into_iter().find(|x| x.identifier == "KADE-1").unwrap();
    main_chat::asks(&t.st, &t.chief_actor(), "Which format?", "question", std::slice::from_ref(&card.id), "CSV or Excel for the export?");
    let dev = team::add_agent(&t.st.db, &t.st.you_id, &team::list(&t.st.db).unwrap()[0].id, AgentInput {
        name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    core_runs::create(&t.st.db, &dev, &card.id, "backend", "S-run", "/tmp/x", "/tmp/x", "kade-1", "/tmp/x.log").unwrap();
    assert!(core_runs::active(&t.st.db).unwrap().iter().any(|r| r.task_id.as_deref() == Some(card.id.as_str())), "KADE-1 runs");

    // 13 hours later: a new session, its first message a short hand-over
    t.answered_ago(13 * HOUR);
    t.turn("Good morning").await;
    let call = t.last();
    let second = t.session().expect("a session");
    assert!(call.resumed().is_none() && second != first, "a new session: {:?}", call.argv);
    assert_eq!(call.flag("--session-id"), Some(second.as_str()));
    let p = &call.prompt;
    let start = p.find("(This chat goes on in a new session, as this chat was quiet for more than 12 hours").expect(p);
    assert!(p.contains(&format!("[Hersir: today is {}.]", today())) && p.contains("[Hersir: your Memory, as it is now:]"),
            "a new session is told the date and the Memory: {p}");
    // the last 20 messages before it, oldest first: older-12 to older-30 and the Chief's question
    assert!(p.contains("You: older-12.") && p.contains("You: older-30.") && p.contains("You asked the user a question about KADE-1"), "{p}");
    assert!(!p.contains("older-11.") && !p.contains("Still there?"), "only the last 20: {p}");
    assert!(p.find("older-12.").unwrap() < p.find("older-30.").unwrap());
    // what waits for you, and the cards that run
    let waits = p.find(&format!("(What waits for {}:)", t.you())).expect(p);
    assert!(p[waits..].contains("CSV or Excel for the export?"), "{p}");
    let runs = p.find("(The cards that run now:)").expect(p);
    assert!(p[runs..].contains("KADE-1"), "{p}");
    assert!(start < waits && waits < runs, "{p}");
    assert!(p.ends_with("(New message:)\nGood morning"), "{p}");

    // the chat shows one quiet line, before the answer, and nothing else
    let notes = t.fresh_notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].meta.as_ref().and_then(|m| m.get("kind")).and_then(Value::as_str), Some(app_chat::FRESH_NOTE));
    let msgs = chat::messages(&t.st.db, &t.main).unwrap();
    let at = msgs.iter().position(|m| m.id == notes[0].id).unwrap();
    assert_eq!(msgs[at - 1].body_md.as_deref(), Some("Good morning"));
    assert!(msgs[at + 1..].iter().any(|m| m.role == "agent"), "the answer comes after it");
    let page = chat::messages_page(&t.st.db, &t.main, None, None, None).unwrap();
    assert!(page.messages.iter().filter(|m| m.role == "system").all(|m| m.id == notes[0].id || m.body_md.as_deref() != Some(app_chat::STARTED_FRESH)));

    // the next message resumes the new session, with no second line
    t.turn("And the invoices?").await;
    assert_eq!(t.last().resumed(), Some(second.as_str()));
    assert_eq!(t.last().prompt, "And the invoices?");
    assert_eq!(t.fresh_notes().len(), 1);
}

#[tokio::test]
async fn an_answer_that_filled_more_than_60_percent_of_the_context_makes_the_next_turn_start_fresh() {
    let t = setup().await;
    // 110,000 of 200,000 tokens (55%): the next turn resumes
    t.turn("Look around FAKE_CONTEXT 110000").await;
    let first = t.session().unwrap();
    let s = chat::session_state(&t.st.db, &t.main).unwrap();
    assert_eq!((s.context_tokens, s.window), (Some(110_000), Some(200_000)), "its last message's usage, of the model's 200k");
    t.turn("Next").await;
    assert_eq!(t.last().resumed(), Some(first.as_str()));

    // 130,000 of a 1,000,000 window that the result names (13%): resumes too
    t.turn("More FAKE_CONTEXT 130000 FAKE_WINDOW 1000000").await;
    let s = chat::session_state(&t.st.db, &t.main).unwrap();
    assert_eq!((s.context_tokens, s.window), (Some(130_000), Some(1_000_000)));
    t.turn("Next").await;
    assert_eq!(t.last().resumed(), Some(first.as_str()));
    assert!(t.fresh_notes().is_empty());

    // 130,000 of 200,000 (65%): the next turn starts fresh, with a hand-over that says why
    t.turn("Even more FAKE_CONTEXT 130000").await;
    assert_eq!(t.last().resumed(), Some(first.as_str()));
    assert_eq!(chat::session_state(&t.st.db, &t.main).unwrap().context_tokens, Some(130_000));
    t.turn("Next again").await;
    let call = t.last();
    assert!(call.resumed().is_none(), "{:?}", call.argv);
    assert_ne!(t.session().as_deref(), Some(first.as_str()));
    assert!(call.prompt.contains("(This chat goes on in a new session, as the last session's context was more than 60% full"), "{}", call.prompt);
    assert!(call.prompt.ends_with("(New message:)\nNext again"), "{}", call.prompt);
    assert_eq!(t.fresh_notes().len(), 1);
}

#[tokio::test]
async fn two_turns_with_a_memory_note_written_between_pass_the_same_system_prompt_and_the_second_message_carries_the_changed_memory() {
    let t = setup().await;
    t.turn("Hello").await;
    let one = t.last();
    assert!(!one.system().contains("## Memory") && !one.system().contains("Today is"), "{}", one.system());
    assert!(one.prompt.contains("[Hersir: your Memory, as it is now:]") && one.prompt.contains("### Chief/Notes (version 1)"), "{}", one.prompt);

    memory::append(&t.st.db, &Who::Lead(t.lead.clone()), "Chief/Notes", Some("Open threads"), "- KADE waits on the CSV sample.", None).unwrap();
    t.turn("And now?").await;
    let two = t.last();
    assert_eq!(two.resumed(), t.session().as_deref());
    assert_eq!(two.system(), one.system(), "the same --append-system-prompt, so the prompt cache holds");
    let p = &two.prompt;
    let memory_at = p.find("[Hersir: your Memory changed since you last had it; this is it now, in place of what you had:]").expect(p);
    assert!(p[memory_at..].contains("- KADE waits on the CSV sample.") && p[memory_at..].contains("### Chief/Notes (version 2)"), "{p}");
    assert!(p.ends_with("\n\nAnd now?") && !p.contains("today is"), "the date didn't change: {p}");

    // nothing changed: your message alone, the same system prompt
    t.turn("Thanks").await;
    let three = t.last();
    assert_eq!((three.system(), three.prompt.as_str()), (one.system(), "Thanks"));

    // Memory turned off: the session hears that once
    memory::set_enabled(&t.st.db, false).unwrap();
    t.turn("Still?").await;
    assert_eq!(t.last().prompt, "[Hersir: your Memory is empty now, or turned off.]\n\nStill?");
    assert_eq!(t.last().system(), one.system());
    t.turn("Bye").await;
    assert_eq!(t.last().prompt, "Bye");
}

#[tokio::test]
async fn a_turn_on_a_new_day_carries_the_date_in_its_message() {
    let t = setup().await;
    t.turn("Hello").await;
    let one = t.last();
    assert!(!one.system().contains("Today is"), "no date in the system prompt: {}", one.system());
    assert!(one.prompt.contains(&format!("[Hersir: today is {}.]", today())), "a new session is told the date: {}", one.prompt);
    assert_eq!(chat::session_state(&t.st.db, &t.main).unwrap().told_day, Some(today()));

    // the same day: no date
    t.turn("Same day").await;
    assert_eq!(t.last().prompt, "Same day");

    // the session was last told yesterday's date: the next message says today's, first
    let mut s = chat::session_state(&t.st.db, &t.main).unwrap();
    s.told_day = Some(tools::ymd(ids::now_ms() - 24 * HOUR));
    chat::record_session_state(&t.st.db, &t.main, &s).unwrap();
    t.turn("A new day").await;
    let call = t.last();
    assert!(call.resumed().is_some(), "a new day alone doesn't renew the session");
    assert_eq!(call.prompt, format!("[Hersir: today is {}.]\n\nA new day", today()));
    assert_eq!(call.system(), one.system());
    assert_eq!(chat::session_state(&t.st.db, &t.main).unwrap().told_day, Some(today()));
    t.turn("Later that day").await;
    assert_eq!(t.last().prompt, "Later that day");
}

#[tokio::test]
async fn a_chat_run_keeps_what_of_its_input_came_from_the_prompt_cache() {
    let t = setup().await;
    // without cache reads: 0
    let s = t.turn("Hello").await;
    let run = core_runs::get(&t.st.db, &s.run_id).unwrap();
    assert_eq!((run.input_tokens, run.cache_read_tokens), (1_000, 0));
    // resumed: the session's totals so far are 2,000 + 1,500 in, 1,500 of them from the cache; the turn's own 2,500 have the
    // same share from the cache (the fake's usage is cumulative per session, as Claude Code's)
    let s = t.turn("Next FAKE_CACHE_READ 1500").await;
    let run = core_runs::get(&t.st.db, &s.run_id).unwrap();
    assert_eq!((run.input_tokens, run.cache_read_tokens), (2_500, (2_500.0_f64 * 1_500.0 / 3_500.0).round() as i64));
    // a new session: its result's numbers are the turn's own. (Its hand-over repeats "FAKE_CACHE_READ 1500", the first the
    // fake finds: 1,000 input tokens and 1,500 read from the cache, so 2,500 in, 1,500 of them from the cache.)
    t.answered_ago(13 * HOUR);
    let s = t.turn("Good morning").await;
    assert!(t.last().resumed().is_none() && t.last().prompt.contains("FAKE_CACHE_READ 1500"));
    let run = core_runs::get(&t.st.db, &s.run_id).unwrap();
    assert_eq!((run.input_tokens, run.cache_read_tokens), (2_500, 1_500));
    let _ = &t.project;
}
