// Linux and macOS only: the Chief's turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-6 QA: one chat with the Chief, the main chat. The commands run as the window and a device run them
//! (`dispatch::handler` over Tauri's mock app calls the same `commands::…` as `generate_handler!`).
//! - `main_chat` gives the same chat each time, also after a restart, and makes one only when you wrote in none.
//! - A message that names no chat goes there and resumes its session, also after a restart.
//! - A message, Send now and Answer on in any other chat are refused with the card's sentence and change nothing, from the
//!   window and from a device. HT-8: Claude Desktop writes in the main chat too, and in no other.
//! - Runs on picked with a message that names no chat moves the main chat; with one that names the chat it is left out.
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_core::model::*;
use gizai_core::{chat, projects, settings, team};
use gizai_lib::remote::{Caller, Handler, dispatch};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
/// Word for word as the card has it.
const EARLIER: &str = "This is an earlier chat. Write in the chat with the Chief.";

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

/// Hersir on the data in `dir`, with its socket served. `heard`: what its window hears.
struct H {
    st: AppState,
    heard: Arc<Mutex<Vec<String>>>,
    server: tokio::task::JoinHandle<()>,
}

/// The commands, as a window or a device (`device`) runs them. Tauri's mock app never lets go
/// of the state it manages, so a test that starts Hersir again on the same data makes none.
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

/// The Chief (Team Lead, Chat on) and project KADE: the Chief's id.
fn seed(st: &AppState) -> String {
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap()
}

impl Commands {
    /// The command as MacBook's window runs it here, with its scope: its answer, or (sentence, kind).
    async fn call(&self, scope: &str, cmd: &str, args: Value) -> Result<Value, (String, String)> {
        let (handler, st, cmd) = (self.device.clone(), self.st.clone(), cmd.to_string());
        let caller = Caller { device_id: "11111111-1111-4111-8111-111111111111".into(), name: "MacBook".into(), scope: scope.into() };
        tokio::task::spawn_blocking(move || handler(&st, &caller, &cmd, &args)).await.unwrap()
    }
}

impl H {
    /// What the command `main_chat` answers: the chat's id.
    fn main(&self) -> String {
        app_chat::main_chat(&self.st).unwrap().id
    }
    async fn turn(&self, thread: Option<&str>, text: &str) -> (String, app_chat::TurnSummary) {
        self.turn_on(thread, text, None).await
    }
    async fn turn_on(&self, thread: Option<&str>, text: &str, cli: Option<&str>) -> (String, app_chat::TurnSummary) {
        let (id, done) = app_chat::send_on(&self.st, thread.map(str::to_string), text.into(), cli.map(str::to_string), None).await.unwrap();
        (id, tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap())
    }
    /// No chat is being answered any more.
    async fn idle(&self) {
        for _ in 0..600 {
            if app_chat::live(&self.st).is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("still answering: {:?}", app_chat::live(&self.st).len());
    }
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn chats(&self) -> usize {
        chat::list_threads(&self.st.db).unwrap().len()
    }
    fn session(&self, thread: &str) -> Option<String> {
        chat::get_thread(&self.st.db, thread).unwrap().session_id
    }
    /// What you wrote in the chat, oldest first.
    fn yours(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "user").map(|m| m.body_md.unwrap_or_default()).collect()
    }
    /// Hersir quits: its state is gone and its data free to open again.
    async fn quit(self) {
        let data = self.st.data_dir.clone();
        self.server.abort();
        let _ = self.server.await;
        drop(self.st);
        data_lock::released(&data).await;
    }
}

/// The session a start of Claude Code resumes (`--resume`).
fn resumes(call: &Value) -> Option<String> {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv.iter().position(|a| a == "--resume").map(|i| argv[i + 1].clone())
}

/// A message you typed in `thread`, saved with no answer behind it.
fn say(st: &AppState, thread: &str, text: &str) {
    chat::add_message(&st.db, chat::NewMessage { thread_id: thread.into(), role: "user".into(), author_id: Some(st.you_id.clone()),
        body_md: Some(text.into()), ..Default::default() }).unwrap();
}

/// The chat From Claude Desktop as a Hersir from before HT-8 made it, with a message Claude Desktop sent in it: its id.
fn from_claude_desktop(st: &AppState, chief: &str) -> String {
    let id = chat::create_thread(&st.db, &st.you_id, chief, "From Claude Desktop").unwrap();
    settings::set(&st.db, "claude_desktop_chat", &id).unwrap();
    chat::add_message(&st.db, chat::NewMessage { thread_id: id.clone(), role: "user".into(), author_id: Some(st.you_id.clone()),
        body_md: Some("Which cards are stuck?".into()), meta: Some(chat::desktop_meta()), ..Default::default() }).unwrap();
    id
}

/// Every row of the chats, their messages and queues, the runs and the settings, as text: to see that a call changed nothing.
fn dump(st: &AppState) -> Vec<String> {
    st.db.read(|c| {
        let mut out = vec![];
        for table in ["chat_threads", "chat_messages", "chat_queue", "runs", "settings", "files", "api_tokens"] {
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

// ---- main_chat ----

#[tokio::test(flavor = "multi_thread")]
async fn two_calls_of_the_command_main_chat_give_the_same_chat_in_the_window_and_on_a_device() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let chief = seed(&h.st);
    let c = commands(&h);
    h.heard.lock().unwrap().clear();
    let first = c.call("full", "main_chat", json!({})).await.unwrap();
    assert_eq!((first["title"].as_str(), first["agentId"].as_str()), (Some("Chat with the Chief"), Some(chief.as_str())), "{first}");
    assert_eq!(h.heard.lock().unwrap().iter().filter(|t| *t == "chat_threads").count(), 1, "the window hears of the new chat");
    let id = first["id"].as_str().unwrap().to_string();
    let again = c.call("full", "main_chat", json!({})).await.unwrap();
    assert_eq!(again, first, "the same chat, as it was");
    assert_eq!(h.heard.lock().unwrap().iter().filter(|t| *t == "chat_threads").count(), 1, "and nothing to hear the second time");
    // a Board and chat only device gets it too
    assert_eq!(c.call("board", "main_chat", json!({})).await.unwrap()["id"], id.as_str());
    c.call("full", "rename_chat", json!({"threadId": id, "title": "Mine"})).await.unwrap();
    let renamed = c.call("full", "main_chat", json!({})).await.unwrap();
    assert_eq!((renamed["id"].as_str(), renamed["title"].as_str()), (Some(id.as_str()), Some("Mine")));
    assert_eq!(h.chats(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_the_same_chat_after_a_restart_and_exactly_one_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    seed(&h.st);
    let id = h.main();
    assert_eq!(h.main(), id);
    h.quit().await;

    let h = start(dir.path());
    assert_eq!(h.main(), id, "after a restart");
    assert_eq!(h.main(), id);
    assert_eq!(h.chats(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn on_data_from_before_it_is_the_chat_you_wrote_in_last_and_stays_it() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let chief = seed(&h.st);
    let mut chats = vec![];
    for (i, title) in ["Older", "Last", "Newer without you"].into_iter().enumerate() {
        let id = chat::create_thread(&h.st.db, &h.st.you_id, &chief, title).unwrap();
        let (role, author) = if i == 2 { ("agent", &chief) } else { ("user", &h.st.you_id) };
        chat::add_message(&h.st.db, chat::NewMessage { thread_id: id.clone(), role: role.into(), author_id: Some(author.clone()),
            body_md: Some("Hello".into()), ..Default::default() }).unwrap();
        tokio::time::sleep(Duration::from_millis(3)).await;
        chats.push(id);
    }
    let (question, _) = chat::start_lead_chat(&h.st.db, &chief, "KADE-1?", "question", &[], "CSV or JSON?", None).unwrap();
    assert_eq!(h.main(), chats[1]);
    assert_eq!(h.chats(), 4, "none made");
    // a newer message elsewhere, and a restart: still that one
    chat::add_message(&h.st.db, chat::NewMessage { thread_id: chats[0].clone(), role: "user".into(), author_id: Some(h.st.you_id.clone()),
        body_md: Some("Later".into()), ..Default::default() }).unwrap();
    assert_eq!(h.main(), chats[1]);
    h.quit().await;
    let h = start(dir.path());
    assert_eq!(h.main(), chats[1]);
    assert_ne!(h.main(), question);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_chief_main_chat_gives_the_chat_you_have_and_else_says_to_set_one_up_and_makes_none() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let c = commands(&h);
    let e = c.call("full", "main_chat", json!({})).await.unwrap_err();
    assert_eq!(e, ("Set up the Chief first: an agent with Chat turned on (Team page → Add agent).".to_string(), "failed".to_string()));
    assert_eq!(h.chats(), 0);

    let chief = seed(&h.st);
    let id = h.main();
    let m = team::agent(&h.st.db, &chief).unwrap();
    team::update_agent(&h.st.db, &h.st.you_id, &chief, AgentInput { name: m.name, role_key: m.role_key, chat_enabled: Some(false), ..Default::default() }).unwrap();
    assert_eq!(h.main(), id, "there to read while no agent is the Chief");
}

// ---- its session ----

#[tokio::test(flavor = "multi_thread")]
async fn the_next_answer_resumes_the_main_chats_session_whether_the_message_names_it_or_not_also_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    seed(&h.st);
    let id = h.main();
    // the first message, that names no chat
    let (thread, s) = h.turn(None, "What is going on?").await;
    assert_eq!((thread.as_str(), s.status.as_str()), (id.as_str(), "succeeded"));
    let session = h.session(&id).expect("a session");
    assert_eq!(resumes(&h.calls()[0]), None, "its first answer starts the session");
    // the next ones: without its id, as New chat sends, and with it
    for (named, text) in [(None, "And now?"), (Some(id.as_str()), "And after that?")] {
        let (thread, s) = h.turn(named, text).await;
        assert_eq!((thread.as_str(), s.status.as_str()), (id.as_str(), "succeeded"));
        assert_eq!(resumes(h.calls().last().unwrap()).as_deref(), Some(session.as_str()), "{text}");
        assert_eq!(h.session(&id).as_deref(), Some(session.as_str()));
    }
    h.quit().await;

    let h = start(dir.path());
    assert_eq!(h.main(), id);
    let (thread, s) = h.turn(None, "Good morning").await;
    assert_eq!((thread.as_str(), s.status.as_str()), (id.as_str(), "succeeded"));
    assert_eq!(resumes(h.calls().last().unwrap()).as_deref(), Some(session.as_str()), "after a restart");
    assert_eq!(h.yours(&id), ["What is going on?", "And now?", "And after that?", "Good morning"]);
    assert_eq!(h.chats(), 1, "no second chat");
}

// ---- an earlier chat ----

#[tokio::test(flavor = "multi_thread")]
async fn a_message_in_an_earlier_chat_is_refused_with_the_cards_sentence_from_the_window_and_a_device() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let chief = seed(&h.st);
    let c = commands(&h);
    let main = h.main();
    // an older chat of yours, ones the Chief started (one you answered before), and the one From Claude Desktop from before HT-8
    let older = chat::create_thread(&h.st.db, &h.st.you_id, &chief, "An older chat").unwrap();
    let (question, _) = chat::start_lead_chat(&h.st.db, &chief, "KADE-1?", "question", &[], "CSV or JSON?", None).unwrap();
    let (approval, _) = chat::start_lead_chat(&h.st.db, &chief, "Merge?", "approval", &[], "Shall I merge?", None).unwrap();
    chat::add_message(&h.st.db, chat::NewMessage { thread_id: approval.clone(), role: "user".into(), author_id: Some(h.st.you_id.clone()),
        body_md: Some("Yes".into()), ..Default::default() }).unwrap();
    let desktop = from_claude_desktop(&h.st, &chief);
    let before = dump(&h.st);
    let want = || Err((EARLIER.to_string(), "failed".to_string()));
    for (what, id) in [("an older chat", &older), ("a question", &question), ("an approval", &approval), ("From Claude Desktop", &desktop)] {
        let args = json!({"threadId": id, "text": "Hello", "cli": null, "files": null});
        assert_eq!(c.call("full", "send_chat", args.clone()).await, want(), "{what}, from a device");
        assert_eq!(c.call("board", "send_chat", args).await, want(), "{what}, from a Board and chat only device");
        assert_eq!(c.call("full", "send_chat_queue", json!({"threadId": id})).await, want(), "{what}, Send now");
        // the window's own function, with nothing typed too: the same sentence
        assert_eq!(app_chat::send(&h.st, Some(id.clone()), "  ".into(), None).await.err().as_deref(), Some(EARLIER), "{what}");
    }
    // one that isn't there says so
    let e = c.call("full", "send_chat", json!({"threadId": "gone", "text": "Hello", "cli": null, "files": null})).await.unwrap_err();
    assert!(e.0 != EARLIER && e.0.contains("gone"), "{e:?}");
    assert_eq!(dump(&h.st), before, "nothing saved, queued or started");
    assert!(h.calls().is_empty() && app_chat::live(&h.st).is_empty());

    // reading them still works, and the main chat takes the same message
    assert!(c.call("full", "chat_messages", json!({"threadId": question})).await.unwrap().to_string().contains("CSV or JSON?"));
    let sent = c.call("board", "send_chat", json!({"threadId": main, "text": "Hello", "cli": null, "files": null})).await.unwrap();
    assert_eq!(sent, json!(main));
    h.idle().await;
    let sent = c.call("full", "send_chat", json!({"threadId": null, "text": "Hello again", "cli": null, "files": null})).await.unwrap();
    assert_eq!(sent, json!(main));
    h.idle().await;
    assert_eq!(h.yours(&main), ["Hello", "Hello again"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn send_now_and_answer_on_in_an_earlier_chat_are_refused_and_its_queue_stays_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let chief = seed(&h.st);
    let c = commands(&h);
    h.main();
    // from before: a message that waited for Send now, and a note that an answer hit a limit
    let older = chat::create_thread(&h.st.db, &h.st.you_id, &chief, "An older chat").unwrap();
    chat::enqueue(&h.st.db, &h.st.you_id, &older, "Waited here").unwrap();
    chat::hold_queue(&h.st.db, &older).unwrap();
    let yours = chat::add_message(&h.st.db, chat::NewMessage { thread_id: older.clone(), role: "user".into(), author_id: Some(h.st.you_id.clone()),
        body_md: Some("Plan the week".into()), ..Default::default() }).unwrap();
    let note = chat::add_message(&h.st.db, chat::NewMessage { thread_id: older.clone(), role: "system".into(), body_md: Some("A limit".into()),
        meta: Some(json!({"kind": "limit", "cli": "claude_code", "messageIds": [yours.id]})), ..Default::default() }).unwrap();
    let before = dump(&h.st);
    assert_eq!(c.call("full", "send_chat_queue", json!({"threadId": older})).await, Err((EARLIER.to_string(), "failed".to_string())));
    let args = json!({"threadId": older, "cli": "claude_code", "noteId": note.id});
    assert_eq!(c.call("full", "answer_chat_on", args).await, Err((EARLIER.to_string(), "failed".to_string())));
    assert_eq!(dump(&h.st), before);
    // what waits there can still be read and removed
    let queue = c.call("full", "chat_queue", json!({"threadId": older})).await.unwrap();
    assert_eq!(queue[0]["bodyMd"], "Waited here", "{queue}");
    c.call("full", "remove_queued_chat", json!({"id": queue[0]["id"]})).await.unwrap();
    assert!(chat::queue(&h.st.db, &older).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_desktop_writes_in_the_main_chat_named_or_not_and_in_no_earlier_one() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    let chief = seed(&h.st);
    let main = h.main();
    let older = chat::create_thread(&h.st.db, &h.st.you_id, &chief, "An older chat").unwrap();
    // the one it wrote in before HT-8, with a message that waited there for Send now
    let desktop = from_claude_desktop(&h.st, &chief);
    chat::enqueue_with_meta(&h.st.db, &h.st.you_id, &desktop, "Waited here", &[], Some(&chat::desktop_meta())).unwrap();
    chat::hold_queue(&h.st.db, &desktop).unwrap();
    let before = dump(&h.st);
    for id in [&older, &desktop] {
        assert_eq!(app_chat::send_from_desktop(&h.st, Some(id.clone()), "Hello".into()).await.err().as_deref(), Some(EARLIER));
        assert_eq!(app_chat::send_queue(&h.st, id, None).await.err().as_deref(), Some(EARLIER));
    }
    assert_eq!(dump(&h.st), before);
    for (named, text) in [(None, "One"), (Some(main.clone()), "Two")] {
        let sent = app_chat::send_from_desktop(&h.st, named, text.into()).await.unwrap();
        assert_eq!(sent.thread_id, main);
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
    }
    assert_eq!(h.yours(&main), ["One", "Two"]);
    assert!(chat::messages(&h.st.db, &main).unwrap().iter().filter(|m| m.role == "user").all(|m| m.from_desktop()), "both marked");
    assert_eq!((h.main(), h.chats()), (main, 3), "no chat made");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chat_from_claude_desktop_from_before_stays_to_read_unless_you_wrote_there_last() {
    for yours_last in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        // data from before HT-6: no main chat kept yet, your own chat, and the one From Claude Desktop, written in later
        let h = start(dir.path());
        let chief = seed(&h.st);
        let mine = chat::create_thread(&h.st.db, &h.st.you_id, &chief, "My chat").unwrap();
        say(&h.st, &mine, "Typed in my chat");
        let desktop = from_claude_desktop(&h.st, &chief);
        if yours_last {
            say(&h.st, &desktop, "Typed in Claude Desktop's chat");
        }
        h.quit().await;

        let h = start(dir.path());
        let want = if yours_last { &desktop } else { &mine };
        let sent = app_chat::send_from_desktop(&h.st, None, "After the update".into()).await.unwrap();
        assert_eq!(&sent.thread_id, want, "yours last in Claude Desktop's: {yours_last}");
        h.idle().await;
        assert_eq!((&h.main(), h.chats()), (want, 2));
        let earlier = if yours_last { &mine } else { &desktop };
        assert_eq!(app_chat::send_from_desktop(&h.st, Some(earlier.clone()), "Hello".into()).await.err().as_deref(), Some(EARLIER));
        assert!(!h.yours(earlier).is_empty(), "there to read");
    }
}

// ---- Runs on ----

#[tokio::test(flavor = "multi_thread")]
async fn runs_on_picked_with_a_message_that_names_no_chat_moves_the_main_chat_and_with_its_id_it_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    seed(&h.st);
    let all = gizai_core::clis::save(&h.st.db, vec![gizai_core::clis::Cli { name: "Claude Code 2".into(), kind: "claude_code".into(), command: FAKE.into(),
        env: vec![format!("CLAUDE_CONFIG_DIR={}", dir.path().join("acct-2").display())], ..Default::default() }]).unwrap();
    let two = all.into_iter().find(|c| c.name == "Claude Code 2").unwrap().id;
    let main = h.main();
    h.turn(None, "First question").await;
    let cli = || chat::get_thread(&h.st.db, &main).unwrap().cli;
    assert_eq!(cli(), None, "on the Chief's");
    // named: what was picked is left out, as before
    let (_, s) = h.turn_on(Some(&main), "Second question", Some(&two)).await;
    assert_eq!((s.status.as_str(), cli()), ("succeeded", None));
    // under New chat: the main chat moves there, says so, and gets the conversation handed over
    let (thread, s) = h.turn_on(None, "Third question", Some(&two)).await;
    assert_eq!((thread.as_str(), s.status.as_str()), (main.as_str(), "succeeded"));
    assert_eq!(cli().as_deref(), Some(two.as_str()));
    let last = h.calls().pop().unwrap();
    assert_eq!(resumes(&last), None, "the session is in the other account");
    let prompt = last["prompt"].as_str().unwrap();
    assert!(prompt.contains("First question") && prompt.ends_with("Third question"), "{prompt}");
    let notes: Vec<String> = chat::messages(&h.st.db, &main).unwrap().into_iter().filter(|m| m.role == "system").map(|m| m.body_md.unwrap_or_default()).collect();
    assert_eq!(notes, ["Now on Claude Code 2. The conversation so far was handed over."]);
    // nothing picked: it stays where it is, and resumes there
    let (_, s) = h.turn(None, "Fourth question").await;
    assert_eq!((s.status.as_str(), cli().as_deref()), ("succeeded", Some(two.as_str())));
    assert!(resumes(&h.calls().pop().unwrap()).is_some());
    // one that can't run the chat is refused, and changes nothing
    let before = dump(&h.st);
    assert!(app_chat::send_on(&h.st, None, "Fifth question".into(), Some("not-a-cli".into()), None).await.is_err());
    assert_eq!(dump(&h.st), before);
}

// ---- the first start ----

#[tokio::test(flavor = "multi_thread")]
async fn two_first_messages_at_once_go_in_one_chat() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    seed(&h.st);
    let (a, b) = tokio::join!(app_chat::send(&h.st, None, "One".into(), None), app_chat::send(&h.st, None, "Two".into(), None));
    let ((a, _), (b, _)) = (a.unwrap(), b.unwrap());
    assert_eq!(a, b);
    h.idle().await;
    let mut yours = h.yours(&a);
    yours.sort();
    assert_eq!(yours, ["One", "Two"]);
    assert_eq!(h.chats(), 1);
    assert_eq!(h.main(), a);
}
