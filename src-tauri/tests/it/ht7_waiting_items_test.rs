// Linux and macOS only: the Chief's turns and board checks run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-7 QA: what the Chief starts itself lands in the main chat. The commands run as a device runs them (`dispatch::handler`
//! over Tauri's mock app calls the same `commands::…` as the window's `generate_handler!`).
//! - A board check with two cards that need you adds two items and no chat, whether it calls ask_you or start_chat. The window
//!   hears of them. HT-47: the check is the project's Coordinator's, so they wait in its thread, under Waiting for you with the
//!   project (`waiting`), not in `waiting_items`.
//! - An answer sent with `answersItem` reaches the Chief with the item and its cards named, as they are now, and the item stops
//!   waiting; a ready answer is sent as written. Answered already, or asked elsewhere: refused, and nothing changes.
//! - Queued while the Chief answers, it answers too; taken out of the queue, the item waits again.
//! - A message that answers nothing: the chat's session hears what was asked from elsewhere since its last answer, once.
//! - `dismiss_item` puts one away, also from a Board and chat only device.
//! - At the start, the chats the Chief started that still wait become one item each, once.
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_core::model::*;
use gizai_core::{chat, comments, ids, projects, settings, tasks, team};
use gizai_lib::remote::{Caller, Handler, dispatch};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, board, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

use crate::main_chat;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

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

/// Hersir on the data in `dir`, with its socket served. `heard`: the tables its window hears of.
struct H {
    st: AppState,
    heard: Arc<Mutex<Vec<String>>>,
    server: tokio::task::JoinHandle<()>,
}

/// The commands, as a device runs them. Tauri's mock app never lets go of the state it manages, so a test that starts Hersir
/// again on the same data makes none.
struct Commands {
    st: AppState,
    device: Handler,
    _app: tauri::App<tauri::test::MockRuntime>,
}

fn start(dir: &Path) -> H {
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let h2 = heard.clone();
    let mut st = gizai_lib::test_state(dir);
    st.notify = Arc::new(move |n: Note| if let Note::RowsChanged(t) = n { h2.lock().unwrap().push(t.to_string()) });
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let server = mcp::start(&st).unwrap();
    H { st, heard, server }
}

fn commands(h: &H) -> Commands {
    let app = tauri::test::mock_builder().manage(h.st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let device = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    Commands { st: h.st.clone(), device, _app: app }
}

/// The Chief (Team Lead, Chat on, a board check every 15 minutes) and project KADE with KADE-1 and KADE-2 in To do, which no
/// agent starts: the Chief's id and the cards' ids.
fn seed(st: &AppState) -> (String, Vec<String>) {
    let kade = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team = team::get(&st.db, &team::list(&st.db).unwrap()[0].id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let cards = ["Export invoices", "Import contacts"].map(|title| tasks::create(&st.db, &st.you_id, TaskInput { project_id: kade.clone(), title: title.into(),
        state_id: Some(todo.clone()), ..Default::default() }).unwrap()).to_vec();
    let chief = team::add_agent(&st.db, &st.you_id, &team.id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        board_check_minutes: Some(15), ..Default::default() }).unwrap();
    (chief, cards)
}

impl Commands {
    /// The command as a device with `scope` runs it: its answer, or the sentence it is refused with.
    async fn call(&self, scope: &str, cmd: &str, args: Value) -> Result<Value, String> {
        let (handler, st, cmd) = (self.device.clone(), self.st.clone(), cmd.to_string());
        let caller = Caller { device_id: "11111111-1111-4111-8111-111111111111".into(), name: "MacBook".into(), scope: scope.into() };
        tokio::task::spawn_blocking(move || handler(&st, &caller, &cmd, &args)).await.unwrap().map_err(|(why, _)| why)
    }
    /// What `waiting_items` gives, the newest first.
    async fn waits(&self) -> Vec<Value> {
        self.call("full", "waiting_items", json!({})).await.unwrap().as_array().unwrap().clone()
    }
    /// `sendChat(main, text, null, [], answersItem)`.
    async fn answer(&self, scope: &str, thread: &str, text: &str, item: &str) -> Result<Value, String> {
        self.call(scope, "send_chat", json!({"threadId": thread, "text": text, "cli": null, "files": [], "answersItem": item})).await
    }
}

impl H {
    fn main(&self) -> String {
        app_chat::main_chat(&self.st).unwrap().id
    }
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// What the Chief was told last, with your name (the test data takes it from the computer) as Jeffrey.
    fn prompt(&self) -> String {
        let you = gizai_core::users::list(&self.st.db).unwrap().into_iter().find(|p| p.id == self.st.you_id).unwrap().name;
        self.calls().last().expect("a start of Claude Code")["prompt"].as_str().unwrap()
            .replace(&format!("asked {you} "), "asked Jeffrey ")
    }
    /// The tools the next start of the fake calls, one after the other.
    fn will_call(&self, calls: Value) {
        std::fs::create_dir_all(self.st.data_dir.join("chat")).unwrap();
        std::fs::write(self.st.data_dir.join("chat/fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    async fn turn(&self, text: &str) -> app_chat::TurnSummary {
        let (_, done) = app_chat::send(&self.st, None, text.into(), None).await.unwrap();
        tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap()
    }
    /// A board check on what is new, `minutes` from now: it runs to its end. HT-64: a check starts two quiet minutes after
    /// the latest change, so `minutes` is 2 or more.
    async fn check(&self, minutes: i64) -> app_chat::CheckSummary {
        let h = board::tick(&self.st, ids::now_ms() + minutes * 60_000).await.expect("a check started");
        tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap()
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        for _ in 0..600 {
            if ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("timed out waiting for: {what}");
    }
    async fn idle(&self) {
        self.until("no chat is being answered", || app_chat::live(&self.st).is_empty()).await;
    }
    fn chats(&self) -> Vec<String> {
        chat::list_threads(&self.st.db).unwrap().into_iter().map(|t| t.id).collect()
    }
    async fn quit(self) {
        let data = self.st.data_dir.clone();
        self.server.abort();
        let _ = self.server.await;
        drop(self.st);
        data_lock::released(&data).await;
    }
}

/// Every row of the chats, their messages and queues, and the runs, as text: to see that a call changed nothing.
fn dump(st: &AppState) -> Vec<String> {
    st.db.read(|c| {
        let mut out = vec![];
        for table in ["chat_threads", "chat_messages", "chat_queue", "runs"] {
            let mut q = c.prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))?;
            let n = q.column_count();
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                out.push(format!("{table}: {:?}", (0..n).map(|i| format!("{:?}", r.get_ref(i))).collect::<Vec<_>>()));
            }
        }
        Ok(out)
    }).unwrap()
}

fn ask(title: &str, card: &str, answers: Value) -> Value {
    json!({"title": title, "kind": "question", "tasks": [card], "body_md": format!("{title} I recommend the **first**."), "answers": answers})
}

// ---- criterion 1: a board check ----

#[tokio::test(flavor = "multi_thread")]
async fn a_board_check_with_two_cards_that_need_you_adds_two_items_under_waiting_for_you_with_its_project_and_no_chat() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    seed(&h.st);
    let c = commands(&h);
    assert_eq!(h.turn("Good morning").await.status, "succeeded");
    let main = h.main();
    h.will_call(json!([["ask_you", ask("CSV or JSON?", "KADE-1", json!(["CSV", "JSON"]))],
                       ["start_chat", {"title": "May I assign it?", "kind": "approval", "tasks": ["KADE-2"], "body_md": "Nobody is on KADE-2."}]]));
    h.heard.lock().unwrap().clear();
    let s = h.check(2).await;
    assert_eq!((s.status.as_str(), s.project.as_str()), ("succeeded", "KADE"), "{s:?}");

    // HT-47: the check is KADE's Coordinator's, in its own thread: what it asks waits there, under Waiting for you with KADE,
    // and nothing waits in the main chat itself
    assert_eq!(h.chats(), [main.clone()], "no chat was made");
    assert!(c.waits().await.is_empty(), "the Chief asked nothing");
    let items = chat::coordinator_items(&h.st.db).unwrap();
    assert_eq!(items.iter().map(|i| (i.ask.title.as_str(), i.ask.kind.as_str(), i.ask.tasks.clone(), i.ask.answers.clone(), i.thread_id.as_str()))
        .collect::<Vec<_>>(), [("May I assign it?", "approval", vec!["KADE-2".to_string()], vec![], s.thread_id.as_str()),
                               ("CSV or JSON?", "question", vec!["KADE-1".to_string()], vec!["CSV".to_string(), "JSON".to_string()], s.thread_id.as_str())],
               "the newest first");
    assert!(items.iter().all(|i| i.ask.waiting && i.ask.answered_at.is_none() && i.ask.dismissed_at.is_none()));
    // they are messages of the Coordinator's in its thread, from the check's run
    let kade = gizai_core::coordinator::of(&h.st.db, &projects::list(&h.st.db).unwrap()[0].id).unwrap().unwrap();
    for i in &items {
        let m = chat::message(&h.st.db, &i.id).unwrap();
        assert_eq!((m.role.as_str(), m.run_id.as_deref(), m.author_id.as_deref()), ("agent", Some(s.run_id.as_str()), Some(kade.actor_id.as_str())));
    }
    // a Board and chat only device reads them under Waiting for you, with KADE
    let waits = c.call("board", "waiting", json!({})).await.unwrap();
    for i in &items {
        let w = waits.as_array().unwrap().iter().find(|w| w["id"] == i.id).unwrap_or_else(|| panic!("{} in {waits}", i.ask.title));
        assert_eq!(w["project"]["name"], "Kade portal", "{w}");
    }
    let heard = h.heard.lock().unwrap().clone();
    assert!(heard.iter().any(|t| t == "chat_messages") && heard.iter().any(|t| t == "chat_threads"), "the window hears of them: {heard:?}");

    // the check is told to ask with ask_you, under Waiting for you
    let argv: Vec<String> = serde_json::from_value(h.calls().last().unwrap()["argv"].clone()).unwrap();
    let rules = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    assert!(rules.contains("checking the board for KADE") && rules.contains("(ask_you)") && rules.contains("under Waiting for you, with KADE")
            && rules.contains("three ready answers"), "{rules}");
    for gone in ["start_chat", "in a chat", "one chat", "Inbox"] {
        assert!(!rules.contains(gone), "{gone:?} in {rules}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_asked_from_elsewhere_before_you_wrote_anything_is_in_the_chat_you_write_in_first_and_your_first_message_hears_it() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, _) = seed(&h.st);
    // HT-47: a board check asks in its Coordinator's thread now; the Chief's ask_you with no chat in its token still asks here
    tools::call(&h.st, &chief, "ask_you", ask("CSV or JSON?", "KADE-1", json!([]))).await.unwrap();
    let main = h.main();
    assert_eq!(h.chats(), [main.clone()], "the main chat, and no other");
    assert_eq!(chat::waiting_items(&h.st.db).unwrap()[0].thread_id, main);
    assert_eq!(h.turn("What do you need?").await.status, "succeeded");
    let prompt = h.prompt();
    assert!(prompt.contains("You asked the user a question about KADE-1, \"CSV or JSON?\": CSV or JSON? I recommend the **first**."), "{prompt}");
    assert!(prompt.contains("This is your first answer in this chat") && !prompt.contains("could not be resumed"), "{prompt}");
    assert!(prompt.ends_with("What do you need?"), "{prompt}");
    assert_eq!(chat::waiting_items(&h.st.db).unwrap().len(), 1, "it still waits: the message answered nothing");
}

// ---- criteria 2 and 3: your answer ----

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_with_answers_item_reaches_the_chief_with_the_items_cards_named_and_the_item_stops_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, cards) = seed(&h.st);
    let c = commands(&h);
    h.turn("Good morning").await;
    let main = h.main();
    let first = main_chat::asks(&h.st, &chief, "CSV or JSON?", "question", &cards, "The agent asks CSV or JSON.");
    let other = main_chat::asks(&h.st, &chief, "May I assign it?", "approval", &cards[1..], "Nobody is on KADE-2.");
    // a card changed since it was asked: the Chief hears how it is now
    tasks::update(&h.st.db, &h.st.you_id, &cards[0], TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Which format?".into()), ..Default::default() }).unwrap();
    h.heard.lock().unwrap().clear();

    assert_eq!(c.answer("board", &main, "JSON, but  *indented*", &first).await, Ok(json!(main)));
    assert!(h.heard.lock().unwrap().iter().any(|t| t == "chat_messages"));
    assert_eq!(c.waits().await.iter().map(|i| i["id"].clone()).collect::<Vec<_>>(), [json!(other)], "it stops waiting as it is sent; the other still waits");
    h.idle().await;
    let prompt = h.prompt();
    let line = "[Hersir: this message answers what you asked Jeffrey in this chat, a question about KADE-1, KADE-2, \"CSV or JSON?\". You wrote:\nThe agent asks CSV or JSON.";
    assert!(prompt.contains(line), "{prompt}");
    let now = &prompt[prompt.find("The cards now:").expect("the cards now")..];
    assert!(now.contains("- KADE-1 \"Export invoices\": To do, on hold needs_decision: Which format?") && now.contains("- KADE-2 \"Import contacts\": To do, not on hold"), "{now}");
    assert!(prompt.ends_with("]\n\nJSON, but  *indented*"), "your message comes last, as you wrote it: {prompt}");
    // the chat keeps your message as written, with what it answers
    let m = chat::messages(&h.st.db, &main).unwrap().into_iter().rfind(|m| m.role == "user").unwrap();
    assert_eq!((m.body_md.as_deref(), m.meta), (Some("JSON, but  *indented*"), Some(json!({"answers": first, "device": {"id": "11111111-1111-4111-8111-111111111111", "name": "MacBook"}}))),
               "HT-177: sent from MacBook, it keeps that device too");
    assert!(chat::item(&h.st.db, &first).unwrap().ask.answered_at.is_some());

    // answered already, asked in no chat, or asked elsewhere: refused, and nothing is saved or started
    let before = (dump(&h.st), h.calls().len());
    assert_eq!(c.answer("full", &main, "CSV", &first).await.unwrap_err(), "You answered this already.");
    for id in ["gone", m.id.as_str()] {
        assert_eq!(c.answer("full", &main, "CSV", id).await.unwrap_err(), "What you answer isn't in this chat.", "{id}");
    }
    assert_eq!((dump(&h.st), h.calls().len()), before);
    // without answersItem, as a window from before sends it, a message answers nothing
    c.call("full", "send_chat", json!({"threadId": main, "text": "Thanks", "cli": null, "files": null})).await.unwrap();
    h.idle().await;
    assert!(!h.prompt().contains("this message answers"), "{}", h.prompt());
    assert_eq!(c.waits().await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ready_answer_is_sent_as_written_and_names_no_file_for_the_chief_to_attach() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, _) = seed(&h.st);
    let c = commands(&h);
    h.turn("Good morning").await;
    let main = h.main();
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "s3cret").unwrap();
    let path = secret.display().to_string();
    let args = |title: &str, answers: Value| ask(title, "KADE-1", answers);
    let asked = tools::call_in(&h.st, &chief, Some(&main), "ask_you", args("Which one?", json!(["  Use *CSV*, \"now\"  ", "Wait"]))).await.unwrap();
    let ready = asked["item"]["answers"][0].as_str().unwrap().to_string();
    assert_eq!(ready, "Use *CSV*, \"now\"");
    c.answer("full", &main, &ready, asked["item"]["id"].as_str().unwrap()).await.unwrap();
    h.idle().await;
    let m = chat::messages(&h.st.db, &main).unwrap().into_iter().rfind(|m| m.role == "user").unwrap();
    assert_eq!(m.body_md.as_deref(), Some(ready.as_str()));
    assert!(h.prompt().ends_with(&format!("]\n\n{ready}")), "{}", h.prompt());
    assert!(c.waits().await.is_empty());

    // a path in a ready answer is the Chief's own, not one you named; typed by you, it is
    let attach = || tools::call_in(&h.st, &chief, Some(&main), "attach_file", json!({"path": path, "task": "KADE-1"}));
    if path.chars().count() <= chat::ANSWER_MAX {
        let asked = tools::call_in(&h.st, &chief, Some(&main), "ask_you", args("Attach it?", json!([path]))).await.unwrap();
        c.answer("full", &main, &path, asked["item"]["id"].as_str().unwrap()).await.unwrap();
        h.idle().await;
        assert!(attach().await.is_err(), "a ready answer names no file");
    }
    h.turn(&format!("Attach {path} to KADE-1")).await;
    attach().await.expect("you named it");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_waits_in_the_queue_answers_at_once_and_taken_out_the_item_waits_again() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, cards) = seed(&h.st);
    let c = commands(&h);
    let main = h.main();
    let item = main_chat::asks(&h.st, &chief, "CSV or JSON?", "question", &cards[..1], "The agent asks CSV or JSON.");
    // HT-63: yours go into an answer under way now (ht63_send_in_answer_test); while it answers Claude Desktop they still wait
    // in the queue (GA-351)
    let done = app_chat::send_from_desktop(&h.st, None, "FAKE_CHAT_WAIT Good morning".into()).await.unwrap().done;
    h.until("the Chief is answering", || h.st.data_dir.join("chat/fake-waiting").exists()).await;
    let queued = || app_chat::queue(&h.st, &main).unwrap();
    c.answer("full", &main, "CSV", &item).await.unwrap();
    assert_eq!(queued().iter().map(|q| (q.body_md.as_str(), q.meta.clone())).collect::<Vec<_>>(), [("CSV", Some(json!({"answers": item, "device": {"id": "11111111-1111-4111-8111-111111111111", "name": "MacBook"}})))],
               "HT-177: queued from MacBook, it keeps that device too");
    assert!(c.waits().await.is_empty(), "it has its answer while the message waits");
    assert_eq!(c.answer("full", &main, "JSON", &item).await.unwrap_err(), "You answered this already.");
    // you take it out: the question waits again, and the window hears it
    h.heard.lock().unwrap().clear();
    c.call("full", "remove_queued_chat", json!({"id": queued()[0].id})).await.unwrap();
    assert!(h.heard.lock().unwrap().iter().any(|t| t == "chat_messages"));
    assert_eq!(c.waits().await.len(), 1);
    // another answer goes when the Chief is done, with one that answers nothing: each as written, the answer under its line
    c.answer("full", &main, "JSON", &item).await.unwrap();
    c.call("full", "send_chat", json!({"threadId": main, "text": "And hurry", "cli": null, "files": []})).await.unwrap();
    std::fs::write(h.st.data_dir.join("chat/fake-go"), "").unwrap();
    tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    h.until("the queue went", || queued().is_empty() && h.calls().len() == 2).await;
    h.idle().await;
    let prompt = h.prompt();
    assert!(prompt.contains("(2 messages, written while you answered, oldest first:)\n\n[Hersir: this message answers what you asked Jeffrey in this chat, a question about KADE-1, \"CSV or JSON?\"."), "{prompt}");
    assert!(prompt.ends_with("]\n\nJSON\n\nAnd hurry"), "{prompt}");
    assert!(c.waits().await.is_empty());
}

// ---- a message that answers nothing ----

#[tokio::test(flavor = "multi_thread")]
async fn the_resumed_session_hears_once_what_was_asked_from_elsewhere_since_its_last_answer() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, cards) = seed(&h.st);
    h.turn("Good morning").await;
    // HT-47: a board check asks in its Coordinator's thread now; the Chief's ask_you with no chat in its token still asks here
    for (title, card) in [("CSV or JSON?", "KADE-1"), ("Who builds it?", "KADE-2")] {
        tools::call(&h.st, &chief, "ask_you", ask(title, card, json!([]))).await.unwrap();
    }
    let items = chat::waiting_items(&h.st.db).unwrap();
    app_chat::dismiss_item(&h.st, &items[0].id).unwrap();
    h.turn("Anything new?").await;
    let prompt = h.prompt();
    assert!(prompt.contains("[Hersir: since your last answer here, you asked Jeffrey this in this chat from elsewhere, like a board check:\n\
                             - a question about KADE-1, \"CSV or JSON?\": CSV or JSON? I recommend the **first**.\n\
                             - a question about KADE-2, \"Who builds it?\" (no longer waits): Who builds it? I recommend the **first**.]"), "{prompt}");
    assert!(prompt.ends_with("Anything new?"), "{prompt}");
    // the session knows them now
    h.turn("And now?").await;
    assert!(!h.prompt().contains("from elsewhere"), "{}", h.prompt());
    // what it asks in an answer of its own, the session knows too
    h.will_call(json!([["ask_you", ask("Which plan?", "KADE-1", json!([]))]]));
    h.turn("Ask me about the plan").await;
    assert_eq!(chat::waiting_items(&h.st.db).unwrap()[0].ask.title, "Which plan?", "the later question took the earlier one's place");
    assert_eq!(chat::waiting_items(&h.st.db).unwrap().len(), 1);
    h.turn("Let me think").await;
    assert!(!h.prompt().contains("from elsewhere") && !h.prompt().contains("Which plan?"), "{}", h.prompt());
    // one answered with its own line isn't told twice
    comments::add(&h.st.db, &h.st.you_id, &cards[1], "Look again", None).unwrap();
    tools::call(&h.st, &chief, "ask_you", ask("Is it done?", "KADE-2", json!([]))).await.unwrap();
    let id = chat::waiting_items(&h.st.db).unwrap()[0].id.clone();
    let sent = app_chat::send_answer(&h.st, None, "Yes".into(), None, vec![], Some(id), None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    let prompt = h.prompt();
    assert!(prompt.contains("this message answers what you asked") && !prompt.contains("from elsewhere") && prompt.matches("Is it done?").count() == 2, "{prompt}");
}

// ---- dismiss ----

#[tokio::test(flavor = "multi_thread")]
async fn dismiss_item_puts_one_away_from_a_board_and_chat_only_device_too_and_it_stays_to_read() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, cards) = seed(&h.st);
    let c = commands(&h);
    let item = main_chat::asks(&h.st, &chief, "CSV or JSON?", "question", &cards[..1], "The agent asks CSV or JSON.");
    h.heard.lock().unwrap().clear();
    assert_eq!(c.call("board", "dismiss_item", json!({"id": item})).await, Ok(Value::Null));
    assert!(c.waits().await.is_empty());
    assert!(h.heard.lock().unwrap().iter().any(|t| t == "chat_messages"));
    let all = c.call("full", "chat_messages", json!({"threadId": h.main()})).await.unwrap();
    assert_eq!((all[0]["bodyMd"].as_str(), all[0]["item"]["waiting"].as_bool()), (Some("The agent asks CSV or JSON."), Some(false)), "{all}");
    assert_eq!(c.call("full", "dismiss_item", json!({"id": item})).await, Ok(Value::Null), "again is fine");
    assert!(c.call("full", "dismiss_item", json!({"id": "gone"})).await.is_err());
    assert!(h.calls().is_empty(), "no answer started");
}

// ---- from before ----

#[tokio::test(flavor = "multi_thread")]
async fn at_the_start_the_chats_the_chief_started_that_still_wait_become_one_item_each_once() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let (chief, cards) = seed(&h.st);
    h.turn("Good morning").await;
    let main = h.main();
    let (question, _) = chat::start_lead_chat(&h.st.db, &chief, "CSV or JSON?", "question", &cards[..1], "The agent asks CSV or JSON.", None).unwrap();
    chat::start_lead_chat(&h.st.db, &chief, "May I assign it?", "approval", &cards[1..], "Nobody is on KADE-2.", None).unwrap();
    assert!(chat::waiting_items(&h.st.db).unwrap().is_empty());
    let chats = h.chats();
    h.quit().await;

    let h = start(dir.path());
    let items = chat::waiting_items(&h.st.db).unwrap();
    assert_eq!(items.iter().map(|i| (i.thread_id.as_str(), i.ask.title.as_str(), i.ask.tasks.join(" "), i.body_md.as_str())).collect::<Vec<_>>(),
               [(main.as_str(), "May I assign it?", "KADE-2".to_string(), "Nobody is on KADE-2."), (main.as_str(), "CSV or JSON?", "KADE-1".into(), "The agent asks CSV or JSON.")]);
    assert_eq!(h.chats(), chats, "no chat made or gone, in the same order");
    assert!(!chat::get_thread(&h.st.db, &question).unwrap().waiting);
    assert_eq!(chat::messages(&h.st.db, &question).unwrap().len(), 1, "there to read");
    // you answer one: the Chief hears it as any other
    let sent = app_chat::send_answer(&h.st, None, "JSON".into(), None, vec![], Some(items[1].id.clone()), None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    let prompt = h.prompt();
    assert!(prompt.contains("a question about KADE-1, \"CSV or JSON?\". You wrote:\nThe agent asks CSV or JSON."), "{prompt}");
    assert!(prompt.contains("- an approval for KADE-2, \"May I assign it?\": Nobody is on KADE-2."), "the session never heard of the other: {prompt}");
    h.quit().await;

    let h = start(dir.path());
    assert_eq!(chat::waiting_items(&h.st.db).unwrap().into_iter().map(|i| i.ask.title).collect::<Vec<_>>(), ["May I assign it?"], "none added by another start");
}
