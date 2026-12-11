// HT-8 QA: the last messages said in a chat (`chat::last_said`), which Claude Desktop's chief_reply and its view of the chat with
// the Chief ask for every few seconds. Yours, the Chief's and Hersir's notes in the order written, never a tool call, each
// exactly as `messages` gives it (files, details, the cards of a question too). `after` gives only those written after a
// message, a tool call's too, and at most `limit` of them, the newest. A deleted message, one in another chat and an unknown one
// are refused as `after`.
use gizai_core::chat::{self, ChatMessage, NewItem, NewMessage};
use gizai_core::model::*;
use gizai_core::{Error, db::Db, files, projects, seed, tasks, team};
use serde_json::{Value, json};

struct C {
    db: Db,
    you: String,
    lead: String,
    thread: String,
}

fn chat() -> C {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let (thread, _) = chat::main_thread(&db, &s.you_id, &lead).unwrap();
    C { db, you: s.you_id, lead, thread }
}

impl C {
    fn add(&self, thread: &str, role: &str, text: &str, meta: Option<Value>) -> String {
        let author_id = match role {
            "user" => Some(self.you.clone()),
            "system" => None,
            _ => Some(self.lead.clone()),
        };
        chat::add_message(&self.db, NewMessage { thread_id: thread.into(), role: role.into(), author_id, body_md: Some(text.into()), meta,
            tool_name: (role == "tool").then(|| "mcp__hersir__get_overview".to_string()), ..Default::default() }).unwrap().id
    }
    fn say(&self, role: &str, text: &str) -> String {
        self.add(&self.thread, role, text, None)
    }
    fn last(&self, after: Option<&str>, limit: usize) -> Vec<ChatMessage> {
        chat::last_said(&self.db, &self.thread, after, limit).unwrap()
    }
    fn texts(&self, after: Option<&str>, limit: usize) -> Vec<String> {
        self.last(after, limit).into_iter().map(|m| m.body_md.unwrap_or_default()).collect()
    }
    fn delete(&self, id: &str) {
        self.db.write(None, |w| { w.conn().execute("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", [id])?; Ok(()) }).unwrap();
    }
}

#[test]
fn it_gives_the_newest_in_the_order_written_without_tool_calls_also_after_a_message_or_a_tool_call() {
    let c = chat();
    assert!(c.last(None, 20).is_empty(), "nothing said yet");
    let you = c.say("user", "one");
    let call = c.say("tool", "a call");
    c.say("agent", "two");
    c.say("tool", "another call");
    c.say("system", "three");
    let last = c.say("agent", "four");
    c.say("tool", "a last call");

    assert_eq!(c.texts(None, 20), ["one", "two", "three", "four"]);
    assert_eq!(c.texts(None, 2), ["three", "four"], "the newest, not the first; tool calls don't count");
    assert_eq!(c.texts(Some(&you), 20), ["two", "three", "four"]);
    assert_eq!(c.texts(Some(&call), 20), ["two", "three", "four"], "after a tool call");
    assert_eq!(c.texts(Some(&you), 2), ["three", "four"], "after an early one: still the newest");
    assert!(c.last(Some(&last), 20).is_empty(), "nothing after the last");

    // the order is the one they were written in, whatever the clock says
    c.db.write(None, |w| { w.conn().execute("UPDATE chat_messages SET created_at = 1 WHERE id = ?1", [&last])?; Ok(()) }).unwrap();
    assert_eq!(c.texts(None, 2), ["three", "four"]);
}

#[test]
fn another_chats_messages_and_deleted_ones_are_left_out_and_refused_as_after() {
    let c = chat();
    let other = chat::create_thread(&c.db, &c.you, &c.lead, "An earlier chat").unwrap();
    c.say("user", "mine");
    let theirs = c.add(&other, "user", "elsewhere", None);
    let gone = c.say("agent", "deleted");
    c.say("agent", "kept");
    c.delete(&gone);
    assert_eq!(c.texts(None, 20), ["mine", "kept"]);
    let earlier = chat::last_said(&c.db, &other, None, 20).unwrap();
    assert_eq!(earlier.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), [theirs.as_str()], "an earlier chat can still be read");
    for after in [gone.as_str(), theirs.as_str(), "nope", ""] {
        let e = chat::last_said(&c.db, &c.thread, Some(after), 20).unwrap_err();
        assert!(matches!(&e, Error::NotFound(_)), "{after}: {e}");
    }
    assert!(chat::last_said(&c.db, "nope", None, 20).unwrap().is_empty(), "a chat that isn't there has none");
}

#[test]
fn each_is_as_messages_gives_it_in_a_long_chat_with_files_marks_and_a_question_about_a_card() {
    let c = chat();
    let project = projects::create(&c.db, &c.you, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let card = tasks::create(&c.db, &c.you, TaskInput { project_id: project, title: "Export".into(), ..Default::default() }).unwrap();
    for i in 0..300 {
        c.say(["user", "agent", "tool", "system"][i % 4], &format!("message {i}"));
    }
    let blob = files::Blob { sha256: "a".repeat(64), name: "brief.pdf".into(), size_bytes: 7 };
    chat::add_message(&c.db, NewMessage { thread_id: c.thread.clone(), role: "user".into(), author_id: Some(c.you.clone()), body_md: Some("With a file".into()),
        files: vec![blob], ..Default::default() }).unwrap();
    c.add(&c.thread, "user", "From Claude Desktop", Some(chat::desktop_meta()));
    chat::add_item(&c.db, &c.lead, &c.thread, &NewItem { title: "Export".into(), kind: "question".into(), task_ids: vec![card], body_md: "CSV or JSON?".into(),
        ..Default::default() }, None).unwrap();

    let last = c.last(None, 20);
    assert_eq!(last.len(), 20);
    let said: Vec<ChatMessage> = chat::messages(&c.db, &c.thread).unwrap().into_iter().filter(|m| m.role != "tool").collect();
    let js = |m: &[ChatMessage]| serde_json::to_value(m).unwrap();
    assert_eq!(js(&last), js(&said[said.len() - 20..]), "every field as messages has it");
    // and that says something: the file, the mark and the question's card are there
    let [file, marked, question] = &last[17..] else { panic!("{}", last.len()) };
    assert_eq!(file.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["brief.pdf"]);
    assert_eq!((marked.meta.clone(), marked.from_desktop()), (Some(json!({"from": "claude-desktop"})), true));
    assert_eq!(question.item.as_ref().expect("a question").tasks, ["KADE-1"]);
}
