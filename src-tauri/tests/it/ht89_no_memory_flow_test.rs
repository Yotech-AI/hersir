//! HT-89 QA, end to end with the fake chat Claude Code (never the real one): agents and Coordinators work without Memory.
//! - The memory tools are offered only to the Chief's chat turns and Claude Desktop. A Coordinator's turn, a board check, a
//!   look at an agent's question and an agent's run are offered none, and a call from them is refused with the card's
//!   sentence; nothing changes.
//! - In a real turn: HT's Coordinator's memory_read comes back refused with that sentence; the Chief's memory_read works.
//! - At start, once: an agent's saved instructions with the old `## Memory` paragraph, and a Coordinator's with the old line
//!   about notes, word for word, get the new texts; others that talk about Memory are listed in an open thread in Chief/Notes.
// Linux and macOS only: the turns run a Python script as a fake Claude Code.
#![cfg(unix)]
#[path = "../support/data_lock.rs"]
mod data_lock;

use std::path::PathBuf;
use std::time::Duration;

use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{chat, coordinator, projects, seed, settings, team};
use gizai_lib::tools::{self, GizaiTools, MEMORY_IS_THE_CHIEFS, MEMORY_TOOLS};
use gizai_lib::{AppState, chat as app_chat, mcp};
use gizai_mcp::Tools;
use serde_json::{Value, json};

use crate::main_chat;

const CHAT_FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The card's sentence, word for word.
const SENTENCE: &str = "Memory is the Chief's: what the agents need goes in the repository's AGENTS.md, decisions in record_decision.";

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
    ht: String,
    coord: String,
    builder: String,
    _tmp: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// The Chief with Chat on, project HT with its Coordinator, a Backend Agent, Chief/Notes and a shared note for HT, on the
/// fake chat Claude Code with Hersir's MCP server.
async fn setup() -> T {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &CHAT_FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let builder = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    gizai_lib::coordinator::after_save(&st, &st.you_id, &ht);
    let coord = coordinator::of(&st.db, &ht).unwrap().expect("HT's Coordinator").actor_id;
    memory::ensure_lead_notes(&st.db, &chief, "Jeffrey").unwrap();
    memory::append(&st.db, &Who::Lead(chief.clone()), "Chief/Notes", Some("Working agreements"), "- Invoices in euros.", None).unwrap();
    // HT-90: a project's note from before is in the Chief's archive now, under its old path, and Projects/HT still finds it
    let you = Who::Person(st.you_id.clone());
    memory::write(&st.db, &you, "Chief/HT", "---\ntype: project\nproject: HT\n---\nHT deploys on Fridays.", None, None).unwrap();
    memory::move_note(&st.db, &you, "Chief/HT", "Chief/Archive/Projects/HT", false).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, chief, ht, coord, builder, _tmp: tmp, _server: server }
}

impl T {
    fn token(&self, actor: &str) -> GizaiTools {
        GizaiTools { st: self.st.clone(), actor: actor.into(), thread: None, check: None, run: None, question: None, client: None, answers: None,
                     project: None }
    }
    /// Every note in Memory with its version: a refused call changes none.
    fn notes(&self) -> Vec<(String, i64)> {
        memory::list(&self.st.db, &Who::Person(self.st.you_id.clone())).unwrap().into_iter().map(|n| (n.path, n.current_version)).collect()
    }
    fn will_call(&self, calls: Value) {
        let dir = self.st.data_dir.join("chat");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    /// The tool row `name` in `thread`: whether it is an error, and what it holds.
    fn row(&self, thread: &str, name: &str) -> (bool, String) {
        let m = chat::messages(&self.st.db, thread).unwrap().into_iter().rev()
            .find(|m| m.tool_name.as_deref() == Some(&format!("mcp__hersir__{name}"))).unwrap_or_else(|| panic!("no {name} row in {thread}"));
        let x = m.tool.unwrap_or_default();
        (x["isError"].as_bool().unwrap_or(false), x.to_string())
    }
}

fn names(t: &GizaiTools) -> Vec<String> {
    t.list().into_iter().map(|d| d.name).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_tools_are_offered_to_the_chiefs_turns_and_claude_desktop_only_and_refused_to_everyone_else_with_the_cards_sentence() {
    let t = setup().await;
    assert_eq!(MEMORY_IS_THE_CHIEFS, SENTENCE);
    let (main, _) = chat::main_thread(&t.st.db, &t.st.you_id, &t.chief).unwrap();
    let own = coordinator::thread(&t.st.db, &t.st.you_id, &t.ht).unwrap();
    let read = json!({"note": "Projects/HT"});

    // the Chief's chat turn and Claude Desktop: every memory tool, and memory_read works
    let chief = GizaiTools { thread: Some(main.clone()), ..t.token(&t.chief) };
    let desktop = GizaiTools { client: Some(tools::CLAUDE_DESKTOP.into()), ..t.token(&t.st.you_id) };
    for (who, tok) in [("the Chief's turn", &chief), ("Claude Desktop", &desktop)] {
        let listed = names(tok);
        for n in MEMORY_TOOLS {
            assert!(listed.iter().any(|l| l == n), "{who}: {n} in {listed:?}");
        }
        let r = tok.call("memory_read", read.clone()).await.unwrap_or_else(|e| panic!("{who}: {e}"));
        assert!(r.to_string().contains("HT deploys on Fridays."), "{who}: {r}");
    }

    // everyone else: none offered, and each call refused with the card's sentence, nothing changed
    let before = t.notes();
    let others = [
        ("HT's Coordinator's turn", GizaiTools { thread: Some(own.clone()), project: Some(t.ht.clone()), ..t.token(&t.coord) }),
        ("HT's board check", GizaiTools { check: Some("R1".into()), project: Some(t.ht.clone()), ..t.token(&t.coord) }),
        ("a Coordinator's look at a question", GizaiTools { question: Some("R2".into()), project: Some(t.ht.clone()), ..t.token(&t.coord) }),
        ("the Chief's look at a question", GizaiTools { question: Some("R3".into()), ..t.token(&t.chief) }),
        ("the Backend Agent's run", GizaiTools { run: Some("R4".into()), ..t.token(&t.builder) }),
    ];
    for (who, tok) in &others {
        let listed = names(tok);
        assert!(!listed.is_empty(), "{who} is offered Hersir's other tools");
        for n in MEMORY_TOOLS {
            assert!(!listed.iter().any(|l| l == n), "{who}: {n} offered: {listed:?}");
        }
        for (name, args) in [("memory_read", read.clone()), ("memory_list", json!({})), ("memory_search", json!({"query": "Fridays"}))] {
            assert_eq!(tok.call(name, args).await.unwrap_err(), SENTENCE, "{who}: {name}");
        }
    }
    // the ones that write, from a turn, a check or a look: refused with the same sentence
    for (who, tok) in &others[..4] {
        for (name, args) in [("memory_write", json!({"path": "Projects/HT", "body_md": "x", "version": 1})),
                             ("memory_append", json!({"note": "Projects/HT", "text": "- x"})),
                             ("memory_move", json!({"note": "Projects/HT", "to": "Lessons/"}))] {
            assert_eq!(tok.call(name, args).await.unwrap_err(), SENTENCE, "{who}: {name}");
        }
    }
    // an agent's run token may only read anyway: its writes are refused too
    let (_, run) = &others[4];
    for (name, args) in [("memory_write", json!({"path": "Agents/Backend Agent/Notes", "body_md": "x", "version": 1})),
                         ("memory_append", json!({"note": "Agents/Backend Agent/Notes", "text": "- x"}))] {
        assert!(run.call(name, args).await.is_err(), "the Backend Agent's run: {name}");
    }
    assert_eq!(t.notes(), before, "no note made or changed");
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_real_turn_hts_coordinators_memory_read_is_refused_and_the_chiefs_works() {
    let t = setup().await;
    let before = t.notes();
    // HT's Coordinator's turn calls memory_read (the fake calls what fake-tool-calls.json says)
    t.will_call(json!([["memory_read", {"note": "Projects/HT"}]]));
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "What do we know about HT's deploys?", &t.chief).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let (error, held) = t.row(&sent.thread_id, "memory_read");
    assert!(error && held.contains(SENTENCE) && !held.contains("HT deploys on Fridays."), "{held}");
    assert_eq!(t.notes(), before);
    // one start of the fake so far: the Coordinator's
    let calls: Vec<Value> = std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap().lines()
        .map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(calls.len(), 1);

    // the Chief's turn: its memory_read works
    t.will_call(json!([["memory_read", {"note": "Chief/Notes"}]]));
    let (id, done) = app_chat::send(&t.st, main_chat::in_chat(&t.st, None), "What did we agree on invoices?".into(), None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let (error, held) = t.row(&id, "memory_read");
    assert!(!error && held.contains("Invoices in euros."), "{held}");
    // and the Chief's turn still has its Memory block in its message
    let calls: Vec<Value> = std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap().lines()
        .map(|l| serde_json::from_str(l).unwrap()).collect();
    let prompt = calls.last().unwrap()["prompt"].as_str().unwrap();
    assert!(prompt.contains("[Hersir: your Memory, as it is now:]") && prompt.contains("- Invoices in euros."), "{prompt}");
}

#[tokio::test(flavor = "multi_thread")]
async fn at_start_once_saved_instructions_with_the_old_paragraph_or_line_get_the_new_texts_and_the_others_are_listed_in_chief_notes() {
    let dir = tempfile::tempdir().unwrap();
    let old_paragraph = gizai_core::seed::MEMORY_PARAGRAPHS[0];
    let backend_before = seed::role_template("backend").replacen(seed::AGENTS_MD_PARAGRAPH, old_paragraph, 1);
    let coord_before = seed::role_template("coordinator").replacen(seed::COORDINATOR_DECISIONS, seed::COORDINATOR_NOTES_BEFORE, 1);
    let own_words = "You are the QA Agent. Look in Hersir's Memory for the test accounts first.\n";
    // a Hersir from before HT-89: the step hasn't run on it
    let (builder, qa, coord) = {
        let st = gizai_lib::test_state(dir.path());
        let team_id = team::list(&st.db).unwrap()[0].id.clone();
        team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
            ..Default::default() }).unwrap();
        let builder = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
            ..Default::default() }).unwrap();
        let qa = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
        let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
        gizai_lib::coordinator::after_save(&st, &st.you_id, &ht);
        let coord = coordinator::of(&st.db, &ht).unwrap().unwrap().actor_id;
        for (agent, text) in [(&builder, backend_before.as_str()), (&qa, own_words), (&coord, coord_before.as_str())] {
            st.db.write(Some(&st.you_id), |w| {
                w.conn().execute("UPDATE agent_configs SET instructions_md=?2 WHERE actor_id=?1", rusqlite::params![agent, text])?;
                Ok(())
            }).unwrap();
        }
        st.db.write(None, |w| { w.conn().execute("DELETE FROM settings WHERE key = 'agents_md_in_instructions'", [])?; Ok(()) }).unwrap();
        (builder, qa, coord)
    };
    let instructions = |st: &AppState, a: &str| team::agent(&st.db, a).unwrap().instructions_md;
    // the update starts
    data_lock::released(&dir.path().join("data")).await;
    let st = gizai_lib::test_state(dir.path());
    assert_eq!(instructions(&st, &builder), Some(seed::role_template("backend")));
    assert_eq!(instructions(&st, &coord), Some(seed::role_template("coordinator")));
    assert_eq!(instructions(&st, &qa).as_deref(), Some(own_words), "words of its own stay");
    let notes = memory::get(&st.db, &Who::Person(st.you_id.clone()), "Chief/Notes").expect("Chief/Notes");
    let line = notes.body_md.lines().find(|l| l.contains("(HT-89)")).unwrap_or_else(|| panic!("{}", notes.body_md));
    assert!(line.contains("The instructions of QA Agent still talk about Memory") && !line.contains("Backend Agent"), "{line}");
    assert!(notes.body_md.find("## Open threads").unwrap() < notes.body_md.find(line).unwrap(), "an open thread: {}", notes.body_md);
    // once: the old text saved again stays at the next start, and Chief/Notes gets no second line
    st.db.write(Some(&st.you_id), |w| {
        w.conn().execute("UPDATE agent_configs SET instructions_md=?2 WHERE actor_id=?1", rusqlite::params![builder, backend_before])?;
        Ok(())
    }).unwrap();
    let version = notes.current_version;
    drop(st);
    data_lock::released(&dir.path().join("data")).await;
    let st = gizai_lib::test_state(dir.path());
    assert_eq!(instructions(&st, &builder), Some(backend_before));
    assert_eq!(memory::get(&st.db, &Who::Person(st.you_id.clone()), "Chief/Notes").unwrap().current_version, version);
}
