// HT-11 QA: a chat's cards are kept in `chat_cards` (migration 0029), so a chat's first page doesn't read the whole chat for
// its linked and held cards.
// - Migration 0029 on a schema 28 database: after a backup, chat_cards holds the cards the Chief's messages link (upper case,
//   in the order written) and the cards its calls put on hold, from the messages there are; yours, tool calls' text, notes
//   and deleted messages count for none. A page's linked cards and holds are what they were before the upgrade, and what
//   the scan before HT-11 finds. A chat with a session gets the end of its last run as session_at; the other new columns
//   stay empty. A second open changes nothing.
// - On a new database chat_cards is kept as messages are written: a link adds rows, deleting the message (deleted_at, or
//   the row itself) takes them away, a call's result written later that puts a card on hold adds one, and a failed result
//   in its place takes it away again. Another chat's cards stay in that chat.
use std::path::Path;

use gizai_core::chat::{self, ChatMessage, MessagesPage, NewMessage};
use gizai_core::db::{self, Db};
use gizai_core::model::*;
use gizai_core::{projects, runs, seed, tasks, team};
use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};
use serde_json::{Value, json};

/// Undoes HT-11's 0029: no chat_cards (its index and triggers first) and none of the session columns on chat_threads.
const UNDO_0029: &str = "DROP TRIGGER chat_cards_deleted; DROP TRIGGER chat_cards_gone; DROP INDEX chat_cards_thread; DROP TABLE chat_cards;
    ALTER TABLE chat_threads DROP COLUMN session_at; ALTER TABLE chat_threads DROP COLUMN session_context;
    ALTER TABLE chat_threads DROP COLUMN session_window; ALTER TABLE chat_threads DROP COLUMN told_day; ALTER TABLE chat_threads DROP COLUMN told_memory;";

/// Undoes HT-27's 0030: no search indexes (chat_search, task_search) and none of their triggers.
const UNDO_0030: &str = "DROP TRIGGER chat_search_added; DROP TRIGGER chat_search_changed; DROP TRIGGER chat_search_gone; DROP TABLE chat_search; DROP TRIGGER task_search_added; DROP TRIGGER task_search_changed; DROP TRIGGER task_search_gone; DROP TABLE task_search;";

/// Undoes HT-136's 0034: no Hersir Cloud tables and no run summaries.
/// HT-155's 0035: a project's website
const UNDO_0035: &str = "ALTER TABLE projects DROP COLUMN site_icon; ALTER TABLE projects DROP COLUMN site_json; ALTER TABLE projects DROP COLUMN website_url;";
const UNDO_0034: &str = "DROP TABLE run_summaries; DROP TABLE cloud_audit_heads; DROP TABLE cloud_outbox; DROP TABLE cloud_members; DROP TABLE cloud_projects; DROP TABLE cloud_workspaces;";
/// Undoes HT-111's 0033: no batches.
const UNDO_0033: &str = "DROP TABLE batch_cards; DROP TABLE batches;";
/// Undoes HT-22's 0032: no runs_on_json on projects and cards, no runs_on_default on agents.
const UNDO_0032: &str = "ALTER TABLE agent_configs DROP COLUMN runs_on_default; ALTER TABLE tasks DROP COLUMN runs_on_json; ALTER TABLE projects DROP COLUMN runs_on_json;";

/// Undoes HT-44's 0031: no Coordinator links on agents and chats, their indexes and none of their triggers.
const UNDO_0031: &str = "DROP TRIGGER coordinator_not_deleted; DROP TRIGGER coordinator_not_removed; DROP TRIGGER coordinator_member_stays; DROP TRIGGER coordinator_member_not_removed; DROP TRIGGER coordinator_keeps_role; DROP TRIGGER coordinator_keeps_project; DROP TRIGGER coordinator_on_no_column; DROP INDEX agent_configs_coordinator; DROP INDEX chat_threads_coordinator; ALTER TABLE agent_configs DROP COLUMN coordinator_of; ALTER TABLE chat_threads DROP COLUMN coordinator_of;";

/// Migrations 0001..0028 on a new file at `path`: a genuine schema 28 database, as the version before HT-11 leaves it.
fn v28_db(path: &Path) -> Connection {
    let all = [
        include_str!("../../migrations/0001_init.sql"), include_str!("../../migrations/0002_agents.sql"), include_str!("../../migrations/0003_chat.sql"),
        include_str!("../../migrations/0004_effort.sql"), include_str!("../../migrations/0005_pull_requests.sql"),
        include_str!("../../migrations/0006_worktree_prepare.sql"), include_str!("../../migrations/0007_card_flow.sql"),
        include_str!("../../migrations/0008_board_check.sql"), include_str!("../../migrations/0009_agent_folders.sql"),
        include_str!("../../migrations/0010_run_refusals.sql"), include_str!("../../migrations/0011_column_agents.sql"),
        include_str!("../../migrations/0012_chat_runs_on.sql"), include_str!("../../migrations/0013_bitbucket.sql"),
        include_str!("../../migrations/0014_memory.sql"), include_str!("../../migrations/0015_lead_merges.sql"),
        include_str!("../../migrations/0016_memory_groups.sql"), include_str!("../../migrations/0017_pending_actions.sql"),
        include_str!("../../migrations/0018_indexes.sql"), include_str!("../../migrations/0019_screenshots.sql"),
        include_str!("../../migrations/0020_test_runs_at_once.sql"), include_str!("../../migrations/0021_builds_on.sql"),
        include_str!("../../migrations/0022_outside_marks.sql"), include_str!("../../migrations/0023_queued_meta.sql"),
        include_str!("../../migrations/0024_dev_docs.sql"), include_str!("../../migrations/0025_docs_records.sql"),
        include_str!("../../migrations/0026_remote.sql"), include_str!("../../migrations/0027_hersir_result.sql"),
        include_str!("../../migrations/0028_waiting_items.sql"),
    ];
    assert_eq!(all.len() as i64, db::SCHEMA_VERSION - 7, "seven schema steps back (HT-11's 0029, and HT-27's 0030 and HT-44's 0031 and HT-22's 0032 and HT-111's 0033 and HT-136's 0034 and HT-155's 0035 after it)");
    let mut c = Connection::open(path).unwrap();
    c.pragma_update(None, "foreign_keys", "OFF").unwrap();
    Migrations::new(all.iter().map(|sql| M::up(sql)).collect()).to_latest(&mut c).unwrap();
    c.pragma_update(None, "foreign_keys", "ON").unwrap();
    c
}

fn schema(c: &Connection) -> Vec<(String, String, Option<String>)> {
    let mut v: Vec<_> = c.prepare("SELECT type, name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'").unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect();
    v.sort();
    v
}

fn version(c: &Connection) -> i64 {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

/// chat_cards as (thread, card, message, kind), in the order its rows were written.
fn chat_cards(c: &Connection) -> Vec<(String, String, String, String)> {
    c.prepare("SELECT thread_id, task_id, message_id, kind FROM chat_cards ORDER BY rowid").unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
}

/// A call's result that put `card` on the waiting-for-OK hold, as Hersir's create_task, move_task and update_task give it.
fn held_result(card: &str, identifier: &str) -> String {
    json!({ "on_hold": "approval", "task": { "id": card, "identifier": identifier, "hold_at": 1_700_000_000_000_i64, "title": "Export" } }).to_string()
}

struct T {
    db: Db,
    you: String,
    lead: String,
    /// The Chief's chat with cards in it.
    thread: String,
    /// Another chat of the Chief's.
    other: String,
    /// KADE-1, KADE-2 and KADE-3 (their ids).
    cards: Vec<String>,
}

fn on(db: Db) -> T {
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let kade = projects::create(&db, &s.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let cards = ["Export", "Import", "Invoices"].map(|title| tasks::create(&db, &s.you_id, TaskInput { project_id: kade.clone(), title: title.into(),
        ..Default::default() }).unwrap()).to_vec();
    let thread = chat::create_thread(&db, &s.you_id, &lead, "Cards").unwrap();
    let other = chat::create_thread(&db, &s.you_id, &lead, "Another chat").unwrap();
    T { db, you: s.you_id, lead, thread, other, cards }
}

impl T {
    fn add(&self, thread: &str, m: NewMessage) -> ChatMessage {
        chat::add_message(&self.db, NewMessage { thread_id: thread.to_string(), ..m }).unwrap()
    }
    fn user(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "user".into(), author_id: Some(self.you.clone()), body_md: Some(text.into()), ..Default::default() })
    }
    fn chief(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "agent".into(), author_id: Some(self.lead.clone()), body_md: Some(text.into()), ..Default::default() })
    }
    fn tool(&self, thread: &str, name: &str, tool: Value) -> ChatMessage {
        self.add(thread, NewMessage { role: "tool".into(), author_id: Some(self.lead.clone()), tool_name: Some(name.into()), tool: Some(tool),
            ..Default::default() })
    }
    fn note(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "system".into(), body_md: Some(text.into()), ..Default::default() })
    }
    fn delete(&self, id: &str) {
        self.db.write(None, |w| { w.conn().execute("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", [id])?; Ok(()) }).unwrap();
    }
    fn page(&self, thread: &str) -> MessagesPage {
        chat::messages_page(&self.db, thread, None, None, None).unwrap()
    }
    fn rows(&self) -> Vec<(String, String, String, String)> {
        self.db.read(|c| Ok(chat_cards(c))).unwrap()
    }
}

fn ids(ms: &[ChatMessage]) -> Vec<String> {
    ms.iter().map(|m| m.id.clone()).collect()
}

/// The cards a chat links as the first page found them before HT-11: every message of the chat that isn't deleted, yours,
/// a tool's or a note, in the order written, each card once (`chat::linked_cards_in`).
fn scanned_links(db: &Db, thread: &str) -> Vec<String> {
    let mut out = vec![];
    for m in chat::messages(db, thread).unwrap() {
        if !["user", "tool", "system"].contains(&m.role.as_str()) && let Some(b) = &m.body_md {
            chat::linked_cards_in(b, &mut out);
        }
    }
    out
}

// ---- migration 0029 ----

#[test]
fn a_schema_28_database_gets_its_chats_cards_and_session_ends_after_a_backup_and_pages_show_what_they_showed() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0029 is HT-11's");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    // a chat as HT-10's Hersir leaves it, written through the API
    let (t_ids, msgs, page_before, other_page_before) = {
        let t = on(Db::open(&path).unwrap());
        let th = t.thread.clone();
        let kade1 = tasks::get(&t.db, &t.cards[0]).unwrap().identifier;
        assert_eq!(kade1, "KADE-1");
        let m_you = t.user(&th, "Look at [GA-1 - Login](hersir:task/GA-1) please");
        let m_links = t.chief(&th, "Made [GA-12 - x](hersir:task/GA-12) and [the export](gizai:task/ga-7), see [Kade](hersir:project/KADE).");
        let m_gone = t.chief(&th, "Wrong one: [GA-13](hersir:task/GA-13)");
        t.delete(&m_gone.id);
        let m_made = t.tool(&th, "mcp__hersir__create_task", json!({ "id": "call-1", "input": { "title": "Export" },
            "result": held_result(&t.cards[0], "KADE-1"), "isError": false }));
        let m_moved = t.tool(&th, "mcp__hersir__move_task", json!({ "id": "call-2", "input": { "id": "KADE-2" } }));
        chat::set_tool_result(&t.db, &m_moved.id, &held_result(&t.cards[1], "KADE-2"), false).unwrap();
        let m_failed = t.tool(&th, "mcp__hersir__update_task", json!({ "id": "call-3", "input": {}, "result": held_result(&t.cards[2], "KADE-3"),
            "isError": true }));
        let m_tool_text = t.add(&th, NewMessage { role: "tool".into(), body_md: Some("[GA-10](hersir:task/GA-10)".into()), tool_name: Some("x".into()),
            ..Default::default() });
        let m_note = t.note(&th, "[GA-11](hersir:task/GA-11)");
        let m_again = t.chief(&th, "Again [GA-7](hersir:task/GA-7) and [KADE-2](hersir:task/KADE-2).");
        // the other chat links a card of its own and none of these
        let m_other = t.chief(&t.other, "Over here: [GA-99](hersir:task/GA-99)");
        // the first chat has a session and three runs (one still without an end); the other has a run but no session
        let r1 = runs::create_chat(&t.db, &t.lead, &th, "SESS", "/tmp", "/tmp/a.jsonl").unwrap();
        let r2 = runs::create_chat(&t.db, &t.lead, &th, "SESS", "/tmp", "/tmp/b.jsonl").unwrap();
        let r3 = runs::create_chat(&t.db, &t.lead, &th, "SESS", "/tmp", "/tmp/c.jsonl").unwrap();
        let r4 = runs::create_chat(&t.db, &t.lead, &t.other, "OTHER", "/tmp", "/tmp/d.jsonl").unwrap();
        for r in [&r1, &r2, &r4] {
            runs::finish_chat(&t.db, r, "succeeded", 1_000, 100, 10, None).unwrap();
        }
        chat::record_session_on(&t.db, &th, "SESS", "claude", chat::Totals::default()).unwrap();
        t.db.write(None, |w| {
            let c = w.conn();
            c.execute("UPDATE runs SET created_at = 1000, ended_at = 2000 WHERE id = ?1", [&r1])?;
            c.execute("UPDATE runs SET created_at = 3000, ended_at = 9000 WHERE id = ?1", [&r2])?;
            c.execute("UPDATE runs SET created_at = 5000, ended_at = NULL WHERE id = ?1", [&r3])?;
            c.execute("UPDATE runs SET created_at = 1000, ended_at = 50000 WHERE id = ?1", [&r4])?;
            Ok(())
        }).unwrap();
        let msgs = [m_you, m_links, m_gone, m_made, m_moved, m_failed, m_tool_text, m_note, m_again, m_other];
        (t.cards.clone(), msgs.map(|m| m.id), t.page(&th), t.page(&t.other))
    };
    let [_you, links, _gone, made, moved, _failed, _tool_text, _note, again, other_msg] = msgs.clone();
    assert_eq!(page_before.linked_cards, ["GA-12", "GA-7", "KADE-2"], "kept on write, before the step back");
    assert_eq!(ids(&page_before.held), [made.clone(), moved.clone()]);
    assert_eq!(other_page_before.linked_cards, ["GA-99"]);

    // four steps back (HT-22's 0032, HT-44's 0031, HT-27's 0030, then 0029), to the database HT-10's Hersir leaves (schema 28)
    let c = Connection::open(&path).unwrap();
    let thread: String = c.query_row("SELECT thread_id FROM chat_messages WHERE id = ?1", [&links], |r| r.get(0)).unwrap();
    let other: String = c.query_row("SELECT thread_id FROM chat_messages WHERE id = ?1", [&other_msg], |r| r.get(0)).unwrap();
    c.execute_batch(&format!("{UNDO_0035} {UNDO_0034} {UNDO_0033} {UNDO_0032} {UNDO_0031} {UNDO_0030} {UNDO_0029} PRAGMA user_version = 28;")).unwrap();
    let genuine_dir = tempfile::tempdir().unwrap();
    let genuine = v28_db(&genuine_dir.path().join("gizai.db"));
    assert_eq!(schema(&c), schema(&genuine), "the step back is exactly schema 28 (migrations 0001..0028)");
    let before_28 = schema(&c);
    drop(c);

    let db = Db::open(&path).unwrap();
    let (v, rows, sessions) = db.read(|c| {
        let sessions: Vec<(String, Option<i64>, Option<i64>, Option<i64>, Option<String>, Option<String>)> = c.prepare(
            "SELECT id, session_at, session_context, session_window, told_day, told_memory FROM chat_threads WHERE id IN (?1, ?2) ORDER BY id = ?2")?
            .query_map([&thread, &other], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok((version(c), chat_cards(c), sessions))
    }).unwrap();
    assert_eq!(v, 35);
    let link = |card: &str, m: &str| (thread.clone(), card.to_string(), m.to_string(), "link".to_string());
    let hold = |card: &str, m: &str| (thread.clone(), card.to_string(), m.to_string(), "hold".to_string());
    assert_eq!(rows, vec![
        link("GA-12", &links), link("GA-7", &links), hold(&t_ids[0], &made), hold(&t_ids[1], &moved), link("GA-7", &again), link("KADE-2", &again),
        (other.clone(), "GA-99".into(), other_msg.clone(), "link".into()),
    ], "the Chief's links in upper case and its holds, in the order written; yours, a tool's text, a note, a failed call and a deleted message none");
    // a chat with a session gets the end of its last run (a run without an end counts by its start), one without none
    assert_eq!(sessions, vec![(thread.clone(), Some(9000), None, None, None, None), (other.clone(), None, None, None, None, None)]);

    // a page shows what it showed before the step back, and what the scan before HT-11 finds
    let page = chat::messages_page(&db, &thread, None, None, None).unwrap();
    assert_eq!(page.linked_cards, page_before.linked_cards);
    assert_eq!(page.linked_cards, scanned_links(&db, &thread));
    assert_eq!(ids(&page.held), ids(&page_before.held));
    assert_eq!(serde_json::to_value(&page.held).unwrap(), serde_json::to_value(&page_before.held).unwrap(), "the same holds, field for field");
    let other_page = chat::messages_page(&db, &other, None, None, None).unwrap();
    assert_eq!((other_page.linked_cards, other_page.held.len()), (vec!["GA-99".to_string()], 0));

    // the backup is the schema 28 database
    let snaps: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(snaps.len() == 1 && snaps[0].file_name().unwrap().to_string_lossy().starts_with("hersir-before-v35-"), "{snaps:?}");
    let backup = Connection::open(&snaps[0]).unwrap();
    assert_eq!((version(&backup), schema(&backup)), (28, before_28));

    // a second open changes nothing and makes no backup
    let schema_29 = db.read(|c| Ok(schema(c))).unwrap();
    drop(db);
    let db = Db::open(&path).unwrap();
    assert_eq!(db.read(|c| Ok((version(c), schema(c), chat_cards(c)))).unwrap(), (35, schema_29, rows));
    assert_eq!(std::fs::read_dir(dir.path().join("backups")).unwrap().count(), 1, "no new backup");
}

#[test]
fn a_schema_28_database_without_chats_opens_with_chat_cards_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    drop(v28_db(&path));
    let db = Db::open(&path).unwrap();
    assert_eq!(db.read(|c| Ok((version(c), chat_cards(c).len()))).unwrap(), (35, 0));
}

// ---- kept on write ----

#[test]
fn chat_cards_is_kept_as_messages_are_written_and_deleted() {
    let t = on(Db::open_in_memory().unwrap());
    let th = t.thread.clone();
    // a message of yours, a note and a tool's text that link cards add nothing
    t.user(&th, "[GA-1](hersir:task/GA-1)");
    t.note(&th, "[GA-2](hersir:task/GA-2)");
    t.add(&th, NewMessage { role: "tool".into(), body_md: Some("[GA-3](hersir:task/GA-3)".into()), tool_name: Some("x".into()), ..Default::default() });
    t.chief(&th, "Nothing linked, [Kade](hersir:project/KADE) is a project.");
    assert!(t.rows().is_empty(), "{:?}", t.rows());
    assert!(t.page(&th).linked_cards.is_empty());

    // the Chief's links add rows, each card once a message
    let a = t.chief(&th, "[GA-12](hersir:task/GA-12), [again](hersir:task/ga-12) and [GA-7](gizai:task/GA-7)");
    assert_eq!(t.rows(), vec![(th.clone(), "GA-12".into(), a.id.clone(), "link".into()), (th.clone(), "GA-7".into(), a.id.clone(), "link".into())]);
    let b = t.chief(&th, "[GA-7](hersir:task/GA-7) and [GA-8](hersir:task/GA-8)");
    assert_eq!(t.page(&th).linked_cards, ["GA-12", "GA-7", "GA-8"]);
    // another chat's links stay in that chat
    t.chief(&t.other, "[GA-99](hersir:task/GA-99)");
    assert_eq!(t.page(&th).linked_cards, ["GA-12", "GA-7", "GA-8"]);
    assert_eq!(t.page(&t.other).linked_cards, ["GA-99"]);

    // deleting a message (deleted_at) takes its rows away: GA-12 goes, GA-7 stays through the later message
    t.delete(&a.id);
    assert!(!t.rows().iter().any(|r| r.2 == a.id));
    assert_eq!(t.page(&th).linked_cards, ["GA-7", "GA-8"]);
    assert_eq!(t.page(&th).linked_cards, scanned_links(&t.db, &th), "as the scan before HT-11 finds them");
    // and so does a message row that is gone
    t.db.write(None, |w| { w.conn().execute("DELETE FROM chat_messages WHERE id = ?1", [&b.id])?; Ok(()) }).unwrap();
    assert!(!t.rows().iter().any(|r| r.2 == b.id));
    assert!(t.page(&th).linked_cards.is_empty());

    // a call's result written later that puts a card on hold adds a hold; a failed result in its place takes it away
    let call = t.tool(&th, "mcp__hersir__move_task", json!({ "id": "call-1", "input": { "id": "KADE-1" } }));
    assert!(t.page(&th).held.is_empty(), "no result yet");
    chat::set_tool_result(&t.db, &call.id, &held_result(&t.cards[0], "KADE-1"), false).unwrap();
    assert_eq!(t.rows().into_iter().filter(|r| r.0 == th).collect::<Vec<_>>(), vec![(th.clone(), t.cards[0].clone(), call.id.clone(), "hold".into())]);
    let held = t.page(&th).held;
    assert_eq!(ids(&held), [call.id.clone()]);
    assert_eq!(chat::held_calls(&t.db, &th).unwrap().iter().map(|m| m.id.clone()).collect::<Vec<_>>(), [call.id.clone()]);
    chat::set_tool_result(&t.db, &call.id, &held_result(&t.cards[0], "KADE-1"), true).unwrap();
    assert!(t.page(&th).held.is_empty(), "a failed call holds nothing");
    assert!(!t.rows().iter().any(|r| r.2 == call.id));
    // a call written with its result at once, of a tool that doesn't hold, adds nothing; one that holds does
    t.tool(&th, "mcp__hersir__comment_task", json!({ "id": "call-2", "input": {}, "result": held_result(&t.cards[1], "KADE-2") }));
    let made = t.tool(&th, "mcp__gizai__create_task", json!({ "id": "call-3", "input": {}, "result": held_result(&t.cards[2], "KADE-3") }));
    assert_eq!(ids(&t.page(&th).held), [made.id.clone()]);
    assert_eq!(t.rows().into_iter().filter(|r| r.0 == th).collect::<Vec<_>>(), vec![(th.clone(), t.cards[2].clone(), made.id.clone(), "hold".into())]);
    // a deleted hold is no hold
    t.delete(&made.id);
    assert!(t.page(&th).held.is_empty());
    assert!(t.rows().iter().all(|r| r.0 != th));
}
