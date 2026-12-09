//! GA-433 QA: the Chief's MCP server is called hersir in every MCP config Hersir writes for it, so Claude Code names its
//! tools `mcp__hersir__<tool>`. A CLI's init line from before the rename names it gizai: what reads an init line takes
//! both as Hersir's own (`mcp_run::is_hersir`), and no other name. The terminal's Codex settings name it hersir.
use gizai_agents::chat_stream::{ChatEvent, parse_line};
use gizai_agents::chief_terminal as ct;
use gizai_agents::cli::{Kind, Parser};
use gizai_agents::mcp_run::{self, RunServer};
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
    assert_eq!(ct::SERVER, mcp_run::HERSIR, "the terminal's server has the chat's name");
    for own in ["hersir", "gizai"] {
        assert!(mcp_run::is_hersir(own), "{own}");
    }
    for other in ["Hersir", "HERSIR", "Gizai", "hersir_", "hersir__notes", "hersir2", "gizai_", "chrome-devtools", "otus", ""] {
        assert!(!mcp_run::is_hersir(other), "{other:?} isn't Hersir's own");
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
fn a_chat_turns_config_puts_hersir_first_and_the_chiefs_own_servers_after_it() {
    let shim = json!({"type": "stdio", "command": "/opt/hersir/hersir-mcp", "args": [], "env": {"HERSIR_TOKEN": "t"}});
    let otus = RunServer { name: "otus".into(), entry: json!({"type": "http", "url": "https://os.example/mcp"}), tools_off: vec![], known_tools: vec![] };
    let c = mcp_run::config(vec![(mcp_run::HERSIR.into(), shim.clone())], &[otus]);
    assert_eq!(c["mcpServers"].as_object().unwrap().keys().collect::<Vec<_>>(), ["hersir", "otus"]);
    assert_eq!(c["mcpServers"]["hersir"], shim);
    assert!(c["mcpServers"].get("gizai").is_none(), "{c}");
}
