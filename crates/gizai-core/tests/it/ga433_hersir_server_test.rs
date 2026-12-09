//! GA-433 QA: the Chief's MCP server is called hersir, so a chat's tool messages name Hersir's tools
//! `mcp__hersir__<tool>`; messages kept from before have `mcp__gizai__<tool>`. Both count as Hersir's own where stored
//! messages are read: the chat's held cards (`messages_page`'s `held`) and the hand-over to a new session. An MCP server
//! named hersir or gizai (in any case) can't be added, and neither name is kept as an agent's own server's last state.
use gizai_core::chat::{self, NewMessage};
use gizai_core::db::Db;
use gizai_core::mcp_servers::{self, McpServer};
use gizai_core::model::*;
use gizai_core::{runs, seed, team};
use serde_json::json;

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
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let thread = chat::create_thread(&db, &s.you_id, &lead, "From before the rename").unwrap();
    let run = runs::create_chat(&db, &lead, &thread, "SESS", "/tmp/lead", "/tmp/r.jsonl").unwrap();
    C { db, you: s.you_id, lead, thread, run }
}

impl C {
    fn tool(&self, name: &str, tool: serde_json::Value) -> chat::ChatMessage {
        chat::add_message(&self.db, NewMessage { thread_id: self.thread.clone(), role: "tool".into(), author_id: Some(self.lead.clone()),
            tool_name: Some(name.into()), tool: Some(tool), run_id: Some(self.run.clone()), ..Default::default() }).unwrap()
    }
    fn say(&self, role: &str, text: &str) {
        let author = if role == "user" { self.you.clone() } else { self.lead.clone() };
        chat::add_message(&self.db, NewMessage { thread_id: self.thread.clone(), role: role.into(), author_id: Some(author), body_md: Some(text.into()),
            ..Default::default() }).unwrap();
    }
}

fn held(card: &str, identifier: &str) -> String {
    json!({ "on_hold": "approval", "task": { "id": card, "identifier": identifier, "hold_at": 5 } }).to_string()
}

#[test]
fn own_tool_takes_both_prefixes_and_nothing_else() {
    assert_eq!(chat::OWN_TOOL_PREFIXES, ["mcp__hersir__", "mcp__gizai__"]);
    assert_eq!(chat::own_tool("mcp__hersir__create_task"), Some("create_task"));
    assert_eq!(chat::own_tool("mcp__gizai__create_task"), Some("create_task"));
    for other in ["create_task", "Read", "mcp__otus__create_task", "mcp__hersirx__create_task", "mcp__Hersir__create_task", "mcp_hersir__x"] {
        assert_eq!(chat::own_tool(other), None, "{other}");
    }
}

#[test]
fn an_old_chats_holds_and_the_new_ones_are_its_held_cards_in_the_order_written() {
    let c = chat();
    c.say("user", "make them");
    let old_made = c.tool("mcp__gizai__create_task", json!({ "id": "c1", "input": {}, "result": held("t1", "GA-1"), "isError": false }));
    let old_moved = c.tool("mcp__gizai__move_task", json!({ "id": "c2", "input": {}, "result": held("t2", "GA-2"), "isError": false }));
    let new_updated = c.tool("mcp__hersir__update_task", json!({ "id": "c3", "input": {}, "result": held("t3", "GA-3"), "isError": false }));
    let new_made = c.tool("mcp__hersir__create_task", json!({ "id": "c4", "input": {}, "result": held("t4", "GA-4"), "isError": false }));
    let old_updated = c.tool("mcp__gizai__update_task", json!({ "id": "c5", "input": {}, "result": held("t5", "GA-5"), "isError": false }));
    // not holds: another server's tool of that name, one that looks like Hersir's, a tool that doesn't hold, a failed call
    c.tool("mcp__otus__create_task", json!({ "id": "c6", "input": {}, "result": held("t6", "GA-6"), "isError": false }));
    c.tool("mcp__hersirx__create_task", json!({ "id": "c7", "input": {}, "result": held("t7", "GA-7"), "isError": false }));
    c.tool("mcp__gizai__comment_task", json!({ "id": "c8", "input": {}, "result": held("t8", "GA-8"), "isError": false }));
    c.tool("mcp__hersir__move_task", json!({ "id": "c9", "input": {}, "result": held("t9", "GA-9"), "isError": true }));
    let page = chat::messages_page(&c.db, &c.thread, None, None, None).unwrap();
    let ids: Vec<&str> = page.held.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, [old_made.id.as_str(), old_moved.id.as_str(), new_updated.id.as_str(), new_made.id.as_str(), old_updated.id.as_str()]);
    // each keeps its own tool name, as stored
    assert_eq!(page.held.iter().map(|m| m.tool_name.as_deref().unwrap()).collect::<Vec<_>>(),
               ["mcp__gizai__create_task", "mcp__gizai__move_task", "mcp__hersir__update_task", "mcp__hersir__create_task", "mcp__gizai__update_task"]);
}

#[test]
fn the_hand_over_names_hersirs_tools_without_their_prefix_by_either_name() {
    let c = chat();
    c.say("user", "Look it up");
    let old = c.tool("mcp__gizai__get_task", json!({ "id": "t1", "input": { "task": "GA-12" } }));
    chat::set_tool_result(&c.db, &old.id, "{\"title\": \"Export\"}", false).unwrap();
    let new = c.tool("mcp__hersir__get_doc", json!({ "id": "t2", "input": { "doc": "Plan" } }));
    chat::set_tool_result(&c.db, &new.id, "{\"title\": \"Plan\"}", false).unwrap();
    let other = c.tool("mcp__otus__search", json!({ "id": "t3", "input": { "query": "x" } }));
    chat::set_tool_result(&c.db, &other.id, "[]", false).unwrap();
    c.say("agent", "Done");
    let h = chat::handover(&chat::messages(&c.db, &c.thread).unwrap(), chat::HANDOVER_CAP);
    assert!(h.lines().any(|l| l.starts_with("(You called get_task (") && l.contains("task: GA-12")), "{h}");
    assert!(h.lines().any(|l| l.starts_with("(You called get_doc (") && l.contains("doc: Plan")), "{h}");
    assert!(h.lines().any(|l| l.starts_with("(You called mcp__otus__search (")), "another server's tool keeps its name: {h}");
    assert!(!h.contains("mcp__gizai__") && !h.contains("mcp__hersir__"), "{h}");
}

#[test]
fn a_server_named_hersir_or_gizai_in_any_case_is_refused() {
    assert_eq!(mcp_servers::TAKEN, ["hersir", "gizai", "chrome-devtools"]);
    for name in ["hersir", "Hersir", "HERSIR", "gizai", "GizAi", "chrome-devtools"] {
        assert_eq!(mcp_servers::name_problem(&[], name, ""), Some(format!("{name} is Hersir's own: give the server another name")), "{name}");
    }
    for name in ["hersir2", "my-hersir", "gizai-old"] {
        assert_eq!(mcp_servers::name_problem(&[], name, ""), None, "{name}");
    }
    // and saving one fails with that reason
    let db = Db::open_in_memory().unwrap();
    seed::ensure_seed(&db, "Jeffrey").unwrap();
    for name in ["hersir", "gizai"] {
        let e = mcp_servers::save(&db, McpServer { name: name.into(), transport: "stdio".into(), command: "x-mcp".into(), ..Default::default() })
            .unwrap_err().to_string();
        assert!(e.contains(&format!("{name} is Hersir's own")), "{name}: {e}");
    }
    assert!(mcp_servers::list(&db).unwrap().iter().all(|s| !["hersir", "gizai"].contains(&s.name.as_str())));
    mcp_servers::save(&db, McpServer { name: "hersir2".into(), transport: "stdio".into(), command: "x-mcp".into(), ..Default::default() }).unwrap();
}

#[test]
fn an_agents_last_run_keeps_its_own_servers_states_not_hersirs_by_either_name() {
    let db = Db::open_in_memory().unwrap();
    seed::ensure_seed(&db, "Jeffrey").unwrap();
    let states: Vec<(String, String)> = [("hersir", "connected"), ("gizai", "failed"), ("otus", "failed"), ("wiki", "connected")]
        .iter().map(|(n, s)| (n.to_string(), s.to_string())).collect();
    mcp_servers::set_last_run(&db, "agent-1", &states).unwrap();
    let all = mcp_servers::last_runs(&db).unwrap();
    assert_eq!(all["agent-1"].keys().collect::<Vec<_>>(), ["otus", "wiki"], "hersir and gizai left out");
}
