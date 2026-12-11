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
    chat::add_item(&st.db, chief, &main, &new, None).unwrap().item.id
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
