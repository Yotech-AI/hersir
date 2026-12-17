// Linux and macOS only: the card runs and the Chief's turns use the fake Claude Code scripts (shell and Python).
#![cfg(unix)]
//! HT-73 QA: a quiet chat shows what moved on the boards, by itself. End to end in the app (`board_summary::post`, and the
//! Chief's heartbeat beat that calls it), with the fake Claude Code only. Messages are saved at real time, so a beat "31
//! minutes later" is `now` = that message's time + 31 minutes.
//! - Your last message 31 minutes old, 2 cards running in HT and 1 waiting for your review: the next beat posts one summary,
//!   an HT block of 3 rows, as the Chief, with no run and no spend; the beat after posts none.
//! - No second summary while you don't write, unless 5 more cards moved; after you write and go quiet again, a new one.
//! - Nothing changed since your last message, or fewer than 3 rows: none.
//! - A turn running in the main chat, or a message in its queue: none.
//! - What waits for you follows Waiting for you (HT-83: a card in Review waits for you whoever it is assigned to).
//! - The Chief's session never hears a summary: not as the conversation of a first turn, nor in a hand-over; and the Chief
//!   answered notification takes the Chief's answer, not the summary after it.
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use gizai_core::board_summary as core_summary;
use gizai_core::chat::{self, ChatMessage, NewMessage};
use gizai_core::model::*;
use gizai_core::{projects, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, board_summary, chat as app_chat, heartbeat, mcp, notifications, runs, tools};
use serde_json::{Value, json};

const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const FAKE_RUN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const MIN: i64 = 60_000;

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

fn git_repo(dir: &std::path::Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// Changes are told apart from a message's time by the millisecond.
fn tick() {
    std::thread::sleep(Duration::from_millis(3));
}

struct T {
    st: AppState,
    chief: String,
    main: String,
    /// Project HT, with a git repository for its runs; no Coordinator, so the heartbeat's own look finds nothing to turn on.
    ht: String,
    be: String,
    fe: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief with its heartbeat at 5 minutes, Hersir's MCP server, the main chat, project HT
/// "Hersir trimmed" with a repository, and a Backend and a Frontend Agent.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    settings::set(&st.db, "max_concurrent_runs", &5).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(5), ..Default::default() }).unwrap();
    let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() })
        .unwrap();
    let fe = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Frontend Agent".into(), role_key: "frontend".into(), ..Default::default() })
        .unwrap();
    let repo = git_repo(dir.path());
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(repo.to_string_lossy().into()), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht, be, fe, _dir: dir, _server: server }
}

fn kind(m: &ChatMessage) -> Option<&str> {
    m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str)
}

impl T {
    fn state(&self, name: &str) -> String {
        self.st.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name=?1", [name], |r| r.get(0))?)).unwrap()
    }
    fn card(&self, column: &str, title: &str, assignee: Option<&str>) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: self.ht.clone(), title: title.into(), state_id: Some(self.state(column)),
            assignee_id: assignee.map(String::from), description_md: "FAKE_HANG".into(), ..Default::default() }).unwrap()
    }
    fn ident(&self, id: &str) -> String {
        tasks::get(&self.st.db, id).unwrap().identifier
    }
    fn hold(&self, task: &str) {
        tick();
        tasks::update(&self.st.db, &self.st.you_id, task, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("no key".into()),
            ..Default::default() }).unwrap();
    }
    fn held_cards(&self, n: usize) -> Vec<String> {
        (0..n).map(|i| {
            let c = self.card("To do", &format!("Held card {i}"), None);
            self.hold(&c);
            c
        }).collect()
    }
    fn move_to(&self, task: &str, column: &str) {
        tick();
        tasks::move_to(&self.st.db, &self.st.you_id, task, &self.state(column), "a1").unwrap();
    }
    /// A message of yours in the main chat, saved as the chat saves it, without a turn of the Chief's.
    fn say(&self, text: &str) -> ChatMessage {
        tick();
        let m = chat::add_message(&self.st.db, NewMessage { thread_id: self.main.clone(), role: "user".into(), author_id: Some(self.st.you_id.clone()),
            body_md: Some(text.into()), ..Default::default() }).unwrap();
        tick();
        m
    }
    fn summaries(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter().filter(|m| kind(m) == Some("board_summary")).collect()
    }
    /// A card's run, with the fake Claude Code hanging until it is stopped.
    async fn start(&self, task: &str) -> (String, tokio::task::JoinHandle<runs::RunSummary>) {
        runs::start(&self.st, task, None, Some(FAKE_RUN.into()), "manual").await.unwrap()
    }
    fn chief_runs(&self) -> usize {
        core_runs::list_for_agent(&self.st.db, &self.chief, 100).unwrap().len()
    }
    fn chief_spend(&self) -> i64 {
        core_runs::agent_spend_since(&self.st.db, &self.chief, 0).unwrap()
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    async fn turn(&self, text: &str) -> app_chat::TurnSummary {
        let (_, done) = app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap();
        tokio::time::timeout(Duration::from_secs(30), done).await.expect("the turn finished").unwrap()
    }
}

/// The first project's rows: identifier, group, column and agent (None for null).
fn rows(meta: &Value) -> Vec<(String, String, String, Option<String>)> {
    meta["projects"][0]["rows"].as_array().unwrap().iter()
        .map(|r| {
            assert!(r["agent"].is_null() || r["agent"].is_string(), "agent is a name or null: {r}");
            (r["identifier"].as_str().unwrap().to_string(), r["group"].as_str().unwrap().to_string(), r["column"].as_str().unwrap().to_string(),
             r["agent"].as_str().map(String::from))
        })
        .collect()
}

/// AC 1 and 6: your last message 31 minutes old, 2 cards run in HT and 1 waits for your review: the next beat of the Chief's
/// heartbeat posts one summary with an HT block of 3 rows, as the Chief, with no model turn and no spend. The beat after posts
/// no second one.
#[tokio::test]
async fn a_quiet_chat_gets_one_summary_at_the_next_beat_with_an_ht_block_of_3_rows_and_no_model_turn() {
    let t = setup().await;
    let yours = t.say("Run HT-1 and HT-2, I'll review HT-3 later");
    let a = t.card("To do", "Export invoices", Some(&t.be));
    let b = t.card("To do", "Import clients", Some(&t.fe));
    let review = t.card("Review", "Show the summary", Some(&t.st.you_id));
    let (run_a, done_a) = t.start(&a).await;
    let (run_b, done_b) = t.start(&b).await;
    assert_eq!(runs::live(&t.st).len(), 2, "both cards run");
    let (chief_runs, chief_spend) = (t.chief_runs(), t.chief_spend());

    let turn = heartbeat::tick(&t.st, yours.created_at + 31 * MIN).await;
    assert!(turn.is_none(), "the beat starts no turn of the Chief's");
    let posted = t.summaries();
    assert_eq!(posted.len(), 1, "one summary");
    let s = &posted[0];
    assert_eq!((s.role.as_str(), s.author_id.as_deref(), s.run_id.as_deref()), ("agent", Some(t.chief.as_str()), None), "the Chief's, with no run");
    assert_eq!(s.body_md.as_deref(), Some(format!("What moved on the boards since {}.", core_summary::clock(yours.created_at)).as_str()));
    let meta = s.meta.clone().unwrap();
    assert_eq!((meta["kind"].as_str(), meta["since"].as_i64()), (Some("board_summary"), Some(yours.created_at)));
    assert!(meta.get("more").is_none(), "one project: no more");
    let projects = meta["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!((projects[0]["id"].as_str(), projects[0]["key"].as_str(), projects[0]["name"].as_str()),
               (Some(t.ht.as_str()), Some("HT"), Some("Hersir trimmed")));
    let mut got = rows(&meta);
    assert_eq!(got.len(), 3, "an HT block of 3 rows: {got:?}");
    let waiting = got.pop().unwrap();
    assert_eq!(waiting, (t.ident(&review), "waiting".into(), "Review".into(), None));
    got.sort();
    let mut want = vec![(t.ident(&a), "running".to_string(), "In progress".to_string(), Some("Backend Agent".to_string())),
                        (t.ident(&b), "running".to_string(), "In progress".to_string(), Some("Frontend Agent".to_string()))];
    want.sort();
    assert_eq!(got, want);
    for r in projects[0]["rows"].as_array().unwrap() {
        let mut keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["agent", "column", "group", "identifier", "taskId", "title"]);
    }
    assert_eq!((t.chief_runs(), t.chief_spend()), (chief_runs, chief_spend), "no model turn: the Chief's spend doesn't change");
    assert_eq!(core_summary::quiet(&t.st.db, &t.main).unwrap().last_yours, yours.created_at, "it isn't a message of yours");

    // the next beat, 5 minutes on: no second summary
    assert!(heartbeat::tick(&t.st, yours.created_at + 36 * MIN).await.is_none());
    assert_eq!(t.summaries().len(), 1, "no second summary while you don't write");

    runs::stop(&t.st, &run_a);
    runs::stop(&t.st, &run_b);
    let _ = tokio::time::timeout(Duration::from_secs(15), done_a).await;
    let _ = tokio::time::timeout(Duration::from_secs(15), done_b).await;
}

/// The heartbeat off (an empty interval) or watching the boards off: no beat, so no summary.
#[tokio::test]
async fn no_beat_no_summary() {
    let t = setup().await;
    let yours = t.say("Hello");
    t.held_cards(3);
    let now = yours.created_at + 31 * MIN;
    // watching the boards off (Settings → Runs)
    let mut set = runs::get_settings(&t.st);
    set.watch_boards = false;
    runs::save_settings(&t.st, &set).unwrap();
    assert!(heartbeat::tick(&t.st, now).await.is_none());
    assert!(t.summaries().is_empty(), "watching the boards off: no beat, no summary");
    set.watch_boards = true;
    runs::save_settings(&t.st, &set).unwrap();
    // the heartbeat's interval empty
    tools::call(&t.st, &t.st.you_id, "update_agent", json!({"agent": "Chief", "board_check_minutes": 0})).await.unwrap();
    assert!(heartbeat::tick(&t.st, now).await.is_none());
    assert!(t.summaries().is_empty(), "the heartbeat off: no summary");
    // on again: the beat posts it
    tools::call(&t.st, &t.st.you_id, "update_agent", json!({"agent": "Chief", "board_check_minutes": 5})).await.unwrap();
    assert!(heartbeat::tick(&t.st, now).await.is_none(), "no turn of the Chief's");
    assert_eq!(t.summaries().len(), 1, "the beat posts it");
}

/// What waits for you is what Waiting for you counts: since HT-83 a card in Review waits for you whoever it is assigned to,
/// and the summary follows that; a card on hold with no other reason shows as On hold, once.
#[tokio::test]
async fn waiting_follows_waiting_for_you_a_card_in_review_of_an_agents_waits_for_you() {
    let t = setup().await;
    let yours = t.say("Hello");
    let review = t.card("Review", "In Review, assigned to an agent", Some(&t.be));
    assert!(gizai_lib::waiting::entries(&t.st, false).unwrap().iter().any(|w| w.card.as_ref().is_some_and(|c| c.id == t.ident(&review))),
            "Waiting for you lists it");
    let held = t.held_cards(2);
    let s = board_summary::post(&t.st, yours.created_at + 31 * MIN).expect("a summary");
    let got = rows(s.meta.as_ref().unwrap());
    assert_eq!(got, [(t.ident(&review), "waiting".to_string(), "Review".to_string(), None),
                     (t.ident(&held[0]), "held".to_string(), "To do".to_string(), None),
                     (t.ident(&held[1]), "held".to_string(), "To do".to_string(), None)]);
}

/// AC 2: no second summary while you don't write, unless 5 more cards moved (finishing counts) since it; that one tells since
/// the last summary. After you write and go quiet again, a new one can come, since your message.
#[tokio::test]
async fn no_second_summary_until_you_write_or_5_more_cards_moved() {
    let t = setup().await;
    let yours = t.say("Hello");
    t.held_cards(3);
    let first = board_summary::post(&t.st, yours.created_at + 31 * MIN).expect("the first summary");
    assert_eq!(t.summaries().len(), 1);
    assert!(board_summary::post(&t.st, yours.created_at + 40 * MIN).is_none(), "you didn't write: none");

    let moving: Vec<String> = (0..5).map(|i| t.card("To do", &format!("Moves {i}"), None)).collect();
    tick();
    for c in &moving[..4] {
        t.move_to(c, "In progress");
    }
    assert!(board_summary::post(&t.st, yours.created_at + 45 * MIN).is_none(), "4 cards moved: none");
    t.move_to(&moving[4], "Done");
    let second = board_summary::post(&t.st, yours.created_at + 50 * MIN).expect("5 cards moved: a second summary");
    assert_eq!(second.meta.as_ref().unwrap()["since"].as_i64(), Some(first.created_at), "since the last summary");
    assert_eq!(second.body_md.as_deref(), Some(core_summary::text(first.created_at).as_str()));
    let meta = second.meta.unwrap();
    assert!(rows(&meta).iter().any(|(id, group, column, _)| id == &t.ident(&moving[4]) && group == "finished" && column == "Done"),
            "the card that reached Done since the last summary: {:?}", rows(&meta));
    assert!(board_summary::post(&t.st, yours.created_at + 55 * MIN).is_none(), "and again none after it");
    assert_eq!(t.summaries().len(), 2);

    // you write: 10 minutes later none; 31 minutes later, with something changed since, a new one since your message
    let again = t.say("Thanks");
    let more = t.card("To do", "Held after your message", None);
    t.hold(&more);
    assert!(board_summary::post(&t.st, again.created_at + 10 * MIN).is_none(), "you wrote 10 minutes ago");
    let third = board_summary::post(&t.st, again.created_at + 31 * MIN).expect("quiet again: a new summary");
    assert_eq!(third.meta.unwrap()["since"].as_i64(), Some(again.created_at));
    assert_eq!(t.summaries().len(), 3);
}

/// AC 3: nothing changed on the boards since your last message, or fewer than 3 rows: no summary.
#[tokio::test]
async fn nothing_changed_or_fewer_than_3_rows_gives_no_summary() {
    let t = setup().await;
    t.held_cards(3);
    let yours = t.say("Hello");
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_none(), "3 rows, but nothing changed since your message");
    assert!(board_summary::post(&t.st, yours.created_at + 600 * MIN).is_none(), "nor ten hours later");
    // a new title isn't a change on the board
    let c = t.card("To do", "Renamed later", None);
    let yours = t.say("And now?");
    tasks::update(&t.st.db, &t.st.you_id, &c, TaskPatch { title: Some("Renamed".into()), ..Default::default() }).unwrap();
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_none());
    assert!(t.summaries().is_empty());

    let t = setup().await;
    let yours = t.say("Hello");
    t.held_cards(2);
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_none(), "2 rows: none");
    assert!(t.summaries().is_empty());
    t.held_cards(1);
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_some(), "the third row: one");
}

/// AC 4: a turn running in the main chat, or a message in its queue: no summary.
#[tokio::test]
async fn a_turn_in_the_main_chat_or_a_queued_message_stops_it() {
    let t = setup().await;
    let (thread, done) = app_chat::send(&t.st, Some(t.main.clone()), "FAKE_CHAT_HANG".into(), None).await.unwrap();
    assert_eq!(thread, t.main);
    for _ in 0..100 {
        if app_chat::live(&t.st).iter().any(|l| l.thread_id == thread && !l.run_id.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let yours = chat::messages(&t.st.db, &t.main).unwrap().into_iter().rfind(|m| m.role == "user").expect("your message");
    t.held_cards(3);
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_none(), "the Chief answers in the main chat: none");
    app_chat::stop(&t.st, &thread);
    let s = tokio::time::timeout(Duration::from_secs(15), done).await.unwrap().unwrap();
    assert_eq!(s.status, "cancelled");
    assert!(t.summaries().is_empty());

    let q = chat::enqueue(&t.st.db, &t.st.you_id, &t.main, "and one more thing").unwrap();
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_none(), "a message waits in the queue: none");
    assert!(t.summaries().is_empty());
    chat::remove_queued(&t.st.db, &t.st.you_id, &q.id).unwrap();
    assert!(board_summary::post(&t.st, yours.created_at + 31 * MIN).is_some(), "nothing runs and nothing waits: one");
}

/// The summary is only for you: a first turn after it gets no conversation, a hand-over leaves it out, and the Chief answered
/// notification says the Chief's answer, not the summary after it.
#[tokio::test]
async fn the_chiefs_session_never_hears_a_summary() {
    let mut t = setup().await;
    let start = chat::get_thread(&t.st.db, &t.main).unwrap().created_at;
    t.held_cards(3);
    // no message of yours yet: the chat's start counts
    let s = board_summary::post(&t.st, start + 31 * MIN).expect("a summary in a chat you didn't write in yet");
    assert_eq!(s.meta.as_ref().unwrap()["since"].as_i64(), Some(start));

    // the first turn after it: no hand-over of a conversation, and no word of the summary
    assert_eq!(t.turn("Hello there").await.status, "succeeded");
    let first = t.calls().last().expect("the turn's call")["prompt"].as_str().unwrap().to_string();
    assert!(!first.contains("What moved on the boards"), "{first}");
    assert!(!first.contains("The conversation so far"), "a summary alone is no conversation to hand over: {first}");

    // a later summary, then a session that can't be resumed: its hand-over has your message, not the summary
    let yours = chat::messages(&t.st.db, &t.main).unwrap().into_iter().rfind(|m| m.role == "user").unwrap();
    t.held_cards(1);
    let later = board_summary::post(&t.st, yours.created_at + 31 * MIN);
    assert!(later.is_some(), "a second summary, after your message");
    assert_eq!(t.turn("FAKE_LOST_SESSION and now?").await.status, "succeeded");
    let handover = t.calls().last().unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(handover.contains("Hello there"), "the hand-over has the conversation: {handover}");
    assert!(!handover.contains("What moved on the boards"), "but not the summary: {handover}");

    // the Chief answered notification: the answer, never the summary
    let answer = chat::messages(&t.st.db, &t.main).unwrap().into_iter().rfind(|m| m.role == "agent" && kind(m).is_none() && m.body_md.is_some())
        .and_then(|m| m.body_md).expect("the Chief's answer");
    let last = chat::messages(&t.st.db, &t.main).unwrap().into_iter().rfind(|m| m.role == "user").unwrap();
    t.held_cards(1);
    board_summary::post(&t.st, last.created_at + 31 * MIN).expect("a summary after the answer");
    t.st.desktop = notifications::Desktop { show: Arc::new(|_| {}), away: Arc::new(|| true) };
    let n = notifications::answered(&t.st, &t.main, &app_chat::TurnSummary { run_id: String::new(), status: "succeeded".into(), error: None })
        .expect("the notification");
    assert!(!n.body.contains("What moved on the boards"), "{}", n.body);
    assert!(answer.starts_with(n.body.trim_end_matches('…')), "the answer's start: {} / {answer}", n.body);
}
