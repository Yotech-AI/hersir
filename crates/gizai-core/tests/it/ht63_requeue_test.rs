//! HT-63 QA: `chat::requeue`, for your messages that went into an answer which ended before its CLI took them in (stopped or
//! failed): each leaves the chat and waits in its queue under its own id, with its files, its details (meta) and the time
//! it was written, and goes again as any queued message does. Only your messages in that chat move. The queue is in the
//! order the messages were written, so one put back takes its place among those queued meanwhile.
use gizai_core::chat::{self, NewMessage};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{files, seed, team};

struct S {
    db: Db,
    you: String,
    thread: String,
    other: String,
    dir: tempfile::TempDir,
}

/// You, the Chief (Chat on) and two chats with it.
fn setup() -> S {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("gizai.db")).unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let thread = chat::create_thread(&db, &s.you_id, &lead, "The chat").unwrap();
    let other = chat::create_thread(&db, &s.you_id, &lead, "Another chat").unwrap();
    S { db, you: s.you_id, thread, other, dir }
}

impl S {
    fn yours(&self, thread: &str, text: &str, blobs: Vec<files::Blob>, meta: Option<serde_json::Value>) -> chat::ChatMessage {
        chat::add_message(&self.db, NewMessage { thread_id: thread.into(), role: "user".into(), author_id: Some(self.you.clone()),
                                                 body_md: Some(text.into()), files: blobs, meta, ..Default::default() }).unwrap()
    }
    fn ids_in_chat(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.db, thread).unwrap().into_iter().map(|m| m.id).collect()
    }
    fn queued(&self, thread: &str) -> Vec<(String, String)> {
        chat::queue(&self.db, thread).unwrap().into_iter().map(|q| (q.id, q.body_md)).collect()
    }
}

/// The clock moves on a millisecond or more, so the next message is written later.
fn later() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

#[test]
fn a_message_put_back_leaves_the_chat_and_waits_in_the_queue_under_its_id_with_its_files_details_and_time() {
    let s = setup();
    let blob = files::store_bytes(s.dir.path(), "notes.txt", b"the notes").unwrap();
    let meta = chat::desktop_meta();
    let m = s.yours(&s.thread, "only two, please", vec![blob], Some(meta.clone()));
    assert_eq!(chat::requeue(&s.db, &s.thread, std::slice::from_ref(&m.id)).unwrap(), [m.id.clone()]);
    assert!(!s.ids_in_chat(&s.thread).contains(&m.id), "it left the chat");
    let q = chat::queue(&s.db, &s.thread).unwrap();
    assert_eq!(q.len(), 1);
    assert_eq!((q[0].id.as_str(), q[0].body_md.as_str(), q[0].created_at), (m.id.as_str(), "only two, please", m.created_at));
    assert_eq!(q[0].meta, Some(meta.clone()));
    assert_eq!(q[0].files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["notes.txt"]);
    assert!(!q[0].held, "the caller holds it for Send now");
    // it goes again as a queued message does: the same message, with its files and details
    let sent = chat::send_queued(&s.db, &s.thread, true).unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].id.as_str(), sent[0].body_md.as_deref(), sent[0].meta.clone()), (m.id.as_str(), Some("only two, please"), Some(meta)));
    assert_eq!(sent[0].files.len(), 1);
    assert_eq!(s.ids_in_chat(&s.thread), [m.id]);
    assert!(s.queued(&s.thread).is_empty());
}

#[test]
fn only_your_messages_in_that_chat_move() {
    let s = setup();
    let agent = chat::add_message(&s.db, NewMessage { thread_id: s.thread.clone(), role: "agent".into(), body_md: Some("Sure.".into()),
                                                      ..Default::default() }).unwrap();
    let elsewhere = s.yours(&s.other, "in another chat", vec![], None);
    let ids = [agent.id.clone(), elsewhere.id.clone(), "no-such-message".to_string()];
    assert!(chat::requeue(&s.db, &s.thread, &ids).unwrap().is_empty());
    assert_eq!(s.ids_in_chat(&s.thread), [agent.id]);
    assert_eq!(s.ids_in_chat(&s.other), [elsewhere.id]);
    assert!(s.queued(&s.thread).is_empty() && s.queued(&s.other).is_empty());
    assert!(chat::requeue(&s.db, &s.thread, &[]).unwrap().is_empty());
}

#[test]
fn a_message_put_back_takes_its_place_among_the_queued_by_when_it_was_written() {
    let s = setup();
    // written into the answer first, then one queued (from Claude Desktop) while it answered
    let into = s.yours(&s.thread, "written into the answer", vec![], None);
    later();
    let queued = chat::enqueue_with_meta(&s.db, &s.you, &s.thread, "from Claude Desktop", &[], Some(&chat::desktop_meta())).unwrap();
    later();
    let last = s.yours(&s.thread, "written last", vec![], None);
    chat::requeue(&s.db, &s.thread, &[last.id.clone(), into.id.clone()]).unwrap();
    let want = [into.id.clone(), queued.id.clone(), last.id.clone()];
    assert_eq!(s.queued(&s.thread).into_iter().map(|q| q.0).collect::<Vec<_>>(), want);
    let sent = chat::send_queued(&s.db, &s.thread, true).unwrap();
    assert_eq!(sent.into_iter().map(|m| m.id).collect::<Vec<_>>(), want, "they go in that order too");
}

#[test]
fn queued_messages_keep_the_order_they_were_queued_in() {
    let s = setup();
    let texts = ["one", "two", "three", "four"];
    for t in texts {
        chat::enqueue(&s.db, &s.you, &s.thread, t).unwrap();
    }
    assert_eq!(s.queued(&s.thread).into_iter().map(|q| q.1).collect::<Vec<_>>(), texts);
    let sent = chat::send_queued(&s.db, &s.thread, true).unwrap();
    assert_eq!(sent.into_iter().map(|m| m.body_md.unwrap()).collect::<Vec<_>>(), texts);
}
