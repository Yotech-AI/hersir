//! HT-4 QA: Hersir has no Chief in a terminal any more.
//! - Its settings (`chief_terminal_chat`, `chief_terminal_chats`, `chief_terminal_marks`) go at the first start without it,
//!   once: the start sets `terminal_chief_deleted`, and the next start deletes nothing. Data from before that has the mark
//!   gone again (a snapshot restored) loses them again. Other settings stay.
//! - Its chats ("Chief in the terminal", "Chief in the terminal · DSO") stay to read as earlier chats: a message, Send now
//!   and Answer on there are refused with HT-6's sentence and change nothing, from the window and from a device, and none
//!   of them becomes the main chat.
//! - Its three commands are gone from the app (`remote_dispatch_test` checks a device gets `unknown`).
//! The commands run as a device runs them (`dispatch::handler` over Tauri's mock app). No CLI starts.
#[path = "../support/data_lock.rs"]
mod data_lock;

use gizai_core::model::*;
use gizai_core::{chat, settings, team};
use gizai_lib::remote::{Caller, Handler, dispatch};
use gizai_lib::{AppState, chat as app_chat};
use serde_json::{Value, json};

/// HT-6's sentence for an earlier chat, word for word.
const EARLIER: &str = "This is an earlier chat. Write in the chat with the Chief.";

const MARK: &str = "terminal_chief_deleted";
const SETTINGS: [&str; 3] = ["chief_terminal_chat", "chief_terminal_chats", "chief_terminal_marks"];

/// The Chief (Team Lead, Chat on): its id.
fn chief(st: &AppState) -> String {
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap()
}

/// The chats and settings of the Chief in a terminal as a Hersir from before left them: the default session's chat and a
/// named one's, each with the Chief's answer and none of your messages (nobody could send there). Their ids.
fn terminal_left(st: &AppState, chief: &str) -> (String, String) {
    let default = chat::create_thread(&st.db, &st.you_id, chief, "Chief in the terminal").unwrap();
    let named = chat::create_thread(&st.db, &st.you_id, chief, "Chief in the terminal · DSO").unwrap();
    for (id, text) in [(&default, "Moved KADE-1 to Review"), (&named, "DSO-12 is done")] {
        chat::add_message(&st.db, chat::NewMessage { thread_id: id.clone(), role: "agent".into(), author_id: Some(chief.into()),
            body_md: Some(text.into()), ..Default::default() }).unwrap();
    }
    settings::set(&st.db, "chief_terminal_chat", &default).unwrap();
    settings::set(&st.db, "chief_terminal_chats", &json!({"dso": named})).unwrap();
    settings::set(&st.db, "chief_terminal_marks", &json!({"session-1": "WebFetch"})).unwrap();
    (default, named)
}

fn setting(st: &AppState, key: &str) -> Option<Value> {
    settings::get::<Value>(&st.db, key).unwrap()
}

/// Hersir quits: its state is gone and its data free to open again.
async fn quit(st: AppState) {
    let data = st.data_dir.clone();
    drop(st);
    data_lock::released(&data).await;
}

/// Every row of the chats, their messages and queues, the runs and the settings, as text: to see that a call changed nothing.
fn dump(st: &AppState) -> Vec<String> {
    st.db.read(|c| {
        let mut out = vec![];
        for table in ["chat_threads", "chat_messages", "chat_queue", "runs", "settings", "pending_actions"] {
            let mut q = c.prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))?;
            let n = q.column_count();
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                out.push(format!("{table}: {:?}", (0..n).map(|i| format!("{:?}", r.get_ref(i))).collect::<Vec<_>>()));
            }
        }
        Ok(out)
    }).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn its_settings_go_at_the_first_start_without_it_once_and_again_after_a_restore_from_before() {
    let dir = tempfile::tempdir().unwrap();
    // a new install: nothing to delete, and the mark is set from the first start
    let st = gizai_lib::test_state(dir.path());
    assert_eq!(setting(&st, MARK).expect("marked at the first start")["deleted"], 0);
    // the data as a Hersir from before left it: its settings, its chats, and no mark
    let lead = chief(&st);
    let (default, named) = terminal_left(&st, &lead);
    settings::set(&st.db, "outside_auto_seen", &true).unwrap();
    st.db.write(None, |w| { assert_eq!(w.conn().execute("DELETE FROM settings WHERE key=?1", [MARK])?, 1); Ok(()) }).unwrap();
    quit(st).await;

    // the first start without the Chief in a terminal
    let st = gizai_lib::test_state(dir.path());
    for key in SETTINGS {
        assert_eq!(setting(&st, key), None, "{key} is gone");
    }
    let mark = setting(&st, MARK).expect("marked");
    assert_eq!(mark["deleted"], 3, "{mark}");
    assert_eq!(setting(&st, "outside_auto_seen"), Some(json!(true)), "other settings stay");
    for (id, title, text) in [(&default, "Chief in the terminal", "Moved KADE-1 to Review"), (&named, "Chief in the terminal · DSO", "DSO-12 is done")] {
        assert_eq!(chat::get_thread(&st.db, id).unwrap().title, title);
        let said: Vec<String> = chat::messages(&st.db, id).unwrap().into_iter().filter_map(|m| m.body_md).collect();
        assert_eq!(said, [text], "its chat stays to read: {title}");
    }
    // a setting by one of those names from now on isn't the start's to delete: it ran once
    settings::set(&st.db, "chief_terminal_chat", &default).unwrap();
    quit(st).await;

    let st = gizai_lib::test_state(dir.path());
    assert_eq!(setting(&st, "chief_terminal_chat"), Some(json!(default)), "the next start deletes nothing");
    assert_eq!(setting(&st, MARK), Some(mark.clone()), "and keeps the first start's mark");

    // a snapshot from before is restored: its settings are back and the mark isn't
    settings::set(&st.db, "chief_terminal_marks", &json!({"session-2": "Bash"})).unwrap();
    st.db.write(None, |w| { w.conn().execute("DELETE FROM settings WHERE key=?1", [MARK])?; Ok(()) }).unwrap();
    quit(st).await;
    let st = gizai_lib::test_state(dir.path());
    for key in SETTINGS {
        assert_eq!(setting(&st, key), None, "{key} is gone again");
    }
    assert_eq!(setting(&st, MARK).expect("marked again")["deleted"], 2);
    quit(st).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn its_chats_are_earlier_chats_to_read_never_the_main_chat_and_nothing_can_be_sent_there() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let lead = chief(&st);
    let (default, named) = terminal_left(&st, &lead);
    // with only those chats, the main chat is a new one: none of them
    let main = app_chat::main_chat(&st).unwrap();
    assert!(main.id != default && main.id != named, "{main:?}");
    assert_eq!(main.title, "Chat with the Chief");
    // and it stays that one, also when a terminal chat gets a newer answer (an old session's, read late)
    chat::add_message(&st.db, chat::NewMessage { thread_id: default.clone(), role: "agent".into(), author_id: Some(lead.clone()),
        body_md: Some("Later".into()), ..Default::default() }).unwrap();
    assert_eq!(app_chat::main_chat(&st).unwrap().id, main.id);

    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let device: Handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let call = |scope: &str, cmd: &str, args: Value| {
        let (handler, st, cmd) = (device.clone(), st.clone(), cmd.to_string());
        let caller = Caller { device_id: "11111111-1111-4111-8111-111111111111".into(), name: "MacBook".into(), scope: scope.into() };
        async move { tokio::task::spawn_blocking(move || handler(&st, &caller, &cmd, &args)).await.unwrap() }
    };
    let want = || Err((EARLIER.to_string(), "failed".to_string()));
    let before = dump(&st);
    for id in [&default, &named] {
        let args = json!({"threadId": id, "text": "Hello", "cli": null, "files": null});
        assert_eq!(call("full", "send_chat", args.clone()).await, want(), "{id}, from a device");
        assert_eq!(call("board", "send_chat", args).await, want(), "{id}, from a Board and chat only device");
        assert_eq!(call("full", "send_chat_queue", json!({"threadId": id})).await, want(), "{id}, Send now");
        let args = json!({"threadId": id, "cli": "claude_code", "noteId": "a-note"});
        assert_eq!(call("full", "answer_chat_on", args).await, want(), "{id}, Answer on");
        // the window's own functions: the same sentence
        assert_eq!(app_chat::send(&st, Some(id.clone()), "Hello".into(), None).await.err().as_deref(), Some(EARLIER), "{id}");
        assert_eq!(app_chat::send_queue(&st, id, None).await.err().as_deref(), Some(EARLIER), "{id}");
        assert_eq!(app_chat::answer_on(&st, id, "claude_code", "a-note", None).await.err().as_deref(), Some(EARLIER), "{id}");
    }
    assert_eq!(dump(&st), before, "nothing saved, queued or started");
    assert!(app_chat::live(&st).is_empty());
    // reading them still works, from a device too
    let read = call("board", "chat_messages", json!({"threadId": named})).await.unwrap();
    assert!(read.to_string().contains("DSO-12 is done"), "{read}");
    assert_eq!(app_chat::main_chat(&st).unwrap().id, main.id, "still the main chat");
}
