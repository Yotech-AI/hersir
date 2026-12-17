// HT-4 QA: Hersir has no Chief in a terminal any more. `chat::delete_terminal_settings` deletes the three settings it kept
// (`chief_terminal_chat`, `chief_terminal_chats`, `chief_terminal_marks`) once per database and marks that it did
// (`terminal_chief_deleted`, with when and how many). The next call deletes nothing. A snapshot from before brings the
// settings back without the mark, so they go again. Other settings stay, and so do the chats of the Chief in a terminal and
// their messages, as earlier chats to read.
use gizai_core::chat::{self, NewMessage};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{seed, settings, team};
use serde_json::{Value, json};

struct T {
    db: Db,
    you: String,
    lead: String,
    path: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let db = Db::open(&path).unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    T { db, you: s.you_id, lead, path, _dir: dir }
}

impl T {
    /// The settings and chats of the Chief in a terminal as a Hersir from before left them: its default session's chat and a
    /// named one's, each with an answer of the Chief's, and a session marked as having used a tool from outside Hersir.
    fn terminal_left(&self) -> (String, String) {
        let default = chat::create_thread(&self.db, &self.you, &self.lead, "Chief in the terminal").unwrap();
        let named = chat::create_thread(&self.db, &self.you, &self.lead, "Chief in the terminal · DSO").unwrap();
        for (id, text) in [(&default, "Done in the terminal"), (&named, "Done for DSO")] {
            chat::add_message(&self.db, NewMessage { thread_id: id.clone(), role: "agent".into(), author_id: Some(self.lead.clone()),
                body_md: Some(text.into()), ..Default::default() }).unwrap();
        }
        settings::set(&self.db, "chief_terminal_chat", &default).unwrap();
        settings::set(&self.db, "chief_terminal_chats", &json!({"dso": named})).unwrap();
        settings::set(&self.db, "chief_terminal_marks", &json!({"session-1": "WebFetch"})).unwrap();
        (default, named)
    }
    fn has(&self, key: &str) -> bool {
        settings::get::<Value>(&self.db, key).unwrap().is_some()
    }
    fn mark(&self) -> Option<Value> {
        settings::get::<Value>(&self.db, chat::TERMINAL_SETTINGS_DELETED).unwrap()
    }
}

#[test]
fn the_three_settings_and_their_mark_have_these_names() {
    assert_eq!(chat::TERMINAL_SETTINGS, ["chief_terminal_chat", "chief_terminal_chats", "chief_terminal_marks"]);
    assert_eq!(chat::TERMINAL_SETTINGS_DELETED, "terminal_chief_deleted");
}

#[test]
fn the_first_time_its_settings_go_and_the_mark_says_how_many_other_settings_and_its_chats_stay() {
    let t = setup();
    let (default, named) = t.terminal_left();
    settings::set(&t.db, "main_chat", &"some-chat").unwrap();
    settings::set(&t.db, "chief_terminal_other", &true).unwrap();
    let before = gizai_core::ids::now_ms();
    assert_eq!(chat::delete_terminal_settings(&t.db).unwrap(), 3);
    for key in chat::TERMINAL_SETTINGS {
        assert!(!t.has(key), "{key} is gone");
    }
    let mark = t.mark().expect("the mark is set");
    assert_eq!(mark["deleted"], 3, "{mark}");
    assert!(mark["at"].as_i64().is_some_and(|at| at >= before), "{mark}");
    assert_eq!(settings::get::<String>(&t.db, "main_chat").unwrap().as_deref(), Some("some-chat"), "other settings stay");
    assert!(t.has("chief_terminal_other"), "only the three named settings go");
    // its chats stay to read, with their titles and messages
    for (id, title, text) in [(&default, "Chief in the terminal", "Done in the terminal"), (&named, "Chief in the terminal · DSO", "Done for DSO")] {
        let th = chat::get_thread(&t.db, id).unwrap();
        assert_eq!(th.title, title);
        let msgs = chat::messages(&t.db, id).unwrap();
        assert_eq!(msgs.iter().filter_map(|m| m.body_md.as_deref()).collect::<Vec<_>>(), [text], "{title}");
    }
    assert!(chat::list_threads(&t.db).unwrap().iter().any(|th| th.id == default), "listed as a chat");
}

#[test]
fn the_next_time_it_deletes_nothing_and_keeps_the_first_mark() {
    let t = setup();
    t.terminal_left();
    assert_eq!(chat::delete_terminal_settings(&t.db).unwrap(), 3);
    let first = t.mark();
    // a setting with one of those names written since isn't touched again: it ran once on this database
    settings::set(&t.db, "chief_terminal_chat", &"written-since").unwrap();
    assert_eq!(chat::delete_terminal_settings(&t.db).unwrap(), 0);
    assert_eq!(t.mark(), first, "the mark of the first time stays");
    assert!(t.has("chief_terminal_chat"));
    // after a restart on the same data too
    let T { db, path, _dir, .. } = t;
    drop(db);
    let db = Db::open(&path).unwrap();
    assert_eq!(chat::delete_terminal_settings(&db).unwrap(), 0);
}

#[test]
fn with_none_of_its_settings_it_deletes_nothing_and_still_sets_the_mark() {
    let t = setup();
    assert_eq!(chat::delete_terminal_settings(&t.db).unwrap(), 0);
    assert_eq!(t.mark().expect("the mark is set")["deleted"], 0);
    assert_eq!(chat::delete_terminal_settings(&t.db).unwrap(), 0);
}

#[test]
fn a_snapshot_from_before_brings_the_settings_back_without_the_mark_and_they_go_again() {
    let t = setup();
    t.terminal_left();
    // the snapshot: a copy of the database before the first start without the Chief in a terminal
    let snapshot = t.path.with_file_name("snapshot.db");
    rusqlite::Connection::open(&t.path).unwrap().execute("VACUUM INTO ?1", [snapshot.to_str().unwrap()]).unwrap();
    assert_eq!(chat::delete_terminal_settings(&t.db).unwrap(), 3);
    // restored: Hersir opens the snapshot's data (opened where it lies, so no file is copied over an open one on Windows)
    let T { db, _dir, .. } = t;
    drop(db);
    let db = Db::open(&snapshot).unwrap();
    assert!(settings::get::<Value>(&db, chat::TERMINAL_SETTINGS_DELETED).unwrap().is_none(), "the snapshot has no mark");
    assert_eq!(chat::delete_terminal_settings(&db).unwrap(), 3, "they go again");
    for key in chat::TERMINAL_SETTINGS {
        assert!(settings::get::<Value>(&db, key).unwrap().is_none(), "{key}");
    }
    assert_eq!(chat::delete_terminal_settings(&db).unwrap(), 0);
}
