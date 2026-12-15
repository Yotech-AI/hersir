// Linux and macOS only: the turns run a Python script as a fake Claude Code, which Windows can't start.
#![cfg(unix)]
//! HT-61 QA: while the Chief or a Coordinator answers, Hersir knows what it does and since when, end to end with the fake
//! Claude Code (never the real one).
//! - An answer that thinks, writes, runs a tool, compacts and retries (FAKE_STEPS) sends the window a `step` event for each
//!   change, in order: starting, thinking, writing, tool (with the tool), thinking, compacting, thinking, retrying, writing.
//!   Each is `{kind: "step", threadId, step, stepSince, stepTool?}` as the contract says, its time never earlier than the one
//!   before.
//! - `chat_live` gives the answer's `startedAt`, `step`, `stepSince` and (only for a tool or a question) `stepTool`.
//! - A question of the CLI that waits for your OK shows as "asking" with its tool, until you answer it or it times out.
//! - A Coordinator's conversation gets the same steps on its own thread.
//! - The next answer, to messages queued meanwhile, starts again: a new "starting" and a later `startedAt`.
//! - A board check in a Coordinator's thread (HT-47) tells its steps there too, and none in the main chat.
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_core::model::*;
use gizai_core::{projects, settings, team};
use gizai_lib::runs::Note;
use gizai_lib::waiting;
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::Value;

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
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

struct T {
    st: AppState,
    chief: String,
    /// Every `chat-events` event the window got, one per event of a batch, as its `listen` gets them.
    heard: Arc<Mutex<Vec<Value>>>,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief (a board check every 15 minutes, which only `board::tick_all` starts), Hersir's MCP
/// server, the main chat and project KADE.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let heard: Arc<Mutex<Vec<Value>>> = Arc::default();
    let h2 = heard.clone();
    st.notify = Arc::new(move |n: Note| {
        let (name, payload) = n.event();
        if name == "chat-events" {
            h2.lock().unwrap().extend(payload["events"].as_array().cloned().unwrap_or_default());
        }
    });
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(15), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    app_chat::main_chat(&st).unwrap();
    T { st, chief, heard, _dir: dir, _server: server }
}

impl T {
    /// The `step` events of `thread` the window got, oldest first.
    fn steps(&self, thread: &str) -> Vec<Value> {
        self.heard.lock().unwrap().iter().filter(|e| e["kind"] == "step" && e["threadId"] == thread).cloned().collect()
    }
    /// (step, tool) of each step event of `thread`.
    fn shown(&self, thread: &str) -> Vec<(String, Option<String>)> {
        self.steps(thread).iter().map(|e| (e["step"].as_str().unwrap().to_string(), e["stepTool"].as_str().map(str::to_string))).collect()
    }
    /// What `chat_live` gives for `thread`, as the window gets it (None: it doesn't answer).
    fn live(&self, thread: &str) -> Option<Value> {
        app_chat::live(&self.st).into_iter().map(|s| serde_json::to_value(s).unwrap()).find(|s| s["threadId"] == thread)
    }
    /// Waits (at most 20 s) until the fake waits for fake-go (FAKE_CHAT_WAIT).
    async fn until_waiting(&self) {
        let f = self.st.data_dir.join("chat/fake-waiting");
        let t0 = Instant::now();
        while !f.exists() {
            assert!(t0.elapsed() < Duration::from_secs(20), "the fake never started waiting");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    fn go(&self) {
        std::fs::write(self.st.data_dir.join("chat/fake-go"), "").unwrap();
    }
    /// Waits (at most 20 s) until a question of the CLI waits under Waiting for you; its run id.
    async fn asked(&self) -> String {
        let t0 = Instant::now();
        loop {
            if let Some(w) = waiting::entries(&self.st, true).unwrap().into_iter().find(|w| w.kind == "permission") {
                return w.id.strip_prefix("permission:").and_then(|r| r.strip_suffix(":fake-ask-1")).unwrap().to_string();
            }
            assert!(t0.elapsed() < Duration::from_secs(20), "no question came under Waiting for you");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    /// Waits (at most 5 s) until the window heard a step event of `thread` that `ok` likes.
    async fn until_step(&self, thread: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let t0 = Instant::now();
        loop {
            if let Some(e) = self.steps(thread).into_iter().find(|e| ok(e)) {
                return e;
            }
            assert!(t0.elapsed() < Duration::from_secs(5), "no such step event: {:?}", self.shown(thread));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn s(step: &str) -> (String, Option<String>) {
    (step.to_string(), None)
}

fn tool(step: &str, tool: &str) -> (String, Option<String>) {
    (step.to_string(), Some(tool.to_string()))
}

/// What FAKE_STEPS's answer shows, in order, when its one tool call is `name`.
fn whole_answer(name: &str) -> Vec<(String, Option<String>)> {
    vec![s("starting"), s("thinking"), s("writing"), tool("tool", name), s("thinking"), s("compacting"), s("thinking"), s("retrying"), s("writing")]
}

/// Each event is the contract's `{kind: "step", threadId, step, stepSince, stepTool?}`, with nothing else, and its time is
/// never earlier than the one before.
fn assert_contract(events: &[Value], thread: &str) {
    let mut last = 0;
    for e in events {
        let keys: Vec<&str> = e.as_object().unwrap().keys().map(String::as_str).collect();
        let want: &[&str] = if e.get("stepTool").is_some() { &["kind", "step", "stepSince", "stepTool", "threadId"] } else { &["kind", "step", "stepSince", "threadId"] };
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(sorted, want, "{e}");
        assert_eq!(e["threadId"], thread, "{e}");
        let since = e["stepSince"].as_i64().unwrap_or_else(|| panic!("stepSince in ms: {e}"));
        assert!(since >= last, "the steps come in the order they changed: {events:?}");
        assert!(since > 1_700_000_000_000, "ms since 1970: {e}");
        last = since;
        let with_tool = matches!(e["step"].as_str(), Some("tool" | "asking"));
        assert_eq!(e.get("stepTool").is_some(), with_tool, "a tool only with tool and asking: {e}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_answer_tells_the_window_each_step_as_it_changes() {
    let t = setup().await;
    let (thread, done) = app_chat::send(&t.st, None, "What's on the board?\nFAKE_STEPS".into(), None).await.unwrap();
    let sum = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(sum.status, "succeeded", "{sum:?}");
    // the batches go every 50 ms: the last one may still be on its way
    t.until_step(&thread, |e| e["step"] == "retrying").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(t.shown(&thread), whole_answer("mcp__hersir__get_overview"));
    assert_contract(&t.steps(&thread), &thread);
    // the fake waits 50 ms between its steps: each counts from its own start
    let since: Vec<i64> = t.steps(&thread).iter().map(|e| e["stepSince"].as_i64().unwrap()).collect();
    let (tool_at, compacting_at, retrying_at) = (since[3], since[5], since[7]);
    assert!(compacting_at - tool_at >= 50 && retrying_at - compacting_at >= 50, "{since:?}");
    assert!(app_chat::live(&t.st).is_empty(), "the answer is done");
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_live_gives_when_the_answer_started_what_it_does_and_since_when() {
    let t = setup().await;
    let before = gizai_core::ids::now_ms();
    let (thread, done) = app_chat::send(&t.st, None, "What's on the board?\nFAKE_STEPS FAKE_CHAT_WAIT".into(), None).await.unwrap();
    t.until_waiting().await;
    let live = t.live(&thread).expect("it answers");
    let keys: Vec<&str> = live.as_object().unwrap().keys().map(String::as_str).collect();
    for k in ["threadId", "runId", "draft", "seq", "startedAt", "step", "stepSince"] {
        assert!(keys.contains(&k), "{k} in {live}");
    }
    assert!(live.get("stepTool").is_none(), "no tool while it thinks: {live}");
    assert_eq!(live["step"], "thinking", "after its init line and a thinking block: {live}");
    let (started, since) = (live["startedAt"].as_i64().unwrap(), live["stepSince"].as_i64().unwrap());
    assert!(started >= before && since >= started && since <= gizai_core::ids::now_ms(), "{before} {live}");
    // the window heard the same
    let heard = t.until_step(&thread, |e| e["step"] == "thinking").await;
    assert_eq!(heard["stepSince"], live["stepSince"]);
    assert_eq!(t.steps(&thread)[0]["stepSince"].as_i64(), Some(started), "starting counts from the answer's start");
    t.go();
    let sum = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(sum.status, "succeeded", "{sum:?}");
    assert!(t.live(&thread).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_waits_for_your_ok_shows_asking_with_its_tool_until_you_answer() {
    let t = setup().await;
    let (thread, done) = app_chat::send(&t.st, None, "Run the tests\nFAKE_ASK Bash".into(), None).await.unwrap();
    let run = t.asked().await;
    let live = t.live(&thread).expect("it answers");
    assert_eq!((live["step"].as_str(), live["stepTool"].as_str()), (Some("asking"), Some("Bash")), "{live}");
    let asking = t.until_step(&thread, |e| e["step"] == "asking").await;
    assert_eq!(asking["stepTool"], "Bash");
    assert_eq!(asking["stepSince"], live["stepSince"]);
    let n = t.steps(&thread).len();
    waiting::answer_permission(&t.st, &run, "fake-ask-1", "allow").unwrap();
    // answered: it waits no more, and its tool runs
    let after = t.live(&thread).map(|l| l["step"].as_str().unwrap_or_default().to_string());
    assert_ne!(after.as_deref(), Some("asking"), "answered: no longer asking");
    let sum = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(sum.status, "succeeded", "{sum:?}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let shown = t.shown(&thread);
    assert_eq!(shown[..n].last(), Some(&tool("asking", "Bash")), "{shown:?}");
    assert_eq!(shown.get(n), Some(&tool("tool", "Bash")), "answered while its call still runs: the tool again: {shown:?}");
    assert_eq!(shown.iter().filter(|(s, _)| s == "asking").count(), 1, "{shown:?}");
    assert_contract(&t.steps(&thread), &thread);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_nobody_answers_stops_showing_asking_once_it_is_denied() {
    let t = setup().await;
    t.st.chat.asks.set_wait(Duration::from_millis(400));
    let (thread, done) = app_chat::send(&t.st, None, "Read the docs\nFAKE_ASK WebFetch".into(), None).await.unwrap();
    t.asked().await;
    let asking = t.until_step(&thread, |e| e["step"] == "asking").await;
    assert_eq!(asking["stepTool"], "WebFetch");
    let sum = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(sum.status, "succeeded", "{sum:?}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let shown = t.shown(&thread);
    let at = shown.iter().position(|x| x.0 == "asking").unwrap();
    assert!(shown.len() > at + 1 && shown[at + 1].0 != "asking", "denied in time: no longer asking: {shown:?}");
    let next = &t.steps(&thread)[at + 1];
    assert!(next["stepSince"].as_i64().unwrap() - asking["stepSince"].as_i64().unwrap() >= 300, "it asked until it was denied: {next}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_conversation_gets_the_same_steps_on_its_own_thread() {
    let t = setup().await;
    let kade = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
    let sent = gizai_lib::coordinator::send(&t.st, &kade, "What's on KADE's board?\nFAKE_STEPS", &t.chief).await.unwrap();
    let sum = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    assert_eq!(sum.status, "succeeded", "{sum:?}");
    t.until_step(&sent.thread_id, |e| e["step"] == "retrying").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let main = app_chat::main_chat(&t.st).unwrap().id;
    assert_ne!(sent.thread_id, main);
    assert_eq!(t.shown(&sent.thread_id), whole_answer("mcp__hersir__get_overview"));
    assert_contract(&t.steps(&sent.thread_id), &sent.thread_id);
    assert!(t.steps(&main).is_empty(), "the main chat hears none of the Coordinator's steps");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_answer_to_messages_queued_meanwhile_starts_again() {
    let t = setup().await;
    let (thread, done) = app_chat::send(&t.st, None, "FAKE_CHAT_WAIT first".into(), None).await.unwrap();
    t.until_waiting().await;
    let first = t.live(&thread).unwrap()["startedAt"].as_i64().unwrap();
    // HT-63: it goes into the answer under way; this fake doesn't read it, so it goes as the next answer
    let (_, q) = app_chat::send(&t.st, Some(thread.clone()), "second".into(), None).await.unwrap();
    assert_eq!(q.await.unwrap().status, "sent");
    tokio::time::sleep(Duration::from_millis(60)).await;
    t.go();
    let sum = tokio::time::timeout(Duration::from_secs(30), done).await.expect("both answers done").unwrap();
    assert_eq!(sum.status, "succeeded", "{sum:?}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let starts: Vec<i64> = t.steps(&thread).iter().filter(|e| e["step"] == "starting").map(|e| e["stepSince"].as_i64().unwrap()).collect();
    assert_eq!(starts.len(), 2, "one start per answer: {:?}", t.shown(&thread));
    assert_eq!(starts[0], first);
    assert!(starts[1] > first, "the second answer counts from its own start: {starts:?}");
    assert!(t.shown(&thread).iter().filter(|x| x.0 == "thinking").count() >= 2, "each answer thinks after its init: {:?}", t.shown(&thread));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_check_in_a_coordinators_thread_tells_its_steps_there_and_none_in_the_main_chat() {
    let t = setup().await;
    let st = &t.st;
    // the Chief checks the board every 15 minutes (setup), and made project HT, so HT has its Coordinator
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let ht = gizai_lib::tools::call(st, &t.chief, "create_project", serde_json::json!({"name": "Hersir trimmed", "key": "HT"})).await.unwrap()
        ["project"]["id"].as_str().unwrap().to_string();
    let t0 = gizai_core::ids::now_ms();
    assert!(gizai_lib::board::tick_all(st, t0).await.is_empty(), "empty board: no check");
    // a card in To do with no agent on the column: a waiting finding
    let todo = team::get(&st.db, &team_id).unwrap().states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    gizai_core::tasks::create(&st.db, &st.you_id, TaskInput { project_id: ht.clone(), title: "Export invoices".into(), state_id: Some(todo),
                                                             ..Default::default() }).unwrap();
    let mut checks = vec![];
    for h in gizai_lib::board::tick_all(st, t0 + 15 * 60_000).await {
        checks.push(tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap());
    }
    assert_eq!(checks.iter().map(|c| (c.project.as_str(), c.status.as_str())).collect::<Vec<_>>(), [("HT", "succeeded")], "{checks:?}");
    let thread = gizai_core::coordinator::thread_id(&st.db, &ht).unwrap().expect("HT's Coordinator's thread");
    assert_eq!(checks[0].thread_id, thread);
    tokio::time::sleep(Duration::from_millis(300)).await;
    // its stream: init, "Sure, on it.", get_overview and its result, the last text. A check starts from chat_live's "starting".
    assert_eq!(t.shown(&thread), vec![s("thinking"), s("writing"), tool("tool", "mcp__hersir__get_overview"), s("thinking"), s("writing")]);
    assert_contract(&t.steps(&thread), &thread);
    let main = app_chat::main_chat(st).unwrap().id;
    assert!(t.steps(&main).is_empty(), "the main chat hears none of the check's steps");
    assert!(t.live(&thread).is_none(), "the thread is free again");
}
