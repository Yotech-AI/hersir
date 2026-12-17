//! HT-90 QA, in the app: Memory is the Chief's, with a limit of 10,000 characters; the rest moves to its archive.
//! - At start, once, after a backup (`backups/hersir-before-chief-memory-<time>.db`): every note outside `Chief/` moves to
//!   `Chief/Archive/<its path>`, `Chief/Imported/` to `Chief/Archive/Imported/`, with their versions; a path the archive has
//!   already gets " (moved)"; every link still finds its note; the setting `memory_chief_only` says it ran. A second start
//!   changes nothing and makes no second backup.
//! - The read command `memory_size` is on `ALLOWED` and answers `{ "chars": <number>, "limit": 10000 }`; `agent_notes` answers
//!   null for an agent that isn't the Chief.
//! - The Chief's memory tools and the Memory page: a save past 10,000 characters is refused with the card's sentence, a
//!   shorter one goes through; a note outside `Chief/` is refused, naming the folder; the archive is read only, and
//!   memory_search and memory_read still find it. The tools' descriptions name `Chief/` and `Chief/Archive/`.
//! - The Chief's chat turn gets `Memory: {chars} of 10,000 characters.`, its live notes, and nothing from the archive.
//! - Docs → Decisions shows the decision records only, no Memory note.
// Linux and macOS only: the Chief's turn runs a Python script as a fake Claude Code.
#![cfg(unix)]
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gizai_core::db::Db;
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{docs, projects, settings, team};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

use crate::main_chat;

const CHAT_FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The card's sentence, word for word.
const FULL: &str = "Memory is full (10,000 characters): make a note shorter or move it to Chief/Archive/ first.";

/// 3114 → "3,114", as the Chief's block writes the count.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(d);
    }
    out
}

// ---- the move at start ----

fn open(data: &Path) -> AppState {
    gizai_lib::open_state(data.to_path_buf(), Arc::new(|_| {})).unwrap()
}

fn backups(data: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(data.join("backups")).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("hersir-before-chief-memory-")).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Every memory note: (id, path, text, current version, versions kept), by path.
fn notes(db: &Db) -> Vec<(String, String, String, i64, i64)> {
    db.read(|c| {
        let mut st = c.prepare("SELECT id, path, body_md, current_version, (SELECT count(*) FROM doc_versions v WHERE v.doc_id = d.id)
                                FROM docs d WHERE kind = 'memory' AND deleted_at IS NULL ORDER BY path COLLATE NOCASE")?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
    }).unwrap()
}

/// The notes and docs a doc or note links to, by id.
fn links(db: &Db, id: &str) -> BTreeSet<String> {
    memory::links_from(db, id).unwrap().into_iter().map(|l| l.target_id).collect()
}

/// A note as a Hersir from before HT-90 kept it, at `path` outside `Chief/` (a shared folder, an agent's): new notes go in
/// Chief/ only now, so it is written there and put in place by SQL.
fn old(st: &AppState, path: &str, scope: &str, owner: Option<&str>, versions: &[&str]) -> String {
    let you = Who::Person(st.you_id.clone());
    let at = format!("Chief/Old {}", path.replace('/', " - "));
    let id = memory::write(&st.db, &you, &at, versions[0], None, None).unwrap().id;
    for (i, text) in versions.iter().enumerate().skip(1) {
        memory::write(&st.db, &you, &at, text, Some(i as i64), None).unwrap();
    }
    st.db.write(None, |w| {
        w.conn().execute("UPDATE docs SET path = ?2, title = ?3, scope = ?4, owner_actor_id = ?5 WHERE id = ?1",
                         rusqlite::params![id, path, memory::title_of(path), scope, owner])?;
        Ok(())
    }).unwrap();
    id
}

struct Old {
    project: String,
    rust: String,
    archived_rust: String,
    agent_notes: String,
    imported: String,
    chief_notes: String,
    doc: String,
}

/// A data folder as a Hersir from before HT-90 left it: a shared note with two versions (`Projects/HT`), a shared note that
/// links to it (`Standards/Rust style`), an agent's notes, a note the import of Claude Code's memory made, a note in the
/// archive at the path `Standards/Rust style` would move to, and `Chief/Notes` and a project's doc that link to them; the
/// move not run yet.
fn old_data(data: &Path) -> Old {
    let st = open(data);
    let chief = team::chat_agent(&st.db).unwrap().expect("the Chief").actor_id;
    let agent = team::all_agents(&st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.actor_id != chief).expect("an agent");
    let project = old(&st, "Projects/HT", "shared", None, &["---\ntype: project\nproject: HT\n---\n# HT\n\nv1", "---\ntype: project\nproject: HT\n---\n# HT\n\nHT deploys on Fridays."]);
    let rust = old(&st, "Standards/Rust style", "shared", None, &["# Rust style\n\nUse thiserror. Deploys: [[Projects/HT]]."]);
    let agent_notes = old(&st, &format!("Agents/{}/Notes", agent.name), "agent", Some(&agent.actor_id),
                          &["# Notes\n\n## Learned\n\n- 2026-12-01 (HT-1): Run cargo with -j 4.\n"]);
    let you = Who::Person(st.you_id.clone());
    let imported = memory::write(&st.db, &you, "Chief/Imported/proj/file", "---\nsource: claude-code\n---\nFrom Claude Code.", None, None).unwrap().id;
    // already in the archive, at the path Standards/Rust style moves to
    memory::write(&st.db, &you, "Chief/Older rust", "# Rust style\n\nAn older one.", None, None).unwrap();
    let archived_rust = memory::move_note(&st.db, &you, "Chief/Older rust", "Chief/Archive/Standards/Rust style", false).unwrap().id;
    // the Chief's notes and a project's doc link to them
    let chief_notes = memory::ensure_lead_notes(&st.db, &chief, "Jeffrey").unwrap();
    let body = memory::get(&st.db, &you, &chief_notes).unwrap().body_md;
    memory::write(&st.db, &you, "Chief/Notes", &format!("{body}\nSee [[Projects/HT]], [[Rust style]] and [[Agents/{}/Notes]].\n", agent.name),
                  Some(1), None).unwrap();
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let doc = docs::create(&st.db, &st.you_id, &ht, "Requirements").unwrap();
    docs::save(&st.db, &st.you_id, &doc, "# Requirements\n\nAs in [[Rust style]] and [[Projects/HT|the project]].", 1).unwrap();
    // a Hersir from before HT-90: its move hasn't run (this start ran it with nothing to move)
    st.db.write(None, |w| { w.conn().execute("DELETE FROM settings WHERE key = 'memory_chief_only'", [])?; Ok(()) }).unwrap();
    Old { project, rust, archived_rust, agent_notes, imported, chief_notes, doc }
}

#[tokio::test]
async fn at_start_every_note_outside_chief_moves_to_its_archive_once_after_a_backup_with_its_versions_and_links() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let o = old_data(&data);
    data_lock::released(&data).await;
    assert!(backups(&data).is_empty(), "the first start had nothing to move, so no backup");
    let (before, links_before) = {
        let db = Db::open(&data.join("gizai.db")).unwrap();
        let ids = [&o.chief_notes, &o.rust, &o.doc];
        (notes(&db), ids.iter().map(|id| links(&db, id)).collect::<Vec<_>>())
    };
    assert!(links_before.iter().all(|l| !l.is_empty()), "{links_before:?}");
    let agent_path = before.iter().find(|n| n.0 == o.agent_notes).unwrap().1.clone();
    assert!(agent_path.starts_with("Agents/"), "{agent_path}");

    let st = open(&data);
    // one backup, made before anything moved
    let made = backups(&data);
    assert_eq!(made.len(), 1, "{made:?}");
    let copy = dir.path().join("backup-copy.db");
    std::fs::copy(&made[0], &copy).unwrap();
    assert_eq!(notes(&Db::open(&copy).unwrap()), before, "the backup has the notes where they were");

    // every note is in Chief/: the others in Chief/Archive/<their path>, Chief/Imported/ in Chief/Archive/Imported/
    let after = notes(&st.db);
    let path = |id: &str| after.iter().find(|n| n.0 == id).unwrap_or_else(|| panic!("{id} is gone")).1.clone();
    assert_eq!(path(&o.project), "Chief/Archive/Projects/HT");
    assert_eq!(path(&o.rust), "Chief/Archive/Standards/Rust style (moved)", "the archive had that path already");
    assert_eq!(path(&o.archived_rust), "Chief/Archive/Standards/Rust style", "an archived note stays");
    assert_eq!(path(&o.agent_notes), format!("Chief/Archive/{agent_path}"));
    assert_eq!(path(&o.imported), "Chief/Archive/Imported/proj/file");
    assert_eq!(path(&o.chief_notes), "Chief/Notes", "the Chief's own notes stay");
    assert!(after.iter().all(|n| n.1.starts_with("Chief/")), "{after:?}");
    assert_eq!(after.len(), before.len(), "nothing deleted");
    // with their text and versions (a text whose links had to change gets a version for it)
    let project = after.iter().find(|n| n.0 == o.project).unwrap();
    let was = before.iter().find(|n| n.0 == o.project).unwrap();
    assert_eq!((&project.2, project.3, project.4), (&was.2, 2, 2), "both versions kept");
    for id in [&o.agent_notes, &o.imported] {
        let (a, b) = (after.iter().find(|n| &n.0 == id).unwrap(), before.iter().find(|n| &n.0 == id).unwrap());
        assert_eq!((&a.2, a.3, a.4), (&b.2, b.3, b.4), "{}", a.1);
    }
    // every link still finds the note it found
    let links_after: Vec<BTreeSet<String>> = [&o.chief_notes, &o.rust, &o.doc].iter().map(|id| links(&st.db, id)).collect();
    assert_eq!(links_after, links_before);
    assert!(links(&st.db, &o.chief_notes).contains(&o.rust) && !links(&st.db, &o.chief_notes).contains(&o.archived_rust),
            "[[Rust style]] still finds the note it found, not the archive's other Rust style");
    // the setting says it ran
    let set: Value = settings::get(&st.db, "memory_chief_only").unwrap().expect("marked done");
    assert_eq!(set["moved"].as_u64(), Some(4), "{set}");

    // the next start changes nothing and makes no second backup
    drop(st);
    data_lock::released(&data).await;
    let st = open(&data);
    assert_eq!(notes(&st.db), after);
    assert_eq!(backups(&data).len(), 1);
    assert_eq!(settings::get::<Value>(&st.db, "memory_chief_only").unwrap(), Some(set));
}

// ---- the commands, the tools and the Chief's turn ----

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
    builder: String,
    _tmp: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// The Chief with Chat on and a Backend Agent, on the fake chat Claude Code with Hersir's MCP server; a note of the Chief's
/// and one in its archive.
fn setup() -> T {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &CHAT_FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let builder = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    let you = Who::Person(st.you_id.clone());
    memory::write(&st.db, &you, "Chief/Preferences", "# Preferences\n\nInvoices in euros.", None, None).unwrap();
    memory::write(&st.db, &you, "Chief/HT", "---\ntype: project\nproject: HT\n---\nHT deploys on Fridays.", None, None).unwrap();
    memory::move_note(&st.db, &you, "Chief/HT", "Chief/Archive/Projects/HT", false).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, chief, builder, _tmp: tmp, _server: server }
}

impl T {
    async fn tool(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.chief, name, args).await
    }
}

#[test]
fn memory_size_is_a_read_command_a_device_may_call_and_answers_chars_and_limit_and_agent_notes_is_null_for_an_agent() {
    assert!(dispatch::ALLOWED.contains(&"memory_size") && !dispatch::HOST_ONLY.contains(&"memory_size"));
    assert!(!dispatch::writes("memory_size"), "a read command");
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let builder = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let caller = Caller { device_id: "qa-device".into(), name: "QA".into(), scope: "full".into() };
    let call = |cmd: &str, args: Value| (handler)(&st, &caller, cmd, &args).map_err(|(message, _kind)| message);

    assert_eq!(call("memory_size", json!({})).unwrap(), json!({"chars": 0, "limit": 10000}), "no notes yet");
    let you = Who::Person(st.you_id.clone());
    memory::write(&st.db, &you, "Chief/Preferences", "Invoices in euros.", None, None).unwrap();
    memory::write(&st.db, &you, "Chief/Setup", "Two Coordinators.", None, None).unwrap();
    memory::write(&st.db, &you, "Chief/Old", "An archived note that doesn't count.", None, None).unwrap();
    memory::move_note(&st.db, &you, "Chief/Old", "Chief/Archive/", false).unwrap();
    let chars = "Invoices in euros.".chars().count() + "Two Coordinators.".chars().count();
    assert_eq!(call("memory_size", json!({})).unwrap(), json!({"chars": chars, "limit": 10000}), "the archive left out");

    // agent_notes: the Chief's Chief/Notes (made the first time), null for another agent
    assert_eq!(call("agent_notes", json!({"agentId": builder})).unwrap(), Value::Null);
    let n = call("agent_notes", json!({"agentId": chief})).unwrap();
    assert_eq!(n["path"], "Chief/Notes", "{n}");
    assert_eq!(call("memory_size", json!({})).unwrap()["chars"].as_u64(), Some(memory::size(&st.db).unwrap() as u64));

    // the Memory page: a new note outside Chief/ is refused naming the folder; a save past the limit is refused, a shorter one saved
    let e = call("memory_create", json!({"path": "Projects/X", "bodyMd": "x"})).unwrap_err();
    assert!(e.contains("Projects/ is not a memory folder"), "{e}");
    let big = memory::write(&st.db, &you, "Chief/Big", &"a".repeat(9_000), None, None).unwrap();
    let e = call("save_doc", json!({"id": big.id, "bodyMd": "a".repeat(9_900), "baseVersion": 1})).unwrap_err();
    assert!(e.contains(FULL), "{e}");
    call("save_doc", json!({"id": big.id, "bodyMd": "a".repeat(500), "baseVersion": 1})).unwrap();
    assert_eq!(memory::get(&st.db, &you, &big.id).unwrap().current_version, 2);
    // an archived note is read only on the page too
    let old = memory::find(&st.db, "Chief/Archive/Old").unwrap().unwrap();
    let e = call("save_doc", json!({"id": old.id, "bodyMd": "Changed.", "baseVersion": 1})).unwrap_err();
    assert!(e.contains("read only"), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_tools_keep_to_chief_and_its_limit_and_find_the_archive_and_their_descriptions_say_so() {
    let t = setup();
    assert_eq!(memory::FULL, FULL);
    assert_eq!(memory::LIMIT, 10_000);
    // past the limit: refused with the card's sentence, nothing saved
    t.tool("memory_write", json!({"path": "Chief/Big", "body_md": "a".repeat(9_000)})).await.unwrap();
    let before = memory::size(&t.st.db).unwrap();
    assert!(before > 9_000 && before <= 10_000, "{before}");
    let e = t.tool("memory_write", json!({"path": "Chief/More", "body_md": "b".repeat(2_000)})).await.unwrap_err();
    assert!(e.contains(FULL), "{e}");
    assert!(memory::find(&t.st.db, "Chief/More").unwrap().is_none());
    let e = t.tool("memory_append", json!({"note": "Chief/Big", "text": "c".repeat(2_000)})).await.unwrap_err();
    assert!(e.contains(FULL), "{e}");
    assert_eq!(memory::size(&t.st.db).unwrap(), before, "nothing saved");
    // a save that makes the notes shorter goes through
    let w = t.tool("memory_write", json!({"path": "Chief/Big", "body_md": "a".repeat(500), "version": 1})).await.unwrap();
    assert_eq!(w["note"]["version"], 2, "{w}");
    assert!(memory::size(&t.st.db).unwrap() < before);
    // moving a note into the archive makes room
    t.tool("memory_move", json!({"note": "Chief/Big", "to": "Chief/Archive/"})).await.unwrap();
    // a note outside Chief/ is refused, naming the folder
    let e = t.tool("memory_write", json!({"path": "Projects/X", "body_md": "x"})).await.unwrap_err();
    assert!(e.contains("Projects/ is not a memory folder"), "{e}");
    // the archive is read only, and search and read still find it
    let e = t.tool("memory_write", json!({"path": "Chief/Archive/Projects/HT", "body_md": "Changed.", "version": 1})).await.unwrap_err();
    assert!(e.contains("read only"), "{e}");
    let e = t.tool("memory_write", json!({"path": "Chief/Archive/New", "body_md": "New."})).await.unwrap_err();
    assert!(e.contains("read only"), "{e}");
    let found = t.tool("memory_search", json!({"query": "Fridays"})).await.unwrap();
    assert_eq!(found["notes"][0]["path"], "Chief/Archive/Projects/HT", "{found}");
    let only = t.tool("memory_search", json!({"query": "path:\"Chief/Archive\" Fridays"})).await.unwrap();
    assert_eq!(only["notes"].as_array().unwrap().len(), 1, "{only}");
    let read = t.tool("memory_read", json!({"note": "Projects/HT"})).await.unwrap();
    assert_eq!(read["note"]["path"], "Chief/Archive/Projects/HT", "an old path still finds it: {read}");
    // and the Chief may move one out again
    let m = t.tool("memory_move", json!({"note": "Chief/Archive/Projects/HT", "to": "Chief/"})).await.unwrap();
    assert_eq!(m["note"]["path"], "Chief/HT", "{m}");

    // get_agent: only the Chief has a memory folder
    let chief = t.tool("get_agent", json!({"agent": "Chief"})).await.unwrap();
    assert_eq!(chief["agent"]["memory_folder"], "Chief/", "{chief}");
    let be = t.tool("get_agent", json!({"agent": "Backend Agent"})).await.unwrap();
    assert_eq!(be["agent"]["memory_folder"], Value::Null, "{be}");
    let _ = &t.builder;

    // the tools' descriptions name Chief/ and Chief/Archive/, no shared folder and no agent's folder
    let all = tools::catalog();
    for name in ["memory_list", "memory_search", "memory_read", "memory_write", "memory_append", "memory_move"] {
        let d = all.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name}"));
        let text = format!("{} {}", d.description, d.input_schema);
        assert!(text.contains("Chief/"), "{name}: {text}");
        for gone in ["Shared folders", "Agents/<name>/", "Agents/Backend Agent", "Standards/", "Decisions/Memory", "promote"] {
            assert!(!text.contains(gone), "{name} says {gone}: {text}");
        }
    }
    let text = |name: &str| all.iter().find(|d| d.name == name).unwrap().description.clone();
    assert!(text("memory_list").contains("Chief/Archive/ keeps the rest, read only") && text("memory_list").contains("of 10,000"), "{}", text("memory_list"));
    assert!(text("memory_search").contains("path:\"Chief/Archive\""), "{}", text("memory_search"));
    assert!(text("memory_write").contains("a project's decision goes in record_decision") && text("memory_write").contains("10,000 characters"),
            "{}", text("memory_write"));
    assert!(text("memory_append").contains("Chief/Archive/, which is read only"), "{}", text("memory_append"));
    assert!(text("memory_move").contains("Chief/Archive/"), "{}", text("memory_move"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_turn_gets_the_count_and_its_live_notes_and_nothing_from_the_archive() {
    let t = setup();
    let (_, done) = app_chat::send(&t.st, main_chat::in_chat(&t.st, None), "What do you know about me?".into(), None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let calls: Vec<Value> = std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap().lines()
        .map(|l| serde_json::from_str(l).unwrap()).collect();
    let prompt = calls.last().unwrap()["prompt"].as_str().unwrap().to_string();
    let count = format!("Memory: {} of 10,000 characters.", thousands(memory::size(&t.st.db).unwrap()));
    assert!(prompt.contains(&format!("## Memory\n\n{count}\n")), "the block starts with the count, {count}: {prompt}");
    assert!(prompt.contains("### Chief/Notes") && prompt.contains("### Chief/Preferences") && prompt.contains("Invoices in euros."), "{prompt}");
    assert!(prompt.find("### Chief/Notes").unwrap() < prompt.find("### Chief/Preferences").unwrap(), "Chief/Notes first: {prompt}");
    for gone in ["HT deploys on Fridays.", "Chief/Archive/Projects", "### Other notes", "memory_list shows them all"] {
        assert!(!prompt.contains(gone), "{gone}: {prompt}");
    }
    assert!(prompt.contains("A project's decision goes in record_decision, not in `Decisions/`"), "{prompt}");
}

#[test]
fn docs_decisions_shows_the_decision_records_only_and_no_memory_note() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let kade = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), dev_docs: Some(true),
        ..Default::default() }).unwrap();
    // decision notes about KADE, as Docs → Decisions showed them before HT-90: one where it was, one in the archive
    old(&st, "Decisions/Kade portal", "shared", None, &["---\ntype: decision\nproject: KADE\n---\n# Kade portal\n\n- 2026-11-20 (KADE-3): Postgres, not MySQL.\n"]);
    let you = Who::Person(st.you_id.clone());
    memory::write(&st.db, &you, "Chief/Exports", "---\ntype: decision\nproject: KADE\n---\n# Exports\n\nCSV with a header row.\n", None, None).unwrap();
    memory::move_note(&st.db, &you, "Chief/Exports", "Chief/Archive/Decisions/Exports", false).unwrap();
    gizai_core::devdocs::record_decision(&st.db, &st.you_id, "Chief", &kade, 0, gizai_core::devdocs::DecisionInput {
        title: "Use Postgres".into(), decision: "Postgres, not MySQL.".into(), context: "JSON queries.".into(), ..Default::default() }).unwrap();
    let project = projects::get(&st.db, &kade).unwrap();
    let index = gizai_lib::devdocs::index_of(&st, &project).unwrap();
    let shown: Vec<(&str, &str)> = index.decisions.iter().map(|d| (d.title.as_str(), d.file.as_str())).collect();
    assert_eq!(shown, [("Use Postgres", "by Chief in Hersir")], "the record only");
}
