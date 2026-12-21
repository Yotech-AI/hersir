//! Docs in core: migration 0024 on a schema 23 database (every project starts with Docs off, after a backup), and the
//! project setting: off for a new project, turned on and off from the input, kept when left out, and named devDocs for
//! the app.
use gizai_core::db::{self, Db};
use gizai_core::{model::*, projects, seed};
use rusqlite::Connection;

fn version(c: &Connection) -> i64 {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

#[test]
fn a_schema_23_database_gets_docs_off_for_every_project_after_a_backup() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0024 adds projects.dev_docs, and 0025 the Docs records and GA-325's 0026 Remote's tables after it");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let kade = {
        let db = Db::open(&path).unwrap();
        let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
        projects::create(&db, &s.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap()
    };
    // two steps back, to the database the version before Docs leaves (schema 23): 0024 only adds the column, 0025 after it
    // one more and three tables
    let c = Connection::open(&path).unwrap();
    c.execute_batch("ALTER TABLE projects DROP COLUMN site_icon; ALTER TABLE projects DROP COLUMN site_json; ALTER TABLE projects DROP COLUMN website_url; DROP TABLE run_summaries; DROP TABLE cloud_audit_heads; DROP TABLE cloud_outbox; DROP TABLE cloud_members; DROP TABLE cloud_projects; DROP TABLE cloud_workspaces; ALTER TABLE agent_configs DROP COLUMN runs_on_default; ALTER TABLE tasks DROP COLUMN runs_on_json; ALTER TABLE projects DROP COLUMN runs_on_json; DROP TRIGGER coordinator_not_deleted; DROP TRIGGER coordinator_not_removed; DROP TRIGGER coordinator_member_stays; DROP TRIGGER coordinator_member_not_removed; DROP TRIGGER coordinator_keeps_role; DROP TRIGGER coordinator_keeps_project; DROP TRIGGER coordinator_on_no_column; DROP INDEX agent_configs_coordinator; DROP INDEX chat_threads_coordinator; ALTER TABLE agent_configs DROP COLUMN coordinator_of; ALTER TABLE chat_threads DROP COLUMN coordinator_of; DROP TRIGGER chat_search_added; DROP TRIGGER chat_search_changed; DROP TRIGGER chat_search_gone; DROP TABLE chat_search; DROP TRIGGER task_search_added; DROP TRIGGER task_search_changed; DROP TRIGGER task_search_gone; DROP TABLE task_search; DROP TRIGGER chat_cards_deleted; DROP TRIGGER chat_cards_gone; DROP INDEX chat_cards_thread; DROP TABLE chat_cards; ALTER TABLE chat_threads DROP COLUMN session_at; ALTER TABLE chat_threads DROP COLUMN session_context; ALTER TABLE chat_threads DROP COLUMN session_window; ALTER TABLE chat_threads DROP COLUMN told_day; ALTER TABLE chat_threads DROP COLUMN told_memory; DROP INDEX chat_messages_waiting; ALTER TABLE chat_messages DROP COLUMN kind; ALTER TABLE chat_messages DROP COLUMN task_ids_json; ALTER TABLE chat_messages DROP COLUMN answered_at; ALTER TABLE chat_messages DROP COLUMN dismissed_at; ALTER TABLE chat_messages DROP COLUMN answers_json; DROP TABLE remote_hosts; DROP TABLE remote_log; DROP TABLE remote_devices; DROP TABLE docs_baselines; DROP TABLE docs_decisions; DROP TABLE docs_changes; ALTER TABLE projects DROP COLUMN docs_off; ALTER TABLE projects DROP COLUMN dev_docs; PRAGMA user_version = 23;").unwrap();
    drop(c);

    let db = Db::open(&path).unwrap();
    db.read(|c| {
        assert_eq!(version(c), 35, "0024 ran (and 0025 and GA-325's 0026 and GA-434's 0027 and HT-7's 0028 and HT-11's 0029 and HT-27's 0030 and HT-44's 0031 and HT-22's 0032 and HT-111's 0033 and HT-136's 0034 and HT-155's 0035 after it)");
        let col: (String, i64, Option<String>) = c.query_row(
            "SELECT type, \"notnull\", dflt_value FROM pragma_table_info('projects') WHERE name = 'dev_docs'", [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        assert_eq!(col, ("INTEGER".to_string(), 1, Some("0".to_string())), "on or off, off by default");
        Ok(())
    }).unwrap();
    assert!(!projects::get(&db, &kade).unwrap().dev_docs, "Docs is off for a project that was there before");
    // the backup made before the upgrade is the schema 23 database
    let snaps: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(snaps.len() == 1 && snaps[0].file_name().unwrap().to_string_lossy().starts_with("hersir-before-v35-"), "{snaps:?}");
    assert_eq!(version(&Connection::open(&snaps[0]).unwrap()), 23, "the backup is the schema 23 database");
}

#[test]
fn docs_is_off_for_a_new_project_and_turns_on_and_off() {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let input = |dev_docs: Option<bool>| ProjectInput { name: "Kade".into(), key: "KADE".into(), dev_docs, ..Default::default() };
    let id = projects::create(&db, &s.you_id, input(None)).unwrap();
    assert!(!projects::get(&db, &id).unwrap().dev_docs, "off for a new project");
    projects::update(&db, &s.you_id, &id, input(Some(true))).unwrap();
    assert!(projects::get(&db, &id).unwrap().dev_docs, "on");
    projects::update(&db, &s.you_id, &id, input(None)).unwrap();
    assert!(projects::get(&db, &id).unwrap().dev_docs, "left out keeps it");
    assert!(projects::list(&db).unwrap().iter().any(|p| p.id == id && p.dev_docs), "the list says so too");
    projects::update(&db, &s.you_id, &id, input(Some(false))).unwrap();
    assert!(!projects::get(&db, &id).unwrap().dev_docs, "off again");
    let shop = projects::create(&db, &s.you_id, ProjectInput { name: "Shop".into(), key: "SHOP".into(), dev_docs: Some(true),
        ..Default::default() }).unwrap();
    assert!(projects::get(&db, &shop).unwrap().dev_docs, "a new project can start with it on");
}

#[test]
fn the_app_reads_and_sends_it_as_dev_docs() {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let id = projects::create(&db, &s.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), dev_docs: Some(true),
        ..Default::default() }).unwrap();
    let json = serde_json::to_value(projects::get(&db, &id).unwrap()).unwrap();
    assert_eq!(json["devDocs"], serde_json::json!(true));
    let input: ProjectInput = serde_json::from_value(serde_json::json!({ "name": "Kade", "key": "KADE", "devDocs": false })).unwrap();
    assert_eq!(input.dev_docs, Some(false));
}
