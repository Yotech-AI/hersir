// GA-420 QA: a chat's messages a page at a time (`chat::messages_page`), so a long chat opens at once, also from another
// computer. On a 1,000-message chat: the newest 100 in the order written with `has_earlier`; `before` gives the 100 just
// before a message, `after` those after one with `has_later` when there are more; a limit over 500 gives 500 (0 gives 1).
// Its messages are exactly those `messages` gives for the same range (fields, files, tool calls, notes' meta), deleted ones
// left out. `linked_cards` and `held` cover the whole chat, also before the newest 100, and are empty with `before`. A page
// stays under PAGE_BYTES of JSON (tool calls with a long input), at least one message. Refusals: `before` and `after` at
// once, a message that isn't the chat's. `messages` answers as before.
use gizai_core::chat::{self, ChatMessage, MessagesPage, NewMessage, PAGE, PAGE_BYTES, PAGE_MAX};
use gizai_core::model::*;
use gizai_core::{Error, db::Db, files, runs, seed, team};
use serde_json::{Value, json};

struct C {
    db: Db,
    you: String,
    lead: String,
    thread: String,
    run: String,
}

fn chat() -> C {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let thread = chat::create_thread(&db, &s.you_id, &lead, "A long chat").unwrap();
    let run = runs::create_chat(&db, &lead, &thread, "SESS", "/tmp/lead", "/tmp/r.jsonl").unwrap();
    C { db, you: s.you_id, lead, thread, run }
}

impl C {
    fn add(&self, m: NewMessage) -> ChatMessage {
        chat::add_message(&self.db, NewMessage { thread_id: self.thread.clone(), ..m }).unwrap()
    }
    fn user(&self, text: &str) -> ChatMessage {
        self.add(NewMessage { role: "user".into(), author_id: Some(self.you.clone()), body_md: Some(text.into()), ..Default::default() })
    }
    fn chief(&self, text: &str) -> ChatMessage {
        self.add(NewMessage { role: "agent".into(), author_id: Some(self.lead.clone()), body_md: Some(text.into()), run_id: Some(self.run.clone()),
            ..Default::default() })
    }
    fn tool(&self, name: &str, tool: Value) -> ChatMessage {
        self.add(NewMessage { role: "tool".into(), author_id: Some(self.lead.clone()), tool_name: Some(name.into()), tool: Some(tool),
            run_id: Some(self.run.clone()), ..Default::default() })
    }
    /// `n` messages, yours and the Chief's in turn.
    fn fill(&self, n: usize) {
        for i in 0..n {
            if i % 2 == 0 { self.user(&format!("message {i}")) } else { self.chief(&format!("answer {i}")) };
        }
    }
    fn whole(&self) -> Vec<ChatMessage> {
        chat::messages(&self.db, &self.thread).unwrap()
    }
    fn page(&self, limit: Option<usize>, before: Option<&str>, after: Option<&str>) -> MessagesPage {
        chat::messages_page(&self.db, &self.thread, limit, before, after).unwrap()
    }
    fn delete(&self, id: &str) {
        self.db.write(None, |w| { w.conn().execute("UPDATE chat_messages SET deleted_at = 1 WHERE id = ?1", [id])?; Ok(()) }).unwrap();
    }
}

fn ids(ms: &[ChatMessage]) -> Vec<String> {
    ms.iter().map(|m| m.id.clone()).collect()
}

fn js<T: serde::Serialize + ?Sized>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

/// The page is exactly `messages`' slice: every field, files and order.
fn same(page: &MessagesPage, whole: &[ChatMessage], range: std::ops::Range<usize>) {
    assert_eq!(ids(&page.messages), ids(&whole[range.clone()]));
    assert_eq!(js(&page.messages), js(&whole[range]));
}

// ---- the newest, before and after ----

#[test]
fn a_1000_message_chat_opens_with_its_newest_100_in_the_order_written_and_has_earlier() {
    let c = chat();
    c.fill(1000);
    let whole = c.whole();
    assert_eq!(whole.len(), 1000);
    let p = c.page(None, None, None);
    assert_eq!(p.messages.len(), PAGE);
    same(&p, &whole, 900..1000);
    assert!(p.has_earlier);
    assert!(!p.has_later);
    // the answer's names, as the window reads them
    let v = js(&p);
    for key in ["messages", "hasEarlier", "hasLater", "linkedCards", "held"] {
        assert!(v.get(key).is_some(), "{key} in {:?}", v.as_object().unwrap().keys().collect::<Vec<_>>());
    }
}

#[test]
fn before_gives_the_100_just_before_a_message_and_has_earlier_until_the_chats_start() {
    let c = chat();
    c.fill(1000);
    let whole = c.whole();
    let p = c.page(None, Some(&whole[900].id), None);
    same(&p, &whole, 800..900);
    assert!(p.has_earlier);
    assert!(p.has_later, "the message asked from is later than the page");
    // page by page back to the start: the button goes at the chat's first message
    let mut first = whole[800].id.clone();
    let mut pages = 1;
    loop {
        let p = c.page(None, Some(&first), None);
        pages += 1;
        if !p.has_earlier {
            assert_eq!(p.messages[0].id, whole[0].id);
            break;
        }
        first = p.messages[0].id.clone();
    }
    assert_eq!(pages, 9, "800 messages before the first page: 8 more pages");
    // fewer than 100 before it
    let p = c.page(None, Some(&whole[50].id), None);
    same(&p, &whole, 0..50);
    assert!(!p.has_earlier);
    // nothing before the first
    let p = c.page(None, Some(&whole[0].id), None);
    assert!(p.messages.is_empty());
    assert!(!p.has_earlier);
    assert!(p.has_later);
}

#[test]
fn after_gives_those_written_after_a_message_oldest_first_with_has_later_when_there_are_more() {
    let c = chat();
    c.fill(1000);
    let whole = c.whole();
    let p = c.page(None, None, Some(&whole[100].id));
    same(&p, &whole, 101..201);
    assert!(p.has_later);
    assert!(p.has_earlier);
    let p = c.page(Some(50), None, Some(&whole[100].id));
    same(&p, &whole, 101..151);
    assert!(p.has_later);
    let p = c.page(None, None, Some(&whole[949].id));
    same(&p, &whole, 950..1000);
    assert!(!p.has_later);
    // exactly `limit` left: no more
    let p = c.page(None, None, Some(&whole[899].id));
    same(&p, &whole, 900..1000);
    assert!(!p.has_later);
    // after the last: nothing new
    let p = c.page(None, None, Some(&whole[999].id));
    assert!(p.messages.is_empty());
    assert!(!p.has_later);
    assert!(p.has_earlier);
    // a message added after it was asked from comes next time
    let new = c.chief("new");
    let p = c.page(None, None, Some(&whole[999].id));
    assert_eq!(ids(&p.messages), [new.id]);
}

#[test]
fn a_limit_over_500_gives_500_and_one_of_0_gives_1() {
    let c = chat();
    c.fill(1000);
    let whole = c.whole();
    let p = c.page(Some(600), None, None);
    assert_eq!(p.messages.len(), PAGE_MAX);
    same(&p, &whole, 500..1000);
    assert!(p.has_earlier);
    let p = c.page(Some(10_000), Some(&whole[999].id), None);
    same(&p, &whole, 499..999);
    let p = c.page(Some(600), None, Some(&whole[0].id));
    same(&p, &whole, 1..501);
    assert!(p.has_later);
    let p = c.page(Some(0), None, None);
    same(&p, &whole, 999..1000);
    assert!(p.has_earlier);
    let p = c.page(Some(1), None, None);
    same(&p, &whole, 999..1000);
    // a chat shorter than the page: all of it, nothing before
    let short = chat();
    short.fill(7);
    let p = short.page(None, None, None);
    same(&p, &short.whole(), 0..7);
    assert!(!p.has_earlier && !p.has_later);
}

// ---- the same messages as chat_messages ----

#[test]
fn its_messages_are_those_chat_messages_gives_with_their_files_tool_calls_and_notes() {
    let c = chat();
    let dir = tempfile::tempdir().unwrap();
    let blob = |name: &str, body: &str| files::store_bytes(dir.path(), name, body.as_bytes()).unwrap();
    for i in 0..150 {
        match i % 5 {
            0 => c.add(NewMessage { role: "user".into(), author_id: Some(c.you.clone()), body_md: Some(format!("see {i}")),
                files: vec![blob(&format!("a{i}.txt"), "a"), blob(&format!("b{i}.txt"), "bb")], ..Default::default() }),
            1 => c.chief(&format!("answer {i}")),
            2 => c.tool("mcp__hersir__get_task", json!({ "id": format!("call-{i}"), "input": { "id": "GA-1" } })),
            3 => c.add(NewMessage { role: "system".into(), body_md: Some(format!("note {i}")),
                meta: Some(json!({ "kind": "limit", "cli": "claude", "cliName": "Claude Code", "limit": "five_hour", "messageIds": [format!("m{i}")] })),
                ..Default::default() }),
            _ => c.user(&format!("plain {i}")),
        };
    }
    // a result written into a call later
    let calls: Vec<ChatMessage> = c.whole().into_iter().filter(|m| m.role == "tool").collect();
    for m in calls.iter().step_by(2) {
        chat::set_tool_result(&c.db, &m.id, "{\"ok\":true}", false).unwrap();
    }
    let whole = c.whole();
    assert!(whole.iter().any(|m| m.files.len() == 2));
    assert!(whole.iter().any(|m| m.meta.is_some()));
    assert!(whole.iter().any(|m| m.tool.as_ref().is_some_and(|t| t.get("result").is_some())));
    assert!(whole.iter().any(|m| m.tool.as_ref().is_some_and(|t| t.get("result").is_none())));
    same(&c.page(None, None, None), &whole, 50..150);
    same(&c.page(None, Some(&whole[50].id), None), &whole, 0..50);
    same(&c.page(Some(30), None, Some(&whole[60].id)), &whole, 61..91);
    // the files in the order added, as chat_messages has them
    let p = c.page(None, None, None);
    let with_files = p.messages.iter().find(|m| !m.files.is_empty()).unwrap();
    assert_eq!(with_files.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().len(), 2);
    assert!(with_files.files[0].name.starts_with('a') && with_files.files[1].name.starts_with('b'));
}

#[test]
fn deleted_messages_are_left_out_and_one_can_still_be_asked_from() {
    let c = chat();
    c.fill(300);
    let all = c.whole();
    for i in [10, 250, 299, 298, 150] {
        c.delete(&all[i].id);
    }
    let whole = c.whole();
    assert_eq!(whole.len(), 295, "chat_messages leaves them out too");
    let p = c.page(None, None, None);
    same(&p, &whole, 195..295);
    assert!(p.messages.iter().all(|m| ![&all[10].id, &all[250].id, &all[299].id].contains(&&m.id)));
    // before and after a deleted message: its place in the chat
    let p = c.page(Some(5), Some(&all[250].id), None);
    assert_eq!(ids(&p.messages), ids(&all[245..250]));
    let p = c.page(Some(5), None, Some(&all[250].id));
    assert_eq!(ids(&p.messages), ids(&all[251..256]));
    // the newest message deleted: nothing after the last one left
    let p = c.page(None, None, Some(&all[297].id));
    assert!(p.messages.is_empty());
    assert!(!p.has_later, "only deleted ones after it");
    // only deleted ones before: no earlier messages
    let d = chat();
    d.fill(5);
    let five = d.whole();
    d.delete(&five[0].id);
    d.delete(&five[1].id);
    let p = d.page(None, Some(&five[2].id), None);
    assert!(p.messages.is_empty());
    assert!(!p.has_earlier);
    let p = d.page(Some(3), None, None);
    assert_eq!(ids(&p.messages), ids(&five[2..5]));
    assert!(!p.has_earlier, "only deleted messages before the page");
}

// ---- the whole chat's linked cards and holds ----

#[test]
fn linked_cards_are_those_the_chiefs_messages_link_anywhere_in_the_chat_in_upper_case_each_once_and_empty_with_before() {
    let c = chat();
    c.user("start");
    c.chief("Made [GA-7](gizai:task/GA-7) and [the export](gizai:task/ga-8), see [Kade](gizai:project/KADE).");
    c.user("And [GA-9](gizai:task/GA-9)?");
    c.tool("mcp__hersir__get_task", json!({ "id": "c1", "input": {} }));
    c.add(NewMessage { role: "tool".into(), body_md: Some("[GA-10](gizai:task/GA-10)".into()), tool_name: Some("x".into()), ..Default::default() });
    c.add(NewMessage { role: "system".into(), body_md: Some("[GA-11](gizai:task/GA-11)".into()), ..Default::default() });
    let deleted = c.chief("[GA-13](gizai:task/GA-13)");
    c.delete(&deleted.id);
    c.fill(200);
    c.chief("Again [GA-8](gizai:task/GA-8) and [GA-12](gizai:task/GA-12).");
    let whole = c.whole();
    let p = c.page(None, None, None);
    assert!(!p.messages.iter().any(|m| m.body_md.as_deref().is_some_and(|b| b.contains("GA-7"))), "the link is before the newest 100");
    assert_eq!(p.linked_cards, ["GA-7", "GA-8", "GA-12"]);
    assert_eq!(c.page(None, None, Some(&whole[150].id)).linked_cards, ["GA-7", "GA-8", "GA-12"], "also with after");
    let earlier = c.page(None, Some(&p.messages[0].id), None);
    assert!(earlier.linked_cards.is_empty());
    assert!(earlier.held.is_empty());
    // a chat whose Chief links nothing
    let plain = chat();
    plain.fill(3);
    assert!(plain.page(None, None, None).linked_cards.is_empty());
}

fn held_result(card: &str, identifier: &str) -> String {
    json!({ "on_hold": "approval", "task": { "id": card, "identifier": identifier, "hold_at": 1_700_000_000_000_i64, "title": "Export",
        "description_md": "x".repeat(5_000) } }).to_string()
}

#[test]
fn held_is_every_call_in_the_chat_that_put_a_card_on_hold_with_only_what_held_cards_reads_and_empty_with_before() {
    let c = chat();
    c.user("make it");
    let long_input = json!({ "title": "Export", "description_md": "y".repeat(20_000) });
    let made = c.tool("mcp__hersir__create_task", json!({ "id": "call-1", "input": long_input, "result": held_result("t1", "GA-1"), "isError": false }));
    // failed, not one of the holding tools, and one without on_hold: not holds
    c.tool("mcp__hersir__move_task", json!({ "id": "call-2", "input": {}, "result": held_result("t2", "GA-2"), "isError": true }));
    c.tool("mcp__hersir__comment_task", json!({ "id": "call-3", "input": {}, "result": held_result("t3", "GA-3") }));
    c.tool("mcp__hersir__update_task", json!({ "id": "call-4", "input": {}, "result": "{\"task\":{\"id\":\"t4\"}}" }));
    c.tool("mcp__hersir__update_task", json!({ "id": "call-5", "input": {}, "result": "not json on_hold" }));
    // a call whose result (a hold) is written into it later
    let moved = c.tool("mcp__hersir__move_task", json!({ "id": "call-6", "input": { "id": "GA-6" } }));
    chat::set_tool_result(&c.db, &moved.id, &held_result("t6", "GA-6"), false).unwrap();
    c.fill(200);
    let updated = c.tool("mcp__hersir__update_task", json!({ "id": "call-7", "input": {}, "result": held_result("t7", "GA-7") }));
    let p = c.page(None, None, None);
    assert!(!p.messages.iter().any(|m| m.id == made.id), "the hold is before the newest 100");
    assert_eq!(ids(&p.held), [made.id.clone(), moved.id.clone(), updated.id.clone()]);
    let h = &p.held[0];
    assert_eq!((h.role.as_str(), h.tool_name.as_deref(), h.run_id.as_deref(), h.created_at, h.thread_id.as_str()),
               ("tool", Some("mcp__hersir__create_task"), Some(c.run.as_str()), made.created_at, c.thread.as_str()));
    // its tool: the call's id, isError false and a result with on_hold and the card's id, identifier and hold_at; no input
    let tool = h.tool.as_ref().unwrap();
    let mut keys: Vec<&String> = tool.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["id", "isError", "result"]);
    assert_eq!(tool["id"], "call-1");
    assert_eq!(tool["isError"], false);
    let result: Value = serde_json::from_str(tool["result"].as_str().unwrap()).unwrap();
    assert_eq!(result, json!({ "on_hold": "approval", "task": { "id": "t1", "identifier": "GA-1", "hold_at": 1_700_000_000_000_i64 } }));
    assert!(js(&p.held).to_string().len() < 2_000, "the holds stay small: {}", js(&p.held).to_string().len());
    // with after too; empty with before
    let whole = c.whole();
    assert_eq!(ids(&c.page(None, None, Some(&whole[150].id)).held), ids(&p.held));
    assert!(c.page(None, Some(&whole[150].id), None).held.is_empty());
}

// ---- refusals ----

#[test]
fn before_and_after_at_once_and_a_message_that_isnt_the_chats_are_refused_and_an_unknown_chat_is_as_chat_messages_gives_it() {
    let c = chat();
    c.fill(10);
    let whole = c.whole();
    let r = chat::messages_page(&c.db, &c.thread, None, Some(&whole[5].id), Some(&whole[2].id));
    assert!(matches!(&r, Err(Error::Invalid(_))), "{r:?}");
    let r = chat::messages_page(&c.db, &c.thread, None, Some("no-such-message"), None);
    assert!(matches!(&r, Err(Error::NotFound(m)) if m == "message no-such-message"), "{r:?}");
    let r = chat::messages_page(&c.db, &c.thread, None, None, Some("no-such-message"));
    assert!(matches!(&r, Err(Error::NotFound(m)) if m == "message no-such-message"), "{r:?}");
    // a message of another chat
    let other = chat::create_thread(&c.db, &c.you, &c.lead, "Other").unwrap();
    let theirs = chat::add_message(&c.db, NewMessage { thread_id: other.clone(), role: "user".into(), author_id: Some(c.you.clone()),
        body_md: Some("hi".into()), ..Default::default() }).unwrap();
    let r = chat::messages_page(&c.db, &c.thread, None, Some(&theirs.id), None);
    assert!(matches!(&r, Err(Error::NotFound(_))), "{r:?}");
    let r = chat::messages_page(&c.db, &c.thread, None, None, Some(&theirs.id));
    assert!(matches!(&r, Err(Error::NotFound(_))), "{r:?}");
    // the other chat's messages stay out of this one's page
    assert_eq!(ids(&c.page(None, None, None).messages), ids(&whole));
    // an unknown chat: chat_messages gives no messages, and so does a page
    assert!(chat::messages(&c.db, "no-such-chat").unwrap().is_empty());
    let p = chat::messages_page(&c.db, "no-such-chat", None, None, None).unwrap();
    assert!(p.messages.is_empty() && !p.has_earlier && !p.has_later && p.linked_cards.is_empty() && p.held.is_empty());
}

// ---- the page's size ----

#[test]
fn a_page_of_tool_calls_with_a_long_input_stays_under_page_bytes_and_holds_at_least_one() {
    let c = chat();
    let input = json!({ "description_md": "z".repeat(20_000) });
    for i in 0..1000 {
        if i % 2 == 0 { c.user(&format!("message {i}")) } else { c.tool("mcp__hersir__update_task", json!({ "id": format!("c{i}"), "input": input, "result": "ok" })) };
    }
    let whole = c.whole();
    assert!(js(&whole).to_string().len() > 8 << 20, "the whole chat is several MB");
    let p = c.page(None, None, None);
    let len = js(&p).to_string().len();
    assert!(len <= PAGE_BYTES + 1024, "{len} bytes");
    assert!(len <= 1 << 20, "a session message: {len}");
    assert!(p.messages.len() < PAGE && p.messages.len() > 10, "{}", p.messages.len());
    assert!(p.has_earlier);
    // the newest ones, without a gap: the page before goes on from its first
    let n = p.messages.len();
    same(&p, &whole, 1000 - n..1000);
    let q = c.page(None, Some(&p.messages[0].id), None);
    assert_eq!(q.messages.last().unwrap().id, whole[1000 - n - 1].id);
    assert!(js(&q).to_string().len() <= PAGE_BYTES + 1024);
    // after: fewer than asked, and has_later says there are more
    let r = c.page(None, None, Some(&whole[0].id));
    assert!(r.messages.len() < PAGE);
    assert!(r.has_later);
    same(&r, &whole, 1..1 + r.messages.len());
    // one message larger than a page: it comes alone
    let big = chat();
    big.fill(3);
    big.chief(&"w".repeat(PAGE_BYTES + 10));
    let p = big.page(None, None, None);
    assert_eq!(p.messages.len(), 1);
    assert!(p.has_earlier);
}

#[test]
fn chat_messages_answers_as_before_the_whole_chat_in_order() {
    let c = chat();
    c.fill(1000);
    let whole = c.whole();
    assert_eq!(whole.len(), 1000);
    assert_eq!(whole[0].body_md.as_deref(), Some("message 0"));
    assert_eq!(whole[999].body_md.as_deref(), Some("answer 999"));
    let pages: Vec<ChatMessage> = [c.page(Some(500), Some(&whole[500].id), None).messages, c.page(Some(500), None, None).messages].concat();
    assert_eq!(js(&pages), js(&whole));
}

/// `linked_cards_in` finds the cards `linkedCards()` (src/lib/chatOpen.ts) finds, case by case: src/lib/chatPages.test.ts
/// checks the same fixture against the Chat page's own function.
#[test]
fn linked_cards_in_finds_what_the_chat_pages_linked_cards_finds_for_every_case_of_the_shared_fixture() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../fixtures/linked_cards.json")).unwrap();
    assert!(cases.len() > 20);
    for case in cases {
        let md = case["md"].as_str().unwrap();
        let want: Vec<String> = serde_json::from_value(case["cards"].clone()).unwrap();
        let mut got = vec![];
        chat::linked_cards_in(md, &mut got);
        assert_eq!(got, want, "{md:?}");
    }
}
