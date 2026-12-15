// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code, over the Unix socket.
#![cfg(unix)]
//! HT-46 QA: a lean Chief: it chats, and hands a project's work to its Coordinator. End to end with the fake Claude Code
//! (never the real one), in a data folder of the test's own.
//! - A Chief's chat turn gets no `--add-dir`, and neither its prompt nor its message names a copy of the code or a folder,
//!   with a project that has a copy and a folder in the Chief's agent form; its prompt holds the card's sentence on handing
//!   work on. A Coordinator's turn still gets its own copy.
//! - The Chief's chat token is offered exactly the Hersir tools the card lists (read_waiting for read_inbox, HT-13); a
//!   Coordinator's and a board check's are offered what they were, and Claude Desktop every tool it had.
//! - create_task, start_agent_run and comment_on_task from a Chief's chat turn are refused with the card's sentence, word for
//!   word, and change nothing; also after a tool from outside Hersir in that answer, where nothing is kept for Approve.
//!   read_inbox, the old name, still reads.
//! - hand_to_coordinator, create_project and create_agent work from a Chief's chat turn.
//! - An image added to a message is copied into the Chief's own folder, inside the folder its turn runs in, so it reads it
//!   without an `--add-dir`; the line that names it doesn't send the Chief to attach_file, which isn't its tool any more.
//! - The template is the card's text word for word, then the HERSIR_RESULT lines; a Chief's saved instructions stay as saved
//!   after a new start, and its prompt holds them under the rules that send project work on.
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::model::*;
use gizai_core::{chat, coordinator, pending, projects, tasks, team, tokens};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The sentence of the Chief's chat prompt that sends project work on, word for word as the card has it.
const HAND_ON: &str = "Hand every request about a project's work (cards, runs, code, research, MCP use, pull requests) to that project's \
                       Coordinator with hand_to_coordinator. Don't do that research yourself.";

/// The card's Instructions for the Chief, word for word, with HT-81's line about asks and HT-90's about Memory.
const CARD_INSTRUCTIONS: &str = "You are the Chief in Hersir. You talk with the user on Hersir's Chat page and keep them up to date; each project's Coordinator does the work.\n\
- Answer quickly and plainly. Look things up with Hersir's reading tools, and show how far a project is with show_progress. Don't research, read code or use other MCP servers yourself: that is the Coordinators' work.\n\
- Hand every request about a project's work (cards, runs, code, research, pull requests) to that project's Coordinator with hand_to_coordinator, with everything the user said and the files they added. A request for several projects goes to each of their Coordinators. Its answer comes into the chat by itself: say in a sentence what you handed on, and don't wait for it.\n\
- Set up what belongs to no single project yourself: clients, projects, agents, columns, labels and people.\n\
- Keep Hersir's Memory: the user's preferences and how Hersir is set up, in Chief/ within its 10,000 characters (memory_append to Chief/Notes); move what no longer matters to Chief/Archive/. A project's decision goes in record_decision, not in Decisions/: hand it to that project's Coordinator.\n\
- When you need a decision, ask the user with ask_you: one ask per decision, with a few ready answers and your recommendation marked (recommended), not as a question in your text. When an ask of yours no longer matters, close it with close_ask and say why. Releases and deploys stay the user's.\n\
\n\
When you are started on a task instead of in chat, plan it from the card and the project's goal. Allowed outcomes: needs_decision.\n";

/// The HERSIR_RESULT lines every template ends with, as today.
const RESULT_LINES: &str = "When you finish, end your final message with exactly one line:\n\
                            HERSIR_RESULT: {\"outcome\":\"<outcome>\",\"summary\":\"<one paragraph for the task comment>\",\"issues\":[]}\n";

/// The Hersir tools the card lists for the Chief: reading (read_inbox is read_waiting since HT-13), working with the user, and
/// what belongs to no single project. HT-81: close_ask, wherever ask_you is.
const CARD_TOOLS: [&str; 39] = [
    "get_overview", "read_waiting", "check_board", "show_progress", "list_clients", "get_client", "list_projects", "get_project",
    "list_tasks", "get_task", "list_agents", "get_agent", "list_docs", "read_doc", "list_people", "get_workflow",
    "ask_you", "close_ask", "memory_list", "memory_search", "memory_read", "memory_write", "memory_append", "memory_move", "hand_to_coordinator",
    "create_client", "update_client", "save_contact", "create_project", "update_project", "create_agent", "update_agent",
    "set_agent_status", "add_column", "set_column", "save_label", "add_person", "update_checkout",
    // HT-113: the team rules
    "set_team_rules",
];

/// The refusal of `tool` from a Chief's chat turn, word for word as the card has it.
fn refusal(tool: &str) -> String {
    format!("{tool} is the Coordinator's now: hand the request to the project's Coordinator with hand_to_coordinator.")
}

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

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git").args(["-c", "user.name=QA", "-c", "user.email=qa@example.com", "-c", "init.defaultBranch=main"])
        .args(args).current_dir(dir).status().unwrap().success();
    assert!(ok, "git {args:?}");
}

/// The value after `name` in a start of the fake (its argv), each time it is there.
fn flags(call: &Value, name: &str) -> Vec<String> {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv.iter().enumerate().filter(|(_, a)| *a == name).filter_map(|(i, _)| argv.get(i + 1).cloned()).collect()
}

fn argv(call: &Value) -> Vec<String> {
    serde_json::from_value(call["argv"].clone()).unwrap()
}

struct T {
    st: AppState,
    /// The Chief's actor id.
    chief: String,
    /// The main chat.
    main: String,
    /// Project HT, which the Chief made, so it has its Coordinator.
    ht: String,
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief, Hersir's MCP server, project HT (made with `more`) and the main chat.
async fn setup_with(more: Value) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let mut args = json!({"name": "Hersir trimmed", "key": "HT"});
    args.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
    let v = tools::call(&st, &chief, "create_project", args).await.unwrap();
    let ht = v["project"]["id"].as_str().unwrap().to_string();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht, dir, _server: server }
}

async fn setup() -> T {
    setup_with(json!({})).await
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
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.chat_dir().join("fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn last(&self) -> Value {
        self.calls().pop().expect("a start of Claude Code")
    }
    /// Your message (with `files`) in the main chat, and the Chief's turn, which succeeded.
    async fn tell_chief_with(&self, text: &str, files: Vec<String>) {
        let (thread, done) = app_chat::send_with_files(&self.st, Some(self.main.clone()), text.into(), None, files, None).await.unwrap();
        assert_eq!(thread, self.main);
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the Chief's turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
    }
    async fn tell_chief(&self, text: &str) {
        self.tell_chief_with(text, vec![]).await
    }
    /// The tool rows of a thread: (tool without mcp__hersir__, is error, result).
    fn tool_rows(&self, thread: &str) -> Vec<(String, bool, String)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "tool").map(|m| {
            let x = m.tool.unwrap_or_default();
            (m.tool_name.unwrap_or_default().trim_start_matches("mcp__hersir__").to_string(), x["isError"].as_bool().unwrap_or(false),
             x["result"].as_str().unwrap_or_default().to_string())
        }).collect()
    }
    fn ht_thread(&self) -> Option<String> {
        coordinator::thread_id(&self.st.db, &self.ht).unwrap()
    }
    fn cards(&self) -> Vec<Task> {
        tasks::list(&self.st.db, &TaskFilter::default()).unwrap()
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    /// HT's Coordinator is done: nothing runs or waits in its thread.
    async fn ht_idle(&self) {
        let Some(th) = self.ht_thread() else { return };
        self.until("HT's Coordinator to be done", || !app_chat::live(&self.st).iter().any(|l| l.thread_id == th)
            && chat::queue(&self.st.db, &th).unwrap().is_empty()).await;
    }
    /// The names of the tools a token with `scope` is offered over Hersir's MCP socket, in order.
    async fn offered(&self, actor: &str, scope: Value) -> Vec<String> {
        let tok = tokens::mint(&self.st.db, actor, scope, 60_000).unwrap();
        let out = session(&self.st.mcp_socket, &gizai_mcp::hello_line(&tok), &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        ]).await;
        out.iter().find(|o| o["id"] == 2).expect("tools/list's answer")["result"]["tools"].as_array().unwrap().iter()
            .map(|t| t["name"].as_str().unwrap().to_string()).collect()
    }
    /// One call of `name` over Hersir's MCP socket with a token for `scope`: (is error, its text).
    async fn call_over_mcp(&self, actor: &str, scope: Value, name: &str, args: Value) -> (bool, String) {
        let tok = tokens::mint(&self.st.db, actor, scope, 60_000).unwrap();
        let out = session(&self.st.mcp_socket, &gizai_mcp::hello_line(&tok), &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": args}}),
        ]).await;
        let r = &out.iter().find(|o| o["id"] == 2).expect("tools/call's answer")["result"];
        (r["isError"].as_bool().unwrap_or(false), r["content"][0]["text"].as_str().unwrap_or_default().to_string())
    }
}

async fn session(path: &Path, hello: &str, requests: &[Value]) -> Vec<Value> {
    let stream = UnixStream::connect(path).await.unwrap();
    let (r, mut w) = stream.into_split();
    w.write_all(hello.as_bytes()).await.unwrap();
    for q in requests {
        w.write_all(format!("{q}\n").as_bytes()).await.unwrap();
    }
    w.shutdown().await.unwrap();
    let mut lines = BufReader::new(r).lines();
    let mut out = vec![];
    while let Ok(Ok(Some(l))) = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await {
        out.push(serde_json::from_str(&l).unwrap());
    }
    out
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

// ---- no code and no folders ----

#[tokio::test(flavor = "multi_thread")]
async fn a_chiefs_turn_gets_no_add_dir_and_names_no_copy_and_no_folder_while_hts_coordinator_still_gets_its_copy() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("ht-repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("README.md"), "HT\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let t = setup_with(json!({"repo_path": repo.display().to_string()})).await;
    // a folder of the Chief's own, in its agent form
    let folder = t.dir.path().join("chief-notes-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let m = team::agent(&t.st.db, &t.chief).unwrap();
    team::update_agent(&t.st.db, &t.st.you_id, &t.chief, AgentInput { name: m.name, role_key: m.role_key, chat_enabled: Some(true),
        folders: Some(vec![gizai_core::folders::Folder { path: folder.display().to_string(), access: "read".into() }]),
        ..Default::default() }).unwrap();
    let copy = gizai_lib::code::dir_of(&t.st, "HT").display().to_string();
    let code_root = t.st.data_dir.join("code").display().to_string();
    let folder_s = folder.display().to_string();

    t.tell_chief("Where does HT stand?").await;
    let call = t.last();
    // no --add-dir at all, and nothing on its command line names the copy or the folder
    assert!(flags(&call, "--add-dir").is_empty(), "{:?}", argv(&call));
    assert!(!argv(&call).iter().any(|a| a.contains(&code_root) || a.contains(&folder_s)), "{:?}", argv(&call));
    // its prompt holds the card's sentence, and no copy and no folder
    let system = flags(&call, "--append-system-prompt").pop().expect("a system prompt");
    assert!(system.contains(&format!("- {HAND_ON}\n")), "{system}");
    assert_eq!(gizai_lib::chat::HAND_ON, HAND_ON);
    for gone in ["Your copies of the projects' code", "## Your folders", "read-only copy", "your own read-only copies", "Plan work as tasks"] {
        assert!(!system.contains(gone), "{gone:?} in {system}");
    }
    assert!(!system.contains(&copy) && !system.contains(&code_root) && !system.contains(&folder_s), "{system}");
    // nor the message: no line on the copies
    let prompt = call["prompt"].as_str().unwrap();
    assert!(!prompt.contains(&copy) && !prompt.contains(&code_root) && !prompt.contains("copies of the code"), "{prompt}");
    assert!(prompt.ends_with("Where does HT stand?"), "{prompt}");
    // it runs in its own folder
    assert_eq!(call["cwd"].as_str().map(PathBuf::from), Some(t.st.data_dir.join("lead").canonicalize().unwrap()));

    // HT's Coordinator still reads its own copy
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "What is in HT's README?", &t.chief).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let coord = t.last();
    assert!(flags(&coord, "--add-dir").contains(&copy), "{:?}", argv(&coord));
    assert!(!flags(&coord, "--append-system-prompt").pop().unwrap().contains(HAND_ON), "the Coordinator doesn't hand work on");
}

// ---- only the card's tools ----

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_chat_token_is_offered_only_the_cards_tools_and_a_coordinator_a_board_check_and_claude_desktop_keep_theirs() {
    let t = setup().await;
    let catalog: Vec<String> = tools::catalog().into_iter().map(|d| d.name).collect();
    // every tool on the card is one of Hersir's, and every memory tool is among them
    for n in CARD_TOOLS {
        assert!(catalog.iter().any(|c| c == n), "{n} isn't one of Hersir's tools");
    }
    for n in catalog.iter().filter(|n| n.starts_with("memory_")) {
        assert!(CARD_TOOLS.contains(&n.as_str()), "the memory tool {n} is the Chief's too");
    }
    let want = sorted(CARD_TOOLS.iter().map(|s| s.to_string()).collect());
    assert_eq!(sorted(tools::CHIEF_TOOLS.iter().map(|s| s.to_string()).collect()), want);

    // the Chief's chat turn: exactly those
    let chief = t.offered(&t.chief, json!({"chat": t.main})).await;
    assert_eq!(sorted(chief.clone()), want);
    for n in ["create_task", "update_task", "move_task", "start_agent_run", "continue_agent_run", "comment_on_task", "attach_file",
              "merge_pull_request", "archive_tasks", "record_decision"] {
        assert!(!chief.contains(&n.to_string()), "{n} offered to the Chief");
    }

    // HT's Coordinator, in its own thread: every tool but hand_to_coordinator, as before. HT-89: and but the memory tools, which
    // are the Chief's
    t.tell_chief("hello").await;
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "Hello HT", &t.chief).await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), sent.done).await.unwrap().unwrap();
    let coord = coordinator::of(&t.st.db, &t.ht).unwrap().unwrap();
    // HT-113: and but set_team_rules, which is the Chief's
    let not_hand: Vec<String> = catalog.iter().filter(|n| *n != tools::HAND_TO_COORDINATOR && *n != "set_team_rules"
        && !tools::MEMORY_TOOLS.contains(&n.as_str())).cloned().collect();
    assert_eq!(not_hand.len() + 2 + tools::MEMORY_TOOLS.len(), catalog.len());
    assert_eq!(t.offered(&coord.actor_id, json!({"chat": sent.thread_id, "project": t.ht})).await, not_hand);
    // a board check: the same
    assert_eq!(t.offered(&t.chief, json!({"check": "R1"})).await, not_hand);
    // the Chief's chat turn and Claude Desktop keep every memory tool
    for n in tools::MEMORY_TOOLS {
        assert!(chief.contains(&n.to_string()), "{n}");
    }
    // Claude Desktop: its catalog, with every tool of a project's work still in it
    let desktop = t.offered(&t.chief, json!({"client": tools::CLAUDE_DESKTOP})).await;
    assert_eq!(desktop, tools::desktop_catalog().into_iter().map(|d| d.name).collect::<Vec<_>>());
    // HT-81: close_ask goes where ask_you goes, so not to Claude Desktop
    for n in catalog.iter().filter(|n| !["ask_you", "close_ask", "update_checkout", tools::HAND_TO_COORDINATOR].contains(&n.as_str())) {
        assert!(desktop.contains(n), "{n} is gone from Claude Desktop");
    }
    // and its own create_task still makes the card
    let (err, text) = t.call_over_mcp(&t.chief, json!({"client": tools::CLAUDE_DESKTOP}), "create_task",
        json!({"project": "HT", "title": "From Claude Desktop"})).await;
    assert!(!err, "{text}");
    assert!(t.cards().iter().any(|c| c.title == "From Claude Desktop"));
}

// ---- a project's work is refused ----

#[tokio::test(flavor = "multi_thread")]
async fn create_task_start_agent_run_and_comment_from_a_chiefs_chat_turn_are_refused_word_for_word_and_change_nothing() {
    let t = setup().await;
    // a card Hersir made, for the calls on a card
    tools::call(&t.st, &t.chief, "create_task", json!({"project": "HT", "title": "Existing card"})).await.unwrap();
    let before: Vec<(String, String, String)> = t.cards().into_iter().map(|c| (c.identifier, c.title, c.state_id)).collect();
    assert_eq!(before.len(), 1);
    let comments = |st: &AppState| gizai_core::comments::list(&st.db, &tasks::list(&st.db, &TaskFilter::default()).unwrap()[0].id).unwrap().len();
    let had = comments(&t.st);

    t.will_call(json!([
        ["create_task", {"project": "HT", "title": "Export to CSV"}],
        ["start_agent_run", {"task": "HT-1"}],
        ["comment_on_task", {"task": "HT-1", "body_md": "Starting."}],
        ["read_inbox", {}],
        ["list_projects", {}],
    ]));
    t.tell_chief("Make a card in HT for the CSV export and start it").await;
    let rows = t.tool_rows(&t.main);
    let by = |n: &str| rows.iter().find(|r| r.0 == n).unwrap_or_else(|| panic!("{n}: {rows:?}")).clone();
    for n in ["create_task", "start_agent_run", "comment_on_task"] {
        let (_, err, text) = by(n);
        assert!(err, "{n}: {rows:?}");
        assert_eq!(text, refusal(n), "{n}, word for word");
    }
    assert!(!by("read_inbox").1, "the old name still reads: {rows:?}");
    assert!(!by("list_projects").1, "{rows:?}");
    // no card, no run, no comment, no hand-over
    assert_eq!(t.cards().into_iter().map(|c| (c.identifier, c.title, c.state_id)).collect::<Vec<_>>(), before);
    assert_eq!(comments(&t.st), had);
    assert!(gizai_core::runs::list_for_task(&t.st.db, &t.cards()[0].id).unwrap().is_empty());
    assert!(t.ht_thread().is_none(), "nothing went to HT's Coordinator");

    // an unknown tool is still unknown, not "the Coordinator's"
    let (err, text) = t.call_over_mcp(&t.chief, json!({"chat": t.main}), "no_such_tool", json!({})).await;
    assert!(err && text.contains("unknown tool") && !text.contains("Coordinator's now"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_tool_from_outside_hersir_create_task_is_refused_at_once_and_nothing_waits_for_approve() {
    let t = setup().await;
    t.will_call(json!([["create_task", {"project": "HT", "title": "From the web"}], ["memory_append", {"path": "Chief/Notes", "text": "- QA"}]]));
    t.tell_chief("FAKE_OUTSIDE find the export format and make a card").await;
    let rows = t.tool_rows(&t.main);
    let ct = rows.iter().find(|r| r.0 == "create_task").expect("its create_task");
    assert!(ct.1 && ct.2 == refusal("create_task"), "refused, not kept: {rows:?}");
    // the Chief's own tool that acts still waits for Approve after that tool, as before; create_task isn't kept
    let kept = pending::waiting(&t.st.db, &t.main).unwrap();
    assert!(kept.iter().all(|p| p.tool != "create_task"), "{kept:?}");
    assert!(t.cards().is_empty());
}

// ---- what the Chief does itself ----

#[tokio::test(flavor = "multi_thread")]
async fn hand_to_coordinator_create_project_and_create_agent_work_from_a_chiefs_chat_turn() {
    let t = setup().await;
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    t.will_call(json!([
        ["create_project", {"name": "Web shop", "key": "SHOP"}],
        ["create_agent", {"name": "Docs Agent", "role": "backend", "team": team_id}],
        ["hand_to_coordinator", {"project": "HT", "request_md": "Make a card for the CSV export"}],
    ]));
    t.tell_chief("Set up the shop project, add a Docs Agent, and ask HT for a CSV export card").await;
    let rows = t.tool_rows(&t.main);
    assert_eq!(rows.iter().map(|r| (r.0.as_str(), r.1)).collect::<Vec<_>>(),
               vec![("create_project", false), ("create_agent", false), ("hand_to_coordinator", false)], "{rows:?}");
    assert!(projects::list(&t.st.db).unwrap().iter().any(|p| p.key == "SHOP"));
    assert!(team::all_agents(&t.st.db).unwrap().iter().any(|(_, m)| m.name == "Docs Agent"));
    // HT's Coordinator got the request from the Chief
    let th = t.ht_thread().expect("HT's thread");
    let asked: Vec<String> = chat::messages(&t.st.db, &th).unwrap().into_iter().filter(|m| m.role == "user")
        .filter_map(|m| m.body_md).collect();
    assert_eq!(asked, vec!["From the Chief:\n\nMake a card for the CSV export".to_string()]);
    t.ht_idle().await;
}

// ---- files the user adds ----

#[tokio::test(flavor = "multi_thread")]
async fn an_image_you_add_is_copied_into_the_chiefs_own_folder_where_its_turn_reads_it_without_add_dir() {
    let t = setup().await;
    // a 1x1 PNG
    let png: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
                       0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0d,
                       0x0a, 0x2d, 0xb4, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];
    let shot = t.dir.path().join("screenshot.png");
    std::fs::write(&shot, png).unwrap();
    t.tell_chief_with("What does this show?", vec![shot.display().to_string()]).await;
    let call = t.last();
    assert!(flags(&call, "--add-dir").is_empty(), "{:?}", argv(&call));
    let prompt = call["prompt"].as_str().unwrap();
    let path = prompt.lines().find_map(|l| l.strip_prefix("- screenshot.png: ")).unwrap_or_else(|| panic!("the image's line: {prompt}"));
    let path = PathBuf::from(path.trim());
    // the copy is there, byte for byte, inside the folder the Chief's turn runs in (its file tools read there)
    assert_eq!(std::fs::read(&path).unwrap(), png);
    let cwd = PathBuf::from(call["cwd"].as_str().unwrap());
    assert!(path.canonicalize().unwrap().starts_with(&cwd), "{path:?} outside {cwd:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_line_that_names_your_files_doesnt_send_the_chief_to_attach_file_which_is_the_coordinators_now() {
    let t = setup().await;
    let notes = t.dir.path().join("notes.txt");
    std::fs::write(&notes, "Export as CSV.").unwrap();
    t.tell_chief_with("Hand this to HT", vec![notes.display().to_string()]).await;
    let prompt = t.last()["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains("- notes.txt: "), "{prompt}");
    // the Chief's prompt says to pass these paths in hand_to_coordinator's files; attach_file from its chat is refused
    assert!(!prompt.contains("attach_file"), "the Chief can't attach_file any more, yet its message says: {prompt}");
    let (err, text) = t.call_over_mcp(&t.chief, json!({"chat": t.main}), "attach_file", json!({"path": "/x", "project": "HT"})).await;
    assert!(err && text == refusal("attach_file"), "{text}");
}

// ---- the template and saved instructions ----

#[test]
fn the_chiefs_template_is_the_cards_text_word_for_word_then_the_hersir_result_lines() {
    assert_eq!(gizai_core::seed::role_template("lead"), format!("{CARD_INSTRUCTIONS}{RESULT_LINES}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chief_whose_instructions_were_saved_keeps_them_after_a_new_start_and_its_prompt_holds_them_under_the_rules() {
    let t = setup().await;
    let saved = "You are my Chief. Plan work as tasks for the team's agents and make the cards yourself.";
    let m = team::agent(&t.st.db, &t.chief).unwrap();
    team::update_agent(&t.st.db, &t.st.you_id, &t.chief, AgentInput { name: m.name, role_key: m.role_key, chat_enabled: Some(true),
        instructions_md: Some(saved.into()), ..Default::default() }).unwrap();
    let T { st, dir, _server, chief, .. } = t;
    _server.abort();
    let data = st.data_dir.clone();
    drop(st);
    data_lock::released(&data).await;

    // a new start (the update) leaves them as saved
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    let after = team::agent(&st.db, &chief).unwrap();
    assert_eq!(after.instructions_md.as_deref(), Some(saved));
    // the prompt holds them, after the rules that send a project's work on
    let server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    let (_, done) = app_chat::send(&st, Some(main), "hello".into(), None).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
    let call: Value = std::fs::read_to_string(st.data_dir.join("chat/fake-calls.jsonl")).unwrap().lines().last()
        .map(|l| serde_json::from_str(l).unwrap()).unwrap();
    let system = flags(&call, "--append-system-prompt").pop().unwrap();
    let (rules, instructions) = system.split_once("## Your instructions\n\n").expect("its instructions");
    assert!(rules.contains(HAND_ON), "{rules}");
    assert!(instructions.starts_with(saved), "{instructions}");
    // and its tools are the Chief's, whatever its instructions say
    let tok = tokens::mint(&st.db, &chief, json!({"chat": main_chat_id(&st)}), 60_000).unwrap();
    let out = session(&st.mcp_socket, &gizai_mcp::hello_line(&tok), &[
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "create_task", "arguments": {"project": "HT", "title": "x"}}}),
    ]).await;
    let r = &out.iter().find(|o| o["id"] == 2).unwrap()["result"];
    assert_eq!((r["isError"].as_bool(), r["content"][0]["text"].as_str()), (Some(true), Some(refusal("create_task").as_str())));
    server.abort();
}

fn main_chat_id(st: &AppState) -> String {
    app_chat::main_chat(st).unwrap().id
}
