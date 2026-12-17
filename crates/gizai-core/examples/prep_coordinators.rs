//! Prepares a copy of the demo data for the UI test of the Coordinators on screen (HT-48): Claude Code pointed at the fake chat
//! Claude, a Chief with Chat on, and each project's Coordinator (`coordinator::ensure_all`). The main chat has your message, the
//! Chief's answer and, after it, KADE's Coordinator's answer to a request the Chief handed on (HT-45's meta). KADE's Coordinator's
//! own thread has that request ("From the Chief:"), its tool row and its answer. The Chief's next turn calls hand_to_coordinator
//! for KADE (`fake-tool-calls.json` in the data folder's chat folder, which the first chat turn reads and removes) with a request
//! the fake answers after 3 s (FAKE_CHAT_SLOW), so the probe sees KADE's Coordinator work on it. Watching the boards (HT-64) is
//! off, so no board check at the start takes that file first.
//! usage: cargo run -p gizai-core --example prep_coordinators -- <data dir> <fake claude chat>
use gizai_core::{chat, coordinator, db::Db, model::*, projects, seed::ensure_seed, settings, team};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, fake) = (std::path::Path::new(&a[1]), &a[2]);
    let db = Db::open(&dir.join("gizai.db")).unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    settings::set(&db, "claude_bin", fake).unwrap();
    // HT-64: Hersir watches the boards and starts a board check of each project as it opens. Such a check is a chat turn of the
    // fake too, so it would read and remove fake-tool-calls.json (below) before the Chief's turn, and the Chief would hand
    // nothing on. The start checks the Chief's hand-over, not the board checks: watching the boards is off here.
    settings::set(&db, "watch_boards", &false).unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id,
        AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    coordinator::ensure_all(&db, &s.you_id).unwrap();
    let kade = projects::list(&db).unwrap().into_iter().find(|p| p.key == "KADE").expect("the demo's KADE");
    let kade_coordinator = coordinator::of(&db, &kade.id).unwrap().expect("KADE's Coordinator").actor_id;

    let say = |thread: &str, role: &str, author: &str, body: &str, meta: Option<serde_json::Value>| {
        chat::add_message(&db, chat::NewMessage { thread_id: thread.into(), role: role.into(), author_id: Some(author.into()),
                                                  body_md: Some(body.into()), meta, ..Default::default() }).unwrap();
    };
    // KADE's Coordinator's own thread: the Chief's request, its tool row, its answer
    let own = coordinator::thread(&db, &chief, &kade.id).unwrap();
    say(&own, "user", &chief, "From the Chief:\n\nList KADE's open cards", Some(coordinator::handed_meta(&[], None)));
    chat::add_message(&db, chat::NewMessage { thread_id: own.clone(), role: "tool".into(), author_id: Some(kade_coordinator.clone()),
        body_md: Some("list_tasks".into()), tool_name: Some("mcp__hersir__list_tasks".into()),
        tool: Some(json!({"id": "toolu_1", "input": {"project": "KADE"}, "result": "[]", "isError": false})), ..Default::default() }).unwrap();
    say(&own, "agent", &kade_coordinator, "KADE has three open cards.", None);

    // the main chat: your message, the Chief's answer, then KADE's Coordinator's answer
    let main = chat::create_thread(&db, &s.you_id, &chief, "What is open on KADE?").unwrap();
    say(&main, "user", &s.you_id, "What is open on KADE?", None);
    say(&main, "agent", &chief, "I asked KADE's Coordinator.", None);
    say(&main, "agent", &kade_coordinator, "KADE has three open cards.",
        Some(json!({"kind": coordinator::MAIN_CHAT_KIND, "project": "KADE", "thread": own})));

    let chat_dir = dir.join("chat");
    std::fs::create_dir_all(&chat_dir).unwrap();
    std::fs::write(chat_dir.join("fake-tool-calls.json"),
        json!([["hand_to_coordinator", {"project": "KADE", "request_md": "FAKE_CHAT_SLOW Check the KADE board"}]]).to_string()).unwrap();
}
