//! GA-433 QA: the Chief's MCP server is called hersir in every MCP config Hersir writes for it, so Claude Code names its
//! tools `mcp__hersir__<tool>`. A CLI's init line from before the rename names it gizai: what reads an init line takes
//! both as Hersir's own (`mcp_run::is_hersir`), and no other name. HT-4: which tool is one of Hersir's own goes by
//! `mcp_run::hersir_tool` now (before, `gizai_mcp::hook::hersir_tool`, which went with the Chief in a terminal).
use gizai_agents::chat_stream::{ChatEvent, parse_line};
use gizai_agents::cli::{Kind, Parser};
use gizai_agents::mcp_run;
use gizai_agents::stream::{McpState, RunEvent};
use serde_json::json;

fn init(servers: &[(&str, &str)]) -> String {
    let list: Vec<_> = servers.iter().map(|(n, s)| json!({"name": n, "status": s})).collect();
    json!({"type": "system", "subtype": "init", "session_id": "S1", "model": "m", "tools": ["Read"], "mcp_servers": list}).to_string()
}

fn feed(line: &str) -> Vec<RunEvent> {
    let mut p = Parser::new(Kind::ClaudeCode);
    let mut out = p.line(line);
    out.extend(p.finish());
    out
}

#[test]
fn hersirs_own_server_is_hersir_and_gizai_was_its_name_before() {
    assert_eq!((mcp_run::HERSIR, mcp_run::HERSIR_BEFORE), ("hersir", "gizai"));
    for own in ["hersir", "gizai"] {
        assert!(mcp_run::is_hersir(own), "{own}");
    }
    for other in ["Hersir", "HERSIR", "Gizai", "hersir_", "hersir__notes", "hersir2", "gizai_", "chrome-devtools", "otus", ""] {
        assert!(!mcp_run::is_hersir(other), "{other:?} isn't Hersir's own");
    }
}

/// HT-4 (from GA-408's hook test): a tool is Hersir's own by its name `mcp__hersir__<tool>` alone, without the prefix;
/// not Claude Code's own tools, another server's (also one named like Hersir's), a look-alike, or the old name
/// `mcp__gizai__<tool>` (a server of yours may have that name).
#[test]
fn hersirs_own_tools_go_by_mcp_hersir_and_their_name_and_nothing_else_is_hersirs() {
    assert_eq!(mcp_run::HERSIR_TOOL, "mcp__hersir__");
    assert_eq!(mcp_run::HERSIR_TOOL, format!("mcp__{}__", mcp_run::HERSIR));
    for t in ["create_task", "move_task", "update_task", "comment", "memory_write", "archive_tasks", "ask_you", "start_chat", "update_agent",
              "attach_file", "list_tasks", "get_task", "read_file", "check_board", "memory_search", "x", "a_b"] {
        assert_eq!(mcp_run::hersir_tool(&format!("mcp__hersir__{t}")), Some(t), "{t}");
    }
    for name in ["Read", "Glob", "Grep", "Bash", "WebFetch", "WebSearch", "Edit", "mcp__otus__create_task", "mcp__hersirx__create_task",
                 "mcp__HERSIR__create_task", "mcp__Hersir__create_task", "mcp__hersir___create_task", "mcp__hersir__notes__create_task",
                 "mcp__hersir__a__x", "mcp__hersir___x", "mcp__hersir__", "hersir__create_task", "mcp__hersir_create_task",
                 "mcp__gizai__create_task", "mcp__gizai__move_task", "mcp__gizaix__create_task", "mcp__GIZAI__create_task", "create_task", ""] {
        assert_eq!(mcp_run::hersir_tool(name), None, "{name:?} isn't one of Hersir's tools");
    }
}

#[test]
fn a_chat_turns_init_line_reports_hersirs_status_by_either_name_and_no_other_servers() {
    let status = |line: &str| match parse_line(line).into_iter().next() {
        Some(ChatEvent::Init { mcp_status, .. }) => mcp_status,
        other => panic!("{other:?}"),
    };
    assert_eq!(status(&init(&[("hersir", "connected"), ("otus", "failed")])), Some("connected".into()));
    assert_eq!(status(&init(&[("otus", "connected"), ("hersir", "failed")])), Some("failed".into()));
    // a line from before GA-433
    assert_eq!(status(&init(&[("gizai", "connected")])), Some("connected".into()));
    // only other servers, or one that only looks like Hersir's: no status of Hersir's
    assert_eq!(status(&init(&[("otus", "connected"), ("hersir_x", "failed"), ("Hersir", "failed")])), None);
    assert_eq!(status(&init(&[])), None);
}

#[test]
fn a_runs_init_line_leaves_hersirs_own_server_out_of_its_states_and_notes_by_either_name() {
    let evs = feed(&init(&[("hersir", "failed"), ("gizai", "failed"), ("otus", "failed"), ("wiki", "connected")]));
    let notes: Vec<&str> = evs.iter().filter_map(|e| match e { RunEvent::Note { text } => Some(text.as_str()), _ => None }).collect();
    assert_eq!(notes.len(), 1, "{evs:?}");
    assert!(notes[0].starts_with("otus: failed to connect"), "{notes:?}");
    let states: Vec<&Vec<McpState>> = evs.iter().filter_map(|e| match e { RunEvent::McpServers { servers } => Some(servers), _ => None }).collect();
    assert_eq!(states, [&vec![McpState { name: "otus".into(), status: "failed".into() }, McpState { name: "wiki".into(), status: "connected".into() }]]);
    // only Hersir's: no notes, no states
    let evs = feed(&init(&[("hersir", "connected")]));
    assert!(evs.iter().all(|e| !matches!(e, RunEvent::Note { .. } | RunEvent::McpServers { .. })), "{evs:?}");
}

#[test]
fn a_chat_turns_config_holds_hersir_and_nothing_else() {
    // HT-20: Hersir keeps no MCP servers: the config it writes for a chat turn, a board check or a look at a question has
    // only its own server; the Chief's other servers are your CLI's own settings' (HT-17).
    let shim = json!({"type": "stdio", "command": "/opt/hersir/hersir-mcp", "args": [], "env": {"HERSIR_TOKEN": "t"}});
    let c = mcp_run::config(vec![(mcp_run::HERSIR.into(), shim.clone())]);
    assert_eq!(c["mcpServers"].as_object().unwrap().keys().collect::<Vec<_>>(), ["hersir"]);
    assert_eq!(c, json!({"mcpServers": {"hersir": shim}}));
    assert_eq!(c["mcpServers"]["hersir"], shim);
    assert!(c["mcpServers"].get("gizai").is_none(), "{c}");
}
