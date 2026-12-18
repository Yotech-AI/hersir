//! GA-434 QA: what gizai-core does with the new names.
//! - Migration 0027 on a schema 26 database: each agent's saved instructions (the Chief's too) say HERSIR_RESULT where
//!   they said GIZAI_RESULT, every time, and nothing else in them or in the row changes; a backup comes first.
//! - Local snapshots (`db::snapshot`): a new one is `hersir-<label>-<time>.db`; older `gizai-…` ones count toward the
//!   newest 20 with them, the oldest of either name goes, other files stay, and an older one still opens as a database.
//! - Links to items (`chat::linked_cards_in`): `hersir:task/GA-12` and the older `gizai:task/GA-12` both count.
use gizai_core::db::{self, Db};
use gizai_core::{chat, seed};
use rusqlite::Connection;
use std::path::Path;
use std::time::{Duration, SystemTime};

fn version(c: &Connection) -> i64 {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

/// Every agent_configs row as (actor_id, instructions_md, the rest of the row as text), by actor_id.
fn agent_rows(c: &Connection) -> Vec<(String, Option<String>, String)> {
    let cols: Vec<String> = c.prepare("SELECT name FROM pragma_table_info('agent_configs') ORDER BY cid").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap)
        // not HT-44's 0031 column, which comes after 0027 (NULL for every agent it had: checked in the test), nor HT-22's
        // 0032 column, which its upgrade fills (ht22_runs_on_test checks it)
        .filter(|n: &String| n != "instructions_md" && n != "coordinator_of" && n != "runs_on_default").collect();
    let rest = cols.iter().map(|n| format!("quote({n})")).collect::<Vec<_>>().join(" || '|' || ");
    c.prepare(&format!("SELECT actor_id, instructions_md, {rest} FROM agent_configs ORDER BY actor_id")).unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
}

#[test]
fn migration_0027_changes_gizai_result_to_hersir_result_in_the_agents_instructions_and_nothing_else() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0027 is GA-434's, and HT-7's 0028 and HT-11's 0029 and HT-27's 0030 and HT-44's 0031 and HT-22's 0032 and HT-111's 0033 and HT-136's 0034 and HT-155's 0035 after it");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    {
        let db = Db::open(&path).unwrap();
        seed::ensure_seed_with_agents(&db, "Sanne", || None).unwrap();
    }
    // the database a Hersir before GA-434 left: schema 26, and instructions as people and the older templates wrote them
    let c = Connection::open(&path).unwrap();
    let chief: String = c.query_row("SELECT actor_id FROM team_members WHERE role_key = 'lead' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap();
    // the Chief first, so it gets the template's text
    let mut ids: Vec<String> = agent_rows(&c).into_iter().map(|(id, _, _)| id).filter(|id| *id != chief).collect();
    ids.insert(0, chief.clone());
    assert!(ids.len() >= 4, "the seeded agents, the Chief among them: {ids:?}");
    let texts = [
        // the template's line, twice, and words around it that merely look alike
        Some("You are the Chief in Gizai's Software team.\nEnd with:\nGIZAI_RESULT: {\"outcome\":\"<outcome>\"}\nA GIZAI_RESULT line, always. \
              gizai_result, Gizai_Result and gizai: links stay as they are."),
        Some("When stuck: GIZAI_RESULT: {\"outcome\":\"needs_decision\"} (GIZAI_RESULT).\n"),
        // nothing to change: no GIZAI_RESULT, and no instructions at all
        Some("Build the card. Say gizai or GIZAI if you like; end with the result line."),
        None,
    ];
    for (id, text) in ids.iter().zip(texts.iter().cycle()) {
        c.execute("UPDATE agent_configs SET instructions_md = ?2 WHERE actor_id = ?1", rusqlite::params![id, text]).unwrap();
    }
    // (and without HT-7's 0028 after it: five columns and an index; nor HT-11's 0029: a table, its index and triggers, five columns)
    c.execute_batch("ALTER TABLE projects DROP COLUMN site_icon; ALTER TABLE projects DROP COLUMN site_json; ALTER TABLE projects DROP COLUMN website_url; DROP TABLE run_summaries; DROP TABLE cloud_audit_heads; DROP TABLE cloud_outbox; DROP TABLE cloud_members; DROP TABLE cloud_projects; DROP TABLE cloud_workspaces; ALTER TABLE agent_configs DROP COLUMN runs_on_default; ALTER TABLE tasks DROP COLUMN runs_on_json; ALTER TABLE projects DROP COLUMN runs_on_json; DROP TRIGGER coordinator_not_deleted; DROP TRIGGER coordinator_not_removed; DROP TRIGGER coordinator_member_stays; DROP TRIGGER coordinator_member_not_removed; DROP TRIGGER coordinator_keeps_role; DROP TRIGGER coordinator_keeps_project; DROP TRIGGER coordinator_on_no_column; DROP INDEX agent_configs_coordinator; DROP INDEX chat_threads_coordinator; ALTER TABLE agent_configs DROP COLUMN coordinator_of; ALTER TABLE chat_threads DROP COLUMN coordinator_of; DROP TRIGGER chat_search_added; DROP TRIGGER chat_search_changed; DROP TRIGGER chat_search_gone; DROP TABLE chat_search; DROP TRIGGER task_search_added; DROP TRIGGER task_search_changed; DROP TRIGGER task_search_gone; DROP TABLE task_search; DROP TRIGGER chat_cards_deleted; DROP TRIGGER chat_cards_gone; DROP INDEX chat_cards_thread; DROP TABLE chat_cards; ALTER TABLE chat_threads DROP COLUMN session_at; ALTER TABLE chat_threads DROP COLUMN session_context; ALTER TABLE chat_threads DROP COLUMN session_window; ALTER TABLE chat_threads DROP COLUMN told_day; ALTER TABLE chat_threads DROP COLUMN told_memory; DROP INDEX chat_messages_waiting; ALTER TABLE chat_messages DROP COLUMN kind; ALTER TABLE chat_messages DROP COLUMN task_ids_json; ALTER TABLE chat_messages DROP COLUMN answered_at; ALTER TABLE chat_messages DROP COLUMN dismissed_at; ALTER TABLE chat_messages DROP COLUMN answers_json; PRAGMA user_version = 26;").unwrap();
    let before = agent_rows(&c);
    drop(c);

    let db = Db::open(&path).unwrap();
    drop(db);
    let c = Connection::open(&path).unwrap();
    assert_eq!(version(&c), 35);
    let after = agent_rows(&c);
    assert_eq!(after.len(), before.len());
    let linked: i64 = c.query_row("SELECT count(*) FROM agent_configs WHERE coordinator_of IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(linked, 0, "no agent it had is a Coordinator");
    for ((id, old, rest), (id2, new, rest2)) in before.iter().zip(&after) {
        assert_eq!((id, rest), (id2, rest2), "the rest of the row is as it was");
        assert_eq!(new.as_deref(), old.as_ref().map(|t| t.replace("GIZAI_RESULT", "HERSIR_RESULT")).as_deref(), "{id}");
        if let Some(new) = new {
            assert!(!new.contains("GIZAI_RESULT"), "{new}");
        }
    }
    let chief = &after.iter().find(|(id, _, _)| *id == chief).unwrap().1;
    assert_eq!(chief.as_deref(), Some("You are the Chief in Gizai's Software team.\nEnd with:\nHERSIR_RESULT: {\"outcome\":\"<outcome>\"}\nA HERSIR_RESULT line, always. \
              gizai_result, Gizai_Result and gizai: links stay as they are."), "the Chief's: only GIZAI_RESULT changed, words that look alike stay");
    assert!(after.iter().any(|(_, t, _)| t.is_none()), "instructions that weren't there stay away");
    // the schema 26 database is backed up first, as hersir-before-v35-<time>.db, as it was
    let snaps: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(snaps.len() == 1 && snaps[0].file_name().unwrap().to_string_lossy().starts_with("hersir-before-v35-"), "{snaps:?}");
    let backup = Connection::open(&snaps[0]).unwrap();
    assert_eq!((version(&backup), agent_rows(&backup)), (26, before));
    drop(backup);
    // a second start changes nothing and backs nothing up
    drop(c);
    drop(Db::open(&path).unwrap());
    assert_eq!(agent_rows(&Connection::open(&path).unwrap()), after);
    assert_eq!(std::fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);
}

fn snapshot_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn aged(path: &Path, hours_ago: u64) {
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(hours_ago * 3600)).unwrap();
}

#[test]
fn a_snapshot_is_named_hersir_and_older_gizai_ones_count_toward_the_newest_20() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("gizai.db");
    {
        let db = Db::open(&data).unwrap();
        seed::ensure_seed(&db, "Sanne").unwrap();
    }
    let backups = dir.path().join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    // 19 earlier snapshots, oldest first: the two oldest an older Hersir's (gizai-), then both names in turn
    let mut earlier = vec![];
    for i in 0..19u64 {
        let name = if i < 2 || i % 2 == 0 { format!("gizai-before-update-20261101-0000{i:02}-000.db") } else { format!("hersir-manual-20261101-0000{i:02}-000.db") };
        let p = backups.join(&name);
        std::fs::copy(&data, &p).unwrap();
        aged(&p, 100 - i);
        earlier.push(name);
    }
    // files that aren't snapshots: never counted, never removed
    let others = ["notes.db", "gizai-before-update.db.part", "hersir-readme.txt", "my-gizai-copy.db", "gizai.db"];
    for o in others {
        std::fs::write(backups.join(o), "x").unwrap();
        aged(&backups.join(o), 500);
    }

    // the 20th: kept, with every earlier one
    let first = db::snapshot(&data, &backups, "manual").unwrap();
    let name = first.file_name().unwrap().to_string_lossy().into_owned();
    let stamp = name.strip_prefix("hersir-manual-").and_then(|n| n.strip_suffix(".db")).unwrap_or_else(|| panic!("{name}"));
    assert!(stamp.len() >= 19 && stamp.chars().all(|c| c.is_ascii_digit() || c == '-'), "hersir-<label>-<time>.db: {name}");
    let names = snapshot_names(&backups);
    for e in &earlier {
        assert!(names.contains(e), "{e} stays and is counted: {names:?}");
    }
    // the 21st: the oldest of all goes, an older Hersir's, and only it
    let second = db::snapshot(&data, &backups, "before-v99").unwrap();
    assert!(second.file_name().unwrap().to_string_lossy().starts_with("hersir-before-v99-"), "{second:?}");
    let names = snapshot_names(&backups);
    assert!(!names.contains(&earlier[0]), "the oldest, {}, went: {names:?}", earlier[0]);
    for e in &earlier[1..] {
        assert!(names.contains(e), "{e} stays: {names:?}");
    }
    assert!(names.contains(&name), "{names:?}");
    let snaps: Vec<&String> = names.iter().filter(|n| db::is_snapshot_name(n)).collect();
    assert_eq!(snaps.len(), 20, "{snaps:?}");
    assert_eq!(snaps.iter().filter(|n| n.starts_with("gizai-")).count(), 10, "an older Hersir's still count: {snaps:?}");
    for o in others {
        assert!(names.contains(&o.to_string()), "{o} is no snapshot and stays: {names:?}");
    }

    // an older Hersir's snapshot is a whole database: put back as the data, it opens with its rows
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::copy(backups.join(&earlier[1]), elsewhere.path().join("gizai.db")).unwrap();
    let db = Db::open(&elsewhere.path().join("gizai.db")).unwrap();
    let people: i64 = db.read(|c| Ok(c.query_row("SELECT count(*) FROM actors", [], |r| r.get(0))?)).unwrap();
    assert!(people > 0, "its rows are there");
}

#[test]
fn a_snapshots_name_is_hersir_or_gizai_then_anything_then_db() {
    for yes in ["hersir-manual-20261209-101010-123.db", "gizai-manual-20261209-101010-123.db", "hersir-before-v27-x.db", "gizai-before-restore-1.db"] {
        assert!(db::is_snapshot_name(yes), "{yes}");
    }
    for no in ["gizai.db", "hersir.db.part", "notes.db", "Hersir-manual-1.db", "hersir-manual-1.db.zst", "my-hersir-1.db", "hersir-manual-1"] {
        assert!(!db::is_snapshot_name(no), "{no}");
    }
    assert_eq!(db::SNAPSHOT_PREFIXES, ["hersir-", "gizai-"]);
}

#[test]
fn a_card_linked_as_hersir_or_as_gizai_counts_once_in_order() {
    let mut out = vec![];
    chat::linked_cards_in("[GA-12 - Fix](hersir:task/GA-12), then [GA-3](gizai:task/ga-3), [again](gizai:task/GA-12), \
                           [a project](hersir:project/GA), [x](hersir:board/GA-9) and [y](https://hersir.dev/task/GA-8)", &mut out);
    assert_eq!(out, ["GA-12", "GA-3"]);
    let mut only_new = vec![];
    chat::linked_cards_in("Made [KADE-7 - Export](hersir:task/KADE-7).", &mut only_new);
    assert_eq!(only_new, ["KADE-7"]);
    assert_eq!(chat::ITEM_LINK_SCHEMES, ["hersir:", "gizai:"]);
}
