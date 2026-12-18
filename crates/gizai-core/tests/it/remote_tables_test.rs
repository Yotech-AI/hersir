//! GA-325 QA: migration 0026 (Hersir on your other computers) on a schema 25 database: Remote's three tables come, empty,
//! after a backup of the schema 25 database, with their columns and checks as research 5.8 has them, and nothing else
//! changes.
use gizai_core::db::{self, Db};
use gizai_core::{model::*, projects, seed};
use rusqlite::Connection;

fn version(c: &Connection) -> i64 {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

fn columns(c: &Connection, table: &str) -> Vec<String> {
    c.prepare(&format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid")).unwrap()
        .query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<Vec<String>>>().unwrap()
}

#[test]
fn a_schema_25_database_gets_remotes_tables_empty_after_a_backup() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0026 adds Remote's tables, and GA-434's 0027 and HT-7's 0028 and HT-11's 0029 and HT-27's 0030 and HT-44's 0031 and HT-22's 0032 and HT-111's 0033 and HT-136's 0034 and HT-155's 0035 after it");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let kade = {
        let db = Db::open(&path).unwrap();
        let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
        projects::create(&db, &s.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap()
    };
    // one step back, to the database the version before leaves (schema 25): 0026 adds three tables and an index
    let c = Connection::open(&path).unwrap();
    c.execute_batch("ALTER TABLE projects DROP COLUMN site_icon; ALTER TABLE projects DROP COLUMN site_json; ALTER TABLE projects DROP COLUMN website_url; DROP TABLE run_summaries; DROP TABLE cloud_audit_heads; DROP TABLE cloud_outbox; DROP TABLE cloud_members; DROP TABLE cloud_projects; DROP TABLE cloud_workspaces; ALTER TABLE agent_configs DROP COLUMN runs_on_default; ALTER TABLE tasks DROP COLUMN runs_on_json; ALTER TABLE projects DROP COLUMN runs_on_json; DROP TRIGGER coordinator_not_deleted; DROP TRIGGER coordinator_not_removed; DROP TRIGGER coordinator_member_stays; DROP TRIGGER coordinator_member_not_removed; DROP TRIGGER coordinator_keeps_role; DROP TRIGGER coordinator_keeps_project; DROP TRIGGER coordinator_on_no_column; DROP INDEX agent_configs_coordinator; DROP INDEX chat_threads_coordinator; ALTER TABLE agent_configs DROP COLUMN coordinator_of; ALTER TABLE chat_threads DROP COLUMN coordinator_of; DROP TRIGGER chat_search_added; DROP TRIGGER chat_search_changed; DROP TRIGGER chat_search_gone; DROP TABLE chat_search; DROP TRIGGER task_search_added; DROP TRIGGER task_search_changed; DROP TRIGGER task_search_gone; DROP TABLE task_search; DROP TRIGGER chat_cards_deleted; DROP TRIGGER chat_cards_gone; DROP INDEX chat_cards_thread; DROP TABLE chat_cards; ALTER TABLE chat_threads DROP COLUMN session_at; ALTER TABLE chat_threads DROP COLUMN session_context; ALTER TABLE chat_threads DROP COLUMN session_window; ALTER TABLE chat_threads DROP COLUMN told_day; ALTER TABLE chat_threads DROP COLUMN told_memory; DROP INDEX chat_messages_waiting; ALTER TABLE chat_messages DROP COLUMN kind; ALTER TABLE chat_messages DROP COLUMN task_ids_json; ALTER TABLE chat_messages DROP COLUMN answered_at; ALTER TABLE chat_messages DROP COLUMN dismissed_at; ALTER TABLE chat_messages DROP COLUMN answers_json; DROP TABLE remote_hosts; DROP TABLE remote_log; DROP TABLE remote_devices; PRAGMA user_version = 25;").unwrap();
    drop(c);

    let db = Db::open(&path).unwrap();
    db.read(|c| {
        assert_eq!(version(c), 35, "0026 ran (and GA-434's 0027 and HT-7's 0028 and HT-11's 0029 and HT-27's 0030 and HT-44's 0031 and HT-22's 0032 and HT-111's 0033 and HT-136's 0034 and HT-155's 0035 after it)");
        for table in ["remote_devices", "remote_log", "remote_hosts"] {
            assert_eq!(c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0))?, 0, "{table} is there, empty");
        }
        assert_eq!(columns(c, "remote_devices"), ["device_id", "name", "kind", "box_pub", "sign_pub", "scope", "push_on", "paired_at", "last_seen_at", "removed_at"]);
        assert_eq!(columns(c, "remote_log"), ["id", "device_id", "at", "cmd", "target"]);
        assert_eq!(columns(c, "remote_hosts"), ["host_id", "name", "box_pub", "sign_pub", "paired_at", "directory_json", "directory_at"]);
        let index: i64 = c.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = 'remote_log_device_at'", [], |r| r.get(0))?;
        assert_eq!(index, 1);
        Ok(())
    }).unwrap();
    // the checks, on a connection of its own that may write
    let c = Connection::open(&path).unwrap();
    // a device is a desktop or the web, and may do everything or the board and chat only
    let insert = |kind: &str, scope: &str| c.execute(
        "INSERT INTO remote_devices(device_id, name, kind, box_pub, sign_pub, scope, paired_at) VALUES ('d', 'MacBook', ?1, x'01', x'02', ?2, 1)",
        [kind, scope]);
    assert!(insert("phone", "full").is_err(), "kind is desktop or web");
    assert!(insert("desktop", "admin").is_err(), "scope is full or board");
    assert!(c.execute("INSERT INTO remote_hosts(host_id, name, box_pub, sign_pub, paired_at) VALUES ('h', 'PC', 'not a blob', x'02', 1)", []).is_err(),
            "STRICT: a key is a blob");
    let ok = c.execute("INSERT INTO remote_devices(device_id, name, kind, box_pub, sign_pub, scope, paired_at) VALUES ('d', 'MacBook', 'web', x'01', x'02', 'board', 1)", []);
    assert_eq!(ok.unwrap(), 1, "a web device with the board only is fine");
    drop(c);
    assert_eq!(projects::get(&db, &kade).unwrap().name, "Kade", "the rest is kept");
    let snaps: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(snaps.len() == 1 && snaps[0].file_name().unwrap().to_string_lossy().starts_with("hersir-before-v35-"), "{snaps:?}");
    assert_eq!(version(&Connection::open(&snaps[0]).unwrap()), 25, "the backup is the schema 25 database");
}
