// HT-7 QA: what the Chief asks you is a waiting item in the main chat (`chat::add_item`).
// - Migration 0028 on a schema 27 database: five columns and an index on chat_messages, after a backup, every message kept and
//   none of them an item; a kind is question or approval.
// - An item keeps its title, kind, cards and at most three ready answers of at most 80 characters; wrong ones are refused and
//   nothing is saved.
// - One waits per card: asked again in a later run about the same cards or more, it takes the earlier one's place; two that one
//   run asks both wait.
// - A message of yours with `answer_meta` answers it, saved or queued, once; one that answers nothing leaves it waiting; taken
//   out of the queue, it waits again. Dismissed, it waits no longer and stays to read.
// - The chats the Chief started that still wait become one item each, once, and the main chat keeps its place in the list.
//   HT-94: two that last asked in the same millisecond keep the order they were started in.
use std::path::Path;

use gizai_core::chat::{self, ChatItem, NewItem, NewMessage};
use gizai_core::db::{self, Db};
use gizai_core::model::*;
use gizai_core::{projects, seed, tasks, team};
use rusqlite::Connection;
use serde_json::json;

struct T {
    db: Db,
    you: String,
    lead: String,
    main: String,
    /// KADE-1, KADE-2 and KADE-3.
    cards: Vec<String>,
}

fn on(db: Db) -> T {
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let kade = projects::create(&db, &s.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let cards = ["Export", "Import", "Invoices"].map(|title| tasks::create(&db, &s.you_id, TaskInput { project_id: kade.clone(), title: title.into(),
        ..Default::default() }).unwrap()).to_vec();
    let (main, _) = chat::main_thread(&db, &s.you_id, &lead).unwrap();
    T { db, you: s.you_id, lead, main, cards }
}

fn setup() -> T {
    on(Db::open_in_memory().unwrap())
}

/// A question about `cards`, asked by `run`.
fn question(title: &str, cards: &[&String], run: Option<&str>) -> NewItem {
    NewItem { title: title.into(), kind: "question".into(), task_ids: cards.iter().map(|c| c.to_string()).collect(),
              body_md: format!("{title} I recommend the first."), answers: vec![], run_id: run.map(str::to_string), recommended: None, questions: vec![] }
}

impl T {
    fn ask(&self, new: NewItem) -> ChatItem {
        chat::add_item(&self.db, &self.lead, &self.main, &new).unwrap().item
    }
    /// The titles of what waits, the newest first.
    fn waits(&self) -> Vec<String> {
        chat::waiting_items(&self.db).unwrap().into_iter().map(|i| i.ask.title).collect()
    }
    /// Your message in the main chat that answers `item`.
    fn answer(&self, item: &str, text: &str) -> gizai_core::Result<chat::ChatMessage> {
        chat::add_message(&self.db, NewMessage { thread_id: self.main.clone(), role: "user".into(), author_id: Some(self.you.clone()),
            body_md: Some(text.into()), meta: Some(chat::answer_meta(item)), ..Default::default() })
    }
    fn said(&self) -> usize {
        chat::messages(&self.db, &self.main).unwrap().len()
    }
    /// A run of the Chief's, as a board check makes one.
    fn check(&self) -> String {
        gizai_core::board::create_run(&self.db, &self.lead, "S", "/tmp", "/tmp/c.jsonl", &[]).unwrap()
    }
}

fn version(c: &Connection) -> i64 {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

fn messages_of(c: &Connection) -> Vec<String> {
    c.prepare("SELECT id || '|' || thread_id || '|' || role || '|' || coalesce(body_md, '') || '|' || coalesce(meta_json, '') || '|' || created_at
               FROM chat_messages ORDER BY rowid").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
}

// ---- migration 0028 ----

#[test]
fn a_schema_27_database_gets_the_items_columns_after_a_backup_and_no_message_it_had_is_an_item() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0028 is HT-7's, and HT-11's 0029 and HT-27's 0030 and HT-44's 0031 and HT-22's 0032 and HT-111's 0033 and HT-136's 0034 and HT-155's 0035 after it");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let (main, old) = {
        let t = on(Db::open(&path).unwrap());
        let say = |role: &str, author: &str, text: &str, meta: Option<serde_json::Value>| chat::add_message(&t.db, NewMessage { thread_id: t.main.clone(),
            role: role.into(), author_id: Some(author.into()), body_md: Some(text.into()), meta, ..Default::default() }).unwrap();
        say("user", &t.you, "Which cards are stuck?", None);
        say("user", &t.you, "From Claude", Some(chat::desktop_meta()));
        say("agent", &t.lead, "KADE-1 is.", None);
        let (old, _) = chat::start_lead_chat(&t.db, &t.lead, "KADE-1?", "question", &t.cards[..1], "CSV or JSON?", None).unwrap();
        (t.main.clone(), old)
    };
    let c = Connection::open(&path).unwrap();
    c.execute_batch("ALTER TABLE projects DROP COLUMN site_icon; ALTER TABLE projects DROP COLUMN site_json; ALTER TABLE projects DROP COLUMN website_url; DROP TABLE run_summaries; DROP TABLE cloud_audit_heads; DROP TABLE cloud_outbox; DROP TABLE cloud_members; DROP TABLE cloud_projects; DROP TABLE cloud_workspaces; ALTER TABLE agent_configs DROP COLUMN runs_on_default; ALTER TABLE tasks DROP COLUMN runs_on_json; ALTER TABLE projects DROP COLUMN runs_on_json; DROP TRIGGER coordinator_not_deleted; DROP TRIGGER coordinator_not_removed; DROP TRIGGER coordinator_member_stays; DROP TRIGGER coordinator_member_not_removed; DROP TRIGGER coordinator_keeps_role; DROP TRIGGER coordinator_keeps_project; DROP TRIGGER coordinator_on_no_column; DROP INDEX agent_configs_coordinator; DROP INDEX chat_threads_coordinator; ALTER TABLE agent_configs DROP COLUMN coordinator_of; ALTER TABLE chat_threads DROP COLUMN coordinator_of; DROP TRIGGER chat_search_added; DROP TRIGGER chat_search_changed; DROP TRIGGER chat_search_gone; DROP TABLE chat_search; DROP TRIGGER task_search_added; DROP TRIGGER task_search_changed; DROP TRIGGER task_search_gone; DROP TABLE task_search; DROP TRIGGER chat_cards_deleted; DROP TRIGGER chat_cards_gone; DROP INDEX chat_cards_thread; DROP TABLE chat_cards; ALTER TABLE chat_threads DROP COLUMN session_at; ALTER TABLE chat_threads DROP COLUMN session_context; ALTER TABLE chat_threads DROP COLUMN session_window; ALTER TABLE chat_threads DROP COLUMN told_day; ALTER TABLE chat_threads DROP COLUMN told_memory; DROP INDEX chat_messages_waiting; ALTER TABLE chat_messages DROP COLUMN kind; ALTER TABLE chat_messages DROP COLUMN task_ids_json;
                     ALTER TABLE chat_messages DROP COLUMN answered_at; ALTER TABLE chat_messages DROP COLUMN dismissed_at;
                     ALTER TABLE chat_messages DROP COLUMN answers_json; PRAGMA user_version = 27;").unwrap();
    let before = messages_of(&c);
    assert_eq!(before.len(), 4);
    drop(c);

    let db = Db::open(&path).unwrap();
    db.read(|c| {
        assert_eq!(version(c), 35);
        assert_eq!(messages_of(c), before, "every message as it was");
        let cols: Vec<(String, String, i64, Option<String>)> = c.prepare("SELECT name, type, \"notnull\", dflt_value FROM pragma_table_info('chat_messages')
             WHERE name IN ('kind','task_ids_json','answered_at','dismissed_at','answers_json') ORDER BY cid")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        let list = |name: &str| (name.to_string(), "TEXT".to_string(), 1, Some("'[]'".to_string()));
        assert_eq!(cols, [("kind".to_string(), "TEXT".to_string(), 0, None), list("task_ids_json"), ("answered_at".into(), "INTEGER".into(), 0, None),
                          ("dismissed_at".into(), "INTEGER".into(), 0, None), list("answers_json")]);
        Ok(())
    }).unwrap();
    assert!(chat::waiting_items(&db).unwrap().is_empty(), "nothing asks you anything");
    for thread in [&main, &old] {
        assert!(chat::messages(&db, thread).unwrap().iter().all(|m| m.item.is_none()));
    }
    assert!(chat::get_thread(&db, &old).unwrap().waiting, "the Chief's old question still waits where it was: the start moves it, not the migration");
    // a kind is a question or an approval
    drop(db);
    let c = Connection::open(&path).unwrap();
    assert!(c.execute("UPDATE chat_messages SET kind = 'fyi'", []).is_err());
    assert_eq!(c.execute("UPDATE chat_messages SET kind = 'approval' WHERE rowid = 3", []).unwrap(), 1);
    // the backup is the schema 27 database
    let snaps: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(snaps.len() == 1 && snaps[0].file_name().unwrap().to_string_lossy().starts_with("hersir-before-v35-"), "{snaps:?}");
    let backup = Connection::open(&snaps[0]).unwrap();
    assert_eq!((version(&backup), messages_of(&backup)), (27, before));
}

#[test]
fn what_waits_is_read_through_its_own_index() {
    let t = setup();
    let plan: Vec<String> = t.db.read(|c| Ok(c.prepare("EXPLAIN QUERY PLAN SELECT m.id FROM chat_messages m WHERE m.kind IS NOT NULL AND m.answered_at IS NULL
        AND m.dismissed_at IS NULL AND m.deleted_at IS NULL ORDER BY m.created_at DESC, m.rowid DESC")?
        .query_map([], |r| r.get(3))?.collect::<rusqlite::Result<_>>()?)).unwrap();
    assert!(plan.iter().any(|l| l.contains("chat_messages_waiting")), "{plan:?}");
}

// ---- an item ----

#[test]
fn an_item_is_the_chiefs_message_with_its_title_kind_cards_and_ready_answers() {
    let t = setup();
    let run = t.check();
    let asked = t.ask(NewItem { title: "Pick the export format".into(), kind: "approval".into(), task_ids: vec![t.cards[1].clone(), t.cards[0].clone()],
        body_md: "  The agent asks **CSV or JSON**.\n\nI recommend JSON.  ".into(), answers: vec!["Use CSV, now".into(), " Wait\n until  Monday ".into(), "".into(), "Use CSV, now".into()],
        run_id: Some(run.clone()), recommended: None, questions: vec![] });
    let m = chat::message(&t.db, &asked.id).unwrap();
    assert_eq!((m.role.as_str(), m.author_id.as_deref(), m.thread_id.as_str(), m.run_id.as_deref()), ("agent", Some(t.lead.as_str()), t.main.as_str(), Some(run.as_str())));
    assert_eq!(m.body_md.as_deref(), Some("The agent asks **CSV or JSON**.\n\nI recommend JSON."));
    // as the window gets it: flat, each ready answer on one line and once
    let want = json!({"id": asked.id, "threadId": t.main, "bodyMd": "The agent asks **CSV or JSON**.\n\nI recommend JSON.", "createdAt": m.created_at, "kind": "approval",
        "title": "Pick the export format", "taskIds": [t.cards[1], t.cards[0]], "tasks": ["KADE-2", "KADE-1"], "answers": ["Use CSV, now", "Wait until Monday"],
        "answeredAt": null, "dismissedAt": null, "waiting": true,
        // HT-81: no recommendation, not closed, and no answer in a list of what waits
        "recommended": null, "closed": null, "answer": null});
    assert_eq!(serde_json::to_value(chat::waiting_items(&t.db).unwrap()).unwrap(), json!([want]));
    // the message carries it too in every read of the chat, and a message that asks nothing has no such key
    chat::add_message(&t.db, NewMessage { thread_id: t.main.clone(), role: "agent".into(), author_id: Some(t.lead.clone()), body_md: Some("Hello".into()), ..Default::default() }).unwrap();
    let page = chat::messages_page(&t.db, &t.main, None, None, None).unwrap().messages;
    for all in [chat::messages(&t.db, &t.main).unwrap(), page] {
        assert_eq!(all[0].item.as_ref().map(|i| (i.tasks.clone(), i.waiting)), Some((vec!["KADE-2".to_string(), "KADE-1".to_string()], true)));
        assert!(serde_json::to_value(&all[1]).unwrap().get("item").is_none());
    }
    assert_eq!(asked.ask.named(), "an approval for KADE-2, KADE-1, \"Pick the export format\"");
}

#[test]
fn a_wrong_item_is_refused_with_why_and_nothing_is_saved() {
    let t = setup();
    let with = |f: &dyn Fn(&mut NewItem)| {
        let mut new = question("Which plan?", &[&t.cards[0]], None);
        f(&mut new);
        chat::add_item(&t.db, &t.lead, &t.main, &new).expect_err("refused").to_string()
    };
    assert!(with(&|n| n.kind = "fyi".into()).contains("what you ask the user is a question or an approval, not fyi"));
    assert!(with(&|n| n.body_md = " \n ".into()).contains("write what you ask (body_md)"));
    assert!(with(&|n| n.answers = vec!["a".into(), "b".into(), "c".into(), "d".into()]).contains("give at most 3 ready answers, not 4"));
    assert!(with(&|n| n.answers = vec!["é".repeat(81)]).contains("a ready answer is at most 80 characters"));
    assert_eq!((t.said(), t.waits().len()), (0, 0));
    // three of 80 characters are fine
    let mut new = question("Which plan?", &[&t.cards[0]], None);
    new.answers = ["a", "b", "é"].map(|c| c.repeat(80)).to_vec();
    assert_eq!(t.ask(new.clone()).ask.answers, new.answers);
}

#[test]
fn what_waits_is_newest_first_and_leaves_out_deleted_cards_and_chats() {
    let t = setup();
    let run = t.check();
    let first = t.ask(question("First?", &[&t.cards[0], &t.cards[1]], Some(&run)));
    t.ask(question("Second?", &[&t.cards[2]], Some(&run)));
    assert_eq!(t.waits(), ["Second?", "First?"]);
    // a card that was deleted has no identifier any more; the question stays
    t.db.write(None, |w| Ok(w.conn().execute("UPDATE tasks SET deleted_at = 1 WHERE id = ?1", [&t.cards[0]])?)).unwrap();
    let i = chat::item(&t.db, &first.id).unwrap();
    assert_eq!((i.ask.tasks, i.ask.task_ids.len()), (vec!["KADE-2".to_string()], 2));
    t.db.write(None, |w| Ok(w.conn().execute("UPDATE chat_threads SET deleted_at = 1 WHERE id = ?1", [&t.main])?)).unwrap();
    assert!(t.waits().is_empty());
}

// ---- one waits per card ----

#[test]
fn asked_again_in_a_later_run_about_the_same_cards_or_more_it_takes_the_earlier_ones_place() {
    let t = setup();
    let (one, two) = (t.check(), t.check());
    let [a, b, c] = [&t.cards[0], &t.cards[1], &t.cards[2]];
    // one run's two questions about a card both wait
    let first = t.ask(question("KADE-1: format?", &[a], Some(&one)));
    t.ask(question("KADE-1: who builds it?", &[a], Some(&one)));
    t.ask(question("KADE-1 and KADE-2?", &[a, b], Some(&one)));
    t.ask(question("KADE-3?", &[c], Some(&one)));
    assert_eq!(t.waits().len(), 4);
    // a later run about KADE-1: the two that are about KADE-1 only give their place, and stay in the chat to read
    let added = chat::add_item(&t.db, &t.lead, &t.main, &question("KADE-1 again?", &[a], Some(&two))).unwrap();
    let mut replaced: Vec<&str> = added.replaced.iter().map(|i| i.ask.title.as_str()).collect();
    replaced.sort();
    assert_eq!(replaced, ["KADE-1: format?", "KADE-1: who builds it?"]);
    assert_eq!(t.waits(), ["KADE-1 again?", "KADE-3?", "KADE-1 and KADE-2?"]);
    let old = chat::message(&t.db, &first.id).unwrap();
    assert!(old.body_md.is_some() && old.item.is_some_and(|i| !i.waiting && i.dismissed_at.is_some() && i.answered_at.is_none()));
    assert_eq!(t.said(), 5);
    // one with more cards takes the place of those it covers; one you answered is none of them
    t.answer(&chat::waiting_items(&t.db).unwrap()[0].id, "JSON").unwrap();
    let added = chat::add_item(&t.db, &t.lead, &t.main, &question("All three?", &[c, b, a], None)).unwrap();
    assert_eq!(added.replaced.len(), 2);
    assert_eq!(t.waits(), ["All three?"]);
}

// ---- your answer ----

#[test]
fn your_answer_is_saved_as_written_and_answers_it_once() {
    let t = setup();
    let item = t.ask(question("Which plan?", &[&t.cards[0]], None));
    // a message that answers nothing leaves it waiting, and so does one of the Chief's that names it
    chat::add_message(&t.db, NewMessage { thread_id: t.main.clone(), role: "user".into(), author_id: Some(t.you.clone()), body_md: Some("Hello".into()), ..Default::default() }).unwrap();
    chat::add_message(&t.db, NewMessage { thread_id: t.main.clone(), role: "agent".into(), author_id: Some(t.lead.clone()), body_md: Some("Hi".into()),
        meta: Some(chat::answer_meta(&item.id)), ..Default::default() }).unwrap();
    assert_eq!(t.waits(), ["Which plan?"]);
    let m = t.answer(&item.id, "The *second* one,  please").unwrap();
    assert_eq!((m.body_md.as_deref(), m.meta.clone()), (Some("The *second* one,  please"), Some(json!({"answers": item.id}))));
    assert_eq!(chat::answers(m.meta.as_ref()), Some(item.id.as_str()));
    assert!(t.waits().is_empty());
    let i = chat::item(&t.db, &item.id).unwrap().ask;
    assert!(i.answered_at.is_some() && i.dismissed_at.is_none() && !i.waiting);
    // a second answer is refused, sent or queued, and so is one to what isn't asked in this chat: nothing is saved
    let said = t.said();
    let other = chat::create_thread(&t.db, &t.you, &t.lead, "Another").unwrap();
    assert!(t.answer(&item.id, "No, the first").unwrap_err().to_string().contains(chat::ANSWERED));
    assert!(chat::enqueue_with_meta(&t.db, &t.you, &t.main, "No", &[], Some(&chat::answer_meta(&item.id))).unwrap_err().to_string().contains(chat::ANSWERED));
    let next = t.ask(question("And then?", &[&t.cards[1]], None));
    for (thread, id) in [(&other, next.id.as_str()), (&t.main, "gone"), (&t.main, m.id.as_str())] {
        assert!(chat::can_answer(&t.db, thread, id).unwrap_err().to_string().contains("What you answer isn't in this chat."), "{id}");
    }
    assert_eq!((t.said(), chat::queue(&t.db, &t.main).unwrap().len(), chat::messages(&t.db, &other).unwrap().len()), (said + 1, 0, 0), "only the new question");
    assert_eq!(t.waits(), ["And then?"]);
}

#[test]
fn a_queued_answer_answers_it_at_once_also_after_an_edit_and_taken_out_it_waits_again() {
    let t = setup();
    let item = t.ask(question("Which plan?", &[&t.cards[0]], None));
    let queue = |text: &str| chat::enqueue_with_meta(&t.db, &t.you, &t.main, text, &[], Some(&chat::answer_meta(&item.id))).unwrap();
    let q = queue("The first");
    assert!(t.waits().is_empty(), "it has its answer while the message waits");
    chat::remove_queued(&t.db, &t.you, &q.id).unwrap();
    assert_eq!(t.waits(), ["Which plan?"]);
    assert_eq!(chat::item(&t.db, &item.id).unwrap().ask.answered_at, None);
    // a message taken out that answered nothing changes nothing
    let plain = chat::enqueue(&t.db, &t.you, &t.main, "Never mind").unwrap();
    chat::remove_queued(&t.db, &t.you, &plain.id).unwrap();
    assert_eq!(t.waits(), ["Which plan?"]);
    let q = queue("The first");
    chat::edit_queued(&t.db, &t.you, &q.id, "The second").unwrap();
    assert!(t.waits().is_empty());
    let sent = chat::send_queued(&t.db, &t.main, false).unwrap();
    assert_eq!(sent.iter().map(|m| (m.body_md.as_deref(), m.meta.clone())).collect::<Vec<_>>(), [(Some("The second"), Some(json!({"answers": item.id})))]);
    assert!(t.waits().is_empty());
}

#[test]
fn dismissed_it_waits_no_longer_stays_to_read_and_can_still_be_answered() {
    let t = setup();
    let item = t.ask(question("Which plan?", &[&t.cards[0]], None));
    let gone = chat::dismiss_item(&t.db, &t.you, &item.id).unwrap().ask;
    assert!(!gone.waiting && gone.dismissed_at.is_some());
    assert!(t.waits().is_empty());
    assert_eq!(chat::dismiss_item(&t.db, &t.you, &item.id).unwrap().ask, gone, "again changes nothing");
    assert_eq!(t.said(), 1, "still in the chat");
    let mine = t.answer(&item.id, "The first").unwrap();
    assert!(chat::item(&t.db, &item.id).unwrap().ask.answered_at.is_some());
    // a message that asks nothing, or none at all, isn't an item
    for id in [mine.id.as_str(), "gone"] {
        assert!(chat::dismiss_item(&t.db, &t.you, id).is_err(), "{id}");
        assert!(chat::item(&t.db, id).is_err(), "{id}");
    }
}

#[test]
fn a_new_session_hears_what_the_chief_asked_with_its_cards() {
    let t = setup();
    t.ask(question("Which plan?", &[&t.cards[0], &t.cards[1]], None));
    let told = chat::handover(&chat::messages(&t.db, &t.main).unwrap(), 10_000);
    assert!(told.contains("You asked the user a question about KADE-1, KADE-2, \"Which plan?\": Which plan? I recommend the first."), "{told}");
}

// ---- from before: the chats the Chief started ----

fn at(db: &Db, thread: &str) -> i64 {
    chat::get_thread(db, thread).unwrap().updated_at
}

fn reopened(path: &Path) -> Db {
    Db::open(path).unwrap()
}

#[test]
fn each_chat_the_chief_started_that_still_waits_becomes_one_item_once_and_the_main_chat_keeps_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let t = on(Db::open(&path).unwrap());
    let tick = || std::thread::sleep(std::time::Duration::from_millis(3));
    let lead_chat = |title: &str, kind: &str, card: usize, body: &str| {
        tick();
        chat::start_lead_chat(&t.db, &t.lead, title, kind, &t.cards[card..=card], body, None).unwrap().0
    };
    let reply = |thread: &str| chat::add_message(&t.db, NewMessage { thread_id: thread.into(), role: "user".into(), author_id: Some(t.you.clone()),
        body_md: Some("Yes".into()), ..Default::default() }).unwrap();
    reply(&t.main);
    let question = lead_chat("KADE-1: CSV or JSON?", "question", 0, "The agent asks CSV or JSON.");
    let approval = lead_chat("KADE-2: merge it?", "approval", 1, "May I merge?");
    // the first asked once more since, and its chat used a tool from outside Hersir
    lead_chat("KADE-1 still waits", "question", 0, "I recommend JSON.");
    // (as a build before HT-18 marked it, in the column that stays, A8)
    t.db.write(None, |w| Ok(w.conn().execute("UPDATE chat_threads SET outside_tool='mcp__otus__search' WHERE id=?1", [&question])?)).unwrap();
    // one you answered and one you dismissed wait no longer: neither becomes an item
    let answered = lead_chat("KADE-3?", "question", 2, "Which one?");
    reply(&answered);
    let dismissed = lead_chat("KADE-3 again?", "question", 2, "Well?");
    chat::dismiss(&t.db, &t.you, &dismissed).unwrap();
    let (main_at, asked_at, merge_at) = (at(&t.db, &t.main), at(&t.db, &question), at(&t.db, &approval));
    let order: Vec<String> = chat::list_threads(&t.db).unwrap().into_iter().map(|c| c.id).collect();

    assert_eq!(chat::lead_chats_to_items(&t.db, &t.you).unwrap(), 2);
    let items = chat::waiting_items(&t.db).unwrap();
    assert_eq!(items.iter().map(|i| (i.thread_id.as_str(), i.ask.kind.as_str(), i.ask.title.as_str(), i.ask.tasks.join(" "), i.body_md.as_str(), i.created_at)).collect::<Vec<_>>(), [
        (t.main.as_str(), "question", "KADE-1: CSV or JSON?", "KADE-1".to_string(), "The agent asks CSV or JSON.\n\nI recommend JSON.", asked_at),
        (t.main.as_str(), "approval", "KADE-2: merge it?", "KADE-2".to_string(), "May I merge?", merge_at),
    ], "one each, with when it last asked");
    // the list of chats is as it was, and the old chats are there to read, no longer waiting
    assert_eq!(at(&t.db, &t.main), main_at);
    assert_eq!(chat::list_threads(&t.db).unwrap().into_iter().map(|c| c.id).collect::<Vec<_>>(), order);
    assert!(chat::waiting_lead_chats(&t.db).unwrap().is_empty());
    assert_eq!(chat::messages(&t.db, &question).unwrap().len(), 2);
    // HT-18: the main chat isn't marked, as a chat carries no such mark any more (a tool from outside Hersir counts per answer)
    let main_mark: Option<String> = t.db.read(|c| Ok(c.query_row("SELECT outside_tool FROM chat_threads WHERE id=?1", [&t.main], |r| r.get(0))?)).unwrap();
    assert_eq!(main_mark, None, "the main chat isn't marked");
    // the next start finds none, also once you answered one
    let said = t.said();
    t.answer(&items[0].id, "JSON").unwrap();
    let (you, main) = (t.you.clone(), t.main.clone());
    drop(t);
    let db = reopened(&path);
    assert_eq!(chat::lead_chats_to_items(&db, &you).unwrap(), 0);
    assert_eq!(chat::messages(&db, &main).unwrap().len(), said + 1);
    assert_eq!(chat::waiting_items(&db).unwrap().len(), 1);
}

#[test]
fn chief_chats_last_changed_in_the_same_millisecond_become_items_in_the_order_they_were_started() {
    // HT-94: two such chats became items in reverse when both last asked in the same millisecond (CI, now and then)
    let t = setup();
    let start = |title: &str, kind: &str, card: usize, body: &str| {
        chat::start_lead_chat(&t.db, &t.lead, title, kind, &t.cards[card..=card], body, None).unwrap().0
    };
    let csv = start("CSV or JSON?", "question", 0, "The agent asks CSV or JSON.");
    let assign = start("May I assign it?", "approval", 1, "Nobody is on KADE-2.");
    // started last, but it last asked before the other two
    let invoices = start("Which invoices?", "question", 2, "All or only this year's?");
    let tie = at(&t.db, &csv).max(at(&t.db, &assign));
    t.db.write(None, |w| {
        w.conn().execute("UPDATE chat_threads SET updated_at=?1 WHERE id IN (?2, ?3)", rusqlite::params![tie, csv, assign])?;
        Ok(w.conn().execute("UPDATE chat_threads SET updated_at=?1 WHERE id=?2", rusqlite::params![tie - 10, invoices])?)
    }).unwrap();

    assert_eq!(chat::lead_chats_to_items(&t.db, &t.you).unwrap(), 3);
    assert_eq!(t.waits(), ["May I assign it?", "CSV or JSON?", "Which invoices?"],
               "the newest first; of the two from the same millisecond the last one started first, as without a tie");
    let when: Vec<i64> = chat::waiting_items(&t.db).unwrap().into_iter().map(|i| i.created_at).collect();
    assert_eq!(when, [tie, tie, tie - 10], "each when it last asked");
    // the next start adds none
    assert_eq!(chat::lead_chats_to_items(&t.db, &t.you).unwrap(), 0);
    assert_eq!(t.waits().len(), 3);
}
