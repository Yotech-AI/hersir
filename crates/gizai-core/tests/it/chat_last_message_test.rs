// GA-398 QA: the phone's chats list shows each chat's last line (P9), from PC's chats: `last_role` and `last_text` are the
// newest of your messages (`user`) and the Chief's (`agent`) that has text, its first 300 characters as written. System notes,
// tool calls, deleted and empty messages are left out, a text with a colon keeps it, and list_threads, get_thread,
// pinned_threads and search_threads (whose own column comes after them) all carry it, as lastRole and lastText.
use gizai_core::chat::{self, NewMessage};
use gizai_core::model::*;
use gizai_core::{db::Db, seed, team};
use serde_json::json;

struct W {
    db: Db,
    you: String,
    lead: String,
}

fn setup() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id,
        AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    W { db, you: s.you_id, lead }
}

impl W {
    fn chat(&self, first: &str) -> String {
        chat::create_thread(&self.db, &self.you, &self.lead, first).unwrap()
    }
    fn say(&self, th: &str, role: &str, body: Option<&str>) -> String {
        let author = if role == "user" { self.you.clone() } else { self.lead.clone() };
        chat::add_message(&self.db, NewMessage { thread_id: th.into(), role: role.into(), author_id: Some(author), body_md: body.map(str::to_string), ..Default::default() })
            .unwrap().id
    }
    fn last(&self, th: &str) -> (Option<String>, Option<String>) {
        let t = chat::get_thread(&self.db, th).unwrap();
        (t.last_role, t.last_text)
    }
}

fn pair(role: &str, text: &str) -> (Option<String>, Option<String>) {
    (Some(role.into()), Some(text.into()))
}

#[test]
fn a_chat_without_a_message_has_no_last_line() {
    let w = setup();
    let th = w.chat("Hello");
    assert_eq!(w.last(&th), (None, None));
    let listed = chat::list_threads(&w.db).unwrap().into_iter().find(|t| t.id == th).unwrap();
    assert_eq!((listed.last_role, listed.last_text), (None, None));
    // a tool call and a system note alone aren't a last line either
    w.say(&th, "tool", None);
    w.say(&th, "system", Some("The Chief's session was started again."));
    assert_eq!(w.last(&th), (None, None));
}

#[test]
fn the_last_line_is_the_newest_of_yours_and_the_chiefs_with_text_as_written() {
    let w = setup();
    let th = w.chat("What needs me?");
    w.say(&th, "user", Some("What needs me?"));
    assert_eq!(w.last(&th), pair("user", "What needs me?"));

    // the Chief's answer, its Markdown as written, a colon and all
    let answer = "**Two cards** wait: [KADE-1 Invoices](#/task/abc) and `KADE-2`.\n\n- one\n- two";
    w.say(&th, "agent", Some(answer));
    assert_eq!(w.last(&th), pair("agent", answer));

    // a tool call, a system note, an empty and a blank message after it don't count (SQLite's trim takes spaces only;
    // the app saves your text and the Chief's trimmed, crates/hersir-engine/src/chat.rs, so no message is only line breaks)
    w.say(&th, "tool", None);
    w.say(&th, "system", Some("Run stopped."));
    w.say(&th, "agent", Some(""));
    w.say(&th, "agent", Some("   "));
    assert_eq!(w.last(&th), pair("agent", answer));

    // your next message, not answered yet: You
    let mine = w.say(&th, "user", Some("Note: start with KADE-1"));
    assert_eq!(w.last(&th), pair("user", "Note: start with KADE-1"));

    // a deleted message is left out: the one before it again
    w.db.write(None, |wr| {
        wr.conn().execute("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", [&mine])?;
        Ok(())
    }).unwrap();
    assert_eq!(w.last(&th), pair("agent", answer));
}

#[test]
fn the_last_line_keeps_the_first_300_characters_not_bytes() {
    let w = setup();
    let th = w.chat("Long");
    let long = "é".repeat(250) + &"x".repeat(100);
    w.say(&th, "agent", Some(&long));
    let (role, text) = w.last(&th);
    assert_eq!(role.as_deref(), Some("agent"));
    let text = text.unwrap();
    assert_eq!(text.chars().count(), 300);
    assert_eq!(text, "é".repeat(250) + &"x".repeat(50));
}

#[test]
fn every_list_of_chats_carries_the_last_line_and_it_goes_to_the_app_as_last_role_and_last_text() {
    let w = setup();
    let a = w.chat("Invoices");
    w.say(&a, "user", Some("Invoices for Kade"));
    w.say(&a, "agent", Some("Here is the overview."));
    let b = w.chat("Quiet");

    let listed = chat::list_threads(&w.db).unwrap();
    let la = listed.iter().find(|t| t.id == a).unwrap();
    assert_eq!((la.last_role.clone(), la.last_text.clone()), pair("agent", "Here is the overview."));
    let lb = listed.iter().find(|t| t.id == b).unwrap();
    assert_eq!((lb.last_role.clone(), lb.last_text.clone()), (None, None));

    chat::set_pinned(&w.db, &a, true).unwrap();
    let pinned = chat::pinned_threads(&w.db).unwrap();
    assert_eq!(pinned.len(), 1);
    assert_eq!((pinned[0].last_role.clone(), pinned[0].last_text.clone()), pair("agent", "Here is the overview."));

    // the Archive's search: its hit (the search's own column after THREAD_COLS) is still the message that matched
    let hits = chat::search_threads(&w.db, "Kade").unwrap();
    let hit = hits.iter().find(|h| h.thread.id == a).expect("found by its message");
    assert_eq!((hit.thread.last_role.clone(), hit.thread.last_text.clone()), pair("agent", "Here is the overview."));
    assert_eq!(hit.message.as_ref().and_then(|m| m.body_md.clone()).as_deref(), Some("Invoices for Kade"));
    // a hit on the title only has no message
    let by_title = chat::search_threads(&w.db, "Quiet").unwrap();
    let hb = by_title.iter().find(|h| h.thread.id == b).unwrap();
    assert!(hb.message.is_none());
    assert_eq!((hb.thread.last_role.clone(), hb.thread.last_text.clone()), (None, None));

    // as the app reads it
    let v = serde_json::to_value(la).unwrap();
    assert_eq!(v["lastRole"], json!("agent"));
    assert_eq!(v["lastText"], json!("Here is the overview."));
    let v = serde_json::to_value(lb).unwrap();
    assert_eq!(v["lastRole"], json!(null));
    assert_eq!(v["lastText"], json!(null));
}
