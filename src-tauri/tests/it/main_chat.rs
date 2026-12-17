//! HT-6: you write in one chat, the main chat, and a message that names no chat goes there. A test of a rule that holds per
//! chat (a mark, a limit, what a session knows) needs more than one chat you can write in: it makes each the main chat with
//! these before it sends. Shared by the tests beside it.
#![allow(dead_code)] // on Windows the tests that use these are left out

use gizai_core::{chat, settings, team};
use gizai_lib::AppState;

/// `thread` is the chat you write in from now on.
pub fn write_in(st: &AppState, thread: &str) {
    settings::set(&st.db, chat::MAIN_CHAT, &thread.to_string()).unwrap();
}

/// A new, empty chat of yours with the Chief, which is the one you write in from now on: its id.
pub fn fresh(st: &AppState) -> String {
    let chief = team::chat_agent(&st.db).unwrap().expect("a Chief");
    let id = chat::create_thread(&st.db, &st.you_id, &chief.actor_id, "Another chat").unwrap();
    write_in(st, &id);
    id
}

/// HT-7: the Chief `chief` asks you something in the main chat, as its ask_you tool does, with no run behind it: the item's id.
pub fn asks(st: &AppState, chief: &str, title: &str, kind: &str, tasks: &[String], body: &str) -> String {
    let (main, _) = chat::main_thread(&st.db, &st.you_id, chief).unwrap();
    let new = chat::NewItem { title: title.into(), kind: kind.into(), task_ids: tasks.to_vec(), body_md: body.into(), ..Default::default() };
    chat::add_item(&st.db, chief, &main, &new).unwrap().item.id
}

/// For a message in `thread`, or in a new chat (None): that chat, which is the one you write in from now on.
pub fn in_chat(st: &AppState, thread: Option<String>) -> Option<String> {
    Some(match thread {
        Some(id) => {
            write_in(st, &id);
            id
        }
        None => fresh(st),
    })
}

/// HT-46: a project's work (its cards, runs, comments, files and merges) is its Coordinator's now: the Chief's own chat refuses
/// it. The own thread of the Coordinator of the project with key `key`, made when it isn't there yet (and the Coordinator
/// with it): its id.
pub fn coordinator_thread(st: &AppState, key: &str) -> String {
    let project = project_id(st, key);
    gizai_core::coordinator::ensure(&st.db, &st.you_id, &project).unwrap();
    gizai_core::coordinator::thread(&st.db, &st.you_id, &project).unwrap()
}

/// HT-46: who makes a call in `thread`: the Coordinator of its project in a Coordinator's own thread, else `chief`.
pub fn actor_in(st: &AppState, thread: &str, chief: &str) -> String {
    match gizai_core::coordinator::thread_project(&st.db, thread).unwrap() {
        Some(p) => gizai_core::coordinator::of(&st.db, &p).unwrap().expect("its Coordinator").actor_id,
        None => chief.to_string(),
    }
}

/// HT-46: `text` from you to the Coordinator of the project with key `key`, in its own thread, and its turn on it (at most
/// 30 s): that thread and the turn's summary.
pub async fn coordinator_turn(st: &AppState, key: &str, text: &str) -> (String, gizai_lib::chat::TurnSummary) {
    let sent = gizai_lib::coordinator::send(st, &project_id(st, key), text, &st.you_id).await.unwrap();
    let summary = tokio::time::timeout(std::time::Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    (sent.thread_id, summary)
}

fn project_id(st: &AppState, key: &str) -> String {
    gizai_core::projects::list(&st.db).unwrap().into_iter().find(|p| p.key == key).unwrap_or_else(|| panic!("project {key}")).id
}
