//! HT-104 QA: Grok Build's kind (`kinds::grok`, `grok agent stdio`) on ACP's wire.
//! - Its row: key `grok`, last of the rows, runs the chat, `grok login`, keeps `XAI_API_KEY`.
//! - Hersir's tool through `use_tool` (`{tool_name: "hersir__<tool>", tool_input}`) reads as `mcp__hersir__<tool>` and never
//!   asks; another server's (`github__create_issue`) reads as `mcp__github__create_issue` and asks, as a tool from outside
//!   Hersir (HT-18). A question that gives only a title names the tool as its call did.
//! - It signs in with `authenticate` and `cached_token` when `initialize` offers it.
//! - Its `_x.ai/*` notifications, a user MCP server that is `unavailable`, and a reply with an id Hersir didn't send
//!   (`skills-reload`) fail nothing and show no error.
//! - Its run's environment: `GROK_MEMORY=0`, and your Claude Code setup off (`GROK_CLAUDE_*_ENABLED=false`) unless the entry's
//!   switch is on; a line of the entry's own wins.
//! - With the node fake as Grok Build (`FAKE_KIND=grok`): an answer calls Hersir's tool through `use_tool` with no question,
//!   and ends with its text, although a user MCP server is unavailable; the fake gets the run's switches.
use std::time::Duration;

use gizai_agents::chat_stream::ChatEvent;
use gizai_agents::cli::Kind;
use gizai_agents::kinds::{self, grok};
use gizai_agents::process::{self, Answer, Caps, Exec};
use gizai_agents::wire::{Asks, McpServer, Turn, Wire};
use gizai_agents::wires::acp::{self, AcpWire};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-acp.cjs");

fn turn() -> Turn {
    Turn {
        prompt: "What runs?".into(), session: None, instructions: Some("You are the Chief.".into()), model: None, effort: None,
        cwd: "/w".into(), dirs: vec![],
        mcp: vec![McpServer { name: "hersir".into(), command: "/x/hersir-mcp".into(), args: vec![], env: vec![] }],
        asks: Asks::Chat, ephemeral: false,
    }
}

fn parse(lines: &[String]) -> Vec<Value> {
    lines.iter().map(|l| serde_json::from_str(l.trim()).unwrap()).collect()
}

/// Grok Build 1.0.112's `initialize` answer, as its recording has it: no `agentInfo`, the version in `_meta`.
fn grok_init() -> String {
    json!({"jsonrpc": "2.0", "id": acp::ID_INITIALIZE, "result": {"protocolVersion": 1,
        "agentCapabilities": {"loadSession": false, "sessionCapabilities": {"resume": {}, "close": {}}},
        "authMethods": [{"id": "cached_token", "name": "Cached token", "description": "Cached token from ~/.grok/auth.json"},
                        {"id": "grok.com", "name": "grok.com"}],
        "_meta": {"agentVersion": "1.0.112", "defaultAuthMethodId": "cached_token"}}}).to_string()
}

/// A wire with Grok Build's habits, signed in and prompting in session s1.
fn prompting() -> AcpWire {
    let mut w = AcpWire::new(turn(), grok::HABITS);
    w.open();
    let sent = parse(&w.line(&grok_init()).write);
    assert_eq!((sent[0]["method"].as_str(), &sent[0]["params"]), (Some("authenticate"), &json!({"methodId": "cached_token"})));
    let sent = parse(&w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_AUTHENTICATE, "result": {}}).to_string()).write);
    assert_eq!(sent[0]["method"], "session/new");
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1"}}).to_string());
    assert_eq!(parse(&out.write)[0]["method"], "session/prompt");
    w
}

fn upd(u: Value) -> String {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": u}}).to_string()
}

fn ask(id: i64, call: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {"sessionId": "s1", "toolCall": call,
        "options": [{"optionId": "allow-once", "kind": "allow_once"}, {"optionId": "allow-always", "kind": "allow_always"},
                    {"optionId": "reject-once", "kind": "reject_once"}]}}).to_string()
}

#[test]
fn its_row_runs_the_chat_signs_in_with_grok_login_and_keeps_the_xai_key() {
    assert_eq!(Kind::parse("grok"), Some(Kind::Grok));
    assert_eq!(Kind::Grok.key(), "grok");
    assert!(Kind::Grok.speaks_acp() && Kind::Acp.speaks_acp() && Kind::OpenCode.speaks_acp() && !Kind::ClaudeCode.speaks_acp());
    assert_eq!(kinds::ROWS.len(), 8, "HT-103: OpenCode, then HT-104: Grok Build, then HT-107: Antigravity, then HT-105: Muse Code");
    let row = kinds::row(Kind::Grok);
    assert_eq!((row.key, row.kind), ("grok", Kind::Grok));
    assert_eq!(kinds::ROWS[5].key, "grok", "before HT-107's Antigravity in Settings' order");
    assert!(row.can.chat && row.can.asks && row.can.always_allow, "{:?}", row.can);
    assert!(kinds::can("grok").chat);
    assert_eq!(row.login_hint, Some("grok login"));
    assert_eq!(row.keeps, &["XAI_API_KEY"]);
    assert_eq!(gizai_agents::run_env::own(Kind::Grok), &["XAI_API_KEY"]);
    assert_eq!(grok::HABITS.sign_in_line(), "Not signed in: run `grok login` in a terminal, then try again.");
}

#[test]
fn hersirs_tool_through_use_tool_is_hersirs_own_and_another_servers_stays_from_outside() {
    let own = grok::tool_name("use_tool", &json!({"tool_name": "hersir__get_overview", "tool_input": {}}));
    assert_eq!(own, "mcp__hersir__get_overview");
    assert_eq!(grok::hersir_tool(&own), Some("get_overview"));
    let other = grok::tool_name("use_tool", &json!({"tool_name": "github__create_issue", "tool_input": {"title": "x"}}));
    assert_eq!(other, "mcp__github__create_issue");
    assert_eq!(grok::hersir_tool(&other), None, "a tool from outside Hersir");
    // a call named so itself, and Grok's own tools as they are
    assert_eq!(grok::tool_name("hersir__create_task", &json!({})), "mcp__hersir__create_task");
    assert_eq!(grok::tool_name("list_dir", &json!({"path": "."})), "list_dir");
    assert_eq!(grok::tool_name("run_terminal_cmd", &json!({"command": "ls"})), "run_terminal_cmd");
    // not a tool name of Hersir's server: stays as it is, never Hersir's own
    for odd in ["hersir___x", "hersir__a__b", "hersir__"] {
        let n = grok::tool_name("use_tool", &json!({"tool_name": odd}));
        assert_eq!(grok::hersir_tool(&n), None, "{odd} → {n}");
    }
    // a use_tool whose input has no tool name stays use_tool
    assert_eq!(grok::tool_name("use_tool", &json!({"tool_input_file": "/x"})), "use_tool");
}

#[test]
fn on_the_wire_hersirs_tool_through_use_tool_never_asks_and_another_servers_asks() {
    let mut w = prompting();
    // Hersir's own: allowed once at once, never shown
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "use_tool", "kind": "other", "status": "pending",
        "rawInput": {"tool_name": "hersir__get_overview", "tool_input": {}}})));
    let out = w.line(&ask(7, json!({"toolCallId": "c1", "title": "use_tool", "rawInput": {"tool_name": "hersir__get_overview", "tool_input": {}}})));
    assert!(!out.events.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { .. })), "{:?}", out.events);
    let sent = parse(&out.write);
    assert_eq!(sent[0]["id"], 7);
    assert_eq!(sent[0]["result"]["outcome"], json!({"outcome": "selected", "optionId": "allow-once"}));

    // another server's: asks, by its name as Hersir reads it
    let input = json!({"tool_name": "github__create_issue", "tool_input": {"title": "x"}});
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c2", "title": "use_tool", "kind": "other", "status": "pending", "rawInput": input})));
    let out = w.line(&ask(8, json!({"toolCallId": "c2", "title": "use_tool", "rawInput": input})));
    assert!(out.write.is_empty(), "it waits for your answer: {:?}", out.write);
    let asked: Vec<&str> = out.events.iter().filter_map(|e| match e { ChatEvent::PermissionAsk { tool, .. } => Some(tool.as_str()), _ => None }).collect();
    assert_eq!(asked, ["mcp__github__create_issue"]);

    // a question that gives only a title ("Use tool") names the tool as its call did: Hersir's, so no question
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c3", "title": "use_tool", "kind": "other", "status": "pending",
        "rawInput": {"tool_name": "hersir__create_task", "tool_input": {}}})));
    let out = w.line(&ask(9, json!({"toolCallId": "c3", "title": "Use tool"})));
    assert!(!out.events.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { .. })), "{:?}", out.events);
    assert_eq!(parse(&out.write)[0]["id"], 9);
}

#[test]
fn its_x_ai_notifications_an_unavailable_server_and_a_reply_hersir_didnt_ask_for_fail_nothing() {
    let mut w = prompting();
    let mut evs = vec![];
    let mut write = vec![];
    for line in [
        json!({"jsonrpc": "2.0", "method": "_x.ai/session/setup", "params": {"sessionId": "s1", "phase": "mcp"}}).to_string(),
        json!({"jsonrpc": "2.0", "method": "_x.ai/mcp/servers_updated", "params": {"servers": [{"name": "server-1"}]}}).to_string(),
        json!({"jsonrpc": "2.0", "method": "_x.ai/mcp/server_status", "params": {"name": "server-1", "status": "unavailable"}}).to_string(),
        json!({"jsonrpc": "2.0", "method": "_x.ai/something_new", "params": {}}).to_string(),
        json!({"jsonrpc": "2.0", "id": "skills-reload", "result": {"skills": []}}).to_string(),
        json!({"jsonrpc": "2.0", "id": "skills-reload", "error": {"code": -32603, "message": "boom"}}).to_string(),
        upd(json!({"sessionUpdate": "agent_message_chunk", "messageId": "m1", "content": {"type": "text", "text": "Hi."}})),
        json!({"jsonrpc": "2.0", "method": "_x.ai/session/prompt_complete", "params": {"sessionId": "s1"}}).to_string(),
        json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "result": {"stopReason": "end_turn"}}).to_string(),
    ] {
        let out = w.line(&line);
        evs.extend(out.events);
        write.extend(out.write);
    }
    assert!(write.is_empty(), "nothing to answer: {write:?}");
    let results: Vec<(bool, &str)> = evs.iter().filter_map(|e| match e { ChatEvent::Result { is_error, text, .. } => Some((*is_error, text.as_str())), _ => None }).collect();
    assert_eq!(results, [(false, "Hi.")], "{evs:?}");
}

#[test]
fn a_run_starts_with_its_memory_and_your_claude_code_setup_off_unless_the_switch_is_on() {
    let off = grok::run_env(&[("PATH".into(), "/bin".into())], false);
    let get = |env: &[(String, String)], k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    assert_eq!(get(&off, "PATH").as_deref(), Some("/bin"), "the entry's lines stay");
    assert_eq!(get(&off, "GROK_MEMORY").as_deref(), Some("0"), "A7");
    for name in grok::CLAUDE_SETUP {
        assert_eq!(get(&off, name).as_deref(), Some("false"), "{name}");
    }
    assert_eq!(grok::CLAUDE_SETUP.len(), 5);
    assert!(grok::CLAUDE_SETUP.contains(&"GROK_CLAUDE_MCPS_ENABLED") && grok::CLAUDE_SETUP.contains(&"GROK_CLAUDE_HOOKS_ENABLED"));

    let on = grok::run_env(&[], true);
    assert_eq!(get(&on, "GROK_MEMORY").as_deref(), Some("0"), "memory stays off");
    assert!(grok::CLAUDE_SETUP.iter().all(|n| get(&on, n).is_none()), "your settings decide: {on:?}");

    // a line of the entry's own wins, and nothing is set twice
    let mine = grok::run_env(&[("GROK_MEMORY".into(), "1".into()), ("GROK_CLAUDE_HOOKS_ENABLED".into(), "true".into())], false);
    assert_eq!(get(&mine, "GROK_MEMORY").as_deref(), Some("1"));
    assert_eq!(get(&mine, "GROK_CLAUDE_HOOKS_ENABLED").as_deref(), Some("true"));
    assert_eq!(mine.iter().filter(|(k, _)| k == "GROK_MEMORY" || k == "GROK_CLAUDE_HOOKS_ENABLED").count(), 2);
}

#[test]
fn a_cards_run_and_a_chat_turn_start_grok_agent_stdio() {
    let spec = gizai_agents::cli::CliSpec { kind: Kind::Grok, bin: "/x/grok".into(), env: grok::run_env(&[], false), args: "ignored".into() };
    let exec = (kinds::row(Kind::Grok).task)(&spec, &gizai_agents::cli::TaskRun::default());
    assert_eq!(exec.args, ["agent", "stdio"]);
    assert_eq!(exec.kind, Some(Kind::Grok));
    assert!(exec.env.iter().any(|(k, v)| k == "GROK_MEMORY" && v == "0"));
    assert!(exec.stdin.is_empty(), "the prompt goes in through the wire");
}

// ---- with the node fake as Grok Build ----

/// A stand-in for Hersir's MCP server, in node: initialize, tools/list (get_overview) and tools/call.
fn mcp_server(dir: &std::path::Path) -> McpServer {
    let path = dir.join("fake-hersir-mcp.cjs");
    std::fs::write(&path, r#"
const rl = require("readline").createInterface({ input: process.stdin });
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
rl.on("line", (l) => {
  const m = JSON.parse(l);
  if (m.id === undefined) return;
  if (m.method === "initialize") return out({ jsonrpc: "2.0", id: m.id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "hersir", version: "0" } } });
  if (m.method === "tools/list") return out({ jsonrpc: "2.0", id: m.id, result: { tools: [{ name: "get_overview" }] } });
  if (m.method === "tools/call") return out({ jsonrpc: "2.0", id: m.id, result: { content: [{ type: "text", text: "the board: 3 cards" }] } });
});
rl.on("close", () => process.exit(0));
"#).unwrap();
    McpServer { name: "hersir".into(), command: "node".into(), args: vec![path.display().to_string()], env: vec![] }
}

#[tokio::test]
async fn with_the_fake_grok_calls_hersirs_tool_through_use_tool_without_a_question_and_gets_the_runs_switches() {
    for claude_setup in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env = grok::run_env(&[("FAKE_ACP_DIR".into(), dir.path().display().to_string()), ("FAKE_KIND".into(), "grok".into()),
                                  ("HOME".into(), home.display().to_string())], claude_setup);
        let mut args = vec![FAKE.to_string()];
        args.extend(grok::ARGS.map(String::from));
        let exec = Exec { bin: "node".into(), args, env, kind: Some(Kind::Grok), ..Exec::default() };
        let cwd = dir.path().join("work");
        std::fs::create_dir_all(&cwd).unwrap();
        let t = Turn { prompt: "What is on the board?".into(), mcp: vec![mcp_server(dir.path())], cwd: cwd.clone(), ..turn() };
        let caps = Caps { max_time: Duration::from_secs(60), max_tool_calls: 100, after_result: Duration::from_secs(10) };
        let mut h = process::spawn_exec::<ChatEvent, _>(&exec, &cwd, &dir.path().join("run.jsonl"), caps, AcpWire::new(t, grok::HABITS)).unwrap();
        let mut evs = vec![];
        while let Some(e) = tokio::time::timeout(Duration::from_secs(30), h.events.recv()).await.expect("the fake answered in time") {
            if let ChatEvent::PermissionAsk { request_id, tool, .. } = &e {
                h.answer(request_id, Answer::Deny { message: "no".into() }).unwrap();
                panic!("asked about {tool}");
            }
            evs.push(e);
        }
        let result = evs.iter().find_map(|e| match e { ChatEvent::Result { is_error, text, .. } => Some((*is_error, text.clone())), _ => None });
        assert_eq!(result, Some((false, "Here is the overview.".into())), "{evs:?}");
        assert!(evs.iter().any(|e| matches!(e, ChatEvent::ToolUse { name, .. } if name == "mcp__hersir__get_overview")), "{evs:?}");
        let calls: Vec<Value> = std::fs::read_to_string(dir.path().join("fake-acp-calls.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let call = &calls[0];
        assert_eq!(call["argv"], json!(["agent", "stdio"]));
        let auth = call["requests"].as_array().unwrap().iter().find(|r| r["method"] == "authenticate").expect("authenticate");
        assert_eq!(auth["params"]["methodId"], "cached_token");
        assert_eq!(call["env"]["GROK_MEMORY"], "0");
        for name in grok::CLAUDE_SETUP {
            let want = if claude_setup { Value::Null } else { json!("false") };
            assert_eq!(call["env"][name], want, "switch {claude_setup}: {name}");
        }
        assert!(!home.join(".grok").exists(), "Hersir writes nothing in ~/.grok");
    }
}

// ---- QA round 2: the version, and Grok Build 1.0.112's own recording ----

const RECORDING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/grok-1.0.112.jsonl");

#[test]
fn the_version_is_read_from_agent_info_else_from_grok_1x_meta_agent_version() {
    assert_eq!(acp::agent_version(&json!({"agentInfo": {"name": "grok", "version": "2.0.21"}})).as_deref(), Some("2.0.21"));
    assert_eq!(acp::agent_version(&json!({"_meta": {"agentVersion": "1.0.112"}})).as_deref(), Some("1.0.112"), "Grok Build 1.x");
    let both = json!({"agentInfo": {"version": "2.0.21"}, "_meta": {"agentVersion": "1.0.112"}});
    assert_eq!(acp::agent_version(&both).as_deref(), Some("2.0.21"), "ACP's own field first");
    let empty = json!({"agentInfo": {"version": "  "}, "_meta": {"agentVersion": " 1.0.112 "}});
    assert_eq!(acp::agent_version(&empty).as_deref(), Some("1.0.112"), "an empty agentInfo.version passes to _meta, trimmed");
    assert_eq!(acp::agent_version(&json!({"agentInfo": {"name": "x"}})), None);
    assert_eq!(acp::agent_version(&json!({"_meta": {"agentVersion": 1}})), None, "not a string");
    assert_eq!(acp::agent_version(&Value::Null), None);
}

#[test]
fn the_wire_keeps_the_version_of_grok_1x_from_its_initialize_answer() {
    let mut w = AcpWire::new(turn(), grok::HABITS);
    assert_eq!(w.version(), None, "before initialize");
    w.open();
    w.line(&grok_init());
    assert_eq!(w.version(), Some("1.0.112"));
}

/// The recording's events, through the wire with `habits`.
fn replayed(habits: acp::Habits) -> acp::Replayed {
    acp::replay(&std::fs::read_to_string(RECORDING).unwrap(), habits).unwrap_or_else(|e| panic!("the recording: {e}"))
}

#[test]
fn grok_build_1_0_112s_recording_replays_through_the_wire_on_its_own_habits() {
    let r = replayed(grok::HABITS);
    assert_eq!(r.version.as_deref(), Some("1.0.112"), "from initialize's _meta.agentVersion");
    let methods: Vec<&str> = r.sent.iter().filter_map(|v| v["method"].as_str()).collect();
    assert_eq!(methods, ["initialize", "authenticate", "session/new", "session/prompt"], "{:?}", r.sent);
    assert_eq!(r.sent[1]["params"], json!({"methodId": "cached_token"}), "its cached login, offered by its initialize");
    // the session/new and the prompt are the recording's session, with Hersir's own ids
    assert_eq!(r.sent[2]["id"], acp::ID_NEW);
    assert_eq!(r.sent[3]["id"], acp::ID_PROMPT);
    assert_eq!(r.sent[3]["params"]["sessionId"], "00000000-0000-7000-8000-00000000a6e3", "the session its session/new gave");

    // the list_dir tool call, and the answer: "Hi." … hello.txt, ending with end_turn and no error
    let tools: Vec<&str> = r.events.iter().filter_map(|e| match e { ChatEvent::ToolUse { name, .. } => Some(name.as_str()), _ => None }).collect();
    assert_eq!(tools, ["list_dir"], "{:?}", r.events);
    assert!(!r.events.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { .. })), "listing a folder asked nothing");
    let results: Vec<(bool, &str, &str)> = r.events.iter()
        .filter_map(|e| match e { ChatEvent::Result { is_error, subtype, text, .. } => Some((*is_error, subtype.as_str(), text.as_str())), _ => None })
        .collect();
    assert_eq!(results.len(), 1, "{results:?}");
    let (is_error, subtype, text) = results[0];
    assert!(!is_error, "{subtype}: {text}");
    assert!(text.contains("hello.txt"), "{text}");
    let said: String = r.events.iter().filter_map(|e| match e { ChatEvent::Delta { text } | ChatEvent::Text { text } => Some(text.as_str()), _ => None }).collect();
    assert!(said.contains("Hi") || text.contains("Hi"), "said: {said} / {text}");
    // the six unavailable MCP servers, the _x.ai lines and the skills-reload reply show nothing
    for e in &r.events {
        let shown = format!("{e:?}");
        assert!(!shown.contains("server-1") && !shown.contains("handshake failed") && !shown.contains("skills-reload"), "{shown}");
        if let ChatEvent::ToolResult { is_error, text, .. } = e {
            assert!(!is_error, "{text}");
        }
    }
}

#[test]
fn grok_build_1_0_112s_recording_replays_on_any_acp_cli_too_and_its_init_names_the_cached_login() {
    let r = replayed(acp::ANY);
    assert_eq!(r.version.as_deref(), Some("1.0.112"));
    let methods: Vec<&str> = r.sent.iter().filter_map(|v| v["method"].as_str()).collect();
    assert_eq!(methods, ["initialize", "session/new", "session/prompt"], "ANY sends no authenticate");
    assert!(r.events.iter().any(|e| matches!(e, ChatEvent::Result { is_error: false, .. })), "{:?}", r.events);

    // what the recording's initialize says, as the kind counts on it
    let text = std::fs::read_to_string(RECORDING).unwrap();
    let init: Value = text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|v| v.get("got").filter(|g| g["id"] == acp::ID_INITIALIZE).cloned()).expect("initialize's answer");
    let result = &init["result"];
    assert!(result.get("agentInfo").is_none(), "1.x has no agentInfo");
    assert_eq!(result["_meta"]["agentVersion"], "1.0.112");
    assert_eq!(result["_meta"]["defaultAuthMethodId"], "cached_token");
    let ids: Vec<&str> = result["authMethods"].as_array().unwrap().iter().filter_map(|m| m["id"].as_str()).collect();
    assert!(ids.contains(&"cached_token"), "{ids:?}");
}

#[test]
fn grok_build_1_0_112s_recording_holds_no_private_data() {
    let text = std::fs::read_to_string(RECORDING).unwrap();
    let header: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!((header["recording"].as_str(), header["kind"].as_str(), header["version"].as_str()), (Some("acp"), Some("grok"), Some("1.0.112")));
    assert!(text.lines().all(|l| serde_json::from_str::<Value>(l).is_ok()), "every line is JSON");
    for bad in ["/home/", "/Users/", "C:\\\\Users", "Bearer ", "xai-", "sk-", "eyJ", "jefsev", "Jefsev", "jeffrey", "Jeffrey", "sevinga", "yotech", "oranjeuil"] {
        assert!(!text.contains(bad), "the recording has {bad}");
    }
    for home in ["HOME", "USERPROFILE"].iter().filter_map(|k| std::env::var(k).ok()).filter(|h| h.len() > 3) {
        assert!(!text.contains(&home), "the recording has the home folder");
    }
    // no email address, and every URL is example.com's
    let at = regex_free_emails(&text);
    assert!(at.is_empty(), "{at:?}");
    for (i, _) in text.match_indices("://") {
        let rest = &text[i + 3..];
        assert!(rest.starts_with("mcp.example.com/"), "a URL that isn't example.com's: {}", &rest[..rest.len().min(40)]);
    }
}

/// Words with an @ between a name and a domain with a dot (an email address), without a regex crate.
fn regex_free_emails(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || "@._%+-".contains(c)))
        .filter(|w| w.split_once('@').is_some_and(|(n, d)| !n.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')))
        .map(str::to_string).collect()
}

// ---- the version read for Settings → Coding CLIs (kinds::acp::version) ----

fn fake_grok(dir: &std::path::Path, env: &[(&str, &str)]) -> Exec {
    let spec = gizai_agents::cli::CliSpec { kind: Kind::Grok, bin: "node".into(),
        env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).chain([("FAKE_ACP_DIR".to_string(), dir.display().to_string())]).collect(),
        args: String::new() };
    let start = kinds::row(Kind::Grok).version.expect("Grok Build's row reads its version");
    let mut exec = start(&spec);
    assert_eq!(exec.args, ["agent", "stdio"], "as a run starts it");
    exec.args.insert(0, FAKE.to_string());
    exec
}

#[test]
fn only_grok_builds_and_codexs_rows_read_a_version_from_initialize() {
    // HT-102: Codex's app server gives its version in its answer to `initialize` too
    for row in &kinds::ROWS {
        // HT-107: Antigravity's too (`agentInfo.version`); HT-105: Muse Code's too
        assert_eq!(row.version.is_some(), matches!(row.kind, Kind::Grok | Kind::Codex | Kind::Antigravity | Kind::Muse), "{}", row.key);
    }
}

#[test]
fn settings_reads_grok_1x_and_2x_versions_from_initialize_alone_and_starts_no_session() {
    let dir = tempfile::tempdir().unwrap();
    let t0 = std::time::Instant::now();
    let v1 = kinds::acp::version(&fake_grok(dir.path(), &[("FAKE_KIND", "grok")]), dir.path(), kinds::acp::VERSION_LIMIT);
    assert_eq!(v1, Ok(Some("1.0.112".into())), "1.x: _meta.agentVersion");
    let v2 = kinds::acp::version(&fake_grok(dir.path(), &[("FAKE_KIND", "grok"), ("FAKE_GROK_AGENT_INFO", "2.0.21")]), dir.path(), kinds::acp::VERSION_LIMIT);
    assert_eq!(v2, Ok(Some("2.0.21".into())), "2.x: agentInfo.version");
    let other = kinds::acp::version(&fake_grok(dir.path(), &[]), dir.path(), kinds::acp::VERSION_LIMIT);
    assert_eq!(other, Ok(Some("0.0.1".into())), "any ACP CLI's agentInfo");
    assert!(t0.elapsed() < Duration::from_secs(9), "each read ends once it answered: {:?}", t0.elapsed());
    // ended before its stdin closed: the fake recorded no turn, and no session was opened
    assert!(!dir.path().join("fake-acp-calls.jsonl").exists(), "no turn of the fake was recorded");
    assert!(!dir.path().join("fake-acp-sessions.json").exists(), "no session");
}

#[test]
fn a_version_read_that_gets_no_answer_fails_within_its_limit() {
    let dir = tempfile::tempdir().unwrap();
    let node = |script: &str| Exec { bin: "node".into(), args: vec!["-e".into(), script.into()], kind: Some(Kind::Grok), ..Exec::default() };
    // never answers: the limit
    let t0 = std::time::Instant::now();
    let silent = kinds::acp::version(&node("setInterval(() => {}, 1000)"), dir.path(), Duration::from_secs(1));
    assert!(silent.as_ref().is_err_and(|e| e.contains("within 1 seconds")), "{silent:?}");
    assert!(t0.elapsed() < Duration::from_secs(6), "ended after its limit: {:?}", t0.elapsed());
    // ends first
    let gone = kinds::acp::version(&node("process.exit(0)"), dir.path(), Duration::from_secs(5));
    assert!(gone.as_ref().is_err_and(|e| e.contains("ended before")), "{gone:?}");
    // answers initialize with an error; a notification and another id first are passed over
    let script = r#"require("readline").createInterface({input: process.stdin}).on("line", () => {
        const o = (m) => process.stdout.write(JSON.stringify(m) + "\n");
        o({jsonrpc: "2.0", method: "_x.ai/session/setup", params: {}});
        o({jsonrpc: "2.0", id: "skills-reload", result: {}});
        o({jsonrpc: "2.0", id: 1, error: {code: -32603, message: "no"}}); });"#;
    let err = kinds::acp::version(&node(script), dir.path(), Duration::from_secs(5));
    assert!(err.as_ref().is_err_and(|e| e.contains("with an error: no")), "{err:?}");
    // a program that isn't there
    let missing = kinds::acp::version(&Exec { bin: dir.path().join("no-grok"), ..node("") }, dir.path(), Duration::from_secs(1));
    assert!(missing.is_err(), "{missing:?}");
}
