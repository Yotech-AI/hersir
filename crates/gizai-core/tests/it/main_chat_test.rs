// HT-6 QA: the one chat you write in (`main_thread`), kept under the setting `main_chat`. The first time it is the chat with
// your newest message, sent or waiting in the queue; never one the Chief started, one of the Chief in the terminal (HT-4: none of
// your messages is in one) or a deleted one, and a message Claude Desktop sent doesn't count (HT-8: also in the chat From Claude Desktop it wrote in before, which is
// one like any other when you wrote in it yourself). With none it is made once, also by two calls at the same time. Once kept it stays that chat: after a restart, a rename and a newer message
// elsewhere.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use gizai_core::chat::{self, NewMessage};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{seed, settings, team};

struct T {
    db: Db,
    you: String,
    lead: String,
    path: PathBuf,
    _dir: tempfile::TempDir,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let db = Db::open(&path).unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    T { db, you: s.you_id, lead, path, _dir: dir }
}

impl T {
    /// A chat of yours, with no message in it.
    fn chat(&self, title: &str) -> String {
        chat::create_thread(&self.db, &self.you, &self.lead, title).unwrap()
    }
    /// A message in `thread`, `at` on the clock.
    fn message(&self, thread: &str, role: &str, at: i64, meta: Option<serde_json::Value>) -> String {
        let author = if role == "user" { &self.you } else { &self.lead };
        let m = chat::add_message(&self.db, NewMessage { thread_id: thread.into(), role: role.into(), author_id: Some(author.clone()),
            body_md: Some("Hello".into()), meta, ..Default::default() }).unwrap();
        self.sql("UPDATE chat_messages SET created_at = ?2 WHERE id = ?1", &m.id, at);
        m.id
    }
    /// A message of yours in `thread`, sent at `at`.
    fn wrote(&self, thread: &str, at: i64) -> String {
        self.message(thread, "user", at, None)
    }
    /// A message of yours that waits in `thread`'s queue since `at`.
    fn queued(&self, thread: &str, at: i64, meta: Option<serde_json::Value>) {
        let q = chat::enqueue_with_meta(&self.db, &self.you, thread, "Waits", &[], meta.as_ref()).unwrap();
        self.sql("UPDATE chat_queue SET created_at = ?2 WHERE id = ?1", &q.id, at);
    }
    fn sql(&self, sql: &str, id: &str, at: i64) {
        self.db.write(None, |w| { assert_eq!(w.conn().execute(sql, rusqlite::params![id, at])?, 1, "{sql}"); Ok(()) }).unwrap();
    }
    /// The chat From Claude Desktop that a Hersir from before HT-8 made, with a message Claude Desktop sent in it at `at`.
    fn from_claude_desktop(&self, at: i64) -> String {
        let id = self.chat("From Claude Desktop");
        settings::set(&self.db, "claude_desktop_chat", &id).unwrap();
        self.message(&id, "user", at, Some(chat::desktop_meta()));
        id
    }
    fn delete(&self, thread: &str) {
        self.sql("UPDATE chat_threads SET deleted_at = ?2 WHERE id = ?1", thread, 1);
    }
    fn main(&self) -> (String, bool) {
        chat::main_thread(&self.db, &self.you, &self.lead).unwrap()
    }
    fn kept(&self) -> Option<String> {
        kept(&self.db)
    }
    fn chats(&self) -> usize {
        chat::list_threads(&self.db).unwrap().len()
    }
}

fn kept(db: &Db) -> Option<String> {
    settings::get(db, "main_chat").unwrap()
}

fn reopened(path: &Path) -> Db {
    Db::open(path).unwrap()
}

#[test]
fn with_no_chat_it_is_made_once_and_stays_the_same_one_after_a_restart_also_with_a_name_you_gave_it() {
    let t = setup();
    assert_eq!(chat::main_thread_id(&t.db).unwrap(), None, "none yet, and asking makes none");
    assert_eq!((t.chats(), t.kept()), (0, None));
    let (id, is_new) = t.main();
    assert!(is_new);
    assert_eq!(t.kept().as_deref(), Some(id.as_str()), "kept under the setting main_chat");
    let th = chat::get_thread(&t.db, &id).unwrap();
    assert_eq!((th.title.as_str(), th.agent_id.as_str(), th.created_by.as_deref(), th.kind.as_deref()),
               ("Chat with the Chief", t.lead.as_str(), Some(t.you.as_str()), None), "a chat of yours with the Chief");
    assert_eq!(t.main(), (id.clone(), false));
    // a name you gave it in a Hersir from before HT-9, which still had Rename
    t.db.write(None, |w| { w.conn().execute("UPDATE chat_threads SET title = 'My chat' WHERE id = ?1", [&id])?; Ok(()) }).unwrap();
    assert_eq!(t.main(), (id.clone(), false));

    // Hersir starts again on the same data
    let T { db, path, you, lead, _dir } = t;
    drop(db);
    let db = reopened(&path);
    assert_eq!(chat::main_thread(&db, &you, &lead).unwrap(), (id.clone(), false));
    assert_eq!(chat::get_thread(&db, &id).unwrap().title, "My chat", "your name for it stays");
    assert_eq!(chat::list_threads(&db).unwrap().len(), 1);
}

#[test]
fn two_calls_at_the_same_time_make_one_chat() {
    let t = setup();
    let (db, start) = (Arc::new(reopened(&t.path)), Arc::new(Barrier::new(8)));
    let calls: Vec<_> = (0..8).map(|_| {
        let (db, start, you, lead) = (db.clone(), start.clone(), t.you.clone(), t.lead.clone());
        std::thread::spawn(move || {
            start.wait();
            chat::main_thread(&db, &you, &lead).unwrap()
        })
    }).collect();
    let got: Vec<(String, bool)> = calls.into_iter().map(|h| h.join().unwrap()).collect();
    assert!(got.iter().all(|(id, _)| *id == got[0].0), "{got:?}");
    assert_eq!(got.iter().filter(|(_, is_new)| *is_new).count(), 1, "{got:?}");
    assert_eq!(t.chats(), 1);
}

#[test]
fn the_first_time_it_is_the_chat_with_your_newest_message_sent_or_queued_not_the_newest_chat_or_answer() {
    let t = setup();
    let (a, b, c) = (t.chat("A"), t.chat("B"), t.chat("C"));
    t.wrote(&b, 1_000);
    t.wrote(&a, 2_000);
    t.wrote(&b, 3_000);
    // newer, but not yours: an answer, a tool's and Hersir's note; and a newer chat you wrote nothing in
    t.message(&a, "agent", 9_000, None);
    t.message(&a, "system", 9_001, None);
    t.message(&c, "agent", 9_002, None);
    assert_eq!(chat::main_thread_id(&t.db).unwrap().as_deref(), Some(b.as_str()));
    assert_eq!(t.kept(), None, "only looked at");
    // one that waits in the queue is one you wrote, also there
    t.queued(&a, 4_000, None);
    assert_eq!(chat::main_thread_id(&t.db).unwrap().as_deref(), Some(a.as_str()));
    // a message that was deleted doesn't count
    let gone = t.wrote(&c, 8_000);
    t.sql("UPDATE chat_messages SET deleted_at = ?2 WHERE id = ?1", &gone, 1);
    assert_eq!(t.main(), (a.clone(), false));
    assert_eq!(t.kept().as_deref(), Some(a.as_str()));
    assert_eq!(chat::get_thread(&t.db, &a).unwrap().title, "A", "a chat you had keeps its name");
    assert_eq!(t.chats(), 3, "none made");
}

#[test]
fn chats_the_chief_started_claude_desktops_the_terminals_and_deleted_ones_are_never_it() {
    let t = setup();
    let mine = t.chat("Mine");
    t.wrote(&mine, 1_000);
    let mut at = 2_000;
    let mut newer = |thread: &str| { at += 1; t.wrote(thread, at); };
    // each has a newer message of yours
    for kind in ["question", "approval"] {
        let (id, _) = chat::start_lead_chat(&t.db, &t.lead, kind, kind, &[], "CSV or JSON?", None).unwrap();
        newer(&id);
    }
    t.from_claude_desktop(8_000);
    // HT-4: the chats of the Chief in a terminal, as a Hersir from before left them: nobody could send there, so they hold
    // the Chief's answers and none of your messages, however new
    let terminal = t.chat("Chief in the terminal");
    let named = t.chat("Chief in the terminal · DSO");
    settings::set(&t.db, "chief_terminal_chat", &terminal).unwrap();
    settings::set(&t.db, "chief_terminal_chats", &serde_json::json!({"dso": named})).unwrap();
    t.message(&terminal, "agent", 9_500, None);
    t.message(&named, "agent", 9_501, None);
    let deleted = t.chat("Deleted");
    newer(&deleted);
    t.delete(&deleted);
    // Claude Desktop wrote in another chat of yours, sent and queued: you didn't
    let other = t.chat("Other");
    t.message(&other, "user", 9_000, Some(chat::desktop_meta()));
    t.queued(&other, 9_001, Some(chat::desktop_meta()));
    assert_eq!(chat::main_thread_id(&t.db).unwrap().as_deref(), Some(mine.as_str()));
    let before = t.chats();

    // a note in your message's details is still yours
    t.message(&other, "user", 9_002, Some(serde_json::json!({"from": "somewhere else"})));
    assert_eq!(chat::main_thread_id(&t.db).unwrap().as_deref(), Some(other.as_str()));
    assert_eq!(t.main(), (other, false));
    assert_eq!(t.chats(), before, "none made");
}

#[test]
fn with_only_chats_you_cant_write_in_one_is_made() {
    let t = setup();
    let desktop = t.from_claude_desktop(1_000);
    let (question, _) = chat::start_lead_chat(&t.db, &t.lead, "Question", "question", &[], "CSV or JSON?", None).unwrap();
    t.wrote(&question, 2_000);
    let empty = t.chat("Never written in");
    let (id, is_new) = t.main();
    assert!(is_new && ![&desktop, &question, &empty].contains(&&id), "{id}");
    assert_eq!(chat::get_thread(&t.db, &id).unwrap().title, chat::WITH_THE_CHIEF);
}

#[test]
fn once_kept_it_stays_it_also_when_another_chat_gets_a_newer_message_until_it_is_deleted() {
    let t = setup();
    let (a, b) = (t.chat("A"), t.chat("B"));
    t.wrote(&a, 1_000);
    assert_eq!(t.main(), (a.clone(), false));
    t.wrote(&b, 2_000);
    assert_eq!(t.main(), (a.clone(), false));
    assert_eq!(chat::main_thread_id(&t.db).unwrap().as_deref(), Some(a.as_str()));
    // deleted: the one you wrote in last, of those left
    t.delete(&a);
    assert_eq!(t.main(), (b.clone(), false));
    assert_eq!(t.kept().as_deref(), Some(b.as_str()));
    // and with none left, a new one
    t.delete(&b);
    let (c, is_new) = t.main();
    assert!(is_new && c != a && c != b);
    assert_eq!(t.main(), (c, false));
}

#[test]
fn the_chat_from_claude_desktop_from_before_is_it_only_when_you_wrote_there_last_yourself() {
    let t = setup();
    let mine = t.chat("Mine");
    t.wrote(&mine, 2_000);
    let desktop = t.from_claude_desktop(9_000);
    // you wrote there too, but before you wrote in your own chat
    t.wrote(&desktop, 1_000);
    assert_eq!(chat::main_thread_id(&t.db).unwrap().as_deref(), Some(mine.as_str()));
    // and after it: that is the chat you wrote in last, as any chat of yours
    t.wrote(&desktop, 3_000);
    assert_eq!(t.main(), (desktop.clone(), false));
    assert_eq!(chat::get_thread(&t.db, &desktop).unwrap().title, "From Claude Desktop", "with its own name");
    assert_eq!(t.chats(), 2, "none made");
}
