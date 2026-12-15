// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-63 QA: a message sent while the Chief answers goes into that answer, as in Claude Code. End to end with the fake
//! Claude Code (fake-claude-chat.py, never the real one), whose FAKE_TAKE_LINES takes in the user lines written on its stdin
//! during the answer and echoes them (`--replay-user-messages`), and whose FAKE_LATE_TURN takes one in after its result.
//! - Main chat: the message shows in the chat at once (a message event, not Queued, status "sent"), the fake gets it as a user
//!   line with the message's id during that answer, and no answer follows for it. An echo with a uuid of the CLI's own counts
//!   by its text. With its files, the line names them. One taken in after the result, in a turn of its own, isn't sent again.
//! - One the answer ended before reading goes as the next answer by itself, in the same session, and shows once.
//! - After a stopped or failed answer, one it didn't read leaves the chat (a removed event) and waits in the queue for
//!   Send now, with its id; Send now sends it.
//! - A message that waits in the queue (Claude Desktop's) still goes by itself when the answer is done.
//! - HT-7: an answer to what the Chief asked you goes into the answer with the line that says what it answers, and the question
//!   waits no more; one a stopped answer didn't read waits in the queue still answering it, and taken out, the question waits
//!   again.
//! - A Coordinator's conversation: your message goes into its answer, one it didn't read goes as its next answer, and what
//!   the Chief hands on there still waits in its queue and goes after the answer.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_core::chat;
use gizai_core::model::*;
use gizai_core::{projects, team};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::Value;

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

struct T {
    st: AppState,
    chief: String,
    kade: String,
    /// What the window heard: `chat:<kind>` for each chat event, `chat-changed`, `rows:<table>`.
    notes: Arc<Mutex<Vec<String>>>,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let notes: Arc<Mutex<Vec<String>>> = Arc::default();
    let n2 = notes.clone();
    let mut st = gizai_lib::open_state(dir.path().join("data"), Arc::new(move |n: Note| {
        let s: Vec<String> = match n {
            Note::ChatEvents { thread_id: _, events } => events.iter()
                .map(|event| format!("chat:{}", serde_json::to_value(event).unwrap()["kind"].as_str().unwrap())).collect(),
            Note::ChatChanged => vec!["chat-changed".into()],
            Note::RowsChanged(t) => vec![format!("rows:{t}")],
            _ => vec!["other".into()],
        };
        n2.lock().unwrap().extend(s);
    })).unwrap();
    st.mcp_socket = st.data_dir.join("mcp.sock");
    st.mcp_shim = Some(shim());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let kade = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, chief, kade, notes, _dir: dir, _server: server }
}

impl T {
    fn chat_dir(&self) -> PathBuf {
        self.st.data_dir.join("chat")
    }
    /// Each run of the fake: {argv, prompt, …} (fake-calls.jsonl).
    fn calls(&self) -> Vec<Value> {
        lines(&self.chat_dir().join("fake-calls.jsonl"))
    }
    /// The user lines the fake took in during an answer: {uuid, text, late} (fake-said.jsonl).
    fn said(&self) -> Vec<Value> {
        lines(&self.chat_dir().join("fake-said.jsonl"))
    }
    /// Ready for a turn that waits (FAKE_CHAT_WAIT): no fake-waiting or fake-go left from an earlier one.
    fn fresh_wait(&self) {
        let _ = std::fs::remove_file(self.chat_dir().join("fake-waiting"));
        let _ = std::fs::remove_file(self.chat_dir().join("fake-go"));
    }
    async fn waits(&self) {
        let f = self.chat_dir().join("fake-waiting");
        until("the fake to start and wait", || f.exists()).await;
    }
    fn go(&self) {
        std::fs::write(self.chat_dir().join("fake-go"), "").unwrap();
    }
    fn heard(&self) -> Vec<String> {
        self.notes.lock().unwrap().clone()
    }
    fn users(&self, thread: &str) -> Vec<(String, String)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "user")
            .map(|m| (m.id, m.body_md.unwrap_or_default())).collect()
    }
    fn agents(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "agent").map(|m| m.body_md.unwrap_or_default()).collect()
    }
    fn queue(&self, thread: &str) -> Vec<(String, String, bool)> {
        chat::queue(&self.st.db, thread).unwrap().into_iter().map(|q| (q.id, q.body_md, q.held)).collect()
    }
    fn live(&self, thread: &str) -> bool {
        app_chat::live(&self.st).iter().any(|l| l.thread_id == thread)
    }
    async fn idle(&self, thread: &str) {
        until("the chat to be done", || !self.live(thread) && chat::queue(&self.st.db, thread).unwrap().iter().all(|q| q.held)).await;
    }
    /// Starts the Chief's answer in the main chat on `text`, and waits until the fake waits for fake-go (FAKE_CHAT_WAIT).
    async fn answering(&self, text: &str) -> (String, tokio::task::JoinHandle<app_chat::TurnSummary>) {
        self.fresh_wait();
        let (thread, done) = app_chat::send(&self.st, None, text.into(), None).await.unwrap();
        self.waits().await;
        (thread, done)
    }
    /// Sends `text` in the chat while the Chief answers: (its id, its handle's status).
    async fn send_now(&self, thread: &str, text: &str) -> (String, String) {
        let sent = app_chat::send_message(&self.st, Some(thread.into()), text.into(), None, vec![], None).await.unwrap();
        assert_eq!(sent.thread_id, thread);
        let status = tokio::time::timeout(Duration::from_secs(5), sent.done).await.expect("its handle resolves at once").unwrap().status;
        (sent.message_id, status)
    }
}

fn lines(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn argv_of(call: &Value) -> Vec<String> {
    serde_json::from_value(call["argv"].clone()).unwrap()
}

fn session_of(call: &Value) -> String {
    let argv = argv_of(call);
    let at = argv.iter().position(|a| a == "--session-id" || a == "--resume").expect("a session");
    argv[at + 1].clone()
}

async fn until(what: &str, ok: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !ok() {
        assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn finished(done: tokio::task::JoinHandle<app_chat::TurnSummary>) -> app_chat::TurnSummary {
    tokio::time::timeout(Duration::from_secs(30), done).await.expect("the answer finished").unwrap()
}

// ---- the main chat ----

#[tokio::test]
async fn a_message_sent_while_the_chief_answers_shows_at_once_and_goes_into_that_answer_as_a_user_line() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_TAKE_LINES 1 run sleep 5 three times, then say done").await;
    t.notes.lock().unwrap().clear();
    let (id, status) = t.send_now(&thread, "also end with the word PINEAPPLE").await;
    // at once: in the chat, not in the queue, and the window hears it as a message
    assert_eq!(status, "sent");
    assert_eq!(t.users(&thread).last(), Some(&(id.clone(), "also end with the word PINEAPPLE".to_string())));
    assert!(t.queue(&thread).is_empty(), "not Queued: {:?}", t.queue(&thread));
    // chat events go to the window in batches (GA-191)
    until("the window to hear the message", || t.heard().contains(&"chat:message".to_string())).await;
    assert!(t.live(&thread), "the answer still runs");

    t.go();
    let s = finished(done).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    // the CLI got it during that answer, as a user line with the message's id, and echoed it
    let said = t.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!((said[0]["uuid"].as_str(), said[0]["text"].as_str(), said[0]["late"].as_bool()),
               (Some(id.as_str()), Some("also end with the word PINEAPPLE"), Some(false)));
    let calls = t.calls();
    assert_eq!(calls.len(), 1, "no answer of its own after it: {calls:?}");
    let argv = argv_of(&calls[0]);
    let at = argv.iter().position(|a| a == "--include-partial-messages").unwrap();
    assert_eq!(argv[at + 1], "--replay-user-messages", "{argv:?}");
    // the answer read it, and it shows once, in the order it was written
    assert!(t.agents(&thread).last().unwrap().ends_with("Read during the answer: also end with the word PINEAPPLE"), "{:?}", t.agents(&thread));
    assert_eq!(t.users(&thread).iter().map(|(_, b)| b.as_str()).collect::<Vec<_>>(),
               ["FAKE_CHAT_WAIT FAKE_TAKE_LINES 1 run sleep 5 three times, then say done", "also end with the word PINEAPPLE"]);
    t.idle(&thread).await;
    assert!(t.queue(&thread).is_empty());
}

#[tokio::test]
async fn two_messages_sent_while_it_answers_both_go_into_that_answer_in_order() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_TAKE_LINES 2 Good morning").await;
    let (first, s1) = t.send_now(&thread, "first").await;
    let (second, s2) = t.send_now(&thread, "second").await;
    assert_eq!((s1.as_str(), s2.as_str()), ("sent", "sent"));
    t.go();
    assert_eq!(finished(done).await.status, "succeeded");
    let said: Vec<(String, String)> = t.said().iter().map(|l| (l["uuid"].as_str().unwrap().into(), l["text"].as_str().unwrap().into())).collect();
    assert_eq!(said, [(first, "first".to_string()), (second, "second".to_string())]);
    assert_eq!(t.calls().len(), 1);
    assert!(t.agents(&thread).last().unwrap().ends_with("Read during the answer: first | second"));
}

#[tokio::test]
async fn an_echo_with_a_uuid_of_the_clis_own_still_counts_by_its_text_and_the_message_isnt_sent_again() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_TAKE_LINES 1 FAKE_ECHO_OTHER_UUID Good morning").await;
    let (_, status) = t.send_now(&thread, "and the weather?").await;
    assert_eq!(status, "sent");
    t.go();
    assert_eq!(finished(done).await.status, "succeeded");
    t.idle(&thread).await;
    assert_eq!(t.said().len(), 1);
    assert_eq!(t.calls().len(), 1, "taken in: no next answer for it");
    assert_eq!(t.users(&thread).iter().filter(|(_, b)| b == "and the weather?").count(), 1);
}

#[tokio::test]
async fn a_message_with_a_file_goes_into_the_answer_with_the_line_that_names_it() {
    let t = setup().await;
    let file = t._dir.path().join("notes.txt");
    std::fs::write(&file, "the notes").unwrap();
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_TAKE_LINES 1 Good morning").await;
    let sent = app_chat::send_message(&t.st, Some(thread.clone()), "read this too".into(), None, vec![file.to_string_lossy().into_owned()], None)
        .await.unwrap();
    assert_eq!(sent.done.await.unwrap().status, "sent");
    let msg = chat::messages(&t.st.db, &thread).unwrap().into_iter().find(|m| m.id == sent.message_id).expect("in the chat at once");
    assert_eq!(msg.files.len(), 1, "{:?}", msg.files);
    t.go();
    assert_eq!(finished(done).await.status, "succeeded");
    let said = t.said();
    assert_eq!(said.len(), 1, "{said:?}");
    let text = said[0]["text"].as_str().unwrap();
    assert!(text.starts_with("read this too") && text.contains("notes.txt"), "{text}");
    assert_eq!(t.calls().len(), 1);
}

#[tokio::test]
async fn one_the_answer_ended_before_reading_goes_as_the_next_answer_by_itself_and_shows_once() {
    let t = setup().await;
    // the fake doesn't read its stdin during this answer
    let (thread, done) = t.answering("FAKE_CHAT_WAIT Good morning").await;
    let (id, status) = t.send_now(&thread, "and one more thing").await;
    assert_eq!(status, "sent");
    assert!(t.queue(&thread).is_empty());
    t.go();
    let s = finished(done).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    t.idle(&thread).await;
    assert!(t.said().is_empty(), "nothing was taken in");
    let calls = t.calls();
    assert_eq!(calls.len(), 2, "it went as the next answer");
    assert_eq!(session_of(&calls[1]), session_of(&calls[0]), "in the same session");
    assert!(argv_of(&calls[1]).contains(&"--resume".to_string()));
    assert!(calls[1]["prompt"].as_str().unwrap().ends_with("and one more thing"), "{}", calls[1]["prompt"]);
    // shown once, under its own id
    assert_eq!(t.users(&thread).iter().filter(|(_, b)| b == "and one more thing").cloned().collect::<Vec<_>>(), [(id, "and one more thing".to_string())]);
    assert!(t.queue(&thread).is_empty());
}

#[tokio::test]
async fn one_taken_in_after_the_result_is_answered_in_a_turn_of_its_own_and_isnt_sent_again() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_LATE_TURN Good morning").await;
    let (id, status) = t.send_now(&thread, "a late one").await;
    assert_eq!(status, "sent");
    t.go();
    let s = finished(done).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    t.idle(&thread).await;
    let said = t.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!((said[0]["uuid"].as_str(), said[0]["late"].as_bool()), (Some(id.as_str()), Some(true)));
    assert_eq!(t.calls().len(), 1, "taken in after the result: no next answer for it");
    assert!(t.agents(&thread).iter().any(|a| a == "Late: a late one"), "its answer shows: {:?}", t.agents(&thread));
}

#[tokio::test]
async fn after_a_stopped_answer_one_it_didnt_read_leaves_the_chat_and_waits_in_the_queue_for_send_now() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT plan three tasks").await;
    let (id, status) = t.send_now(&thread, "only two, please").await;
    assert_eq!(status, "sent");
    t.notes.lock().unwrap().clear();
    app_chat::stop(&t.st, &thread);
    let s = finished(done).await;
    assert_eq!(s.status, "cancelled");
    assert_eq!(t.calls().len(), 1, "nothing went by itself");
    // back in the queue under its own id, held for Send now; no longer in the conversation, and the window hears that
    assert_eq!(t.queue(&thread), [(id.clone(), "only two, please".to_string(), true)]);
    assert!(!t.users(&thread).iter().any(|(m, _)| *m == id), "{:?}", t.users(&thread));
    until("the window to hear it left the chat", || t.heard().contains(&"chat:removed".to_string())).await;
    assert!(chat::messages(&t.st.db, &thread).unwrap().iter().any(|m| m.role == "system" && m.body_md.as_deref() == Some("Stopped.")));

    let done = app_chat::send_queue(&t.st, &thread, None).await.unwrap();
    assert_eq!(finished(done).await.status, "succeeded");
    assert!(t.calls()[1]["prompt"].as_str().unwrap().ends_with("only two, please"));
    assert!(t.queue(&thread).is_empty());
    assert_eq!(t.users(&thread).iter().filter(|(_, b)| b == "only two, please").count(), 1);
}

#[tokio::test]
async fn after_a_failed_answer_one_it_didnt_read_waits_in_the_queue_with_those_queued() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_CHAT_FAIL Good morning").await;
    let (id, status) = t.send_now(&thread, "and then?").await;
    assert_eq!(status, "sent");
    t.go();
    assert_eq!(finished(done).await.status, "failed");
    assert_eq!(t.calls().len(), 1);
    assert_eq!(t.queue(&thread), [(id, "and then?".to_string(), true)]);
    assert!(!t.users(&thread).iter().any(|(_, b)| b == "and then?"));
}

#[tokio::test]
async fn a_message_that_waits_in_the_queue_still_goes_by_itself_when_the_answer_is_done() {
    let t = setup().await;
    let (thread, done) = t.answering("FAKE_CHAT_WAIT Good morning").await;
    // Claude Desktop's message still waits in the queue (GA-351)
    let sent = app_chat::send_from_desktop(&t.st, Some(thread.clone()), "from Claude Desktop".into()).await.unwrap();
    assert_eq!(sent.done.await.unwrap().status, "queued");
    assert_eq!(t.queue(&thread).iter().map(|q| (q.1.as_str(), q.2)).collect::<Vec<_>>(), [("from Claude Desktop", false)]);
    t.go();
    assert_eq!(finished(done).await.status, "succeeded");
    t.idle(&thread).await;
    let calls = t.calls();
    assert_eq!(calls.len(), 2, "it went by itself");
    assert!(calls[1]["prompt"].as_str().unwrap().ends_with("from Claude Desktop"), "{}", calls[1]["prompt"]);
    assert!(t.queue(&thread).is_empty());
}

// ---- HT-7: an answer to what the Chief asked you ----

#[tokio::test]
async fn an_answer_to_what_the_chief_asked_goes_into_the_answer_with_its_line_and_the_question_waits_no_more() {
    let t = setup().await;
    let item = main_chat::asks(&t.st, &t.chief, "CSV or JSON?", "question", &[], "The agent asks CSV or JSON.");
    let (thread, done) = t.answering("FAKE_CHAT_WAIT FAKE_TAKE_LINES 1 Good morning").await;
    assert_eq!(app_chat::main_chat(&t.st).unwrap().id, thread, "asked in the chat it answers in");
    let sent = app_chat::send_answer(&t.st, Some(thread.clone()), "CSV".into(), None, vec![], Some(item.clone()), None).await.unwrap();
    assert_eq!(sent.done.await.unwrap().status, "sent");
    assert!(chat::waiting_items(&t.st.db).unwrap().is_empty(), "it has its answer");
    assert!(app_chat::send_answer(&t.st, Some(thread.clone()), "JSON".into(), None, vec![], Some(item.clone()), None).await.is_err(),
            "answered already");
    t.go();
    assert_eq!(finished(done).await.status, "succeeded");
    // the CLI read it with the line that says what it answers, as a queued answer's turn has it
    let said = t.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["uuid"].as_str(), Some(sent.message_id.as_str()));
    let text = said[0]["text"].as_str().unwrap();
    assert!(text.starts_with("[Hersir: this message answers what you asked ") && text.contains("\"CSV or JSON?\"") && text.ends_with("]\n\nCSV"),
            "{text}");
    assert_eq!(t.calls().len(), 1, "no answer of its own");
    t.idle(&thread).await;
    assert!(chat::waiting_items(&t.st.db).unwrap().is_empty());
}

#[tokio::test]
async fn an_answer_a_stopped_answer_didnt_read_waits_in_the_queue_still_answering_and_taken_out_the_question_waits_again() {
    let t = setup().await;
    let item = main_chat::asks(&t.st, &t.chief, "CSV or JSON?", "question", &[], "The agent asks CSV or JSON.");
    let (thread, done) = t.answering("FAKE_CHAT_WAIT Good morning").await;
    let sent = app_chat::send_answer(&t.st, Some(thread.clone()), "CSV".into(), None, vec![], Some(item.clone()), None).await.unwrap();
    assert_eq!(sent.done.await.unwrap().status, "sent");
    app_chat::stop(&t.st, &thread);
    assert_eq!(finished(done).await.status, "cancelled");
    let q = chat::queue(&t.st.db, &thread).unwrap();
    assert_eq!(q.iter().map(|x| (x.id.as_str(), x.body_md.as_str(), x.held, chat::answers(x.meta.as_ref()))).collect::<Vec<_>>(),
               [(sent.message_id.as_str(), "CSV", true, Some(item.as_str()))]);
    assert!(chat::waiting_items(&t.st.db).unwrap().is_empty(), "it still has its answer while that waits");
    app_chat::remove_queued(&t.st, &sent.message_id).unwrap();
    assert_eq!(chat::waiting_items(&t.st.db).unwrap().iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), [item.as_str()], "it waits again");
}

// ---- a Coordinator's conversation ----

/// Starts KADE's Coordinator's answer to your message, and waits until the fake waits for fake-go.
async fn coordinator_answering(t: &T, text: &str) -> (String, tokio::task::JoinHandle<app_chat::TurnSummary>) {
    t.fresh_wait();
    let sent = gizai_lib::coordinator::send(&t.st, &t.kade, text, &t.st.you_id).await.unwrap();
    assert!(!sent.queued);
    t.waits().await;
    (sent.thread_id, sent.done)
}

#[tokio::test]
async fn your_message_in_a_coordinators_conversation_goes_into_its_answer_at_once() {
    let t = setup().await;
    let (thread, done) = coordinator_answering(&t, "FAKE_CHAT_WAIT FAKE_TAKE_LINES 1 create task Mine in KADE").await;
    let sent = gizai_lib::coordinator::send(&t.st, &t.kade, "call it Ours", &t.st.you_id).await.unwrap();
    assert_eq!(sent.thread_id, thread);
    assert!(!sent.queued, "not queued");
    assert_eq!(sent.done.await.unwrap().status, "sent");
    assert!(t.users(&thread).iter().any(|(m, b)| *m == sent.message_id && b == "call it Ours"), "in its conversation at once");
    assert!(t.queue(&thread).is_empty());
    t.go();
    assert_eq!(finished(done).await.status, "succeeded");
    t.idle(&thread).await;
    let said = t.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!((said[0]["uuid"].as_str(), said[0]["text"].as_str()), (Some(sent.message_id.as_str()), Some("call it Ours")));
    assert_eq!(t.calls().len(), 1);
}

#[tokio::test]
async fn in_a_coordinators_conversation_one_it_didnt_read_goes_as_its_next_answer_and_the_chiefs_waits_in_the_queue() {
    let t = setup().await;
    let (thread, done) = coordinator_answering(&t, "FAKE_CHAT_WAIT a long job").await;
    let yours = gizai_lib::coordinator::send(&t.st, &t.kade, "and a second", &t.st.you_id).await.unwrap();
    assert!(!yours.queued);
    // what the Chief hands on waits in the queue, as before
    let chiefs = team::agent(&t.st.db, &t.chief).unwrap().actor_id;
    let handed = gizai_lib::coordinator::send(&t.st, &t.kade, "From the Chief: and a third", &chiefs).await.unwrap();
    assert!(handed.queued);
    assert_eq!(handed.done.await.unwrap().status, "queued");
    assert_eq!(t.queue(&thread).iter().map(|q| q.1.as_str()).collect::<Vec<_>>(), ["From the Chief: and a third"]);
    t.go();
    finished(done).await;
    t.idle(&thread).await;
    let calls = t.calls();
    assert_eq!(calls.len(), 2, "one next answer for both: {calls:?}");
    let prompt = calls[1]["prompt"].as_str().unwrap();
    let (a, b) = (prompt.find("and a second").expect(prompt), prompt.find("From the Chief: and a third").expect(prompt));
    assert!(a < b, "yours first, as it was written first: {prompt}");
    assert!(t.queue(&thread).is_empty());
    assert_eq!(t.users(&thread).iter().filter(|(_, b)| b == "and a second").count(), 1);
}

#[tokio::test]
async fn in_a_coordinators_conversation_after_a_stop_one_it_didnt_read_waits_for_send_now() {
    let t = setup().await;
    let (thread, done) = coordinator_answering(&t, "FAKE_CHAT_WAIT a long job").await;
    let yours = gizai_lib::coordinator::send(&t.st, &t.kade, "never mind", &t.st.you_id).await.unwrap();
    assert!(!yours.queued);
    app_chat::stop(&t.st, &thread);
    assert_eq!(finished(done).await.status, "cancelled");
    assert_eq!(t.queue(&thread), [(yours.message_id.clone(), "never mind".to_string(), true)]);
    assert!(!t.users(&thread).iter().any(|(m, _)| *m == yours.message_id));
    assert_eq!(t.calls().len(), 1);
}
