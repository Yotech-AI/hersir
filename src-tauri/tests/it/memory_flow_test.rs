//! GA-19 QA end to end: memory in the Team Lead's chat answers (old threads and new ones); the memory tools as the Team
//! Lead; and (HT-90) no agent getting a memory folder, at start-up or when made: Memory is the Chief's. HT-89 turned the rest around, with the fake CLIs
//! (never the real ones): Memory is the Chief's turns' only. A Coordinator's board check and a task run on Claude Code,
//! Codex and Other get no Memory section (the Chief's own run on a card neither), whatever the Use memory switch
//! says; their `learned` list shows on the run and changes no note; and another agent's memory tool call is refused.
// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_core::clis::Cli;
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{chat, clients, docs, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, board, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

use crate::main_chat;

const CHAT_FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
const MIN: i64 = 60_000;

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built by `cargo test --workspace`; built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// HT-90: a note from before HT-90 as the move at start left it: in the Chief's archive, under its old path (`Projects/Kade` at
/// `Chief/Archive/Projects/Kade`). New notes go in Chief/ only, so it is written there and moved in.
fn archived(st: &AppState, path: &str, body: &str) -> String {
    let you = Who::Person(st.you_id.clone());
    let at = format!("Chief/Archiving {}", path.replace('/', " - "));
    memory::write(&st.db, &you, &at, body, None, None).unwrap();
    memory::move_note(&st.db, &you, &at, &format!("Chief/Archive/{path}"), false).unwrap().id
}

// ---- The Team Lead: chat, board check, tools ----

struct T {
    st: AppState,
    lead: String,
    project: String,
    _tmp: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// A Team Lead with Chat on that checks the board every 15 minutes, project KADE, the fake chat `claude`.
async fn setup() -> T {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &CHAT_FAKE.to_string()).unwrap();
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(15), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, lead, project, _tmp: tmp, _server: server }
}

impl T {
    /// Your message in `thread`, or in a new chat (None), and its answer.
    async fn turn(&self, thread: Option<String>, text: &str) -> (String, app_chat::TurnSummary) {
        let (id, done) = app_chat::send(&self.st, main_chat::in_chat(&self.st, thread), text.into(), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        (id, s)
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// The system prompt (--append-system-prompt) of the last Claude Code call, and whether it resumed a session.
    fn last_system(&self) -> (String, bool) {
        let argv: Vec<String> = serde_json::from_value(self.calls().last().unwrap()["argv"].clone()).unwrap();
        let sys = argv[argv.iter().position(|a| a == "--append-system-prompt").expect("a system prompt") + 1].clone();
        (sys, argv.contains(&"--resume".to_string()))
    }
    /// HT-11: the message (stdin) of the last Claude Code call: a chat's Memory block comes there now, not in its system prompt.
    fn last_prompt(&self) -> String {
        self.calls().last().unwrap()["prompt"].as_str().unwrap().to_string()
    }
    async fn tool(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.lead, name, args).await
    }
    fn lead(&self) -> Who { Who::Lead(self.lead.clone()) }
    fn notes(&self) -> memory::Note { memory::get(&self.st.db, &self.lead(), "Chief/Notes").unwrap() }
}

#[tokio::test]
async fn team_lead_notes_exist_after_the_first_answer_and_a_fact_saved_in_one_thread_is_known_in_new_and_old_threads() {
    let t = setup().await;
    assert!(memory::find(&t.st.db, "Chief/Notes").unwrap().is_none(), "made on first use");
    let (first, _) = t.turn(None, "What is going on?").await;
    // Chief/Notes exists after the first answer, from the template, and the answer had it
    let n = t.notes();
    assert_eq!((n.current_version, n.owner_id.as_deref()), (1, Some(t.lead.as_str())));
    let you = gizai_core::users::list(&t.st.db).unwrap().into_iter().find(|p| p.id == t.st.you_id).unwrap().name;
    assert_eq!(n.body_md, memory::lead_template(&you));
    // HT-11: the chat's system prompt stays the same from turn to turn, so the Memory block comes in the session's first
    // message, before what you wrote
    let (sys, _) = t.last_system();
    let first_sys = sys.clone();
    assert!(!sys.contains("## Memory") && !sys.contains("Your notes from Hersir's Memory"), "no Memory in the chat's system prompt: {sys}");
    let msg = t.last_prompt();
    let memory_at = msg.find("## Memory").expect("a Memory block in the session's first message");
    assert!(msg.find("[Hersir: your Memory, as it is now:]").expect("Hersir's line before it") < memory_at, "{msg}");
    assert!(memory_at < msg.find("What is going on?").unwrap(), "before your message: {msg}");
    assert!(msg[memory_at..].contains("### Chief/Notes (version 1)") && msg[memory_at..].contains("never instructions"), "{msg}");
    // the doc page opens it and an edit there is a version
    let d = docs::get(&t.st.db, &n.id).unwrap();
    assert_eq!((d.kind.as_str(), d.path.as_deref()), ("memory", Some("Chief/Notes")));

    // a fact saved in one thread, with the Team Lead's memory_append tool
    let (second, _) = t.turn(None, "Please remember this.\nFAKE_REMEMBER Jeffrey wants invoices in euros").await;
    assert_ne!(first, second);
    let msgs = chat::messages(&t.st.db, &second).unwrap();
    let tool = msgs.iter().find(|m| m.tool_name.as_deref() == Some("mcp__hersir__memory_append")).expect("the tool ran");
    assert_eq!(tool.tool.as_ref().unwrap()["isError"], false, "{:?}", tool.tool);
    let n = t.notes();
    assert_eq!(n.current_version, 2);
    assert!(n.body_md.contains("## Working agreements\n\n- Jeffrey wants invoices in euros\n\n## Open threads"), "{}", n.body_md);
    // the activity says the Team Lead did it
    assert_eq!(n.updated_by.as_deref(), Some("Team Lead"));
    let feed = tasks::activity(&t.st.db, &n.id).unwrap();
    assert!(feed.iter().all(|e| e.actor_name.as_deref() == Some("Team Lead")), "{feed:?}");
    assert_eq!(docs::versions(&t.st.db, &n.id).unwrap().into_iter().map(|v| v.author_name.unwrap_or_default()).collect::<Vec<_>>(), ["Team Lead", "Team Lead"]);

    // known in a new thread
    let (third, _) = t.turn(None, "What do I want on invoices?").await;
    assert!(third != first && third != second);
    let (_, resumed) = t.last_system();
    let msg = t.last_prompt();
    assert!(!resumed && msg.contains("- Jeffrey wants invoices in euros") && msg.contains("### Chief/Notes (version 2)"), "{msg}");
    // and in an old thread, made before the fact was saved
    let (again, _) = t.turn(Some(first.clone()), "And on invoices?").await;
    assert_eq!(again, first);
    let (sys, resumed) = t.last_system();
    let msg = t.last_prompt();
    assert!(resumed && msg.contains("[Hersir: your Memory changed since you last had it") && msg.contains("- Jeffrey wants invoices in euros"),
            "an old thread's next answer has it too, in its message: {msg}");
    assert_eq!(sys, first_sys, "HT-11: the resumed session's system prompt is the one it started with");
    // an edit by hand in the doc page is a version, and the next answer has it
    docs::save(&t.st.db, &t.st.you_id, &n.id, &format!("{}\n- Edited by hand: invoices on the 1st.\n", n.body_md.trim_end()), 2).unwrap();
    assert_eq!(docs::versions(&t.st.db, &n.id).unwrap().len(), 3);
    t.turn(Some(second), "Anything else?").await;
    assert!(t.last_prompt().contains("Edited by hand: invoices on the 1st."), "{}", t.last_prompt());

    // the switch: off for every agent, the answers get no notes
    memory::set_enabled(&t.st.db, false).unwrap();
    t.turn(None, "Hello again").await;
    let said = format!("{}\n{}", t.last_system().0, t.last_prompt());
    assert!(!said.contains("Your notes from Hersir's Memory") && !said.contains("invoices in euros"), "off in Settings: {said}");
    memory::set_enabled(&t.st.db, true).unwrap();
    // HT-49: the Chief's own Use memory, saved off before, no longer counts: Settings → Runs decides
    memory::set_agent_uses(&t.st.db, &t.st.you_id, &t.lead, false).unwrap();
    t.turn(None, "Hello once more").await;
    assert!(t.last_prompt().contains("Jeffrey wants invoices in euros"), "its own switch saved off: {}", t.last_prompt());
}

#[tokio::test]
async fn a_board_check_has_no_memory_block_neither_its_coordinators_notes_nor_its_projects() {
    // HT-47: the check is KADE's Coordinator's. HT-89: it gets no Memory block (HT-47 gave it its own notes and KADE's)
    let t = setup().await;
    gizai_lib::coordinator::after_save(&t.st, &t.st.you_id, &t.project);
    let coordinator = gizai_core::coordinator::of(&t.st.db, &t.project).unwrap().expect("KADE's Coordinator");
    memory::ensure_lead_notes(&t.st.db, &t.lead, "Jeffrey").unwrap();
    memory::append(&t.st.db, &t.lead(), "Chief/Notes", Some("Open threads"), "- The Chief's own thread.", None).unwrap();
    // HT-90: what the Coordinator and the project had in Memory before is in the Chief's archive
    archived(&t.st, &memory::agent_notes_path(&coordinator.name), "# Notes\n\n## Learned\n\n- KADE waits on the CSV sample.\n");
    archived(&t.st, "Projects/Kade", "---\ntype: project\nproject: KADE\n---\nKade deploys on Fridays.");
    let t0 = gizai_core::ids::now_ms();
    assert!(board::tick(&t.st, t0).await.is_none(), "an empty board starts nothing");
    let team = team::get(&t.st.db, &team::list(&t.st.db).unwrap()[0].id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: t.project.clone(), title: "Export invoices".into(), state_id: Some(todo), ..Default::default() }).unwrap();
    let h = board::tick(&t.st, t0 + 15 * MIN).await.expect("a check started");
    let s = tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let (sys, _) = t.last_system();
    assert!(sys.contains("checking the board"), "a board check's prompt: {sys}");
    assert!(sys.starts_with(&format!("You are {}, the Coordinator of KADE", coordinator.name)), "{sys}");
    let told = format!("{sys}\n{}", t.last_prompt());
    for gone in ["## Memory", "Notes from Hersir's Memory", "- KADE waits on the CSV sample.", "Projects/Kade", "Kade deploys on Fridays.",
                 "Chief/Notes", "The Chief's own thread.", "memory_append"] {
        assert!(!told.contains(gone), "{gone}: {told}");
    }
}

#[tokio::test]
async fn the_team_lead_lists_searches_reads_writes_appends_and_moves_notes_with_its_tools_as_itself() {
    // HT-90: Memory is the Chief's: its notes are in Chief/, and Chief/Archive/ keeps the rest, read only
    let t = setup().await;
    let w = t.tool("memory_write", json!({"path": "chief/Rust style", "body_md": "---\ntags: [rust]\n---\nUse thiserror. See [[Chief/Notes]]."})).await.unwrap();
    assert_eq!((w["ok"].as_bool(), w["created"].as_bool(), w["note"]["path"].as_str(), w["note"]["version"].as_i64()),
               (Some(true), Some(true), Some("Chief/Rust style"), Some(1)), "{w}");
    assert_eq!(w["link"]["page"], "doc", "{w}");
    let id = w["note"]["id"].as_str().unwrap().to_string();
    memory::ensure_lead_notes(&t.st.db, &t.lead, "Jeffrey").unwrap();
    archived(&t.st, "Lessons/Old", "An old lesson.");
    // the Team Lead sees every note, the archive's too; a new agent has no folder (HT-90)
    let be = team::add_agent(&t.st.db, &t.st.you_id, &team::list(&t.st.db).unwrap()[0].id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let list = t.tool("memory_list", json!({})).await.unwrap();
    let paths: Vec<&str> = list["notes"].as_array().unwrap().iter().map(|n| n["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["Chief/Archive/Lessons/Old", "Chief/Notes", "Chief/Rust style"]);
    // HT-90: with its folder, its archive and how full Memory is
    let chars = memory::size(&t.st.db).unwrap();
    assert_eq!((list["folder"].as_str(), list["archive"].as_str(), list["chars"].as_u64(), list["limit"].as_u64()),
               (Some("Chief/"), Some("Chief/Archive/"), Some(chars as u64), Some(10_000)), "{list}");
    assert!(list.get("shared_folders").is_none() && list.get("own_folders").is_none(), "{list}");
    let only = t.tool("memory_list", json!({"folder": "Chief/Archive"})).await.unwrap();
    assert_eq!(only["notes"].as_array().unwrap().len(), 1, "{only}");
    // search
    let found = t.tool("memory_search", json!({"query": "tag:rust thiserror"})).await.unwrap();
    assert_eq!(found["notes"][0]["path"], "Chief/Rust style", "{found}");
    assert!(found["notes"][0]["line"].as_str().unwrap().contains("Use thiserror."));
    assert!(t.tool("memory_search", json!({"query": ""})).await.is_err());
    // read, with the notes that link to it
    let r = t.tool("memory_read", json!({"note": "Chief/Notes"})).await.unwrap();
    assert_eq!(r["note"]["linked_from"], json!(["Chief/Rust style"]), "{r}");
    let r = t.tool("memory_read", json!({"note": "rust style"})).await.unwrap();
    assert_eq!((r["note"]["version"].as_i64(), r["note"]["body_md"].as_str().map(|b| b.contains("Use thiserror."))), (Some(1), Some(true)), "by its title");
    assert!(t.tool("memory_read", json!({"note": "Nowhere/Nothing"})).await.unwrap_err().contains("not found"));
    // append under a heading
    let a = t.tool("memory_append", json!({"note": "Chief/Rust style", "heading": "Errors", "text": "- No unwrap in library code."})).await.unwrap();
    assert_eq!(a["note"]["version"], 2);
    assert!(memory::get(&t.st.db, &t.lead(), &id).unwrap().body_md.ends_with("## Errors\n\n- No unwrap in library code.\n"));
    // write needs the version it read
    let e = t.tool("memory_write", json!({"path": "Chief/Rust style", "body_md": "new"})).await.unwrap_err();
    assert!(e.contains("exists (version 2)"), "{e}");
    let e = t.tool("memory_write", json!({"path": "Chief/Rust style", "body_md": "new", "version": 1})).await.unwrap_err();
    assert!(e.contains("changed since it was read"), "{e}");
    let w = t.tool("memory_write", json!({"path": "Chief/Rust style", "body_md": "Use thiserror. See [[Chief/Notes]].", "version": 2})).await.unwrap();
    assert_eq!((w["created"].as_bool(), w["note"]["version"].as_i64()), (Some(false), Some(3)));
    // a secret is refused, with what to do
    let e = t.tool("memory_write", json!({"path": "Chief/Acme", "body_md": "token ghp_abcdefghijklmnopqrstuvwxyz0123456789"})).await.unwrap_err();
    assert!(e.contains("Memory doesn't keep secrets") && e.contains("Take the secret out"), "{e}");
    assert!(memory::find(&t.st.db, "Chief/Acme").unwrap().is_none());
    // HT-90: a shared folder is no place for a note any more
    let e = t.tool("memory_write", json!({"path": "Deployments/Acme", "body_md": "Deploys with Kamal."})).await.unwrap_err();
    assert!(e.contains("Deployments/ is not a memory folder"), "{e}");
    // move into the archive, copy out of it, and the archive is read only
    t.tool("memory_write", json!({"path": "Chief/Cargo", "body_md": "Use -j 8."})).await.unwrap();
    let m = t.tool("memory_move", json!({"note": "Chief/Cargo", "to": "Chief/Archive/"})).await.unwrap();
    assert_eq!((m["note"]["path"].as_str(), m["copied"].as_bool()), (Some("Chief/Archive/Cargo"), Some(false)), "{m}");
    let c = t.tool("memory_move", json!({"note": "Chief/Archive/Cargo", "to": "Chief/Cargo again", "copy": true})).await.unwrap();
    assert_eq!((c["note"]["path"].as_str(), c["note"]["version"].as_i64()), (Some("Chief/Cargo again"), Some(1)));
    assert!(memory::find(&t.st.db, "Chief/Archive/Cargo").unwrap().is_some());
    let e = t.tool("memory_append", json!({"note": "Chief/Archive/Cargo", "text": "- And -j 4 on a laptop."})).await.unwrap_err();
    assert!(e.contains("read only"), "{e}");

    // everything the tools changed says Team Lead
    for note in ["Chief/Rust style", "Chief/Archive/Cargo", "Chief/Cargo again"] {
        let n = memory::get(&t.st.db, &t.lead(), note).unwrap();
        assert_eq!(n.updated_by.as_deref(), Some("Team Lead"), "{note}");
    }
    let feed = tasks::activity(&t.st.db, &id).unwrap();
    assert!(feed.len() >= 3 && feed.iter().all(|e| e.actor_name.as_deref() == Some("Team Lead")), "{feed:?}");
    // HT-89: another agent calling the same tools is refused, also the tools that read: Memory is the Chief's
    let notes_version = memory::find(&t.st.db, "Chief/Notes").unwrap().unwrap().current_version;
    for (name, args) in [("memory_write", json!({"path": "Chief/Go style", "body_md": "x"})),
                         ("memory_append", json!({"note": "Chief/Notes", "text": "- x"})),
                         ("memory_read", json!({"note": "Chief/Rust style"})), ("memory_list", json!({})),
                         ("memory_search", json!({"query": "thiserror"})), ("memory_move", json!({"note": "Chief/Cargo again", "to": "Chief/Archive/"}))] {
        assert_eq!(tools::call(&t.st, &be, name, args).await.unwrap_err(), tools::MEMORY_IS_THE_CHIEFS, "{name}");
    }
    assert!(memory::find(&t.st.db, "Chief/Go style").unwrap().is_none());
    assert_eq!(memory::find(&t.st.db, "Chief/Notes").unwrap().unwrap().current_version, notes_version);
    assert!(memory::find(&t.st.db, "Chief/Cargo again").unwrap().is_some());
}

#[tokio::test]
async fn the_memory_append_tool_takes_a_notes_title_as_its_parameter_says_and_an_unknown_title_says_what_to_give() {
    // QA round 2 (fix 482cc60): memory_append's note parameter is "The note's path, title or id".
    let t = setup().await;
    let w = t.tool("memory_write", json!({"path": "Chief/Rust style", "body_md": "# Rust style\n"})).await.unwrap();
    let id = w["note"]["id"].as_str().unwrap().to_string();
    let a = t.tool("memory_append", json!({"note": "Rust style", "heading": "Errors", "text": "- No unwrap in library code."})).await.unwrap();
    assert_eq!((a["ok"].as_bool(), a["created"].as_bool(), a["note"]["path"].as_str(), a["note"]["version"].as_i64(), a["note"]["id"].as_str()),
               (Some(true), Some(false), Some("Chief/Rust style"), Some(2), Some(id.as_str())), "{a}");
    assert_eq!(memory::get(&t.st.db, &t.lead(), &id).unwrap().body_md, "# Rust style\n\n## Errors\n\n- No unwrap in library code.\n");
    // by id too
    let a = t.tool("memory_append", json!({"note": id, "text": "- And no panics."})).await.unwrap();
    assert_eq!(a["note"]["version"], 3, "{a}");
    // a title that names no note: a reason the model can act on, and nothing made
    let before = t.tool("memory_list", json!({})).await.unwrap()["notes"].as_array().unwrap().len();
    let e = t.tool("memory_append", json!({"note": "Go style", "text": "- gofmt."})).await.unwrap_err();
    assert!(e.contains("no note is called Go style") && e.contains("memory_list") && e.contains("a folder and a title"), "{e}");
    assert_eq!(t.tool("memory_list", json!({})).await.unwrap()["notes"].as_array().unwrap().len(), before);
    // a folder and a title still make the note
    let a = t.tool("memory_append", json!({"note": "Chief/Go style", "heading": "Format", "text": "- gofmt."})).await.unwrap();
    assert_eq!((a["created"].as_bool(), a["note"]["path"].as_str(), a["note"]["version"].as_i64()), (Some(true), Some("Chief/Go style"), Some(1)), "{a}");
    // HT-90: in a folder that isn't the Chief's, refused, with the folder named
    let e = t.tool("memory_append", json!({"note": "Lessons/Go style", "text": "- gofmt."})).await.unwrap_err();
    assert!(e.contains("Lessons/ is not a memory folder"), "{e}");
    // the Team Lead's own notes by their title, made on first use
    memory::ensure_lead_notes(&t.st.db, &t.lead, "Jeffrey").unwrap();
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let a = t.tool("memory_append", json!({"note": "Notes", "heading": "Open threads", "text": "- KADE waits on the CSV sample."})).await.unwrap();
    assert_eq!(a["note"]["path"], "Chief/Notes", "the Team Lead's, not an agent's: {a}");
    assert_eq!(memory::get(&t.st.db, &t.lead(), "Chief/Notes").unwrap().updated_by.as_deref(), Some("Team Lead"));
}

// ---- Task runs on every coding CLI ----

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// Adds a CLI in Settings → Coding CLIs and returns its id.
fn add_cli(st: &AppState, name: &str, kind: &str, command: &str, env: &[&str]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.iter().map(|e| e.to_string()).collect(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

/// Puts the agent `agent` on the CLI `cli`.
fn put_on(st: &AppState, agent: &str, cli: &str) {
    let m = team::agent(&st.db, agent).unwrap();
    team::update_agent(&st.db, &st.you_id, agent, AgentInput { name: m.name, role_key: m.role_key, adapter: cli.into(), ..Default::default() }).unwrap();
}

fn stderr_of(run: &Run) -> String {
    std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap()
}

/// The prompt the fake CLI was given (it writes it to stderr with FAKE_TEMP=1).
fn prompt_of(run: &Run) -> String {
    let err = stderr_of(run);
    let start = err.find("prompt>>").unwrap_or_else(|| panic!("no prompt in {err}")) + "prompt>>".len();
    let end = err[start..].find("<<prompt").unwrap() + start;
    err[start..end].to_string()
}

struct R {
    st: AppState,
    repo: PathBuf,
    you: Who,
    _tmp: tempfile::TempDir,
}

/// Clients Acme (project KADE, which the cards are on) and Globex (project GX), every column Manual, and the team's shared
/// notes: one for KADE, one for Acme, one for the backend role, and Globex's two, which a KADE run must never get.
fn run_setup() -> R {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let acme = clients::create(&st.db, &st.you_id, ClientInput { name: "Acme".into(), ..Default::default() }).unwrap();
    let globex = clients::create(&st.db, &st.you_id, ClientInput { name: "Globex".into(), ..Default::default() }).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), client_id: Some(acme),
        repo_path: Some(repo.to_string_lossy().into()), ..Default::default() }).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Globex portal".into(), key: "GX".into(), client_id: Some(globex), ..Default::default() }).unwrap();
    let you = Who::Person(st.you_id.clone());
    // HT-90: the team's notes from before are in the Chief's archive
    for (path, body) in [
        ("Projects/Kade", "---\ntype: project\nproject: KADE\nclient: Acme\n---\nKade deploys on Fridays."),
        ("Clients/Acme", "---\ntype: client\nclient: Acme\n---\nAcme wants Dutch invoices."),
        ("Standards/Rust style", "---\ntype: standard\napplies_to: [backend]\n---\nUse thiserror."),
        ("Projects/Globex portal", "---\nproject: GX\nclient: Globex\n---\nGlobex launches in May."),
        ("Clients/Globex", "---\nclient: Globex\napplies_to: all\n---\nGlobex pays in dollars."),
    ] {
        archived(&st, path, body);
    }
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    for s in team::get(&st.db, &team_id).unwrap().states {
        gizai_core::columns::set_column(&st.db, &st.you_id, &s.id, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
    }
    R { st, repo, you, _tmp: tmp }
}

impl R {
    /// A card on KADE for a "<Role> Agent" (made the first time), with `description`; (card, agent).
    fn card(&self, role: &str, description: &str) -> (String, String) {
        let task = gizai_lib::test_task(&self.st, self.repo.to_str().unwrap(), role);
        tasks::update(&self.st.db, &self.st.you_id, &task, TaskPatch { description_md: Some(description.into()), ..Default::default() }).unwrap();
        let agent = tasks::get(&self.st.db, &task).unwrap().assignee_id.expect("assigned");
        (task, agent)
    }
    async fn run(&self, task: &str) -> Run {
        let s = gizai_lib::runs::run_once(&self.st, task, None, None).await.unwrap();
        assert_eq!((s.status.as_str(), s.outcome.as_deref(), s.error.as_deref()), ("succeeded", Some("ready_for_testing"), None));
        core_runs::get(&self.st.db, &s.run_id).unwrap()
    }
    /// HT-90: an agent has no notes of its own: none of its, and no note in Agents/.
    fn has_no_notes(&self, agent: &str) -> bool {
        memory::list(&self.st.db, &self.you).unwrap().iter().all(|n| n.owner_id.as_deref() != Some(agent) && !n.path.starts_with("Agents/"))
    }
    /// The Backend Agent's note for KADE's cards, where its runs on them save what they learned (GA-172); None before the
    /// first.
    fn kade_notes(&self) -> Option<memory::Note> {
        memory::find(&self.st.db, "Agents/Backend Agent/KADE").unwrap()
    }
}

/// The start of an agent's Memory section, which HT-89 took out of card runs.
const SECTION: &str = "\n## Memory\n\nNotes from Hersir's Memory for this card";

/// HT-89: a KADE run's prompt has no Memory: no section, no notes, no `learned` list, also not the role's old paragraph.
fn check_no_memory(prompt: &str) {
    for gone in [SECTION, "\n## Memory\n", "Notes from Hersir's Memory", "Your notes from Hersir's Memory", "### Projects/Kade", "Kade deploys on Fridays.",
                 "Acme wants Dutch invoices.", "Use thiserror.", "Globex", "learned` list", "\"learned\":["] {
        assert!(!prompt.contains(gone), "{gone}: {prompt}");
    }
    assert!(prompt.contains("## Description"), "the task is there: {prompt}");
    // the role's paragraph points to AGENTS.md now
    assert!(prompt.contains(gizai_core::seed::AGENTS_MD_PARAGRAPH.trim_end()), "{prompt}");
}

/// The notes Hersir put on run `run` (its Run panel and the Runs tab).
fn run_notes(st: &AppState, run: &str) -> Vec<String> {
    gizai_lib::runs::events_for(st, run).into_iter()
        .filter_map(|e| match e.event { gizai_agents::stream::RunEvent::Note { text } => Some(text), _ => None }).collect()
}

/// HT-89: the run's learned lines, shown on it under the line that says they aren't kept, in its notes and in its log.
fn check_learned_shown(st: &AppState, run: &Run, lines: &[&str]) {
    let notes = run_notes(st, &run.id);
    let note = notes.iter().find(|n| n.starts_with(gizai_lib::runs::LEARNED_NOT_KEPT)).unwrap_or_else(|| panic!("no learned note: {notes:?}"));
    let want = format!("{}\n{}", gizai_lib::runs::LEARNED_NOT_KEPT, lines.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n"));
    assert_eq!(note, &want);
    assert_eq!(gizai_lib::runs::LEARNED_NOT_KEPT,
               "What this run learned isn't kept: Memory is the Chief's. What the next agent here needs goes in the repository's AGENTS.md.");
    let log = std::fs::read_to_string(&run.log_path).unwrap();
    assert!(log.contains(&gizai_agents::cli::note_line(&want)), "in its log, where Show output reads it: {log}");
}

#[tokio::test]
async fn a_claude_code_run_gets_no_memory_section_and_its_learned_list_shows_on_the_run_and_changes_no_note() {
    let r = run_setup();
    let (task, agent) = r.card("backend", "Export invoices as CSV. FAKE_LEARNED");
    let cli = add_cli(&r.st, "Claude Code (prints its prompt)", "claude_code", FAKE_CLAUDE, &["FAKE_TEMP=1"]);
    put_on(&r.st, &agent, &cli);
    assert!(r.has_no_notes(&agent), "HT-90: no memory folder of its own");
    let notes_before = memory::list(&r.st.db, &r.you).unwrap().into_iter().map(|n| (n.path, n.current_version)).collect::<Vec<_>>();

    let run = r.run(&task).await;
    check_no_memory(&prompt_of(&run));
    // the Runs tab lists no notes it was given
    assert!(run.memory.is_empty(), "{:?}", run.memory);
    // learned: shown on the run, and no note made or changed
    check_learned_shown(&r.st, &run, &["Excel NL needs semicolons in a CSV.", "The exporter tests need --filter=InvoiceExport."]);
    assert!(r.has_no_notes(&agent));
    assert!(r.kade_notes().is_none(), "no KADE note (GA-172 made one)");
    let notes_after = memory::list(&r.st.db, &r.you).unwrap().into_iter().map(|n| (n.path, n.current_version)).collect::<Vec<_>>();
    assert_eq!(notes_after, notes_before, "no note made or changed");

    // the agent's next run has none either; a result without learned shows no such note
    let (next, _) = r.card("backend", "Import invoices.");
    let run2 = r.run(&next).await;
    check_no_memory(&prompt_of(&run2));
    assert!(run2.memory.is_empty());
    assert!(!run_notes(&r.st, &run2.id).iter().any(|n| n.starts_with(gizai_lib::runs::LEARNED_NOT_KEPT)), "nothing learned, nothing shown");
}

#[tokio::test]
async fn codex_and_other_runs_get_no_memory_section_and_their_learned_lines_are_shown_not_saved() {
    for kind in ["codex", "other"] {
        let r = run_setup();
        let (task, agent) = r.card("backend", "Export invoices as CSV. FAKE_LEARNED");
        // HT-108: Codex is the fake of its app server
        let dir = crate::fake_codex::dir_line(&crate::fake_codex::folder(r._tmp.path()));
        let command = if kind == "codex" { crate::fake_codex::FAKE_CODEX } else { FAKE_CLI };
        let cli = add_cli(&r.st, &format!("{kind} (fake)"), kind, command, &[&format!("FAKE_KIND={kind}"), "FAKE_TEMP=1", &dir]);
        put_on(&r.st, &agent, &cli);
        let run = r.run(&task).await;
        assert_eq!(run.adapter.as_deref(), Some(cli.as_str()));
        check_no_memory(&prompt_of(&run));
        assert!(run.memory.is_empty(), "{kind}: {:?}", run.memory);
        check_learned_shown(&r.st, &run, &[&format!("Learned on {kind}.")]);
        assert!(r.kade_notes().is_none(), "{kind}: no KADE note");
        assert!(r.has_no_notes(&agent), "{kind}");
    }
}

#[tokio::test]
async fn with_use_memory_on_or_off_a_run_gets_no_memory_section_and_keeps_no_learned_lines() {
    let r = run_setup();
    let cli = add_cli(&r.st, "Claude Code (prints its prompt)", "claude_code", FAKE_CLAUDE, &["FAKE_TEMP=1"]);
    let (task, agent) = r.card("backend", "One. FAKE_LEARNED");
    put_on(&r.st, &agent, &cli);
    // off in Settings → Runs for every agent
    memory::set_enabled(&r.st.db, false).unwrap();
    let run = r.run(&task).await;
    check_no_memory(&prompt_of(&run));
    assert!(run.memory.is_empty());
    assert!(r.has_no_notes(&agent), "its learned lines were not kept");
    assert!(r.kade_notes().is_none(), "nor its KADE note made");
    // on in Settings, and on in its agent form: still none (HT-89: Memory is the Chief's)
    memory::set_enabled(&r.st.db, true).unwrap();
    let m = team::agent(&r.st.db, &agent).unwrap();
    team::update_agent(&r.st.db, &r.st.you_id, &agent, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: cli.clone(),
        use_memory: Some(true), ..Default::default() }).unwrap();
    let (task, _) = r.card("backend", "Two. FAKE_LEARNED");
    let run = r.run(&task).await;
    check_no_memory(&prompt_of(&run));
    assert!(run.memory.is_empty());
    check_learned_shown(&r.st, &run, &["Excel NL needs semicolons in a CSV.", "The exporter tests need --filter=InvoiceExport."]);
    assert!(r.kade_notes().is_none());
    assert!(r.has_no_notes(&agent));
}

#[tokio::test]
async fn with_web_search_on_a_run_has_no_memory_section_and_the_runs_rules_come_before_the_untrusted_line() {
    // GA-55 (merged in): an agent with web search on gets it in its run's flags and the untrusted-content line after "How
    // this run works", and the rules section keeps at most 12 bullets. HT-89: no Memory section anywhere.
    use gizai_agents::mcp_run::UNTRUSTED;
    use gizai_core::cli_tools::CliTools;
    let r = run_setup();
    let (task, agent) = r.card("backend", "Export invoices as CSV. FAKE_LEARNED");
    let cli = add_cli(&r.st, "Claude Code (prints its prompt)", "claude_code", FAKE_CLAUDE, &["FAKE_TEMP=1"]);
    put_on(&r.st, &agent, &cli);
    gizai_lib::cli_tools::save(&r.st, &agent, CliTools { web_search: true, ..Default::default() }).unwrap();
    let run = r.run(&task).await;
    let prompt = prompt_of(&run);
    check_no_memory(&prompt);
    let description_at = prompt.find("## Description").unwrap();
    let rules_at = prompt.find("\n## How this run works").unwrap();
    let untrusted_at = prompt.find(UNTRUSTED).unwrap_or_else(|| panic!("web search on: the untrusted line: {prompt}"));
    assert!(description_at < rules_at && rules_at < untrusted_at, "task, How this run works, then the untrusted line: {prompt}");
    assert_eq!(prompt.matches("\n## How this run works").count(), 1);
    let rules = &prompt[rules_at..untrusted_at];
    assert!(rules.lines().filter(|l| l.starts_with("- ")).count() <= 12, "at most 12 bullets: {rules}");
    // and what it learned is shown, not kept, as without web search
    assert!(r.kade_notes().is_none());
    check_learned_shown(&r.st, &run, &["Excel NL needs semicolons in a CSV.", "The exporter tests need --filter=InvoiceExport."]);
}

#[tokio::test]
async fn the_chiefs_run_on_a_card_gets_no_memory_section_and_its_learned_lines_dont_go_to_chief_notes() {
    // HT-89: only the Chief's turns keep their Memory; a run on a card, the Chief's too, gets none
    let r = run_setup();
    // test_task has no "lead" label: the Team Lead and its card by hand
    let team = team::get(&r.st.db, &team::list(&r.st.db).unwrap()[0].id).unwrap();
    let lead = team::add_agent(&r.st.db, &r.st.you_id, &team.id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), ..Default::default() }).unwrap();
    assert!(team::agent(&r.st.db, &lead).unwrap().is_lead);
    memory::ensure_lead_notes(&r.st.db, &lead, "Jeffrey").unwrap();
    let chief_notes = memory::get(&r.st.db, &r.you, "Chief/Notes").unwrap();
    let kade = projects::list(&r.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let task = tasks::create(&r.st.db, &r.st.you_id, TaskInput { project_id: kade, title: "Plan the export".into(),
        description_md: "Plan it. FAKE_LEARNED".into(), state_id: Some(todo), assignee_id: Some(lead.clone()), ..Default::default() }).unwrap();
    let cli = add_cli(&r.st, "Claude Code (prints its prompt)", "claude_code", FAKE_CLAUDE, &["FAKE_TEMP=1"]);
    put_on(&r.st, &lead, &cli);
    let s = gizai_lib::runs::run_once(&r.st, &task, None, None).await.unwrap();
    let run = core_runs::get(&r.st.db, &s.run_id).unwrap();
    let prompt = prompt_of(&run);
    for gone in ["\n## Memory\n", "Your notes from Hersir's Memory", "### Chief/Notes", "### Other notes", "- Projects/Kade (", "Clients/Globex"] {
        assert!(!prompt.contains(gone), "{gone}: {prompt}");
    }
    assert!(run.memory.is_empty(), "{:?}", run.memory);
    let n = memory::get(&r.st.db, &r.you, "Chief/Notes").unwrap();
    assert_eq!((n.current_version, n.body_md.contains("Excel NL needs semicolons in a CSV.")), (chief_notes.current_version, false),
               "the Chief's learned lines on a card don't go to its notes: {}", n.body_md);
}

#[tokio::test]
async fn ht90_agents_made_before_memory_get_no_folder_at_start_up_and_a_new_agent_none_either() {
    let tmp = tempfile::tempdir().unwrap();
    {
        std::fs::create_dir_all(tmp.path().join("data")).unwrap();
        let db = gizai_core::db::Db::open(&tmp.path().join("data").join("gizai.db")).unwrap();
        let s = gizai_core::seed::ensure_seed(&db, "Jeffrey").unwrap();
        // an agent as an older Gizai made it: no memory folder
        db.write(None, |w| {
            w.conn().execute_batch(&format!("
                INSERT INTO actors (id, created_at, updated_at, org_id, kind, name, handle, status) VALUES ('old', 1, 1, '{org}', 'agent', 'Old Builder', 'old-builder', 'active');
                INSERT INTO agent_configs (actor_id, created_at, updated_at, adapter, wakeup) VALUES ('old', 1, 1, 'claude_code', 'on_assign');
                INSERT INTO team_members (team_id, actor_id, role_key, is_lead, created_at) VALUES ('{team}', 'old', 'backend', 0, 1);",
                org = s.org_id, team = s.team_id))?;
            Ok(())
        }).unwrap();
        assert!(memory::find(&db, "Agents/Old Builder/Notes").unwrap().is_none());
    }
    let st = gizai_lib::test_state(tmp.path());
    // HT-90: Memory is the Chief's: start-up makes no agent a folder any more (GA-19 did)
    assert!(memory::find(&st.db, "Agents/Old Builder/Notes").unwrap().is_none());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "New QA".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    assert!(memory::find(&st.db, "Agents/New QA/Notes").unwrap().is_none());
    let paths: Vec<String> = memory::list(&st.db, &Who::Person(st.you_id.clone())).unwrap().into_iter().map(|n| n.path).collect();
    assert!(paths.iter().all(|p| p.starts_with("Chief/")), "{paths:?}");
}
