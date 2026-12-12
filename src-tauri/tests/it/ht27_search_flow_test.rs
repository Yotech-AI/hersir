//! HT-27 QA: the search and a chat opened at a hit, through the commands the window and a device call (`search`, and
//! `chat_messages_page` with `around`), run by the host's dispatch over Tauri's mock app, so the real commands answer.
//! - A device with the board and chat only searches every message (a read: nothing in its log) and opens the main chat at a
//!   hit: the hit with 50 messages on each side, as the window gets it.
//! - Without scope, project and limit (as a caller may leave them out) a search looks everywhere.
//! - Refused with their sentences: `around` with `before` or `after`, an unknown scope, a message of another chat.
use gizai_core::chat::{self, NewMessage};
use gizai_lib::AppState;
use gizai_lib::remote::{Caller, Handler, dispatch};
use serde_json::{Value, json};

const MAC: &str = "0198c0de-0000-7000-8000-00000000a11c";
/// `commands::AROUND_ALONE`, word for word.
const AROUND_ALONE: &str = "A page of a chat opens at one message, or is the messages before or after one: one of them at a time.";

struct Host {
    st: AppState,
    handler: Handler,
    _app: tauri::App<tauri::test::MockRuntime>,
    _dir: tempfile::TempDir,
}

/// PC: a Hersir of its own whose device calls run the real commands (`tauri_runner` over a mock app).
fn host() -> Host {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    Host { st, handler, _app: app, _dir: dir }
}

/// MacBook's call on PC, with its scope ("full" or "board").
fn call(h: &Host, scope: &str, cmd: &str, args: Value) -> Result<Value, (String, String)> {
    (h.handler)(&h.st, &Caller { device_id: MAC.into(), name: "MacBook".into(), scope: scope.into() }, cmd, &args)
}

/// The main chat with 300 messages, yours and the Chief's in turn, the one at 120 about the pomegranate export; and an earlier
/// chat with one message about it. (main, its messages' ids, the earlier chat's message id)
fn chats(h: &Host) -> (String, Vec<String>, String) {
    let db = &h.st.db;
    let team = gizai_core::team::list(db).unwrap()[0].id.clone();
    let lead = gizai_core::team::add_agent(db, &h.st.you_id, &team, gizai_core::model::AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let earlier = chat::create_thread(db, &h.st.you_id, &lead, "Last month").unwrap();
    let (main, _) = chat::main_thread(db, &h.st.you_id, &lead).unwrap();
    let old = chat::add_message(db, NewMessage { thread_id: earlier, role: "user".into(), author_id: Some(h.st.you_id.clone()),
        body_md: Some("The pomegranate export of last month".into()), ..Default::default() }).unwrap();
    let ids = (0..300).map(|i| {
        let body = if i == 120 { "Is the pomegranate export done?".to_string() } else { format!("message {i}") };
        let (role, author) = if i % 2 == 0 { ("user", h.st.you_id.clone()) } else { ("agent", lead.clone()) };
        chat::add_message(db, NewMessage { thread_id: main.clone(), role: role.into(), author_id: Some(author), body_md: Some(body),
            ..Default::default() }).unwrap().id
    }).collect();
    (main, ids, old.id)
}

fn ids(page: &Value) -> Vec<String> {
    page["messages"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_device_searches_every_message_and_opens_the_main_chat_at_a_hit_with_50_on_each_side() {
    let h = host();
    let (main, written, old) = chats(&h);
    let r = call(&h, "board", "search", json!({ "query": "pomegranate", "scope": "messages", "projectId": null, "limit": null })).unwrap();
    assert_eq!((r["scope"].as_str(), r["counts"]["messages"].as_i64(), r["messagesSearched"].as_i64()), (Some("messages"), Some(2), Some(301)));
    let hits = r["groups"][0]["hits"].as_array().unwrap();
    assert_eq!((hits[0]["id"].as_str(), hits[0]["threadId"].as_str(), hits[0]["earlier"].clone()), (Some(written[120].as_str()), Some(main.as_str()), json!(false)));
    assert_eq!((hits[1]["id"].as_str(), hits[1]["earlier"].clone(), hits[1]["threadTitle"].as_str()), (Some(old.as_str()), json!(true), Some("Last month")));
    assert_eq!((hits[0]["snippet"].as_str(), hits[0]["ranges"].clone()), (Some("Is the pomegranate export done?"), json!([[7, 18]])));

    // the chat opens at the hit, as the window asks for it
    let page = call(&h, "board", "chat_messages_page", json!({ "threadId": main, "limit": null, "before": null, "after": null,
        "around": hits[0]["id"] })).unwrap();
    assert_eq!(ids(&page), written[70..=170]);
    assert_eq!((page["hasEarlier"].clone(), page["hasLater"].clone()), (json!(true), json!(true)));
    assert_eq!(page["messages"][50]["bodyMd"], "Is the pomegranate export done?");
    // with a limit per side
    let page = call(&h, "board", "chat_messages_page", json!({ "threadId": main, "limit": 3, "around": written[1] })).unwrap();
    assert_eq!(ids(&page), written[0..=4]);
    assert_eq!(page["hasEarlier"], false);
    // without around: the newest page, as before
    let newest = call(&h, "board", "chat_messages_page", json!({ "threadId": main })).unwrap();
    assert_eq!(ids(&newest), written[200..300]);
    // reads: nothing in the device's log
    assert!(dispatch::device_log(&h.st, MAC).unwrap().is_empty());

    // without scope, project and limit: everywhere
    let r = call(&h, "board", "search", json!({ "query": "pomegranate" })).unwrap();
    assert_eq!((r["scope"].as_str(), r["counts"]["messages"].as_i64()), (Some("all"), Some(2)));
}

#[test]
fn around_with_before_or_after_an_unknown_scope_and_another_chats_message_are_refused_with_their_sentences() {
    let h = host();
    let (main, written, old) = chats(&h);
    for (before, after) in [(Some(&written[10]), None), (None, Some(&written[10]))] {
        let (message, _) = call(&h, "full", "chat_messages_page", json!({ "threadId": main, "limit": null, "before": before, "after": after,
            "around": written[150] })).unwrap_err();
        assert_eq!(message, AROUND_ALONE);
    }
    let (message, _) = call(&h, "full", "search", json!({ "query": "pomegranate", "scope": "everything" })).unwrap_err();
    assert_eq!(message, "Search looks in all, messages, cards, pull_requests or files, not everything.");
    let (message, _) = call(&h, "full", "chat_messages_page", json!({ "threadId": main, "around": old })).unwrap_err();
    assert!(message.contains(&format!("message {old}")), "{message}");
}
