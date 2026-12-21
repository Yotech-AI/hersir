// HT-27 QA: search over every message, card, pull request and file (`search::search`, migration 0030), and a chat opened at
// a message (`chat::messages_around`).
// - A word from a message 15,000 messages back in a 20,000-message chat is found in under 100 ms, and the chat opens at it
//   with 50 messages on each side.
// - `around`: the message with 50 on each side, in the order written, field for field as `messages` gives them; fewer at the
//   chat's ends, with has_earlier and has_later; a limit of 1 to 250 a side; deleted ones left out; a deleted `around` opens
//   at its place; another chat's message or an unknown one is refused; the chat's cards and holds as its newest page has them.
// - The index stays right: a message written is found, an edited one by its new words only, a deleted one (deleted_at or its
//   row) not at all, one brought back again; tool calls and notes never; after each step the index holds exactly the kept
//   messages of yours and the Chief's. Cards the same: written, edited, given a pull request, archived.
// - Migration 0030 on a schema 29 database fills both indexes once from what is there; a second open changes nothing.
// - What a search finds: its groups in order (messages, cards, pull requests, files), the scope, the counts, earlier chats
//   marked, the rules for words (the start of a word, joined by a sign, quotes, accents, a lone letter), links' schemes left
//   out, snippets with their ranges in UTF-16, and the refusals.
use std::path::Path;
use std::time::{Duration, Instant};

use gizai_core::chat::{self, AROUND, AROUND_MAX, ChatMessage, MessagesPage, NewMessage};
use gizai_core::db::{self, Db};
use gizai_core::model::*;
use gizai_core::{Error, files, ids, projects, search, seed, tasks, team};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Undoes 0030: no search indexes and none of their triggers (dropping an FTS5 table drops its own tables too).
const UNDO_0030: &str = "DROP TRIGGER chat_search_added; DROP TRIGGER chat_search_changed; DROP TRIGGER chat_search_gone; DROP TABLE chat_search;
    DROP TRIGGER task_search_added; DROP TRIGGER task_search_changed; DROP TRIGGER task_search_gone; DROP TABLE task_search;";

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

struct S {
    db: Db,
    you: String,
    lead: String,
    /// The main chat (`chat::main_thread`).
    main: String,
    /// An earlier chat, titled "Export plans".
    earlier: String,
    /// Project KADE.
    kade: String,
}

fn on(db: Db) -> S {
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let earlier = chat::create_thread(&db, &s.you_id, &lead, "Export plans").unwrap();
    let (main, new) = chat::main_thread(&db, &s.you_id, &lead).unwrap();
    assert!(new && main != earlier);
    let kade = projects::create(&db, &s.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    S { db, you: s.you_id, lead, main, earlier, kade }
}

fn setup() -> S {
    on(Db::open_in_memory().unwrap())
}

impl S {
    fn add(&self, thread: &str, m: NewMessage) -> ChatMessage {
        chat::add_message(&self.db, NewMessage { thread_id: thread.to_string(), ..m }).unwrap()
    }
    fn user(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "user".into(), author_id: Some(self.you.clone()), body_md: Some(text.into()), ..Default::default() })
    }
    fn chief(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "agent".into(), author_id: Some(self.lead.clone()), body_md: Some(text.into()), ..Default::default() })
    }
    fn tool(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "tool".into(), author_id: Some(self.lead.clone()), body_md: Some(text.into()),
            tool_name: Some("mcp__hersir__get_task".into()), tool: Some(json!({ "id": "call-1", "input": { "q": text } })), ..Default::default() })
    }
    fn note(&self, thread: &str, text: &str) -> ChatMessage {
        self.add(thread, NewMessage { role: "system".into(), body_md: Some(text.into()), ..Default::default() })
    }
    /// `n` messages, yours and the Chief's in turn.
    fn fill(&self, thread: &str, n: usize) {
        for i in 0..n {
            if i % 2 == 0 { self.user(thread, &format!("message {i}")) } else { self.chief(thread, &format!("answer {i}")) };
        }
    }
    fn card(&self, title: &str, description: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: self.kade.clone(), title: title.into(), description_md: description.into(),
            ..Default::default() }).unwrap()
    }
    /// Archives a card the way the board does: to Done, then archived.
    fn archive(&self, card: &str) {
        let done: String = self.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name = 'Done'", [], |r| r.get(0))?)).unwrap();
        tasks::move_to(&self.db, &self.you, card, &done, "").unwrap();
        tasks::archive(&self.db, &self.you, card).unwrap();
    }
    /// One statement with the id `id` as ?1, as an edit by hand or an older Hersir would make it.
    fn exec(&self, sql: &str, id: &str) {
        self.db.write(None, |w| { w.conn().execute(sql, [id])?; Ok(()) }).unwrap();
    }
    fn find_in(&self, q: &str, scope: &str, project: Option<&str>, limit: Option<usize>) -> Value {
        serde_json::to_value(search::search(&self.db, q, scope, project, limit).unwrap()).unwrap()
    }
    fn find(&self, q: &str, scope: &str) -> Value {
        self.find_in(q, scope, None, None)
    }
    /// The ids of the messages `q` finds, newest first.
    fn found(&self, q: &str) -> Vec<String> {
        let r = self.find(q, "messages");
        r["groups"].as_array().unwrap().iter().flat_map(|g| g["hits"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap().to_string()))
            .collect()
    }
    fn around(&self, id: &str, limit: Option<usize>) -> MessagesPage {
        chat::messages_around(&self.db, &self.main, id, limit).unwrap()
    }
    fn count(&self, sql: &str) -> i64 {
        self.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }
    /// How many rows of the message index match `fts`, read from the index itself.
    fn raw(&self, fts: &str) -> i64 {
        self.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_search WHERE chat_search MATCH ?1", [fts], |r| r.get(0))?)).unwrap()
    }
    /// The index holds exactly the kept messages of yours and the Chief's that have text, and the cards that aren't archived.
    fn index_is_right(&self) {
        assert_eq!(self.count("SELECT count(*) FROM chat_search"),
                   self.count("SELECT count(*) FROM chat_messages WHERE role IN ('user', 'agent') AND deleted_at IS NULL AND body_md IS NOT NULL"),
                   "chat_search holds the kept messages of yours and the Chief's");
        let stray = self.count("SELECT count(*) FROM chat_search s WHERE NOT EXISTS (SELECT 1 FROM chat_messages m WHERE m.rowid = s.rowid
                                AND m.role IN ('user', 'agent') AND m.deleted_at IS NULL AND m.body_md IS NOT NULL)");
        assert_eq!(stray, 0, "no row of chat_search names a message that isn't one");
        assert_eq!(self.count("SELECT count(*) FROM task_search"), self.count("SELECT count(*) FROM tasks WHERE deleted_at IS NULL"),
                   "task_search holds the cards that aren't archived");
    }
}

fn ids_of(ms: &[ChatMessage]) -> Vec<String> {
    ms.iter().map(|m| m.id.clone()).collect()
}

fn js<T: serde::Serialize + ?Sized>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

/// The page is exactly `messages`' slice: every field, files and order.
fn same(page: &MessagesPage, whole: &[ChatMessage], range: std::ops::Range<usize>) {
    assert_eq!(ids_of(&page.messages), ids_of(&whole[range.clone()]));
    assert_eq!(js(&page.messages), js(&whole[range]));
}

/// The text of `snippet` from UTF-16 unit `a` to `b`, as JavaScript's `snippet.slice(a, b)`.
fn slice16(snippet: &str, [a, b]: [usize; 2]) -> String {
    String::from_utf16(&snippet.encode_utf16().collect::<Vec<u16>>()[a..b]).unwrap()
}

fn ranges(hit: &Value) -> Vec<[usize; 2]> {
    serde_json::from_value(hit["ranges"].clone()).unwrap()
}

fn scopes(r: &Value) -> Vec<String> {
    r["groups"].as_array().unwrap().iter().map(|g| g["scope"].as_str().unwrap().to_string()).collect()
}

// ---- 15,000 messages back ----

#[test]
fn a_word_from_a_message_15000_messages_back_is_found_in_under_100_ms_and_the_chat_opens_there_with_50_on_each_side() {
    const N: usize = 20_000;
    let at = N - 1 - 15_000;
    let s = setup();
    let start = ids::now_ms() - N as i64 * 60_000;
    // 20,000 messages of yours and the Chief's in the main chat, written in one go (the triggers index each)
    let written: Vec<String> = s.db.write(None, |w| {
        let c = w.conn();
        let mut st = c.prepare("INSERT INTO chat_messages(id, created_at, thread_id, role, author_actor_id, body_md) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
        let mut written = Vec::with_capacity(N);
        for i in 0..N {
            let id = ids::new_id();
            let (role, author) = if i % 2 == 0 { ("user", &s.you) } else { ("agent", &s.lead) };
            let body = if i == at { "Shall we move the zeppelinfabriek invoices to Kade?".to_string() }
                else { format!("Message {i}: the export of the invoices, the login page and the webhook of the portal.") };
            st.execute(rusqlite::params![id, start + i as i64 * 60_000, s.main, role, author, body])?;
            written.push(id);
        }
        Ok(written)
    }).unwrap();
    // the same word in a tool call and a note, newer: not found
    s.tool(&s.main, "zeppelinfabriek");
    s.note(&s.main, "zeppelinfabriek");
    s.index_is_right();

    let mut took = vec![];
    let mut r = Value::Null;
    for _ in 0..3 {
        let t = Instant::now();
        let found = search::search(&s.db, "zeppelin", "all", None, None).unwrap();
        took.push(t.elapsed());
        r = js(&found);
    }
    let best = *took.iter().min().unwrap();
    assert!(best < Duration::from_millis(100), "found in {took:?}");
    assert_eq!(r["messagesSearched"], N, "every message of yours and the Chief's, also those the chat hasn't loaded");
    assert_eq!(r["counts"], json!({ "messages": 1, "cards": 0, "pullRequests": 0, "files": 0 }));
    assert_eq!(scopes(&r), ["messages"]);
    let hit = &r["groups"][0]["hits"][0];
    assert_eq!((hit["kind"].as_str(), hit["id"].as_str(), hit["threadId"].as_str()), (Some("message"), Some(written[at].as_str()), Some(s.main.as_str())));
    assert_eq!((hit["earlier"].clone(), hit["role"].clone(), hit["authorName"].clone()), (json!(false), json!("agent"), json!("Team Lead")));
    assert_eq!(hit["createdAt"], start + at as i64 * 60_000);
    assert_eq!(hit["snippet"], "Shall we move the zeppelinfabriek invoices to Kade?");
    assert_eq!(ranges(hit), [[18, 33]], "the whole word the query starts");

    // the chat opens at the hit: it with the 50 written before it and the 50 after it
    let t = Instant::now();
    let page = s.around(&written[at], None);
    let opened = t.elapsed();
    assert_eq!(AROUND, 50);
    assert_eq!(ids_of(&page.messages), written[at - 50..=at + 50]);
    assert_eq!(page.messages[50].id, written[at]);
    assert!(page.has_earlier && page.has_later);
    assert!(opened < Duration::from_secs(1), "opened in {opened:?}");
    eprintln!("HT-27: found 15,000 messages back in {took:?}, the chat opened there in {opened:?}");
}

// ---- around ----

#[test]
fn around_gives_the_message_with_50_on_each_side_field_for_field_and_fewer_at_the_chats_ends() {
    let s = setup();
    s.fill(&s.main, 1000);
    let whole = chat::messages(&s.db, &s.main).unwrap();
    assert_eq!(whole.len(), 1000);
    let p = s.around(&whole[500].id, None);
    same(&p, &whole, 450..551);
    assert!(p.has_earlier && p.has_later);
    // the answer's names, as the window reads them
    let v = js(&p);
    for key in ["messages", "hasEarlier", "hasLater", "linkedCards", "held"] {
        assert!(v.get(key).is_some(), "{key}");
    }
    // the chat's ends: fewer on that side, and nothing more there
    let p = s.around(&whole[10].id, None);
    same(&p, &whole, 0..61);
    assert!(!p.has_earlier && p.has_later);
    let p = s.around(&whole[995].id, None);
    same(&p, &whole, 945..1000);
    assert!(p.has_earlier && !p.has_later);
    let p = s.around(&whole[50].id, None);
    same(&p, &whole, 0..101);
    assert!(!p.has_earlier, "exactly 50 before it: none earlier");
    let p = s.around(&whole[51].id, None);
    same(&p, &whole, 1..102);
    assert!(p.has_earlier);
    let p = s.around(&whole[0].id, None);
    same(&p, &whole, 0..51);
    assert!(!p.has_earlier && p.has_later);
    let p = s.around(&whole[999].id, None);
    same(&p, &whole, 949..1000);
    assert!(p.has_earlier && !p.has_later);
    // a limit per side: at least 1, at most 250
    same(&s.around(&whole[500].id, Some(5)), &whole, 495..506);
    same(&s.around(&whole[500].id, Some(1)), &whole, 499..502);
    same(&s.around(&whole[500].id, Some(0)), &whole, 499..502);
    assert_eq!(AROUND_MAX, 250);
    same(&s.around(&whole[500].id, Some(10_000)), &whole, 250..751);
    // a chat of one message
    let one = s.user(&s.earlier, "only this");
    let p = chat::messages_around(&s.db, &s.earlier, &one.id, None).unwrap();
    assert_eq!((ids_of(&p.messages), p.has_earlier, p.has_later), (vec![one.id.clone()], false, false));
}

#[test]
fn around_leaves_deleted_messages_out_opens_at_a_deleted_ones_place_and_refuses_another_chats_message() {
    let s = setup();
    s.fill(&s.main, 300);
    // the newest message links a card: a page opened far before it still has the chat's cards, as the newest page does
    s.chief(&s.main, "Made [KADE-1 - Export](hersir:task/KADE-1).");
    let whole = chat::messages(&s.db, &s.main).unwrap();
    let gone = [whole[149].id.clone(), whole[151].id.clone(), whole[200].id.clone(), whole[230].id.clone()];
    for id in &gone {
        s.exec("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", id);
    }
    let kept: Vec<ChatMessage> = whole.iter().filter(|m| !gone.contains(&m.id)).cloned().collect();
    // its neighbours deleted: still 50 on each side, without them
    let p = s.around(&whole[150].id, None);
    let i = kept.iter().position(|m| m.id == whole[150].id).unwrap();
    assert_eq!(ids_of(&p.messages), ids_of(&kept[i - 50..=i + 50]));
    assert!(!p.messages.iter().any(|m| gone.contains(&m.id)));
    // a deleted message: the chat opens at its place, without it
    let p = s.around(&whole[200].id, None);
    let before = kept.iter().position(|m| m.id == whole[199].id).unwrap();
    assert_eq!(ids_of(&p.messages), ids_of(&kept[before - 49..=before + 50]), "the 50 before its place and the 50 after it");
    assert!(p.has_earlier && p.has_later);
    // the chat's cards and holds, as its newest page has them
    let newest = chat::messages_page(&s.db, &s.main, None, None, None).unwrap();
    assert_eq!(newest.linked_cards, ["KADE-1"]);
    assert_eq!(p.linked_cards, newest.linked_cards);
    assert_eq!(js(&p.held), js(&newest.held));
    // refused: a message of another chat, an unknown one
    let elsewhere = s.user(&s.earlier, "in the earlier chat");
    assert!(matches!(chat::messages_around(&s.db, &s.main, &elsewhere.id, None), Err(Error::NotFound(_))));
    assert!(matches!(chat::messages_around(&s.db, &s.main, "no-such-message", None), Err(Error::NotFound(_))));
    assert!(matches!(chat::messages_around(&s.db, "no-such-chat", &elsewhere.id, None), Err(Error::NotFound(_))));
}

// ---- the index kept right ----

#[test]
fn writing_editing_and_deleting_a_message_keep_the_index_right() {
    let s = setup();
    // written: yours and the Chief's are found, newest first; a tool call and a note aren't in the index
    let mine = s.user(&s.main, "Where is the kiwiberry export?");
    let answer = s.chief(&s.earlier, "The kiwiberry export runs at night.");
    let tool = s.tool(&s.main, "kiwiberry");
    s.note(&s.main, "kiwiberry");
    assert_eq!(s.found("kiwiberry"), [answer.id.clone(), mine.id.clone()]);
    assert_eq!(s.raw("kiwiberry"), 2);
    s.index_is_right();
    let searched = s.find("x", "all")["messagesSearched"].as_i64().unwrap();
    assert_eq!(searched, 2);

    // edited: found by its new words only, also in the index itself
    s.exec("UPDATE chat_messages SET body_md = 'Where is the mangosteen export?' WHERE id = ?1", &mine.id);
    assert_eq!(s.found("kiwiberry"), [answer.id.clone()]);
    assert_eq!(s.found("mangosteen"), [mine.id.clone()]);
    assert_eq!(s.raw("kiwiberry"), 1, "its old words left the index");
    assert_eq!(s.found("export"), [answer.id.clone(), mine.id.clone()], "the words it kept still find it");
    let hit = &s.find("mangosteen", "messages")["groups"][0]["hits"][0];
    assert_eq!(hit["snippet"], "Where is the mangosteen export?", "the snippet is its new text");
    s.index_is_right();
    // edited to no text and back
    s.exec("UPDATE chat_messages SET body_md = NULL WHERE id = ?1", &mine.id);
    assert!(s.found("mangosteen").is_empty());
    s.index_is_right();
    s.exec("UPDATE chat_messages SET body_md = 'The mangosteen export again' WHERE id = ?1", &mine.id);
    assert_eq!(s.found("mangosteen"), [mine.id.clone()]);
    s.index_is_right();
    // a change to another column leaves it as it is
    s.exec("UPDATE chat_messages SET created_at = created_at + 1, meta_json = '{}' WHERE id = ?1", &mine.id);
    assert_eq!(s.found("mangosteen"), [mine.id.clone()]);
    s.index_is_right();

    // deleted (deleted_at): not found, not counted; brought back: found again
    s.exec("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", &answer.id);
    assert!(s.found("kiwiberry").is_empty());
    assert_eq!(s.raw("kiwiberry"), 0, "out of the index itself");
    assert_eq!(s.find("x", "all")["messagesSearched"], searched - 1);
    s.index_is_right();
    s.exec("UPDATE chat_messages SET deleted_at = NULL WHERE id = ?1", &answer.id);
    assert_eq!(s.found("kiwiberry"), [answer.id.clone()]);
    assert_eq!(s.find("x", "all")["messagesSearched"], searched);
    s.index_is_right();
    // its row removed
    s.exec("DELETE FROM chat_messages WHERE id = ?1", &answer.id);
    assert!(s.found("kiwiberry").is_empty());
    assert_eq!(s.raw("kiwiberry"), 0);
    s.index_is_right();

    // a message that becomes a tool call leaves the index; a tool call edited stays out of it
    s.exec("UPDATE chat_messages SET role = 'tool' WHERE id = ?1", &mine.id);
    assert!(s.found("mangosteen").is_empty());
    s.index_is_right();
    s.exec("UPDATE chat_messages SET body_md = 'papaya' WHERE id = ?1", &tool.id);
    assert!(s.found("papaya").is_empty());
    assert_eq!(s.raw("papaya"), 0);
    s.index_is_right();

    // a chat deleted: its messages are neither found nor counted
    let other = s.user(&s.earlier, "The durian plan");
    assert_eq!(s.found("durian"), [other.id.clone()]);
    let before = s.find("x", "all")["messagesSearched"].as_i64().unwrap();
    s.exec("UPDATE chat_threads SET deleted_at = 1 WHERE id = ?1", &s.earlier);
    assert!(s.found("durian").is_empty());
    assert_eq!(s.find("x", "all")["messagesSearched"], before - 1);
}

#[test]
fn writing_editing_giving_a_pull_request_and_archiving_a_card_keep_its_index_right() {
    let s = setup();
    let card = s.card("Export the invoices", "Send them to **Exact** each night.");
    s.index_is_right();
    let r = s.find("exact", "cards");
    let hit = &r["groups"][0]["hits"][0];
    assert_eq!((hit["kind"].as_str(), hit["id"].as_str(), hit["identifier"].as_str()), (Some("card"), Some(card.as_str()), Some("KADE-1")));
    assert_eq!(hit["snippet"], "Send them to Exact each night.", "the line of its description that matches, as plain text");
    assert_eq!(ranges(hit), [[13, 18]]);
    assert_eq!(s.find("kade-1", "cards")["counts"]["cards"], 1, "by its identifier");

    // edited: found by its new words only
    tasks::update(&s.db, &s.you, &card, TaskPatch { title: Some("Import the invoices".into()), description_md: Some("From Twinfield.".into()),
        ..Default::default() }).unwrap();
    assert_eq!(s.find("exact", "cards")["counts"]["cards"], 0);
    assert_eq!(s.find("export", "cards")["counts"]["cards"], 0);
    assert_eq!(s.find("twinfield", "cards")["counts"]["cards"], 1);
    let r = s.find("import", "cards");
    assert_eq!((r["groups"][0]["hits"][0]["snippet"].as_str(), ranges(&r["groups"][0]["hits"][0])), (Some("Import the invoices"), vec![[0, 6]]));
    s.index_is_right();

    // its pull request: found by its number, in the pull requests' group only
    s.exec("UPDATE tasks SET pr_url = 'https://github.com/acme/kade/pull/212', branch = 'hersir/kade-1' WHERE id = ?1", &card);
    let r = s.find("212", "all");
    assert_eq!(r["counts"], json!({ "messages": 0, "cards": 0, "pullRequests": 1, "files": 0 }));
    let pr = &r["groups"][0]["hits"][0];
    assert_eq!((pr["kind"].as_str(), pr["taskId"].as_str(), pr["number"].as_i64(), pr["branch"].as_str()),
               (Some("pull_request"), Some(card.as_str()), Some(212), Some("hersir/kade-1")));
    assert_eq!(pr["snippet"], "Import the invoices");
    assert_eq!(s.find("import", "all")["counts"]["pullRequests"], 1, "and by its card's title");
    s.exec("UPDATE tasks SET pr_url = 'https://bitbucket.org/acme/kade/pull-requests/7/' WHERE id = ?1", &card);
    assert_eq!(s.find("212", "all")["counts"]["pullRequests"], 0);
    assert_eq!(s.find("7", "pull_requests")["groups"][0]["hits"][0]["number"], 7);
    s.index_is_right();

    // archived: out of the index
    s.archive(&card);
    assert_eq!(s.find("twinfield", "all")["counts"], json!({ "messages": 0, "cards": 0, "pullRequests": 0, "files": 0 }));
    s.index_is_right();
}

// ---- migration 0030 ----

fn version(c: &Connection) -> i64 {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
}

fn backups(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir.join("backups")).map(|d| d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
}

#[test]
fn a_schema_29_database_gets_both_indexes_filled_once_from_what_is_there() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0030 is HT-27's");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let (mine, answer, tool, gone, earlier, older, card, archived) = {
        let s = on(Db::open(&path).unwrap());
        let mine = s.user(&s.main, "Look at [KADE-1 - Export](hersir:task/KADE-1) and the guava plan");
        let answer = s.chief(&s.main, "The guava plan is in [Kade](gizai:project/KADE).");
        let tool = s.tool(&s.main, "guava");
        s.note(&s.main, "guava");
        let gone = s.chief(&s.main, "guava, deleted");
        s.exec("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", &gone.id);
        let earlier = s.user(&s.earlier, "The guava export of last year");
        let card = s.card("Guava export", "Each night.");
        s.exec("UPDATE tasks SET pr_url = 'https://github.com/acme/kade/pull/31' WHERE id = ?1", &card);
        let archived = s.card("Guava import", "Old.");
        s.archive(&archived);
        // one more message, edited later by the older Hersir
        let older = s.user(&s.main, "a message the older Hersir edits");
        (mine, answer, tool, gone, earlier, older, card, archived)
    };
    // three steps back (HT-22's 0032, HT-44's 0031, then 0030), to the database HT-11's Hersir leaves (schema 29), which goes on writing and editing without the index
    let c = Connection::open(&path).unwrap();
    c.execute_batch(&format!("{UNDO_0035} {UNDO_0034} {UNDO_0033} {UNDO_0032} {UNDO_0031} {UNDO_0030} PRAGMA user_version = 29;")).unwrap();
    assert_eq!(c.query_row("SELECT count(*) FROM sqlite_master WHERE name LIKE '%_search%'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    let main: String = c.query_row("SELECT thread_id FROM chat_messages WHERE id = ?1", [&mine.id], |r| r.get(0)).unwrap();
    let you: String = c.query_row("SELECT author_actor_id FROM chat_messages WHERE id = ?1", [&mine.id], |r| r.get(0)).unwrap();
    let late = ids::new_id();
    c.execute("INSERT INTO chat_messages(id, created_at, thread_id, role, author_actor_id, body_md) VALUES (?1, ?2, ?3, 'user', ?4, 'The guava sorbet')",
              rusqlite::params![late, ids::now_ms(), main, you]).unwrap();
    c.execute("UPDATE chat_messages SET body_md = 'The older Hersir made this the guava list' WHERE id = ?1", [&older.id]).unwrap();
    drop(c);

    let db = Db::open(&path).unwrap();
    assert_eq!(db.read(|c| Ok(version(c))).unwrap(), 35);
    let names = backups(dir.path());
    assert!(names.len() == 1 && names[0].starts_with("hersir-before-v35-"), "{names:?}");
    assert_eq!(version(&Connection::open(dir.path().join("backups").join(&names[0])).unwrap()), 29, "the backup is the schema 29 database");
    let r = js(&search::search(&db, "guava", "all", None, None).unwrap());
    let hits: Vec<&str> = r["groups"][0]["hits"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap()).collect();
    assert_eq!(hits, [late.as_str(), older.id.as_str(), earlier.id.as_str(), answer.id.as_str(), mine.id.as_str()],
               "every kept message of yours and the Chief's, newest first; not the tool call, the note or the deleted one");
    assert!(!hits.contains(&tool.id.as_str()) && !hits.contains(&gone.id.as_str()));
    assert_eq!(r["counts"], json!({ "messages": 5, "cards": 1, "pullRequests": 1, "files": 0 }));
    assert_eq!(r["groups"][1]["hits"][0]["id"], card.as_str());
    assert_eq!(r["groups"][2]["hits"][0]["number"], 31);
    assert_ne!(r["groups"][1]["hits"][0]["id"], archived.as_str());
    assert_eq!(r["messagesSearched"], 5);
    for word in ["task", "project", "gizai"] {
        let none = js(&search::search(&db, word, "messages", None, None).unwrap());
        assert_eq!(none["counts"]["messages"], 0, "links' schemes are taken out of what is filled too: {word}");
    }
    let (in_messages, in_cards) = db.read(|c| Ok((c.query_row("SELECT count(*) FROM chat_search", [], |r| r.get::<_, i64>(0))?,
                                                  c.query_row("SELECT count(*) FROM task_search", [], |r| r.get::<_, i64>(0))?))).unwrap();
    assert_eq!((in_messages, in_cards), (5, 1));
    // written after the upgrade: kept by the triggers again
    let s2 = chat::add_message(&db, NewMessage { thread_id: main.clone(), role: "user".into(), author_id: Some(you.clone()),
        body_md: Some("guava once more".into()), ..Default::default() }).unwrap();
    assert_eq!(js(&search::search(&db, "guava", "messages", None, None).unwrap())["groups"][0]["hits"][0]["id"], s2.id.as_str());
    drop(db);

    // a second open fills nothing again and makes no backup
    let db = Db::open(&path).unwrap();
    let again = db.read(|c| Ok((version(c), c.query_row("SELECT count(*) FROM chat_search", [], |r| r.get::<_, i64>(0))?,
                                c.query_row("SELECT count(*) FROM task_search", [], |r| r.get::<_, i64>(0))?))).unwrap();
    assert_eq!(again, (35, 6, 1));
    assert_eq!(backups(dir.path()).len(), 1, "no new backup");
}

// ---- what a search finds ----

#[test]
fn a_search_gives_its_groups_in_order_with_counts_and_marks_the_messages_of_an_earlier_chat() {
    let s = setup();
    let data = tempfile::tempdir().unwrap();
    let card = s.card("Webhook for invoices", "Retry the webhook three times.");
    s.exec("UPDATE tasks SET pr_url = 'https://github.com/acme/kade/pull/7' WHERE id = ?1", &card);
    let old = s.user(&s.earlier, "The webhook failed again");
    let new = s.chief(&s.main, "I fixed the webhook in [KADE-1 - Webhook for invoices](hersir:task/KADE-1).");
    let blob = files::store_bytes(&data.path().join("data"), "webhook-log.txt", b"200 OK").unwrap();
    let with_file = s.add(&s.main, NewMessage { role: "user".into(), author_id: Some(s.you.clone()), body_md: Some("Here is the log".into()),
        files: vec![blob], ..Default::default() });

    let r = s.find("webh", "all");
    assert_eq!((r["query"].as_str(), r["scope"].as_str(), r["projectId"].clone()), (Some("webh"), Some("all"), Value::Null));
    assert_eq!(scopes(&r), ["messages", "cards", "pull_requests", "files"]);
    assert_eq!(r["counts"], json!({ "messages": 2, "cards": 1, "pullRequests": 1, "files": 1 }));
    let msgs = r["groups"][0]["hits"].as_array().unwrap();
    assert_eq!(r["groups"][0]["total"], 2);
    assert_eq!(msgs.iter().map(|h| h["id"].as_str().unwrap()).collect::<Vec<_>>(), [new.id.as_str(), old.id.as_str()], "newest first");
    assert_eq!((msgs[0]["earlier"].clone(), msgs[0]["role"].clone(), msgs[0]["threadId"].as_str()), (json!(false), json!("agent"), Some(s.main.as_str())));
    assert_eq!((msgs[1]["earlier"].clone(), msgs[1]["role"].clone(), msgs[1]["threadTitle"].as_str(), msgs[1]["authorName"].as_str()),
               (json!(true), json!("user"), Some("Export plans"), Some("Jeffrey")));
    assert_eq!(msgs[0]["snippet"], "I fixed the webhook in KADE-1 - Webhook for invoices.", "the link as its text");
    assert_eq!(ranges(&msgs[0]), [[12, 19], [32, 39]]);
    for range in ranges(&msgs[0]) {
        assert!(slice16(msgs[0]["snippet"].as_str().unwrap(), range).to_lowercase().starts_with("webh"));
    }
    let c = &r["groups"][1]["hits"][0];
    assert_eq!((c["kind"].as_str(), c["identifier"].as_str(), c["title"].as_str(), c["projectId"].as_str()),
               (Some("card"), Some("KADE-1"), Some("Webhook for invoices"), Some(s.kade.as_str())));
    assert_eq!((c["snippet"].as_str(), ranges(c)), (Some("Webhook for invoices"), vec![[0, 7]]), "the title when it matches");
    let pr = &r["groups"][2]["hits"][0];
    assert_eq!((pr["kind"].as_str(), pr["number"].as_i64(), pr["url"].as_str(), pr["state"].clone()),
               (Some("pull_request"), Some(7), Some("https://github.com/acme/kade/pull/7"), Value::Null));
    let f = &r["groups"][3]["hits"][0];
    assert_eq!((f["kind"].as_str(), f["name"].as_str(), f["ownerType"].as_str(), f["messageId"].as_str(), f["threadId"].as_str(), f["earlier"].clone()),
               (Some("file"), Some("webhook-log.txt"), Some("chat_message"), Some(with_file.id.as_str()), Some(s.main.as_str()), json!(false)));
    assert_eq!((f["snippet"].as_str(), ranges(f)), (Some("webhook-log.txt"), vec![[0, 7]]));

    // a scope shows its own group; the counts stay those of every group
    for (scope, group) in [("messages", "messages"), ("cards", "cards"), ("pull_requests", "pull_requests"), ("files", "files")] {
        let r = s.find("webh", scope);
        assert_eq!((r["scope"].as_str(), scopes(&r)), (Some(scope), vec![group.to_string()]));
        assert_eq!(r["counts"], json!({ "messages": 2, "cards": 1, "pullRequests": 1, "files": 1 }), "{scope}");
    }
    assert_eq!(s.find("webh", "")["scope"], "all", "empty is all");
    // a limit per group, with the group's total
    let r = s.find_in("webh", "messages", None, Some(1));
    assert_eq!((r["groups"][0]["total"].as_i64(), r["groups"][0]["hits"].as_array().unwrap().len()), (Some(2), 1));
    // a project: its cards, their pull requests, and the messages that link it or one of its cards
    let r = s.find_in("webh", "all", Some(&s.kade), None);
    assert_eq!(r["projectId"], s.kade.as_str());
    assert_eq!(r["counts"], json!({ "messages": 1, "cards": 1, "pullRequests": 1, "files": 0 }));
    assert_eq!(r["groups"][0]["hits"][0]["id"], new.id.as_str());
    let other = projects::create(&s.db, &s.you, ProjectInput { name: "Other".into(), key: "OTH".into(), ..Default::default() }).unwrap();
    assert_eq!(s.find_in("webh", "all", Some(&other), None)["counts"], json!({ "messages": 0, "cards": 0, "pullRequests": 0, "files": 0 }));
    // a deleted message's file isn't found
    s.exec("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", &with_file.id);
    assert_eq!(s.find("webh", "files")["counts"]["files"], 0);

    // refused: an unknown scope or project
    assert!(matches!(search::search(&s.db, "webh", "everything", None, None), Err(Error::Invalid(_))));
    assert!(matches!(search::search(&s.db, "webh", "all", Some("no-such-project"), None), Err(Error::NotFound(_))));
    // nothing to search for: no groups, no counts, but how many messages there are
    for q in ["", "   ", "--", "\"\""] {
        let r = s.find(q, "all");
        assert_eq!((r["groups"].clone(), r["counts"].clone()), (json!([]), json!({ "messages": 0, "cards": 0, "pullRequests": 0, "files": 0 })), "{q:?}");
        assert_eq!(r["messagesSearched"], 2);
    }
}

#[test]
fn each_word_must_start_a_word_signs_and_quotes_join_words_and_case_and_accents_dont_count() {
    let s = setup();
    let a = s.user(&s.main, "The webhook for API-41 is ready");
    let b = s.user(&s.main, "API work, see ticket 41");
    let c = s.chief(&s.main, "Café Zürich opens at nine");
    let d = s.chief(&s.main, "a plan for apples");
    let e = s.user(&s.main, "Look at [GA-12 - Fix the login](hersir:task/GA-12) and [Kade](gizai:project/KADE)");
    let id = |m: &ChatMessage| m.id.clone();
    // the start of a word, in any case
    assert_eq!(s.found("webh"), [id(&a)]);
    assert_eq!(s.found("WEBHOOK"), [id(&a)]);
    assert!(s.found("hook").is_empty(), "not inside a word");
    // every word, in any order
    assert_eq!(s.found("ready webhook"), [id(&a)]);
    assert!(s.found("webhook apples").is_empty());
    // words joined by a sign go together; apart they may be anywhere
    assert_eq!(s.found("API-41"), [id(&a)]);
    assert_eq!(s.found("api 41"), [id(&b), id(&a)]);
    // a phrase in quotes: those words in that order, whole
    assert_eq!(s.found("\"is ready\""), [id(&a)]);
    assert!(s.found("\"ready is\"").is_empty());
    assert!(s.found("\"read\"").is_empty(), "in quotes a word is whole");
    // accents don't count, and the ranges cover the words as written
    assert_eq!(s.found("cafe zurich"), [id(&c)]);
    let hit = &s.find("cafe zurich", "messages")["groups"][0]["hits"][0];
    assert_eq!(ranges(hit), [[0, 4], [5, 11]]);
    assert_eq!(slice16(hit["snippet"].as_str().unwrap(), [5, 11]), "Zürich");
    assert_eq!(s.found("CAFÉ"), [id(&c)]);
    // a lone letter finds only itself; two letters start words
    assert_eq!(s.found("a"), [id(&d)]);
    assert_eq!(s.found("ap"), [id(&d), id(&b), id(&a)]);
    // links: their text and target's identifier are found, their scheme and kind aren't
    for word in ["hersir", "gizai", "task", "project"] {
        assert!(s.found(word).is_empty(), "{word}");
    }
    assert_eq!(s.found("GA-12"), [id(&e)]);
    assert_eq!(s.found("kade"), [id(&e)]);
    let hit = &s.find("login", "messages")["groups"][0]["hits"][0];
    assert_eq!(hit["snippet"], "Look at GA-12 - Fix the login and Kade");
    assert_eq!(ranges(hit), [[24, 29]]);
}

#[test]
fn a_snippet_is_one_plain_line_of_at_most_160_characters_with_its_ranges_in_utf16() {
    let s = setup();
    // a long line: cut around the match, with … where it was cut
    s.user(&s.main, &format!("{}the needle is here {}", "word ".repeat(100), "tail ".repeat(100)));
    let hit = s.find("needle", "messages")["groups"][0]["hits"][0].clone();
    let snippet = hit["snippet"].as_str().unwrap();
    assert!(snippet.starts_with('…') && snippet.ends_with('…'), "{snippet}");
    assert!(snippet.chars().count() <= search::SNIPPET_MAX + 2, "{} characters", snippet.chars().count());
    assert_eq!(search::SNIPPET_MAX, 160);
    let r = ranges(&hit);
    assert_eq!(r.len(), 1);
    assert_eq!(slice16(snippet, r[0]), "needle");
    // characters of two UTF-16 units before the match
    s.user(&s.main, "🎉 Party for the jackfruit team");
    let hit = s.find("jackfruit", "messages")["groups"][0]["hits"][0].clone();
    assert_eq!(ranges(&hit), [[17, 26]]);
    assert_eq!(slice16(hit["snippet"].as_str().unwrap(), [17, 26]), "jackfruit");
    // Markdown over lines: the first line that matches, without its marks
    s.chief(&s.main, "# Plan\n\n- first **step**\n- the `rambutan` step\n\n```\ncode\n```");
    let hit = s.find("rambutan", "messages")["groups"][0]["hits"][0].clone();
    assert_eq!((hit["snippet"].as_str(), ranges(&hit)), (Some("the rambutan step"), vec![[4, 12]]));
}
