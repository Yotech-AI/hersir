//! GA-433 QA: the Chief's MCP server is called hersir, so Claude Code names its tools `mcp__hersir__<tool>` and its
//! prompts say "hersir – Create Task".
//!
//! HT-4: the tests of the Chief in a terminal (`hersir chief`, its MCP config and GA-408's hook) went with it.
//! - A chat kept from before the rename, its tool messages named `mcp__gizai__…`: the phones' "The Chief waits for your
//!   OK" still names the cards its answers put on hold, as for `mcp__hersir__…`.
use gizai_core::chat::{self as core_chat, NewMessage};
use gizai_core::model::{AgentInput, HOLD_WAITING_FOR_OK, ProjectInput, TaskInput, TaskPatch};
use gizai_core::{projects, tasks, team};
use serde_json::json;

// ---- an old chat's held cards (any system) ----

#[test]
fn a_chat_from_before_with_mcp_gizai_tool_names_still_tells_its_held_cards_and_a_new_one_too() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let card = |title: &str| {
        let id = tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.clone(), title: title.into(), ..Default::default() }).unwrap();
        tasks::update(&st.db, &st.you_id, &id, TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Waiting for your OK".into()),
            hold_kind: Some(HOLD_WAITING_FOR_OK.into()), ..Default::default() }).unwrap();
        let t = tasks::get(&st.db, &id).unwrap();
        assert!(t.waits_for_your_ok(), "{title}");
        (id, t.identifier, t.hold_at)
    };
    let tells = |tool_names: &[&str]| {
        let thread = core_chat::create_thread(&st.db, &st.you_id, &lead, "Held cards").unwrap();
        let mut idents = vec![];
        for name in tool_names {
            let (id, identifier, at) = card(&format!("By {name}"));
            core_chat::add_message(&st.db, NewMessage { thread_id: thread.clone(), role: "tool".into(), author_id: Some(lead.clone()),
                tool_name: Some((*name).into()), tool: Some(json!({"id": format!("call-{name}"), "input": {}, "isError": false,
                    "result": json!({"on_hold": "needs_decision", "task": {"id": id, "identifier": identifier, "hold_at": at}}).to_string()})),
                ..Default::default() }).unwrap();
            idents.push(identifier);
        }
        let th = core_chat::get_thread(&st.db, &thread).unwrap();
        let msgs = core_chat::messages(&st.db, &thread).unwrap();
        (gizai_lib::notifications::waiting_for_ok(&st, &th, &msgs).map(|n| n.body), idents)
    };
    // a chat from before GA-433: its calls are mcp__gizai__…
    let (said, ids) = tells(&["mcp__gizai__create_task", "mcp__gizai__move_task", "mcp__gizai__update_task"]);
    assert_eq!(said, Some(format!("{} wait on hold for your OK", ids.join(", "))));
    // a chat since: mcp__hersir__…
    let (said, ids) = tells(&["mcp__hersir__create_task", "mcp__hersir__update_task"]);
    assert_eq!(said, Some(format!("{} wait on hold for your OK", ids.join(", "))));
    // not Hersir's: another server's create_task, a look-alike, a tool that doesn't hold
    let (said, _) = tells(&["mcp__otus__create_task", "mcp__hersirx__create_task", "mcp__gizai__comment_on_task"]);
    assert_eq!(said, None);
}
