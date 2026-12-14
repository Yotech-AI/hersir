// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-18 QA: a tool from outside Hersir counts per answer, not per chat. End to end with the fake Claude Code
//! (fake-claude-chat-outside.py, never the real one), in the one chat and in a Coordinator's conversation.
//! - Answer 1 uses web search and then create_task in To do (an Auto column): the card waits on hold for your OK. Answer 2
//!   in the same chat uses only Hersir's tools: its card isn't held. The same for a call that waits for Approve
//!   (set_agent_status): kept after web search, run at once in the next answer. HT-46: the cards are made in HT's
//!   Coordinator's thread, as the Chief's chat turn can't make one any more.
//! - With Auto on, nothing waits in either answer, the Chief's nor HT's Coordinator's.
//! - In HT's Coordinator's conversation the same two answers behave the same, and the call that waits shows in Waiting for
//!   you with HT. A hand-over from a Chief's answer that used web search starts the Coordinator's answer marked, also one
//!   that waits in its queue while it answers; its next answer starts clean.
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use gizai_core::model::*;
use gizai_core::cli_tools::CliTools;
use gizai_core::{coordinator, pending, settings, tasks, team};
use gizai_lib::{AppState, chat as app_chat, mcp, tools, waiting};
use serde_json::{Value, json};

const FAKE_OUTSIDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat-outside.py");

/// GA-101's hold after WebSearch, word for word.
const HELD_AFTER_WEB: &str = "Waiting for your OK: the Chief put this card here after using WebSearch, a tool from outside Hersir. \
    Check it, then take it off hold.";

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
    /// Project HT, which the Chief made, so it has its Coordinator.
    ht: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code that can use a tool from outside Hersir, the Chief (Chat on, Ask for my OK), a Backend
/// and a Frontend Agent, project HT (with its Coordinator) and Hersir's MCP server. The queue is paused, so no card starts by itself.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE_OUTSIDE.to_string()).unwrap();
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    for (name, role) in [("Backend Agent", "backend"), ("Frontend Agent", "frontend")] {
        team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: name.into(), role_key: role.into(), ..Default::default() }).unwrap();
    }
    let server = mcp::start(&st).unwrap();
    let v = tools::call(&st, &chief, "create_project", json!({"name": "Hersir trimmed", "key": "HT"})).await.unwrap();
    let ht = v["project"]["id"].as_str().unwrap().to_string();
    T { st, chief, ht, _dir: dir, _server: server }
}

/// `CALL <tool> <args>` as the fake reads it: the arguments as one line of JSON.
fn call(tool: &str, args: Value) -> String {
    format!("CALL {tool} {args}")
}

/// After web search, `then`.
fn after_web(then: &str) -> String {
    format!("OUTSIDE OUTSIDE_TOOL=WebSearch Look it up on the web, then {then}")
}

impl T {
    /// Your message in `thread` (the main chat when None), and its answer, which ended: the thread.
    async fn say(&self, thread: Option<String>, text: &str) -> String {
        let (thread, done) = app_chat::send(&self.st, thread, text.into(), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the answer finished").unwrap();
        assert_eq!(s.status, "succeeded", "{text}: {s:?}");
        thread
    }
    /// Your own message to HT's Coordinator, in its thread, and its answer, which ended: the thread.
    async fn tell_ht(&self, text: &str) -> String {
        let sent = gizai_lib::coordinator::send(&self.st, &self.ht, text, &self.st.you_id).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("its answer finished").unwrap();
        assert_eq!(s.status, "succeeded", "{text}: {s:?}");
        sent.thread_id
    }
    /// The card titled `title`: (column, whether it waits for your OK, its hold's reason).
    fn card(&self, title: &str) -> (String, bool, Option<String>) {
        let t = tasks::list(&self.st.db, &Default::default()).unwrap().into_iter().find(|t| t.title == title)
            .unwrap_or_else(|| panic!("a card {title}"));
        let column = team::list(&self.st.db).unwrap().into_iter().flat_map(|tm| team::get(&self.st.db, &tm.id).unwrap().states).find(|s| s.id == t.state_id)
            .map(|s| s.name).unwrap_or_default();
        (column, t.waits_for_your_ok(), t.hold_reason.clone())
    }
    fn status(&self, name: &str) -> String {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == name).unwrap_or_else(|| panic!("{name}")).status
    }
    /// The calls that wait for your Approve in `thread`.
    fn kept(&self, thread: &str) -> Vec<pending::PendingAction> {
        pending::waiting(&self.st.db, thread).unwrap().into_iter().filter(|a| a.status == "pending").collect()
    }
    fn auto(&self, on: bool) {
        // HT-21: an agent's CLI tools are read apart from its settings
        let tools = CliTools { outside_auto: on, ..gizai_core::cli_tools::agent_cli_tools(&self.st.db, &self.chief).unwrap() };
        gizai_lib::cli_tools::save(&self.st, &self.chief, tools).unwrap();
        assert_eq!(app_chat::outside_auto(&self.st), on);
    }
}

// ---- the Chief, in the one chat ----

#[tokio::test(flavor = "multi_thread")]
async fn answer_1_web_search_then_create_task_holds_the_card_and_answer_2_with_only_hersirs_tools_holds_nothing() {
    let t = setup().await;
    // HT-46: cards are made in the project's Coordinator's thread, not by the Chief in chat
    let create = |title: &str| call("create_task", json!({"project": "HT", "title": title, "column": "To do"}));
    let main = t.tell_ht(&after_web(&create("From the web"))).await;
    assert_eq!(t.card("From the web"), ("To do".to_string(), true, Some(HELD_AFTER_WEB.to_string())), "answer 1: the card waits for your OK");
    // answer 2, in the same thread: only Hersir's tools
    assert_eq!(t.tell_ht(&create("Plain")).await, main, "the one thread");
    let (column, waits, reason) = t.card("Plain");
    assert_eq!((column.as_str(), waits, reason), ("To do", false, None), "answer 2 starts clean");
    assert!(t.kept(&main).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_acts_after_web_search_waits_for_approve_and_a_call_in_the_next_answer_runs_at_once() {
    let t = setup().await;
    let pause = call("set_agent_status", json!({"agent": "Backend Agent", "status": "paused"}));
    let main = t.say(None, &after_web(&pause)).await;
    let kept = t.kept(&main);
    assert!(kept.len() == 1 && kept[0].tool == "set_agent_status" && kept[0].outside_tool == "WebSearch", "{kept:?}");
    assert_eq!(t.status("Backend Agent"), "active", "nothing ran before Approve");
    // the tool's answer says why, per answer
    let said: Vec<String> = gizai_core::chat::messages(&t.st.db, &main).unwrap().into_iter()
        .filter(|m| m.tool_name.as_deref() == Some("mcp__hersir__set_agent_status"))
        .map(|m| m.tool.unwrap_or_default()["result"].as_str().unwrap_or_default().to_string()).collect();
    assert_eq!(said, vec!["set_agent_status wasn't run: this answer used WebSearch, a tool from outside Hersir. Hersir keeps the call for the \
                           user to approve with one click. Tell them in a sentence what it does.".to_string()]);
    // no note and no mark in the chat
    assert!(gizai_core::chat::messages(&t.st.db, &main).unwrap().iter().all(|m| m.role != "system"
        || !m.body_md.as_deref().unwrap_or_default().contains("outside Hersir")), "no note about the tool in the chat");

    // answer 2: such a call runs at once (another one: the same call made again would take the kept one's place), and nothing new waits
    t.say(Some(main.clone()), &call("set_agent_status", json!({"agent": "Frontend Agent", "status": "paused"}))).await;
    assert_eq!((t.status("Frontend Agent"), t.status("Backend Agent")), ("paused".to_string(), "active".to_string()), "answer 2 starts clean");
    assert_eq!(t.kept(&main).len(), 1, "only answer 1's call waits");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_auto_on_nothing_waits_in_either_answer() {
    let t = setup().await;
    t.auto(true);
    // HT-46: the cards in HT's Coordinator's thread, the Chief's own call in its chat
    let create = |title: &str| call("create_task", json!({"project": "HT", "title": title, "column": "To do"}));
    let ht = t.tell_ht(&after_web(&create("From the web"))).await;
    t.tell_ht(&create("Plain")).await;
    for title in ["From the web", "Plain"] {
        let (column, waits, reason) = t.card(title);
        assert_eq!((column.as_str(), waits, reason), ("To do", false, None), "{title}");
    }
    let main = t.say(None, &after_web(&call("set_agent_status", json!({"agent": "Backend Agent", "status": "paused"})))).await;
    assert_eq!(t.status("Backend Agent"), "paused", "ran at once after web search");
    assert!(t.kept(&main).is_empty() && t.kept(&ht).is_empty());
}

// ---- HT's Coordinator, in its own conversation ----

#[tokio::test(flavor = "multi_thread")]
async fn in_hts_coordinators_conversation_answer_1_after_web_search_waits_in_waiting_for_you_with_ht_and_answer_2_runs() {
    let t = setup().await;
    let card = tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    let card_id = card["task"]["id"].as_str().unwrap().to_string();
    let comment = |body: &str| call("comment_on_task", json!({"task": "HT-1", "body_md": body}));
    let thread = t.tell_ht(&after_web(&comment("Export as CSV."))).await;
    let kept = t.kept(&thread);
    assert!(kept.len() == 1 && kept[0].tool == "comment_on_task" && kept[0].outside_tool == "WebSearch", "{kept:?}");
    assert!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().is_empty(), "nothing written before Approve");
    // Waiting for you lists it with HT
    let w = waiting::entries(&t.st, true).unwrap();
    let e = w.iter().find(|e| e.id == format!("call:{}", kept[0].id)).expect("the call waits under Waiting for you");
    assert_eq!((e.kind.as_str(), e.title.as_str()), ("approval", "HT's Coordinator waits for your OK"));
    assert_eq!(e.project.as_ref().map(|p| p.id.as_str()), Some(t.ht.as_str()));

    // answer 2 of the Coordinator: only Hersir's tools, so its comment is written at once
    assert_eq!(t.tell_ht(&comment("Sorted by date.")).await, thread);
    assert_eq!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().len(), 1, "answer 2 starts clean");
    assert_eq!(t.kept(&thread).len(), 1, "only answer 1's call waits");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_auto_on_nothing_waits_in_either_answer_of_hts_coordinator() {
    let t = setup().await;
    t.auto(true);
    let card = tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    let card_id = card["task"]["id"].as_str().unwrap().to_string();
    let comment = |body: &str| call("comment_on_task", json!({"task": "HT-1", "body_md": body}));
    let thread = t.tell_ht(&after_web(&comment("Export as CSV."))).await;
    assert_eq!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().len(), 1, "ran at once after web search");
    assert_eq!(t.tell_ht(&comment("Sorted by date.")).await, thread);
    assert_eq!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().len(), 2);
    assert!(t.kept(&thread).is_empty());
    assert!(!waiting::entries(&t.st, true).unwrap().iter().any(|e| e.id.starts_with("call:")), "nothing under Waiting for you");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hand_over_from_an_answer_that_used_web_search_starts_the_coordinators_answer_marked_and_its_next_answer_clean() {
    let t = setup().await;
    let card = tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    let card_id = card["task"]["id"].as_str().unwrap().to_string();
    let comment = call("comment_on_task", json!({"task": "HT-1", "body_md": "Export as CSV."}));
    t.say(None, &after_web(&call("hand_to_coordinator", json!({"project": "HT", "request_md": comment})))).await;
    let thread = coordinator::thread_id(&t.st.db, &t.ht).unwrap().expect("HT's Coordinator's thread");
    let t0 = std::time::Instant::now();
    while t.kept(&thread).is_empty() && gizai_core::comments::list(&t.st.db, &card_id).unwrap().is_empty() {
        assert!(t0.elapsed() < Duration::from_secs(30), "HT's Coordinator's answer");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let kept = t.kept(&thread);
    assert!(kept.len() == 1 && kept[0].tool == "comment_on_task" && kept[0].outside_tool == "WebSearch", "carried mark: {kept:?}");
    assert!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().is_empty());
    // wait until that answer is done, then the Coordinator's next answer starts clean
    while app_chat::live(&t.st).iter().any(|l| l.thread_id == thread) {
        assert!(t0.elapsed() < Duration::from_secs(30), "HT's Coordinator to be done");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(t.tell_ht(&call("comment_on_task", json!({"task": "HT-1", "body_md": "Sorted by date."}))).await, thread);
    assert_eq!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().len(), 1, "its next answer starts clean");
    assert_eq!(t.kept(&thread).len(), 1, "only the handed answer's call waits");
}

/// A hand-over that waits in the Coordinator's queue, because it is still answering, carries the mark too: the answer that
/// takes it once the one before it is done starts marked, and the Coordinator's answer after that starts clean.
#[tokio::test(flavor = "multi_thread")]
async fn a_hand_over_queued_while_the_coordinator_answers_still_starts_the_answer_that_takes_it_marked() {
    let t = setup().await;
    let card = tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    let card_id = card["task"]["id"].as_str().unwrap().to_string();
    let comment = |body: &str| call("comment_on_task", json!({"task": "HT-1", "body_md": body}));
    // HT's Coordinator is busy for about 4 s: its read shows in its stream only then (GIZAI_LATE)
    let busy = gizai_lib::coordinator::send(&t.st, &t.ht, &format!("GIZAI_LATE LATE_MS=4000 {}", call("get_overview", json!({}))), &t.st.you_id)
        .await.unwrap();
    assert!(!busy.queued);
    let thread = busy.thread_id.clone();
    let t0 = std::time::Instant::now();
    while !app_chat::live(&t.st).iter().any(|l| l.thread_id == thread) {
        assert!(t0.elapsed() < Duration::from_secs(10), "HT's Coordinator answers");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // meanwhile the Chief's answer looks it up on the web and hands the comment on: it waits in the Coordinator's queue
    let main = t.say(None, &after_web(&call("hand_to_coordinator", json!({"project": "HT", "request_md": comment("Export as CSV.")})))).await;
    let handed: Vec<Value> = gizai_core::chat::messages(&t.st.db, &main).unwrap().into_iter()
        .filter(|m| m.tool_name.as_deref() == Some("mcp__hersir__hand_to_coordinator"))
        .filter_map(|m| serde_json::from_str(m.tool.unwrap_or_default()["result"].as_str().unwrap_or_default()).ok()).collect();
    assert!(handed.len() == 1 && handed[0]["queued"] == json!(true) && handed[0]["thread"] == json!(thread), "queued: {handed:?}");
    assert!(t.kept(&main).is_empty(), "hand_to_coordinator itself runs");
    // the busy answer ends, then the queued request's answer: its comment waits for your Approve, after WebSearch
    let s = tokio::time::timeout(Duration::from_secs(60), busy.done).await.expect("both answers finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let kept = t.kept(&thread);
    assert!(kept.len() == 1 && kept[0].tool == "comment_on_task" && kept[0].outside_tool == "WebSearch", "carried mark: {kept:?}");
    assert!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().is_empty(), "nothing written before Approve");
    let w = waiting::entries(&t.st, true).unwrap();
    let e = w.iter().find(|e| e.id == format!("call:{}", kept[0].id)).expect("the call waits under Waiting for you");
    assert_eq!((e.title.as_str(), e.project.as_ref().map(|p| p.id.as_str())), ("HT's Coordinator waits for your OK", Some(t.ht.as_str())));
    // the Coordinator's next answer starts clean
    assert_eq!(t.tell_ht(&comment("Sorted by date.")).await, thread);
    assert_eq!(gizai_core::comments::list(&t.st.db, &card_id).unwrap().len(), 1, "its next answer starts clean");
    assert_eq!(t.kept(&thread).len(), 1, "only the queued request's answer's call waits");
}
