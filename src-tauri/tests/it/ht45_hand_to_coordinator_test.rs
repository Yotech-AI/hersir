// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-45 QA: the Chief hands a project's work to its Coordinator, and the answers come into the main chat. End to end with
//! the fake Claude Code (never the real one).
//! - Asked in the main chat, the Chief calls hand_to_coordinator: it returns at once with handed, thread, queued and the
//!   card's line, and the Chief's turn ends while HT's Coordinator still works. Meanwhile HT's chip in the status bar is
//!   working. The Coordinator's thread gets "From the Chief:" and the request, by the Chief.
//! - HT's Coordinator's answer then comes into the main chat by itself: one message by the Coordinator, meta
//!   `{"kind": "coordinator", "project": "HT", "thread": <id>}`, with copies of its create_task rows under it (the cards
//!   made block) and none of its other tool rows. The Chief's next turn hears of it.
//! - What HT's Coordinator asks waits in the main chat's Waiting for you with HT; the answer there goes to its thread and
//!   starts its next turn, whose answer comes into the main chat too. So does Approve of a call it kept for your OK.
//! - A second hand-over while HT's turn runs is queued (within a second), runs after it, and both answers come in.
//! - A turn on your own message in the Coordinator's thread posts nothing in the main chat.
//! - A handed turn that fails, hits a usage limit or is stopped leaves a note in the main chat naming HT's Coordinator.
//! - Only the Chief's chat turns may hand work on: a Coordinator, a board check and a file that isn't the user's are refused.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::{chat, coordinator, pending, settings, tasks, team};
use gizai_lib::status_bar::status_bar;
use gizai_lib::{AppState, chat as app_chat, mcp, tools, waiting};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The line hand_to_coordinator returns with, word for word as the card has it.
const HANDED_LINE: &str = "HT's Coordinator has it. Its answer comes into this chat by itself: tell the user in a sentence what you handed on, and \
                           don't wait for it.";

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
    /// The Chief's agent id.
    chief: String,
    /// The main chat.
    main: String,
    /// Project HT, which the Chief made, so it has its Coordinator.
    ht: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief, Hersir's MCP server, project HT and the main chat.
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
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht, _dir: dir, _server: server }
}

fn meta_kind(m: &ChatMessage) -> Option<&str> {
    m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str)
}

impl T {
    fn chat_dir(&self) -> PathBuf {
        self.st.data_dir.join("chat")
    }
    /// The tools the next start of the fake calls, one after the other.
    fn will_call(&self, calls: Value) {
        std::fs::create_dir_all(self.chat_dir()).unwrap();
        std::fs::write(self.chat_dir().join("fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    /// The fake that waits (FAKE_CHAT_WAIT) has started and waits.
    async fn waits(&self) {
        let f = self.chat_dir().join("fake-waiting");
        self.until("a turn to start and wait", || f.exists()).await;
    }
    /// The fake that waits goes on.
    fn go(&self) {
        std::fs::write(self.chat_dir().join("fake-go"), "").unwrap();
    }
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.chat_dir().join("fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn main_msgs(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap()
    }
    /// The main chat's messages from the Coordinators (`meta.kind` coordinator), in order.
    fn from_coordinators(&self) -> Vec<ChatMessage> {
        self.main_msgs().into_iter().filter(|m| meta_kind(m) == Some("coordinator")).collect()
    }
    /// The Coordinators' answers in the main chat (their agent messages).
    fn answers(&self) -> Vec<ChatMessage> {
        self.from_coordinators().into_iter().filter(|m| m.role == "agent").collect()
    }
    fn thread(&self) -> String {
        coordinator::thread_id(&self.st.db, &self.ht).unwrap().expect("HT's Coordinator's thread")
    }
    fn coordinator(&self) -> team::Member {
        coordinator::of(&self.st.db, &self.ht).unwrap().expect("HT's Coordinator")
    }
    /// The tool rows of a thread: (tool without mcp__hersir__, is error).
    fn tool_rows(&self, thread: &str) -> Vec<(String, bool)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "tool").map(|m| {
            let x = m.tool.unwrap_or_default();
            (m.tool_name.unwrap_or_default().trim_start_matches("mcp__hersir__").to_string(), x["isError"].as_bool().unwrap_or(false))
        }).collect()
    }
    /// HT's chip in the status bar: its state.
    fn ht_state(&self) -> String {
        status_bar(&self.st).unwrap().into_iter().find(|p| p.project.id == self.ht).expect("HT's chip").state
    }
    /// Your message in the main chat, and the Chief's turn, which succeeded: how long that took.
    async fn tell_chief(&self, text: &str) -> Duration {
        let t0 = Instant::now();
        let (thread, done) = app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap();
        assert_eq!(thread, self.main);
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the Chief's turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        t0.elapsed()
    }
    /// hand_to_coordinator as Hersir's own call (no chat named: the main chat), timed.
    async fn hand(&self, request: &str) -> (Value, Duration) {
        let t0 = Instant::now();
        let v = tools::call(&self.st, &self.chief, "hand_to_coordinator", json!({"project": "HT", "request_md": request})).await.unwrap();
        (v, t0.elapsed())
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
        self.until("HT's Coordinator to be done", || !app_chat::live(&self.st).iter().any(|l| l.thread_id == th) && chat::queue(&self.st.db, &th).unwrap().is_empty()).await;
    }
}

/// An answer's meta, as the card has it.
fn coordinator_meta(thread: &str) -> Value {
    json!({"kind": "coordinator", "project": "HT", "thread": thread})
}

// ---- the Chief hands it on, and goes on ----

#[tokio::test(flavor = "multi_thread")]
async fn the_chief_hands_ht_its_request_returns_at_once_and_the_coordinators_answer_comes_into_the_main_chat_by_itself() {
    let t = setup().await;
    assert_eq!(t.ht_state(), "idle");
    // the Chief's turn calls hand_to_coordinator, and the Coordinator's turn waits until the test lets it go
    t.will_call(json!([["hand_to_coordinator", {"project": "HT", "request_md": "FAKE_CHAT_WAIT create task Export to CSV in HT"}]]));
    let took = t.tell_chief("Make a card in HT for the CSV export").await;
    t.waits().await;
    // the Chief's turn ended while HT's Coordinator still works
    let thread = t.thread();
    assert!(app_chat::live(&t.st).iter().any(|l| l.thread_id == thread), "HT's Coordinator still works");
    assert!(!t.chat_dir().join("fake-go").exists());
    assert!(took < Duration::from_secs(10), "the Chief's turn took {took:?}");
    // its tool row: handed, thread, queued, and the card's line word for word
    let row = t.main_msgs().into_iter().find(|m| m.tool_name.as_deref() == Some("mcp__hersir__hand_to_coordinator")).expect("the Chief's call");
    let tool = row.tool.clone().unwrap();
    assert_eq!(tool["isError"].as_bool(), Some(false), "{tool}");
    let result: Value = serde_json::from_str(tool["result"].as_str().unwrap()).unwrap();
    assert_eq!(result, json!({"handed": "HT", "thread": thread, "queued": false, "note": HANDED_LINE}));
    // nothing of the Coordinator's in the main chat yet; the Chief's answer is there
    assert!(t.from_coordinators().is_empty());
    assert_eq!(t.main_msgs().last().map(|m| (m.role.clone(), m.body_md.clone().unwrap_or_default())),
               Some(("agent".into(), "Here is the overview.".into())));
    // the Coordinator's thread has the request, from the Chief
    let asked: Vec<ChatMessage> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].body_md.as_deref(), Some("From the Chief:\n\nFAKE_CHAT_WAIT create task Export to CSV in HT"));
    assert_eq!(asked[0].author_id.as_deref(), Some(t.chief.as_str()));
    // while the Coordinator works, HT's chip shows it working
    assert_eq!(t.ht_state(), "working");
    let chip = status_bar(&t.st).unwrap().into_iter().find(|p| p.project.id == t.ht).unwrap();
    assert_eq!(chip.active_cards, 0, "a Coordinator's turn is on no card");

    t.go();
    t.until("HT's Coordinator's answer in the main chat", || !t.answers().is_empty()).await;
    t.idle().await;
    let card = tasks::list(&t.st.db, &TaskFilter { project_id: Some(t.ht.clone()), ..Default::default() }).unwrap();
    assert_eq!(card.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["Export to CSV"]);
    // one message by HT's Coordinator, marked with HT, then its create_task row
    let coord = t.coordinator();
    let came = t.from_coordinators();
    assert_eq!(came.len(), 2, "{:?}", came.iter().map(|m| (&m.role, &m.tool_name)).collect::<Vec<_>>());
    assert_eq!((came[0].role.as_str(), came[0].body_md.as_deref()), ("agent", Some("Sure, on it.\n\nDone: HT-1.")));
    assert_eq!(came[0].author_id.as_deref(), Some(coord.actor_id.as_str()));
    assert_eq!(came[0].meta, Some(coordinator_meta(&thread)));
    assert!(came[0].item.is_none());
    assert_eq!((came[1].role.as_str(), came[1].tool_name.as_deref()), ("tool", Some("mcp__hersir__create_task")));
    assert_eq!(came[1].meta, Some(coordinator_meta(&thread)));
    // the copy is the row in the Coordinator's thread, word for word
    let own = chat::messages(&t.st.db, &thread).unwrap().into_iter().find(|m| m.role == "tool").unwrap();
    assert_eq!(came[1].tool, own.tool);
    // they come last, after the Chief's answer
    let all = t.main_msgs();
    assert_eq!(all[all.len() - 2].id, came[0].id);
    assert_eq!(all[all.len() - 1].id, came[1].id);
    // and the chip is back
    assert_eq!(t.ht_state(), "idle");

    // the Chief's next turn hears what HT's Coordinator answered
    t.tell_chief("What came back?").await;
    let prompt = t.calls().last().unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains("[Hersir: since the user's last message here, the Coordinators you handed work to answered in this chat:\n\
                             - HT's Coordinator: Sure, on it.\n\nDone: HT-1.]"), "{prompt}");
    assert!(prompt.contains("What came back?"), "{prompt}");
}

// ---- the cards made, and nothing else ----

#[tokio::test(flavor = "multi_thread")]
async fn three_cards_made_in_ht_come_into_the_main_chat_under_its_answer_and_its_other_tool_rows_stay_in_its_thread() {
    let t = setup().await;
    // a get_project and a list_tasks around the three create_task calls: they stay in the Coordinator's thread
    t.will_call(json!([
        ["get_project", {"project": "HT"}],
        ["create_task", {"project": "HT", "title": "Export: the button"}],
        ["create_task", {"project": "HT", "title": "Export: the CSV writer"}],
        ["create_task", {"project": "HT", "title": "Export: the docs"}],
        ["list_tasks", {"project": "HT"}],
        ["memory_search", {"query": "export"}],
    ]));
    let (v, _) = t.hand("Plan the CSV export in three cards").await;
    assert_eq!(v["handed"], "HT");
    t.until("HT's Coordinator's answer", || !t.answers().is_empty()).await;
    t.idle().await;
    let thread = t.thread();
    // all six rows are in its own thread. HT-89: its memory_search is refused, as Memory is the Chief's
    let own: Vec<String> = t.tool_rows(&thread).into_iter().map(|(n, e)| { assert_eq!(e, n == "memory_search", "{n}"); n }).collect();
    assert_eq!(own, vec!["get_project", "create_task", "create_task", "create_task", "list_tasks", "memory_search"]);
    let refused = chat::messages(&t.st.db, &thread).unwrap().into_iter()
        .find(|m| m.tool_name.as_deref() == Some("mcp__hersir__memory_search")).and_then(|m| m.tool).expect("its memory_search row");
    assert!(refused.to_string().contains(tools::MEMORY_IS_THE_CHIEFS), "{refused}");
    // the main chat: its answer, then the three create_task rows right under it, in the order made
    let came = t.from_coordinators();
    assert_eq!(came.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), vec!["agent", "tool", "tool", "tool"]);
    assert_eq!(came[0].body_md.as_deref(), Some("Sure, on it.\n\nHere is the overview."));
    let made: Vec<String> = came[1..].iter().map(|m| {
        assert_eq!(m.tool_name.as_deref(), Some("mcp__hersir__create_task"));
        let r: Value = serde_json::from_str(m.tool.as_ref().unwrap()["result"].as_str().unwrap()).unwrap();
        r["task"]["identifier"].as_str().unwrap().to_string()
    }).collect();
    assert_eq!(made, vec!["HT-1", "HT-2", "HT-3"]);
    // none of its other tool rows, and nothing else of its run, in the main chat
    let all = t.main_msgs();
    assert!(all.iter().filter(|m| m.role == "tool").all(|m| m.tool_name.as_deref() == Some("mcp__hersir__create_task")),
            "{:?}", all.iter().map(|m| &m.tool_name).collect::<Vec<_>>());
    let tail: Vec<&str> = all[all.len() - 4..].iter().map(|m| m.id.as_str()).collect();
    assert_eq!(tail, came.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), "nothing comes between them");
    // the three rows are the ones a Chief's answer has (HT-29's create_task rows): foldCardsMade folds them into one block
    // (src/lib/chatBlocks.ht45.test.ts folds these shapes)
    for m in &came[1..] {
        let x = m.tool.as_ref().unwrap();
        assert!(x["input"]["project"] == "HT" && x["result"].is_string() && !x["isError"].as_bool().unwrap_or(false), "{x}");
        assert_eq!(m.run_id, came[0].run_id);
        assert_eq!(m.author_id, came[0].author_id);
    }
}

// ---- what it asks waits for you in the main chat ----

#[tokio::test(flavor = "multi_thread")]
async fn what_hts_coordinator_asks_waits_in_the_main_chat_with_ht_and_your_answer_there_starts_its_next_turn() {
    let t = setup().await;
    tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    t.will_call(json!([["ask_you", {"title": "CSV or JSON?", "kind": "question", "tasks": ["HT-1"],
                                    "body_md": "CSV or JSON? I recommend **CSV**.", "answers": ["CSV", "JSON"]}]]));
    t.hand("Decide the export's format with the user").await;
    t.until("HT's Coordinator's answer", || !t.answers().is_empty()).await;
    t.idle().await;
    let thread = t.thread();
    // the question is in its own thread, not in the main chat
    let item = chat::messages(&t.st.db, &thread).unwrap().iter().find_map(ChatMessage::as_item).expect("its question");
    assert_eq!(item.thread_id, thread);
    assert!(t.main_msgs().iter().all(|m| m.item.is_none()), "the question isn't copied");
    // its answer in the main chat says it asks
    assert_eq!(t.answers()[0].body_md.as_deref(), Some("Sure, on it.\n\nHere is the overview."));
    // HT-81: its ask_you row comes under its answer as a block, as its create_task rows do, and its result names the ask
    let rows: Vec<ChatMessage> = t.from_coordinators().into_iter().filter(|m| m.role == "tool").collect();
    assert_eq!(rows.iter().map(|m| m.tool_name.as_deref()).collect::<Vec<_>>(), vec![Some("mcp__hersir__ask_you")]);
    let r: Value = serde_json::from_str(rows[0].tool.as_ref().unwrap()["result"].as_str().unwrap()).unwrap();
    assert_eq!(r["item"]["id"].as_str(), Some(item.id.as_str()), "{r}");
    // Waiting for you lists it, with HT
    let w = waiting::entries(&t.st, true).unwrap();
    let mine: Vec<&waiting::Waiting> = w.iter().filter(|e| e.id == item.id).collect();
    assert_eq!(mine.len(), 1, "{:?}", w.iter().map(|e| &e.title).collect::<Vec<_>>());
    let e = mine[0];
    assert_eq!((e.kind.as_str(), e.title.as_str()), ("question", "HT's Coordinator asks"));
    assert_eq!(e.project.as_ref().map(|p| p.id.as_str()), Some(t.ht.as_str()));
    assert_eq!(e.card.as_ref().map(|c| (c.id.as_str(), c.title.as_str())), Some(("HT-1", "Export")));
    assert_eq!(e.text.as_deref(), Some("CSV or JSON? I recommend **CSV**."));
    assert_eq!(e.answers, Some(vec!["CSV".to_string(), "JSON".to_string()]));
    // HT's chip says it asks
    assert_eq!(t.ht_state(), "asks");
    let calls = t.calls().len();

    // your answer in the main chat goes to its thread and starts its next turn there
    let sent = app_chat::send_answer(&t.st, Some(t.main.clone()), "CSV".into(), None, vec![], Some(item.id.clone()), None).await.unwrap();
    assert_eq!(sent.thread_id, t.main, "you wrote in the main chat");
    t.until("its next answer in the main chat", || t.answers().len() == 2).await;
    t.idle().await;
    assert_eq!(t.calls().len(), calls + 1, "one more turn");
    let prompt = t.calls().last().unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains("CSV"), "{prompt}");
    let last = t.calls().last().unwrap().clone();
    let cwd = PathBuf::from(last["cwd"].as_str().unwrap()).canonicalize().unwrap();
    assert_eq!(cwd, t.st.data_dir.join("coordinators").join("HT").canonicalize().unwrap(), "HT's Coordinator's turn, not the Chief's");
    // the answer is your message in its thread, answering the question; the question no longer waits
    let yours = chat::messages(&t.st.db, &thread).unwrap().into_iter().find(|m| m.id == sent.message_id).expect("your answer in its thread");
    assert_eq!((yours.role.as_str(), yours.body_md.as_deref()), ("user", Some("CSV")));
    assert_eq!(chat::answers(yours.meta.as_ref()), Some(item.id.as_str()));
    assert!(chat::coordinator_items(&t.st.db).unwrap().is_empty());
    assert!(waiting::entries(&t.st, true).unwrap().iter().all(|e| e.id != item.id));
    assert!(t.main_msgs().iter().all(|m| m.id != sent.message_id), "your answer isn't in the main chat's own messages");
    assert_eq!(t.answers()[1].meta, Some(coordinator_meta(&thread)));
    assert_eq!(t.ht_state(), "idle");
    // a second answer to it is refused
    let again = app_chat::send_answer(&t.st, Some(t.main.clone()), "JSON".into(), None, vec![], Some(item.id.clone()), None).await;
    assert!(again.is_err());
}

// ---- round 2: what you type, with a file, answers a question that has no ready answers ----

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_answer_with_a_file_to_hts_question_without_ready_answers_goes_to_its_thread_and_starts_its_next_turn_there() {
    let t = setup().await;
    tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    t.will_call(json!([["ask_you", {"title": "Which columns?", "kind": "question", "tasks": ["HT-1"],
                                    "body_md": "Which columns should the export have?"}]]));
    t.hand("Ask the user which columns the export needs").await;
    t.until("HT's Coordinator's answer", || !t.answers().is_empty()).await;
    t.idle().await;
    let thread = t.thread();
    let item = chat::messages(&t.st.db, &thread).unwrap().iter().find_map(ChatMessage::as_item).expect("its question");
    // Waiting for you lists it with HT, with no ready answers: only what you type can answer it
    let e = waiting::entries(&t.st, true).unwrap().into_iter().find(|e| e.id == item.id).expect("it waits in the main chat");
    assert_eq!((e.kind.as_str(), e.title.as_str()), ("question", "HT's Coordinator asks"));
    assert_eq!(e.project.as_ref().map(|p| p.id.as_str()), Some(t.ht.as_str()));
    assert!(e.answers.as_ref().is_none_or(|a| a.is_empty()), "{:?}", e.answers);
    // the Chief asked nothing: what the main chat's next message answers is only in Waiting for you (the front end's answeringItem)
    assert!(chat::waiting_items(&t.st.db).unwrap().iter().all(|i| i.id != item.id));
    let calls = t.calls().len();

    // you type an answer in the main chat, with a file added
    let file = t._dir.path().join("columns.txt");
    std::fs::write(&file, "id, name, total").unwrap();
    let before = t.main_msgs().len();
    let sent = app_chat::send_answer(&t.st, Some(t.main.clone()), "These three, see the file".into(), None,
                                     vec![file.to_string_lossy().into()], Some(item.id.clone()), None).await.unwrap();
    assert_eq!(sent.thread_id, t.main, "you wrote in the main chat");
    // the main chat doesn't answer it: no turn of its own there, only HT's Coordinator's in its thread
    assert!(app_chat::live(&t.st).iter().all(|l| l.thread_id != t.main), "the main chat has no turn of its own");
    t.until("its next answer in the main chat", || t.answers().len() == 2).await;
    t.idle().await;
    assert!(app_chat::live(&t.st).iter().all(|l| l.thread_id != t.main));

    // one more turn, HT's Coordinator's, on your answer and the file
    assert_eq!(t.calls().len(), calls + 1, "one more turn");
    assert!(t.calls().iter().all(|c| PathBuf::from(c["cwd"].as_str().unwrap()).ends_with("coordinators/HT")), "the Chief never ran");
    let last = t.calls().last().unwrap().clone();
    let prompt = last["prompt"].as_str().unwrap();
    assert!(prompt.contains("These three, see the file"), "{prompt}");
    let copy = prompt.lines().find_map(|l| l.strip_prefix("- columns.txt: ")).unwrap_or_else(|| panic!("the file is named: {prompt}"));
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "id, name, total", "its copy is there to read");
    let folder = PathBuf::from(copy).parent().unwrap().to_string_lossy().to_string();
    assert!(last["argv"].as_array().unwrap().iter().any(|a| a.as_str() == Some(folder.as_str())), "it may read the file's folder: {}", last["argv"]);

    // your answer is a message in its thread, answering the question, with the file; the question no longer waits
    let yours = chat::messages(&t.st.db, &thread).unwrap().into_iter().find(|m| m.id == sent.message_id).expect("your answer in its thread");
    assert_eq!((yours.role.as_str(), yours.body_md.as_deref()), ("user", Some("These three, see the file")));
    assert_eq!(chat::answers(yours.meta.as_ref()), Some(item.id.as_str()));
    assert_eq!(yours.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), vec!["columns.txt"]);
    assert!(chat::coordinator_items(&t.st.db).unwrap().is_empty());
    assert!(waiting::entries(&t.st, true).unwrap().iter().all(|e| e.id != item.id));
    // the main chat got only HT's Coordinator's answer: not your message, nor a turn of the Chief's
    let added: Vec<ChatMessage> = t.main_msgs().into_iter().skip(before).collect();
    assert_eq!(added.iter().map(|m| (m.role.as_str(), meta_kind(m))).collect::<Vec<_>>(), vec![("agent", Some("coordinator"))],
               "{:?}", added.iter().map(|m| (&m.role, &m.body_md)).collect::<Vec<_>>());
    assert_eq!(added[0].meta, Some(coordinator_meta(&thread)));
    assert_eq!(t.ht_state(), "idle");
}

// ---- Approve of a call it kept for your OK ----

#[tokio::test(flavor = "multi_thread")]
async fn a_call_hts_coordinator_kept_for_your_ok_waits_in_the_main_chat_and_approve_continues_it() {
    let t = setup().await;
    let card = tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    let card_id = card["task"]["id"].as_str().unwrap().to_string();
    // the Chief's answer used a tool from outside Hersir, then handed this on: what the Coordinator does in its answer to it
    // waits for your Approve. HT-18: the Chief's answer is marked, not the main chat (the fake Chief here can't use such a
    // tool, so the hand-over is that answer's call; ht18_outside_per_answer_test has one from a real answer)
    app_chat::mark_answer(&t.st, "chiefs-answer", "mcp__otus__search");
    let thread = coordinator::thread(&t.st.db, &t.chief, &t.ht).unwrap();
    tools::call_in_answer(&t.st, &t.chief, &t.main, "chiefs-answer", "hand_to_coordinator",
                          json!({"project": "HT", "request_md": "FAKE_CHAT_WAIT Note the format on HT-1"})).await.unwrap();
    t.waits().await;
    // comment_on_task always waits after a tool from outside Hersir (NOT_AFTER_OUTSIDE)
    t.will_call(json!([["comment_on_task", {"task": "HT-1", "body_md": "Export as CSV."}]]));
    t.go();
    t.until("HT's Coordinator's answer", || !t.answers().is_empty()).await;
    t.idle().await;
    // the call waits; nothing was written
    assert!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().is_empty());
    let kept: Vec<_> = pending::waiting(&t.st.db, &thread).unwrap().into_iter().filter(|a| a.status == "pending").collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].tool, "comment_on_task");
    // HT-18: the Coordinator's answer started marked with the Chief's tool
    assert_eq!(app_chat::answer_outside(&t.st, kept[0].run_id.as_deref().expect("its answer")).as_deref(), Some("mcp__otus__search"));
    // a call kept for your OK is no block: it stays in its thread
    assert!(t.from_coordinators().iter().all(|m| m.role != "tool"),
            "{:?}", t.from_coordinators().iter().map(|m| (&m.tool_name, &m.tool)).collect::<Vec<_>>());
    // Waiting for you lists it with HT
    let w = waiting::entries(&t.st, true).unwrap();
    let e = w.iter().find(|e| e.id == format!("call:{}", kept[0].id)).expect("the call waits in the main chat");
    assert_eq!((e.kind.as_str(), e.title.as_str()), ("approval", "HT's Coordinator waits for your OK"));
    assert_eq!(e.project.as_ref().map(|p| p.id.as_str()), Some(t.ht.as_str()));

    // Approve runs it, and the Coordinator goes on in its thread; its answer comes into the main chat
    gizai_lib::pending::approve(&t.st, &kept[0].id).await.unwrap();
    t.until("its next answer in the main chat", || t.answers().len() == 2).await;
    t.idle().await;
    let comments = gizai_core::comments::list(&t.st.db, &card_id).unwrap();
    assert_eq!(comments.len(), 1, "Approve ran the call");
    let go_on: Vec<String> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user")
        .map(|m| m.body_md.unwrap_or_default()).collect();
    assert_eq!(go_on.last().map(String::as_str), Some(gizai_lib::pending::GO_ON));
    assert!(waiting::entries(&t.st, true).unwrap().iter().all(|e| !e.id.starts_with("call:")));
}

// ---- its queue ----

#[tokio::test(flavor = "multi_thread")]
async fn a_second_hand_over_while_hts_turn_runs_is_queued_at_once_runs_after_it_and_both_answers_come_into_the_main_chat() {
    let t = setup().await;
    t.will_call(json!([["hand_to_coordinator", {"project": "HT", "request_md": "FAKE_CHAT_WAIT Where does HT stand?"}]]));
    t.tell_chief("Ask HT where it stands").await;
    t.waits().await;
    let thread = t.thread();

    // the second request, while the first runs: queued, within a second
    let (v, took) = t.hand("create task Search filters in HT").await;
    assert!(took < Duration::from_secs(1), "hand_to_coordinator took {took:?}");
    assert_eq!(v, json!({"handed": "HT", "thread": thread, "queued": true, "note": HANDED_LINE}));
    // and a third, through the Chief's own turn, which also ends while HT's Coordinator works
    t.will_call(json!([["hand_to_coordinator", {"project": "HT", "request_md": "And the sort order"}]]));
    t.tell_chief("Also the sort order in HT").await;
    let queued: Vec<String> = chat::queue(&t.st.db, &thread).unwrap().into_iter().map(|q| q.body_md).collect();
    assert_eq!(queued, vec!["From the Chief:\n\ncreate task Search filters in HT".to_string(), "From the Chief:\n\nAnd the sort order".into()]);
    assert_eq!(t.calls().iter().filter(|c| c["cwd"].as_str().unwrap_or_default().contains("coordinators")).count(), 1, "they wait");
    assert!(t.answers().is_empty());

    t.go();
    t.until("both answers in the main chat", || t.answers().len() == 2).await;
    t.idle().await;
    let answers: Vec<String> = t.answers().into_iter().map(|m| m.body_md.unwrap_or_default()).collect();
    assert_eq!(answers, vec!["Sure, on it.\n\nHere is the overview.".to_string(), "Sure, on it.\n\nDone: HT-1.".into()], "in the order handed");
    // the queued ones went together, after the first, in one turn of their own
    let turns: Vec<Value> = t.calls().into_iter().filter(|c| c["cwd"].as_str().unwrap_or_default().contains("coordinators")).collect();
    assert_eq!(turns.len(), 2);
    let second = turns[1]["prompt"].as_str().unwrap();
    assert!(second.contains("Search filters") && second.contains("sort order") && !second.contains("Where does HT stand"), "{second}");
    // the second answer's card is under it
    let came = t.from_coordinators();
    assert_eq!(came.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), vec!["agent", "agent", "tool"]);
    for m in &came {
        assert_eq!(m.meta, Some(coordinator_meta(&thread)));
    }
}

// ---- your own message in its thread ----

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_on_your_own_message_in_the_coordinators_thread_posts_nothing_in_the_main_chat() {
    let t = setup().await;
    let before = t.main_msgs().len();
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "create task Your own card in HT", &t.st.you_id).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("its turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    t.idle().await;
    // it did its work in its own thread
    assert_eq!(t.tool_rows(&sent.thread_id), vec![("create_task".to_string(), false)]);
    let agent: Vec<String> = chat::messages(&t.st.db, &sent.thread_id).unwrap().into_iter().filter(|m| m.role == "agent")
        .map(|m| m.body_md.unwrap_or_default()).collect();
    assert!(agent.contains(&"Done: HT-1.".to_string()), "{agent:?}");
    // and posted nothing in the main chat
    assert_eq!(t.main_msgs().len(), before);
    // nor does one that failed
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "FAKE_CHAT_FAIL anything", &t.st.you_id).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.unwrap().unwrap();
    assert_eq!(s.status, "failed");
    t.idle().await;
    assert_eq!(t.main_msgs().len(), before);
    // the note is in its own thread, naming it
    let notes: Vec<String> = chat::messages(&t.st.db, &sent.thread_id).unwrap().into_iter().filter(|m| m.role == "system")
        .map(|m| m.body_md.unwrap_or_default()).collect();
    assert!(notes.iter().any(|n| n.starts_with("HT Coordinator couldn't answer:")), "{notes:?}");
}

// ---- a handed turn that doesn't answer ----

#[tokio::test(flavor = "multi_thread")]
async fn a_handed_turn_that_fails_hits_a_limit_or_is_stopped_leaves_a_note_in_the_main_chat_naming_hts_coordinator() {
    let t = setup().await;
    let notes = || -> Vec<ChatMessage> { t.from_coordinators().into_iter().filter(|m| m.role == "system").collect() };

    // fails
    t.hand("FAKE_CHAT_FAIL Plan the export").await;
    t.until("the note on the failed turn", || notes().len() == 1).await;
    t.idle().await;
    let thread = t.thread();
    let n = &notes()[0];
    assert!(n.body_md.as_deref().unwrap().starts_with("HT's Coordinator couldn't answer: "), "{:?}", n.body_md);
    assert!(n.body_md.as_deref().unwrap().contains("the fake failed"), "{:?}", n.body_md);
    assert_eq!(n.meta, Some(json!({"kind": "coordinator", "project": "HT", "thread": thread, "status": "failed"})));
    assert!(t.answers().is_empty(), "no answer");

    // hits a usage limit
    t.hand("FAKE_CHAT_LIMIT Plan the export").await;
    t.until("the note on the limit", || notes().len() == 2).await;
    t.idle().await;
    let text = notes()[1].body_md.clone().unwrap();
    assert!(text.contains(", so HT's Coordinator couldn't answer."), "{text}");
    assert_eq!(notes()[1].meta.as_ref().unwrap()["status"], "failed");

    // is stopped
    let wait = t.chat_dir().join("fake-waiting");
    let _ = std::fs::remove_file(&wait);
    t.hand("FAKE_CHAT_WAIT Plan the export").await;
    t.waits().await;
    app_chat::stop(&t.st, &thread);
    t.until("the note on the stopped turn", || notes().len() == 3).await;
    t.idle().await;
    assert_eq!(notes()[2].body_md.as_deref(), Some("HT's Coordinator was stopped."));
    assert_eq!(notes()[2].meta.as_ref().unwrap()["status"], "cancelled");
    assert!(t.answers().is_empty());
}

// ---- only the Chief's chat turns hand work on ----

#[tokio::test(flavor = "multi_thread")]
async fn only_the_chiefs_chat_hands_work_on_a_coordinator_a_board_check_and_a_file_that_isnt_the_users_are_refused() {
    let t = setup().await;
    // HT's Coordinator may not: it is the Chief's tool
    t.will_call(json!([["hand_to_coordinator", {"project": "HT", "request_md": "Do it yourself"}]]));
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "Hand it on", &t.chief).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), sent.done).await.unwrap().unwrap().status, "succeeded");
    t.idle().await;
    let row = chat::messages(&t.st.db, &sent.thread_id).unwrap().into_iter().find(|m| m.role == "tool").unwrap();
    let x = row.tool.unwrap();
    assert_eq!(x["isError"].as_bool(), Some(true), "{x}");
    assert_eq!(x["result"].as_str(), Some("hand_to_coordinator is the Chief's: say in your answer what you need."));
    assert_eq!(chat::queue(&t.st.db, &sent.thread_id).unwrap().len(), 0);
    let users = chat::messages(&t.st.db, &sent.thread_id).unwrap().into_iter().filter(|m| m.role == "user").count();
    assert_eq!(users, 1, "nothing more went to its thread");

    // only the Chief's chat turn is offered it: not a board check's, a question's or a Coordinator's
    let listed = |actor: &str, thread: Option<&str>, check: Option<&str>, question: Option<&str>, project: Option<&str>| -> bool {
        let tools = tools::GizaiTools { st: t.st.clone(), actor: actor.into(), thread: thread.map(Into::into), check: check.map(Into::into),
            run: None, question: question.map(Into::into), client: None, answers: None, project: project.map(Into::into) };
        gizai_mcp::Tools::list(&tools).into_iter().any(|d| d.name == "hand_to_coordinator")
    };
    assert!(listed(&t.chief, Some(&t.main), None, None, None), "the Chief's chat turn");
    assert!(!listed(&t.chief, None, Some("R1"), None, None), "a board check");
    assert!(!listed(&t.chief, Some(&t.main), None, Some("R1"), None), "a question's run");
    assert!(!listed(&t.coordinator().actor_id, Some(&sent.thread_id), None, None, Some(&t.ht)), "a Coordinator's turn");

    // a file that isn't one the user added in the main chat is refused, and nothing is handed on
    let secret = t._dir.path().join("id_ed25519");
    std::fs::write(&secret, "secret").unwrap();
    let e = tools::call(&t.st, &t.chief, "hand_to_coordinator",
                        json!({"project": "HT", "request_md": "Attach this", "files": [secret.display().to_string()]})).await.unwrap_err();
    assert!(e.contains("isn't a file the user added to a message in this chat") && e.contains("Nothing was handed on."), "{e}");
    let users = chat::messages(&t.st.db, &sent.thread_id).unwrap().into_iter().filter(|m| m.role == "user").count();
    assert_eq!(users, 1);
    // an unknown project is refused
    assert!(tools::call(&t.st, &t.chief, "hand_to_coordinator", json!({"project": "NOPE", "request_md": "Hi"})).await.is_err());
}
