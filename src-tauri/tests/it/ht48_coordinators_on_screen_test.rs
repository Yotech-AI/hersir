// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-48 QA: the Coordinators on screen, the backend the chat and the side panel read. End to end with the fake Claude Code
//! (never the real one).
//! - `coordinator::states` (the command coordinators): HT's Coordinator is idle with no thread before its first message;
//!   while it works on a request the Chief handed on it is working, with the request's first line (without "From the
//!   Chief:") and handed, so the main chat shows "HT Coordinator is working…"; when its answer comes it is idle again.
//! - It waits for you while what it asked waits, and is idle once you answered.
//! - Your message from its conversation (`send_yours`, the command message_coordinator) goes to its own thread: while that
//!   turn runs it is working but not handed (no working line in the main chat), and its answer and tool rows stay in its
//!   thread, with nothing new in the main chat.
//! - Stop in its tab (stop_chat on its thread) stops its turn, and it is idle again.
//! - A project that is archived has no line, and a message to its Coordinator is refused.
//! - `coordinator::request_line`: the Projects tab's line of a request.
//! - Both commands are on the remote ALLOWED list: coordinators a read, message_coordinator a write on its project.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::{chat, coordinator, projects, settings, team};
use gizai_lib::coordinator::{CoordinatorState, send_yours, states};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const COLOR: &str = "#4f8cff";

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

struct T {
    st: AppState,
    chief: String,
    main: String,
    ht: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief, Hersir's MCP server, project HT (with its colour) and the main chat.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let v = tools::call(&st, &chief, "create_project", json!({"name": "Hersir trimmed", "key": "HT"})).await.unwrap();
    let ht = v["project"]["id"].as_str().unwrap().to_string();
    projects::update(&st.db, &st.you_id, &ht, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), color: Some(COLOR.into()),
        ..Default::default() }).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht, _dir: dir, _server: server }
}

impl T {
    fn chat_dir(&self) -> PathBuf {
        self.st.data_dir.join("chat")
    }
    fn will_call(&self, calls: Value) {
        std::fs::create_dir_all(self.chat_dir()).unwrap();
        std::fs::write(self.chat_dir().join("fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    /// Ready for a turn that waits (FAKE_CHAT_WAIT): no fake-waiting or fake-go left from an earlier one.
    fn fresh_wait(&self) {
        let _ = std::fs::remove_file(self.chat_dir().join("fake-waiting"));
        let _ = std::fs::remove_file(self.chat_dir().join("fake-go"));
    }
    async fn waits(&self) {
        let f = self.chat_dir().join("fake-waiting");
        self.until("a turn to start and wait", || f.exists()).await;
    }
    fn go(&self) {
        std::fs::write(self.chat_dir().join("fake-go"), "").unwrap();
    }
    fn main_msgs(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap()
    }
    fn answers(&self) -> Vec<ChatMessage> {
        self.main_msgs().into_iter()
            .filter(|m| m.role == "agent" && m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str) == Some("coordinator")).collect()
    }
    fn thread(&self) -> String {
        coordinator::thread_id(&self.st.db, &self.ht).unwrap().expect("HT's Coordinator's thread")
    }
    /// HT's line, as the command coordinators gives it.
    fn ht(&self) -> CoordinatorState {
        states(&self.st).unwrap().into_iter().find(|c| c.project_id == self.ht).expect("HT's Coordinator")
    }
    fn live(&self, thread: &str) -> bool {
        app_chat::live(&self.st).iter().any(|l| l.thread_id == thread)
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    async fn idle(&self) {
        let th = self.thread();
        self.until("HT's Coordinator to be done", || !self.live(&th) && chat::queue(&self.st.db, &th).unwrap().is_empty()).await;
    }
}

// ---- idle, working on the handed request, idle ----

#[tokio::test(flavor = "multi_thread")]
async fn hts_coordinator_is_idle_works_on_the_request_the_chief_handed_on_and_is_idle_again_when_its_answer_comes() {
    let t = setup().await;
    // before its first message: idle, no thread, the project's colour and its name
    let c = t.ht();
    assert_eq!(c, CoordinatorState { project_id: t.ht.clone(), key: "HT".into(), color: Some(COLOR.into()), name: "HT Coordinator".into(),
        thread_id: None, state: "idle".into(), working: false, request: None, handed: false });
    // the JSON the front end reads (types.ts CoordinatorState), camelCase, without the empty request
    let j = serde_json::to_value(&c).unwrap();
    assert_eq!(j, json!({"projectId": t.ht, "key": "HT", "color": COLOR, "name": "HT Coordinator", "threadId": null, "state": "idle",
        "working": false, "handed": false}));

    // the Chief hands a request on; the Coordinator's turn waits until the test lets it go
    t.fresh_wait();
    t.will_call(json!([["hand_to_coordinator", {"project": "HT",
        "request_md": "FAKE_CHAT_WAIT create task Export to CSV in HT\n\nWith a header row, and the totals at the end."}]]));
    let (_, done) = app_chat::send(&t.st, Some(t.main.clone()), "Make a card in HT for the CSV export".into(), None).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
    t.waits().await;
    let thread = t.thread();
    // working on it, the request's first line without "From the Chief:", handed (its answer comes into the main chat)
    let c = t.ht();
    assert_eq!((c.state.as_str(), c.working, c.handed), ("working", true, true));
    assert_eq!(c.thread_id.as_deref(), Some(thread.as_str()));
    assert_eq!(c.request.as_deref(), Some("FAKE_CHAT_WAIT create task Export to CSV in HT"));
    assert!(t.answers().is_empty(), "no answer yet");

    // its answer comes into the main chat: idle again, no request
    t.go();
    t.until("HT's Coordinator's answer in the main chat", || !t.answers().is_empty()).await;
    t.idle().await;
    let c = t.ht();
    assert_eq!((c.state.as_str(), c.working, c.handed, c.request.as_deref()), ("idle", false, false, None));
    assert_eq!(c.thread_id.as_deref(), Some(thread.as_str()));
    // its answer is marked with HT (the head's key) and, of its tool rows, only the card it made came into the main chat
    assert_eq!(t.answers()[0].meta, Some(json!({"kind": "coordinator", "project": "HT", "thread": thread})));
    let own: Vec<String> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "tool")
        .filter_map(|m| m.tool_name).collect();
    assert!(!own.is_empty(), "its tool rows are in its own thread");
    assert!(t.main_msgs().iter().filter(|m| m.role == "tool").all(|m| m.tool_name.as_deref() != Some("mcp__hersir__get_overview")),
            "{:?}", t.main_msgs().iter().map(|m| &m.tool_name).collect::<Vec<_>>());
}

// ---- it waits for you ----

#[tokio::test(flavor = "multi_thread")]
async fn hts_coordinator_waits_for_you_while_what_it_asked_waits_and_is_idle_once_you_answered() {
    let t = setup().await;
    tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    t.will_call(json!([["ask_you", {"title": "CSV or JSON?", "kind": "question", "tasks": ["HT-1"],
                                    "body_md": "CSV or JSON?", "answers": ["CSV", "JSON"]}]]));
    tools::call(&t.st, &t.chief, "hand_to_coordinator", json!({"project": "HT", "request_md": "Decide the export's format with the user"})).await.unwrap();
    t.until("HT's Coordinator's answer", || !t.answers().is_empty()).await;
    t.idle().await;
    let c = t.ht();
    assert_eq!((c.state.as_str(), c.working, c.request.as_deref()), ("waits", false, None));

    // your answer in the main chat goes to its thread: it works on it, then is idle
    let thread = t.thread();
    let item = chat::messages(&t.st.db, &thread).unwrap().iter().find_map(ChatMessage::as_item).expect("its question");
    app_chat::send_answer(&t.st, Some(t.main.clone()), "CSV".into(), None, vec![], Some(item.id.clone()), None).await.unwrap();
    t.until("its next answer in the main chat", || t.answers().len() == 2).await;
    t.idle().await;
    assert_eq!(t.ht().state, "idle");
}

// ---- your message from its conversation ----

#[tokio::test(flavor = "multi_thread")]
async fn your_message_from_its_conversation_goes_to_its_thread_works_unhanded_and_its_answer_stays_there() {
    let t = setup().await;
    let before = t.main_msgs().len();
    t.fresh_wait();
    let thread = send_yours(&t.st, &t.ht, "FAKE_CHAT_WAIT create task Mine in HT").await.unwrap();
    assert_eq!(thread, t.thread(), "its own thread");
    t.waits().await;
    // working on your message, but not handed: the main chat shows no working line for it
    let c = t.ht();
    assert_eq!((c.state.as_str(), c.working, c.handed), ("working", true, false));
    assert_eq!(c.request.as_deref(), Some("FAKE_CHAT_WAIT create task Mine in HT"));

    t.go();
    t.idle().await;
    assert_eq!(t.ht().state, "idle");
    // your message, by you, then its answer and its tool row, in its thread
    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    let yours: Vec<&ChatMessage> = msgs.iter().filter(|m| m.role == "user").collect();
    assert_eq!(yours.len(), 1);
    assert_eq!(yours[0].author_id.as_deref(), Some(t.st.you_id.as_str()));
    assert_eq!(yours[0].body_md.as_deref(), Some("FAKE_CHAT_WAIT create task Mine in HT"));
    assert!(!coordinator::is_handed(yours[0].meta.as_ref()), "{:?}", yours[0].meta);
    assert!(msgs.iter().any(|m| m.role == "tool" && m.tool_name.as_deref() == Some("mcp__hersir__create_task")));
    assert!(msgs.iter().any(|m| m.role == "agent" && m.body_md.as_deref() == Some("Done: HT-1.")),
            "{:?}", msgs.iter().map(|m| (&m.role, &m.body_md)).collect::<Vec<_>>());
    // and nothing new in the main chat
    assert_eq!(t.main_msgs().len(), before);

    // a second one while a turn runs goes into that answer at once (HT-63), also only in its thread; this fake doesn't read
    // it, so it goes as the next answer there
    t.fresh_wait();
    send_yours(&t.st, &t.ht, "FAKE_CHAT_WAIT first").await.unwrap();
    t.waits().await;
    send_yours(&t.st, &t.ht, "And a second").await.unwrap();
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());
    let last_user = || chat::messages(&t.st.db, &thread).unwrap().into_iter().rfind(|m| m.role == "user").and_then(|m| m.body_md);
    assert_eq!(last_user().as_deref(), Some("And a second"), "it shows in its thread at once");
    t.go();
    t.idle().await;
    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    let second = msgs.iter().position(|m| m.body_md.as_deref() == Some("And a second")).unwrap();
    assert!(msgs[second..].iter().any(|m| m.role == "agent"), "answered there: {:?}", msgs.iter().map(|m| (&m.role, &m.body_md)).collect::<Vec<_>>());
    assert_eq!(t.main_msgs().len(), before);
    // an empty message is refused
    assert!(send_yours(&t.st, &t.ht, "   ").await.is_err());
}

// ---- Stop in its tab ----

#[tokio::test(flavor = "multi_thread")]
async fn stop_on_its_thread_stops_its_turn_and_it_is_idle_again() {
    let t = setup().await;
    t.fresh_wait();
    let thread = send_yours(&t.st, &t.ht, "FAKE_CHAT_WAIT a long job").await.unwrap();
    t.waits().await;
    assert!(t.live(&thread));
    assert_eq!(t.ht().state, "working");
    // what Stop in the tab calls: stop_chat on its thread
    app_chat::stop(&t.st, &thread);
    t.idle().await;
    assert_eq!(t.ht().state, "idle");
    assert!(!t.chat_dir().join("fake-go").exists(), "it was stopped, not let go");
    // no answer of it came: the turn was stopped
    let answered = chat::messages(&t.st.db, &thread).unwrap().into_iter().any(|m| m.role == "agent" && m.body_md.as_deref().is_some_and(|b| b.contains("Here is")));
    assert!(!answered);
}

// ---- an archived project ----

#[tokio::test(flavor = "multi_thread")]
async fn an_archived_project_has_no_coordinator_line_and_a_message_to_it_is_refused() {
    let t = setup().await;
    assert!(states(&t.st).unwrap().iter().any(|c| c.key == "HT"));
    projects::update(&t.st.db, &t.st.you_id, &t.ht, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), status: Some("archived".into()),
        color: Some(COLOR.into()), ..Default::default() }).unwrap();
    assert!(states(&t.st).unwrap().iter().all(|c| c.key != "HT"));
    let e = send_yours(&t.st, &t.ht, "Anything").await.unwrap_err();
    assert!(e.contains("archived"), "{e}");
}

// ---- the request's line ----

#[test]
fn the_request_line_is_its_first_line_without_from_the_chief_and_markdowns_marks_cut_at_120_characters() {
    assert_eq!(coordinator::request_line("From the Chief:\n\nExport to CSV\n\nMore."), "Export to CSV");
    assert_eq!(coordinator::request_line("  \n## Plan the export\nbody"), "Plan the export");
    assert_eq!(coordinator::request_line("- one item\n- two"), "one item");
    assert_eq!(coordinator::request_line("> quoted"), "quoted");
    assert_eq!(coordinator::request_line(""), "");
    let long = "word ".repeat(40);
    let line = coordinator::request_line(&long);
    assert_eq!(line.chars().count(), coordinator::REQUEST_LINE_MAX);
    assert!(line.ends_with('…') && !line.ends_with(" …"), "{line}");
    let exact = "x".repeat(coordinator::REQUEST_LINE_MAX);
    assert_eq!(coordinator::request_line(&exact), exact);
}

// ---- the remote list ----

#[test]
fn coordinators_is_a_remote_read_and_message_coordinator_a_remote_write_on_its_project() {
    use gizai_lib::remote::dispatch::{ALLOWED, HOST_ONLY};
    assert!(ALLOWED.contains(&"coordinators") && ALLOWED.contains(&"message_coordinator"));
    assert!(!HOST_ONLY.contains(&"coordinators") && !HOST_ONLY.contains(&"message_coordinator"));
    assert!(!gizai_lib::remote::dispatch::writes("coordinators"), "a read");
    assert!(gizai_lib::remote::dispatch::writes("message_coordinator"), "a write, in the device log");
}
