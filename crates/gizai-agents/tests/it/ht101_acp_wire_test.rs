//! HT-101 QA: ACP's wire (`wires::acp`), the kind `acp` and `stream::run_events`.
//! - The wire on its own, line by line, as the CLI's side says it: `initialize` (and `authenticate` when the kind names a method
//!   the CLI offers), `session/new` with the turn's MCP servers and folders, the instructions as a system prompt or in front of
//!   a new session's first prompt (not after a resume), `session/resume` or else `session/load` (its replay dropped), model and
//!   effort through `session/set_config_option`, the answer as it is written, `usage_update`, the stop reason.
//! - A question (`session/request_permission`): Allow, Always allow and Deny pick allow_once, allow_always and reject_once; no
//!   allow_always option: Always allow is Allow and no suggestions; no reject_once: cancelled. Stop sends `session/cancel` and
//!   `cancelled` for each question that waits. Hersir's own tool (in each kind's name for it) is allowed once and never shown.
//! - auth_required: the kind's sign-in line. A board check's turn (`ephemeral`) sends `session/close` and `session/delete`.
//! - The OpenCode `initialize` fixture replays through the wire.
//! - With the node fake (fake-acp.cjs, Linux, macOS and Windows), started as a CLI (`process::spawn_exec`): an answer streams
//!   as it is written, uses Hersir's server (a stand-in MCP server here), ends; the next turn resumes the session; FAKE_ASK
//!   waits for the answer; FAKE_NOT_LOGGED_IN fails with the sign-in line.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_agents::chat_stream::ChatEvent;
use gizai_agents::cli::{CliSpec, Kind, RunFolder, TaskRun};
use gizai_agents::kinds;
use gizai_agents::process::{self, Answer, Caps, Exec};
use gizai_agents::stream::{RunEvent, run_events};
use gizai_agents::wire::{Asks, McpServer, Turn, Wire};
use gizai_agents::wires::acp::{self, AcpWire, Habits};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-acp.cjs");
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/opencode-2.5.1-initialize.jsonl");

fn turn() -> Turn {
    Turn {
        prompt: "What runs?".into(), session: None, instructions: Some("You are the Chief.".into()), model: None, effort: None,
        cwd: "/w".into(), dirs: vec!["/code".into()],
        mcp: vec![McpServer { name: "hersir".into(), command: "/x/hersir-mcp".into(), args: vec![], env: vec![("HERSIR_TOKEN".into(), "t".into())] }],
        asks: Asks::Chat, ephemeral: false,
    }
}

fn parse(lines: &[String]) -> Vec<Value> {
    lines.iter().map(|l| {
        assert!(l.ends_with('\n'), "a line each: {l:?}");
        serde_json::from_str(l.trim()).unwrap()
    }).collect()
}

/// The CLI's `initialize` answer with these session abilities.
fn init(load: bool, session: Value, auth: &[&str]) -> String {
    json!({"jsonrpc": "2.0", "id": acp::ID_INITIALIZE, "result": {"protocolVersion": 1,
        "agentCapabilities": {"loadSession": load, "sessionCapabilities": session},
        "authMethods": auth.iter().map(|a| json!({"id": a, "name": a})).collect::<Vec<_>>()}}).to_string()
}

fn options(model: &str, effort: &str) -> Value {
    json!([{"id": "model", "category": "model", "currentValue": model}, {"id": "effort", "category": "thought_level", "currentValue": effort}])
}

fn update(u: Value) -> String {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": u}}).to_string()
}

fn ask(id: i64, title: &str, input: Value, kinds: &[&str]) -> String {
    let opts: Vec<Value> = kinds.iter().map(|k| json!({"optionId": format!("opt-{k}"), "name": k, "kind": k})).collect();
    json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission",
           "params": {"sessionId": "s1", "toolCall": {"toolCallId": format!("call-{id}"), "title": title, "rawInput": input}, "options": opts}}).to_string()
}

/// A wire on a CLI with every ability, its session open (s1) and its prompt sent.
fn prompting(t: Turn) -> AcpWire {
    let mut w = AcpWire::new(t, acp::ANY);
    w.open();
    w.line(&init(true, json!({"resume": {}, "close": {}, "delete": {}, "systemPrompt": {}}), &[]));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1", "configOptions": options("m", "medium")}}).to_string());
    assert_eq!(parse(&out.write)[0]["method"], "session/prompt");
    w
}

#[test]
fn a_new_session_gets_hersirs_server_the_folders_and_the_instructions_as_a_system_prompt_and_its_answer_streams() {
    let mut w = AcpWire::new(Turn { model: Some("fake-large".into()), effort: Some("high".into()), ..turn() }, acp::ANY);
    let first = parse(&w.open());
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["method"], "initialize");
    assert_eq!(first[0]["params"]["protocolVersion"], 1);
    assert_eq!(first[0]["params"]["clientCapabilities"], json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false}));

    let out = w.line(&init(true, json!({"resume": {}, "systemPrompt": {}, "additionalDirectories": {}}), &[]));
    let sent = parse(&out.write);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["method"], "session/new");
    let p = &sent[0]["params"];
    assert_eq!(p["cwd"], "/w");
    assert_eq!(p["mcpServers"], json!([{"name": "hersir", "command": "/x/hersir-mcp", "args": [], "env": [{"name": "HERSIR_TOKEN", "value": "t"}]}]));
    assert_eq!(p["additionalDirectories"], json!(["/code"]));
    assert_eq!(p["systemPrompt"], json!({"mode": "append", "text": "You are the Chief."}));

    // the session is open: the turn hears of it, then the model and the effort are set, one after the other, then the prompt
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1", "configOptions": options("fake-model", "medium")}}).to_string());
    assert_eq!(out.events, [ChatEvent::Init { session_id: "s1".into(), model: "fake-large".into(), mcp_status: Some("connected".into()) }]);
    let sent = parse(&out.write);
    assert_eq!((sent[0]["method"].as_str(), &sent[0]["params"]), (Some("session/set_config_option"), &json!({"sessionId": "s1", "configId": "model", "value": "fake-large"})));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_MODEL, "result": {"configOptions": options("fake-large", "medium")}}).to_string());
    let sent = parse(&out.write);
    assert_eq!(&sent[0]["params"], &json!({"sessionId": "s1", "configId": "effort", "value": "high"}));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_EFFORT, "result": {"configOptions": options("fake-large", "high")}}).to_string());
    let sent = parse(&out.write);
    assert_eq!(sent[0]["method"], "session/prompt");
    assert_eq!(sent[0]["params"]["prompt"], json!([{"type": "text", "text": "What runs?"}]), "the instructions went as a system prompt");

    // the answer as it is written: a block per message id, its text in parts
    let mut evs = vec![];
    for u in [json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "Hm"}}),
              json!({"sessionUpdate": "agent_message_chunk", "messageId": "a", "content": {"type": "text", "text": "Sure, "}}),
              json!({"sessionUpdate": "agent_message_chunk", "messageId": "a", "content": {"type": "text", "text": "on it."}}),
              json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "hersir_get_overview", "status": "pending", "rawInput": {}}),
              json!({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "in_progress"}),
              json!({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed", "content": [{"type": "content", "content": {"type": "text", "text": "{}"}}]}),
              json!({"sessionUpdate": "agent_message_chunk", "messageId": "b", "content": {"type": "text", "text": "Here it is."}}),
              json!({"sessionUpdate": "usage_update", "used": 1234, "size": 200000, "cost": {"amount": 0.02, "currency": "USD"}})] {
        let out = w.line(&update(u));
        assert!(out.write.is_empty() && !out.close);
        evs.extend(out.events);
    }
    assert_eq!(evs, [
        ChatEvent::ThinkingStart,
        ChatEvent::BlockStart, ChatEvent::Delta { text: "Sure, ".into() }, ChatEvent::Delta { text: "on it.".into() },
        ChatEvent::Text { text: "Sure, on it.".into() },
        ChatEvent::ToolStart { id: "c1".into(), name: "mcp__hersir__get_overview".into() },
        ChatEvent::ToolUse { id: "c1".into(), name: "mcp__hersir__get_overview".into(), input: json!({}) },
        ChatEvent::ToolResult { tool_use_id: "c1".into(), is_error: false, text: "{}".into() },
        ChatEvent::BlockStart, ChatEvent::Delta { text: "Here it is.".into() },
        ChatEvent::Context { tokens: 1234 },
    ]);
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "result": {"stopReason": "end_turn", "usage": {"inputTokens": 1000, "outputTokens": 100}}}).to_string());
    assert!(out.close, "stdin closes so the CLI exits");
    assert!(out.write.is_empty(), "a chat answer keeps its session: no close or delete");
    assert_eq!(out.events, [
        ChatEvent::Text { text: "Here it is.".into() },
        ChatEvent::Result { is_error: false, subtype: "success".into(), text: "Here it is.".into(), cost_usd: Some(0.02), input_tokens: 1000,
                            output_tokens: 100, num_turns: 1, cache_read_tokens: 0, context_window: Some(200_000) },
    ]);
    assert!(w.stop().is_empty(), "nothing to stop once it is done");
}

#[test]
fn a_cli_without_a_system_prompt_gets_the_instructions_in_front_of_a_new_sessions_first_prompt_and_not_after_a_resume() {
    let mut w = AcpWire::new(turn(), acp::ANY);
    w.open();
    let sent = parse(&w.line(&init(true, json!({"resume": {}}), &[])).write);
    assert!(sent[0]["params"].get("systemPrompt").is_none(), "{}", sent[0]);
    assert!(sent[0]["params"].get("additionalDirectories").is_none(), "it doesn't take more folders: {}", sent[0]);
    let sent = parse(&w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1"}}).to_string()).write);
    assert_eq!(sent[0]["params"]["prompt"][0]["text"], "You are the Chief.\n\nWhat runs?");

    // the next turn resumes: the prompt alone
    let mut w = AcpWire::new(Turn { session: Some("s1".into()), ..turn() }, acp::ANY);
    w.open();
    let sent = parse(&w.line(&init(true, json!({"resume": {}}), &[])).write);
    assert_eq!(sent[0]["method"], "session/resume");
    assert_eq!(sent[0]["params"]["sessionId"], "s1");
    assert!(sent[0]["params"]["mcpServers"].as_array().is_some_and(|a| a.len() == 1), "Hersir's server again, with this turn's token");
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_RESUME, "result": {}}).to_string());
    assert_eq!(out.events, [ChatEvent::Init { session_id: "s1".into(), model: String::new(), mcp_status: Some("connected".into()) }]);
    assert_eq!(parse(&out.write)[0]["params"]["prompt"][0]["text"], "What runs?");
}

#[test]
fn without_resume_the_session_is_loaded_and_its_replay_isnt_shown_and_without_either_the_turn_fails() {
    let mut w = AcpWire::new(Turn { session: Some("s1".into()), ..turn() }, acp::ANY);
    w.open();
    let sent = parse(&w.line(&init(true, json!({}), &[])).write);
    assert_eq!(sent[0]["method"], "session/load");
    for u in [json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "Earlier"}}),
              json!({"sessionUpdate": "agent_message_chunk", "messageId": "old", "content": {"type": "text", "text": "Earlier answer"}})] {
        assert!(w.line(&update(u)).events.is_empty(), "the replay is dropped");
    }
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_LOAD, "result": null}).to_string());
    assert!(matches!(&out.events[..], [ChatEvent::Init { session_id, .. }] if session_id == "s1"), "{:?}", out.events);
    assert_eq!(parse(&out.write)[0]["method"], "session/prompt");
    let out = w.line(&update(json!({"sessionUpdate": "agent_message_chunk", "messageId": "new", "content": {"type": "text", "text": "Now"}})));
    assert_eq!(out.events, [ChatEvent::BlockStart, ChatEvent::Delta { text: "Now".into() }]);

    // a lost session: the turn fails, and says the session couldn't be resumed
    let mut w = AcpWire::new(Turn { session: Some("gone".into()), ..turn() }, acp::ANY);
    w.open();
    w.line(&init(true, json!({"resume": {}}), &[]));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_RESUME, "error": {"code": -32002, "message": "Session not found"}}).to_string());
    assert!(out.close);
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, text, .. }] if text == "the session couldn't be resumed: Session not found"), "{:?}", out.events);

    let mut w = AcpWire::new(Turn { session: Some("s1".into()), ..turn() }, acp::ANY);
    w.open();
    let out = w.line(&init(false, json!({}), &[]));
    assert!(out.close && out.write.is_empty());
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, .. }]), "{:?}", out.events);
}

#[test]
fn allow_always_allow_and_deny_each_send_the_right_option() {
    let all = ["allow_once", "allow_always", "reject_once", "reject_always"];
    for (answer, option) in [(Answer::Allow { updated_permissions: vec![] }, "opt-allow_once"),
                             (Answer::Allow { updated_permissions: vec![json!({"kind": "allow_always"})] }, "opt-allow_always"),
                             (Answer::Deny { message: "no".into() }, "opt-reject_once")] {
        let mut w = prompting(turn());
        let out = w.line(&ask(100, "Bash", json!({"command": "npm test"}), &all));
        assert!(out.write.is_empty(), "it waits for your answer");
        let [ChatEvent::PermissionAsk { request_id, tool, input, suggestions }] = &out.events[..] else { panic!("{:?}", out.events) };
        assert_eq!((request_id.as_str(), tool.as_str(), input), ("100", "Bash", &json!({"command": "npm test"})));
        assert_eq!(suggestions.len(), 1, "Always allow is offered: {suggestions:?}");
        assert_eq!(suggestions[0]["kind"], "allow_always");
        let line: Value = serde_json::from_str(w.answer("100", answer).unwrap().trim()).unwrap();
        assert_eq!(line, json!({"jsonrpc": "2.0", "id": 100, "result": {"outcome": {"outcome": "selected", "optionId": option}}}));
        assert!(w.answer("100", Answer::Allow { updated_permissions: vec![] }).is_none(), "answered once");
    }

    // without an allow_always option: no Always allow to offer, and an answer with it is Allow
    let mut w = prompting(turn());
    let out = w.line(&ask(7, "Write", json!({}), &["allow_once", "reject_once"]));
    let [ChatEvent::PermissionAsk { suggestions, .. }] = &out.events[..] else { panic!("{:?}", out.events) };
    assert!(suggestions.is_empty(), "no Always allow: {suggestions:?}");
    let line: Value = serde_json::from_str(w.answer("7", Answer::Allow { updated_permissions: vec![json!({})] }).unwrap().trim()).unwrap();
    assert_eq!(line["result"]["outcome"]["optionId"], "opt-allow_once");

    // Muse Code's options (allow_once, allow_session, abort): HT-105: Deny has no reject_once, so it sends abort
    let mut w = prompting(turn());
    w.line(&ask(8, "Bash", json!({}), &["allow_once", "allow_session", "abort"]));
    let line: Value = serde_json::from_str(w.answer("8", Answer::Deny { message: "no".into() }).unwrap().trim()).unwrap();
    assert_eq!(line["result"]["outcome"], json!({"outcome": "selected", "optionId": "opt-abort"}));
    w.line(&ask(9, "Bash", json!({}), &["allow_once", "allow_session", "abort"]));
    let line: Value = serde_json::from_str(w.answer("9", Answer::Allow { updated_permissions: vec![] }).unwrap().trim()).unwrap();
    assert_eq!(line["result"]["outcome"]["optionId"], "opt-allow_once");
}

#[test]
fn a_question_about_hersirs_own_tool_is_answered_by_the_wire_and_never_shown_in_any_kinds_name() {
    let all = ["allow_once", "allow_always", "reject_once"];
    for (title, input) in [("mcp__hersir__get_overview", json!({})), ("hersir_get_overview", json!({})), ("mcp_hersir_get_overview", json!({})),
                           ("hersir.get_overview", json!({})), ("hersir/get_overview", json!({})),
                           ("use_tool", json!({"server_name": "hersir", "tool_name": "get_overview", "arguments": {}}))] {
        let mut w = prompting(turn());
        let out = w.line(&ask(42, title, input, &all));
        assert!(out.events.is_empty(), "{title}: never shown: {:?}", out.events);
        let sent = parse(&out.write);
        assert_eq!(sent, [json!({"jsonrpc": "2.0", "id": 42, "result": {"outcome": {"outcome": "selected", "optionId": "opt-allow_once"}}})], "{title}");
        assert!(w.line(&ask(42, title, json!({"server_name": "hersir", "tool_name": "get_overview"}), &all)).write.is_empty(), "{title}: a line read twice answers once");
        assert!(w.stop().iter().all(|l| !l.contains("\"id\":42")), "{title}: nothing waits");
    }
    // a tool of another server named like Hersir's is asked about
    for (title, input) in [("otus_get_card", json!({})), ("mcp__hersirx__get", json!({})), ("hersir__x", json!({})),
                           ("use_tool", json!({"server_name": "otus", "tool_name": "get_card"}))] {
        let mut w = prompting(turn());
        let out = w.line(&ask(43, title, input, &all));
        assert!(matches!(&out.events[..], [ChatEvent::PermissionAsk { tool, .. }] if tool == title), "{title}: {:?}", out.events);
        assert!(out.write.is_empty());
    }
    assert_eq!(acp::tool_name("use_tool", &json!({"server": "hersir", "tool": "create_task"})), "mcp__hersir__create_task");
    assert_eq!(acp::tool_name("hersir_create_task", &json!({})), "mcp__hersir__create_task");
    assert_eq!(acp::tool_name("Bash", &json!({})), "Bash");
}

#[test]
fn stop_cancels_the_answer_and_each_question_that_waits() {
    let mut w = prompting(turn());
    w.line(&ask(100, "Bash", json!({}), &["allow_once", "reject_once"]));
    w.line(&ask(101, "Write", json!({}), &["allow_once", "reject_once"]));
    let sent = parse(&w.stop());
    assert_eq!(sent[0], json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": "s1"}}));
    assert_eq!(sent[1..], [json!({"jsonrpc": "2.0", "id": 100, "result": {"outcome": {"outcome": "cancelled"}}}),
                           json!({"jsonrpc": "2.0", "id": 101, "result": {"outcome": {"outcome": "cancelled"}}})]);
    assert!(w.answer("100", Answer::Allow { updated_permissions: vec![] }).is_none(), "no longer waits");
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "result": {"stopReason": "cancelled"}}).to_string());
    assert!(out.close);
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, subtype, text, .. }] if subtype == "cancelled" && text == "stopped"), "{:?}", out.events);
    // before the session is open: nothing to cancel
    let mut w = AcpWire::new(turn(), acp::ANY);
    w.open();
    assert!(w.stop().is_empty());
}

#[test]
fn a_board_checks_turn_closes_and_deletes_its_session_where_the_cli_has_them() {
    for (session, want) in [(json!({"close": {}, "delete": {}}), vec!["session/close", "session/delete"]),
                            (json!({"close": {}}), vec!["session/close"]), (json!({}), vec![])] {
        let mut w = AcpWire::new(Turn { ephemeral: true, asks: Asks::Deny, ..turn() }, acp::ANY);
        w.open();
        w.line(&init(false, session.clone(), &[]));
        w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1"}}).to_string());
        let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "result": {"stopReason": "end_turn"}}).to_string());
        let sent = parse(&out.write);
        assert_eq!(sent.iter().map(|v| v["method"].as_str().unwrap()).collect::<Vec<_>>(), want, "{session}");
        assert!(sent.iter().all(|v| v["params"] == json!({"sessionId": "s1"})));
        assert!(out.close);
    }
}

#[test]
fn not_signed_in_fails_with_the_kinds_sign_in_line_and_a_kinds_auth_method_is_sent_when_offered() {
    let line = "Not signed in: sign in to this CLI in a terminal, as its own docs say, then try again.";
    assert_eq!(acp::ANY.sign_in_line(), line);
    let mut w = prompting(turn());
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "error": {"code": acp::AUTH_REQUIRED, "message": "Authentication required"}}).to_string());
    assert!(out.close);
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, text, .. }] if text == line), "{:?}", out.events);
    // as session/new answers it
    let mut w = AcpWire::new(turn(), acp::ANY);
    w.open();
    w.line(&init(false, json!({}), &[]));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "error": {"code": -32000, "message": "Authentication required"}}).to_string());
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, text, .. }] if text == line), "{:?}", out.events);
    // another error is said as it is
    let mut w = prompting(turn());
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "error": {"code": -32603, "message": "Internal error: the fake failed"}}).to_string());
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, text, .. }] if text == "Internal error: the fake failed"), "{:?}", out.events);

    // a kind with a login hint and an auth method: authenticate when the CLI offers it, else straight to the session
    let habits = Habits { login_hint: Some("grok login"), auth_method: Some("cached"), tool_name: acp::tool_name };
    assert_eq!(habits.sign_in_line(), "Not signed in: run `grok login` in a terminal, then try again.");
    let mut w = AcpWire::new(turn(), habits);
    w.open();
    let sent = parse(&w.line(&init(false, json!({}), &["cached", "other"])).write);
    assert_eq!((sent[0]["method"].as_str(), &sent[0]["params"]), (Some("authenticate"), &json!({"methodId": "cached"})));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_AUTHENTICATE, "error": {"code": -32000, "message": "nope"}}).to_string());
    assert!(matches!(&out.events[..], [ChatEvent::Result { is_error: true, text, .. }] if text == &habits.sign_in_line()), "{:?}", out.events);
    let mut w = AcpWire::new(turn(), habits);
    w.open();
    assert_eq!(parse(&w.line(&init(false, json!({}), &["other"])).write)[0]["method"], "session/new");
}

#[test]
fn a_model_the_cli_refuses_leaves_its_own_and_the_turn_goes_on() {
    let mut w = AcpWire::new(Turn { model: Some("nope".into()), ..turn() }, acp::ANY);
    w.open();
    w.line(&init(false, json!({}), &[]));
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1", "configOptions": options("fake-model", "medium")}}).to_string());
    assert_eq!(parse(&out.write)[0]["method"], "session/set_config_option");
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_MODEL, "error": {"code": -32602, "message": "Invalid value"}}).to_string());
    assert!(out.events.contains(&ChatEvent::Other { raw_type: "model_refused".into() }), "{:?}", out.events);
    assert_eq!(parse(&out.write)[0]["method"], "session/prompt");
}

#[test]
fn the_opencode_initialize_fixture_replays_through_the_wire() {
    let recording = std::fs::read_to_string(FIXTURE).unwrap();
    let header: Value = serde_json::from_str(recording.lines().next().unwrap()).unwrap();
    assert_eq!((header["recording"].as_str(), header["kind"].as_str(), header["only"].as_str()), (Some("acp"), Some("opencode"), Some("initialize")));
    let replayed = acp::replay(&recording, acp::ANY).unwrap();
    assert_eq!(replayed.sent[0]["method"], "initialize");
    assert_eq!(replayed.sent[0]["params"]["protocolVersion"], 1);
    // OpenCode can resume and takes more folders, but no system prompt; no session is given, so the next step is a new session
    assert_eq!(replayed.sent.len(), 2, "{:?}", replayed.sent);
    assert_eq!(replayed.sent[1]["method"], "session/new");
    assert!(replayed.sent[1]["params"].get("systemPrompt").is_none());
    assert!(replayed.events.is_empty(), "{:?}", replayed.events);
    // no token or home folder in it
    let home = dirs_home();
    for bad in ["token", "Bearer", "sk-", "/home/", "/Users/", "C:\\\\Users"].iter().map(|s| s.to_string()).chain(home) {
        assert!(!recording.contains(&bad), "the fixture has {bad}");
    }
    // a recording whose wire sends something else, or that isn't one, is refused
    let wrong = recording.replace("\"method\":\"initialize\"", "\"method\":\"session/new\"");
    assert!(acp::replay(&wrong, acp::ANY).is_err());
    assert!(acp::replay("{\"recording\":\"stream-json\"}\n", acp::ANY).is_err());
    assert!(acp::replay("", acp::ANY).is_err());
}

/// Every recording of an ACP turn in tests/fixtures (`scripts/record-cli.mjs`) replays through the wire, with no token or home
/// folder in it.
#[test]
fn every_acp_recording_in_the_fixtures_replays_through_the_wire() {
    let dir = Path::new(FIXTURE).parent().unwrap();
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().and_then(|x| x.to_str()) != Some("jsonl") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let Some(header) = text.lines().next().and_then(|l| serde_json::from_str::<Value>(l).ok()) else { continue };
        if header.get("recording").and_then(Value::as_str) != Some("acp") {
            continue;
        }
        n += 1;
        let replayed = acp::replay(&text, acp::ANY).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(replayed.sent[0]["method"], "initialize", "{}", path.display());
        if header["only"].is_null() {
            assert!(replayed.events.iter().any(|e| matches!(e, ChatEvent::Result { .. })), "{}: a whole turn ends: {:?}", path.display(), replayed.events);
        }
        for bad in dirs_home() {
            assert!(!text.contains(&bad), "{}: has the home folder", path.display());
        }
    }
    assert!(n >= 1, "at least OpenCode's initialize");
}

fn dirs_home() -> Vec<String> {
    ["HOME", "USERPROFILE"].iter().filter_map(|k| std::env::var(k).ok()).filter(|h| h.len() > 3).collect()
}

#[test]
fn run_events_give_the_run_panel_its_events_and_leave_out_what_only_the_chat_shows() {
    let r = |e: ChatEvent| run_events(&e);
    assert_eq!(r(ChatEvent::Init { session_id: "s".into(), model: "m".into(), mcp_status: None }), [RunEvent::Init { session_id: "s".into(), model: "m".into() }]);
    assert_eq!(r(ChatEvent::Text { text: "Done".into() }), [RunEvent::Text { text: "Done".into() }]);
    assert!(r(ChatEvent::Text { text: "  ".into() }).is_empty());
    assert!(matches!(&r(ChatEvent::ToolUse { id: "1".into(), name: "Bash".into(), input: json!({"command": "ls"}) })[..],
                     [RunEvent::ToolUse { name, summary }] if name == "Bash" && summary.contains("ls")));
    assert!(matches!(&r(ChatEvent::ToolResult { tool_use_id: "1".into(), is_error: true, text: "x".repeat(500) })[..],
                     [RunEvent::ToolResult { is_error: true, preview }] if preview.chars().count() <= 201));
    assert_eq!(r(ChatEvent::PermissionAsk { request_id: "9".into(), tool: "Bash".into(), input: json!({}), suggestions: vec![] }),
               [RunEvent::PermissionAsk { request_id: "9".into(), tool: "Bash".into(), input: json!({}), suggestions: vec![] }]);
    assert_eq!(r(ChatEvent::Result { is_error: false, subtype: "success".into(), text: "t".into(), cost_usd: Some(0.1), input_tokens: 5,
                                     output_tokens: 6, num_turns: 1, cache_read_tokens: 2, context_window: Some(9) }),
               [RunEvent::Result { is_error: false, subtype: "success".into(), text: "t".into(), cost_usd: Some(0.1), input_tokens: 5,
                                   output_tokens: 6, num_turns: 1, cache_read_tokens: 2 }]);
    for e in [ChatEvent::BlockStart, ChatEvent::Delta { text: "a".into() }, ChatEvent::Context { tokens: 3 }, ChatEvent::ThinkingStart,
              ChatEvent::ToolStart { id: "1".into(), name: "x".into() }, ChatEvent::Compacting, ChatEvent::Compacted, ChatEvent::Retrying] {
        assert!(r(e.clone()).is_empty(), "{e:?}");
    }
}

#[test]
fn the_kind_acp_is_an_other_entry_with_its_own_arguments_that_runs_the_chat() {
    assert_eq!(Kind::parse("acp"), Some(Kind::Acp));
    assert_eq!(Kind::Acp.key(), "acp");
    let row = kinds::row(Kind::Acp);
    assert_eq!(row.key, "acp");
    assert!(row.can.chat && row.can.asks && row.can.always_allow && row.can.text_as_written && row.can.context);
    assert!(!row.can.says && !row.can.limits && !row.can.models, "{:?}", row.can);
    assert!(row.chat.is_some() && row.login_hint.is_none());
    assert_eq!((row.hersir_tool)("mcp__hersir__get_overview"), Some("get_overview"));

    // a card's run: the program with its own arguments, and the turn on the wire
    let spec = CliSpec { kind: Kind::Acp, bin: "/x/agent".into(), env: vec![("A".into(), "1".into())], args: "agent stdio".into() };
    let run = TaskRun { prompt: "Do HT-1 and end with HERSIR_RESULT".into(), session_id: "sess-1".into(), resume: true,
                        model: Some("m".into()), effort: Some("high".into()),
                        folders: vec![RunFolder { path: "/notes".into(), change: false }], temp_dir: Some("/tmp/run".into()), ..TaskRun::default() };
    let exec = (row.task)(&spec, &run);
    assert_eq!((exec.bin.as_path(), exec.args.as_slice(), exec.kind), (Path::new("/x/agent"), &["agent".to_string(), "stdio".to_string()][..], Some(Kind::Acp)));
    assert!(exec.stdin.is_empty(), "the prompt goes in through the wire");
    let t = kinds::acp::run_turn(&run, Path::new("/wt"));
    assert_eq!((t.session.as_deref(), t.prompt.as_str(), t.cwd.as_path()), (Some("sess-1"), run.prompt.as_str(), Path::new("/wt")));
    assert_eq!(t.dirs, ["/notes", "/tmp/run"]);
    assert_eq!(t.asks, Asks::Chat);
    assert!(t.instructions.is_none() && t.mcp.is_empty() && !t.ephemeral);
    assert_eq!(kinds::acp::run_turn(&TaskRun { resume: false, ..run.clone() }, Path::new("/wt")).session, None, "a new run starts a session");
    assert!(gizai_agents::cli::folders_left_out(Kind::Acp, &run.folders).is_none());
}

// ---- with the node fake, started as a CLI ----

struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    fn new() -> Fake {
        Fake { dir: tempfile::tempdir().unwrap() }
    }
    fn exec(&self, kind: &str, env: &[(&str, &str)]) -> Exec {
        let mut e = vec![("FAKE_ACP_DIR".to_string(), self.dir.path().display().to_string()), ("FAKE_KIND".to_string(), kind.to_string())];
        e.extend(env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Exec { bin: "node".into(), args: vec![FAKE.into(), "acp".into()], env: e, kind: Some(Kind::Acp), ..Exec::default() }
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("fake-acp-calls.jsonl")).unwrap_or_default().lines()
            .map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn log(&self) -> PathBuf {
        self.dir.path().join("run.jsonl")
    }
}

fn caps() -> Caps {
    Caps { max_time: Duration::from_secs(60), max_tool_calls: 100, after_result: Duration::from_secs(10) }
}

/// A turn of the fake, to its end: its events, each question answered with `answer` as it comes.
async fn run(fake: &Fake, exec: &Exec, t: Turn, answer: impl Fn(&str) -> Answer) -> Vec<ChatEvent> {
    run_with(fake, exec, t, acp::ANY, answer).await
}

/// HT-104 QA: `run` with a kind's habits (Grok Build's for the fake's `grok`).
async fn run_with(fake: &Fake, exec: &Exec, t: Turn, habits: Habits, answer: impl Fn(&str) -> Answer) -> Vec<ChatEvent> {
    let cwd = fake.dir.path().join("work");
    std::fs::create_dir_all(&cwd).unwrap();
    let t = Turn { cwd: cwd.clone(), ..t };
    let mut h = process::spawn_exec::<ChatEvent, _>(exec, &cwd, &fake.log(), caps(), AcpWire::new(t, habits)).unwrap();
    let mut evs = vec![];
    while let Some(e) = tokio::time::timeout(Duration::from_secs(30), h.events.recv()).await.expect("the fake answered in time") {
        if let ChatEvent::PermissionAsk { request_id, tool, .. } = &e {
            h.answer(request_id, answer(tool)).unwrap();
        }
        evs.push(e);
    }
    evs
}

fn result(evs: &[ChatEvent]) -> (bool, String) {
    evs.iter().find_map(|e| match e { ChatEvent::Result { is_error, text, .. } => Some((*is_error, text.clone())), _ => None }).expect("a result")
}

/// A stand-in for Hersir's MCP server, in node: initialize, tools/list (get_overview) and tools/call.
fn mcp_server(dir: &Path) -> McpServer {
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
async fn with_the_fake_an_answer_streams_uses_hersirs_tool_ends_and_the_next_turn_resumes_its_session() {
    for kind in ["", "opencode", "grok", "antigravity", "muse"] {
        let fake = Fake::new();
        let exec = fake.exec(kind, &[]);
        let server = mcp_server(fake.dir.path());
        let t = Turn { prompt: "What is on the board?".into(), mcp: vec![server.clone()], ..turn() };
        // HT-104: Grok Build is a kind of its own, with its habits (Hersir's tool through `use_tool`); HT-105 QA: Muse Code too
        let habits = match kind { "grok" => kinds::grok::HABITS, "muse" => kinds::muse::HABITS, _ => acp::ANY };
        let evs = run_with(&fake, &exec, t.clone(), habits, |tool| panic!("{kind}: asked about {tool}")).await;
        assert_eq!(result(&evs), (false, "Here is the overview.".into()), "{kind}: {evs:?}");
        // as it is written: the text comes in parts before the result
        let deltas: Vec<&str> = evs.iter().filter_map(|e| match e { ChatEvent::Delta { text } => Some(text.as_str()), _ => None }).collect();
        assert_eq!(deltas.concat(), "Sure, on it.Here is the overview.", "{kind}");
        assert!(deltas.len() >= 4, "{kind}: in parts: {deltas:?}");
        let at = |f: &dyn Fn(&ChatEvent) -> bool| evs.iter().position(f).unwrap();
        assert!(at(&|e| matches!(e, ChatEvent::Delta { .. })) < at(&|e| matches!(e, ChatEvent::Result { .. })));
        // Hersir's tool, as Hersir names it, ran without a question
        assert!(evs.iter().any(|e| matches!(e, ChatEvent::ToolUse { name, .. } if name == "mcp__hersir__get_overview")), "{kind}: {evs:?}");
        assert!(evs.iter().any(|e| matches!(e, ChatEvent::ToolResult { text, is_error: false, .. } if text == "the board: 3 cards")), "{kind}");
        assert!(!evs.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { .. })), "{kind}");
        let ChatEvent::Init { session_id, .. } = evs.iter().find(|e| matches!(e, ChatEvent::Init { .. })).unwrap().clone() else { unreachable!() };
        let calls = fake.calls();
        assert_eq!(calls.len(), 1, "{kind}");
        assert_eq!(calls[0]["mcp"], json!(["hersir"]), "{kind}: it got Hersir's server");
        // HT-105 QA: Muse Code's option is named allow_once
        let once = if kind == "muse" { "allow_once" } else { "allow-once" };
        assert_eq!(calls[0]["answers"][0]["line"].as_str().map(|l| l.contains(&format!("\"optionId\":\"{once}\""))), Some(true), "{kind}: allowed once: {}", calls[0]);
        let system = kind == "" || kind == "grok" || kind == "muse";
        assert_eq!(calls[0]["instructions"].is_string(), system, "{kind}: {}", calls[0]);
        assert_eq!(calls[0]["prompts"][0].as_str().unwrap().starts_with("You are the Chief.\n\n"), !system, "{kind}: {}", calls[0]["prompts"]);

        // the next message: the same session again, the prompt alone
        let evs = run_with(&fake, &exec, Turn { session: Some(session_id.clone()), prompt: "And now?".into(), ..t }, habits, |_| panic!()).await;
        assert_eq!(result(&evs).0, false, "{kind}: {evs:?}");
        assert!(evs.iter().any(|e| matches!(e, ChatEvent::Init { session_id: s, .. } if *s == session_id)), "{kind}");
        let calls = fake.calls();
        let methods: Vec<&str> = calls[1]["requests"].as_array().unwrap().iter().map(|r| r["method"].as_str().unwrap()).collect();
        let open = if kind == "" || kind == "opencode" || kind == "grok" || kind == "antigravity" { "session/resume" } else { "session/load" };
        assert!(methods.contains(&open) && !methods.contains(&"session/new"), "{kind}: {methods:?}");
        assert_eq!(calls[1]["prompts"][0], "And now?", "{kind}: no instructions after a resume");
    }
}

#[tokio::test]
async fn with_the_fake_muse_loads_its_session_without_showing_the_replay() {
    let fake = Fake::new();
    let exec = fake.exec("muse", &[]);
    let evs = run(&fake, &exec, Turn { mcp: vec![], prompt: "First".into(), ..turn() }, |_| panic!()).await;
    // no tool call between its two messages: the result is both
    assert_eq!(result(&evs), (false, "Sure, on it.\n\nDone.".into()));
    let ChatEvent::Init { session_id, .. } = evs.iter().find(|e| matches!(e, ChatEvent::Init { .. })).unwrap().clone() else { unreachable!() };
    let evs = run(&fake, &exec, Turn { mcp: vec![], prompt: "Second".into(), session: Some(session_id), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (false, "Sure, on it.\n\nDone.".into()));
    let deltas: String = evs.iter().filter_map(|e| match e { ChatEvent::Delta { text } => Some(text.as_str()), _ => None }).collect();
    assert_eq!(deltas, "Sure, on it.Done.", "the replay of the first answer isn't shown");
    let calls = fake.calls();
    assert!(calls[1]["requests"].as_array().unwrap().iter().any(|r| r["method"] == "session/load"));
}

#[tokio::test]
async fn with_the_fake_a_question_waits_for_your_answer_and_each_answer_sends_its_option() {
    for (answer, said, option) in [("allow", "Bash: allowed once", "allow-once"), ("always", "Bash: allowed always", "allow-always"),
                                   ("deny", "Bash: denied", "reject-once")] {
        let fake = Fake::new();
        let exec = fake.exec("", &[]);
        let evs = run(&fake, &exec, Turn { mcp: vec![], prompt: "Test it\nFAKE_ASK Bash".into(), ..turn() }, |tool| {
            assert_eq!(tool, "Bash");
            match answer {
                "allow" => Answer::Allow { updated_permissions: vec![] },
                "always" => Answer::Allow { updated_permissions: vec![json!({"kind": "allow_always"})] },
                _ => Answer::Deny { message: "no".into() },
            }
        }).await;
        let asked: Vec<&Vec<Value>> = evs.iter().filter_map(|e| match e { ChatEvent::PermissionAsk { suggestions, .. } => Some(suggestions), _ => None }).collect();
        assert_eq!(asked.len(), 1, "{answer}");
        assert_eq!(asked[0].len(), 1, "Always allow offered");
        assert_eq!(result(&evs), (false, format!("{said}\n\nDone.")), "{answer}");
        assert!(fake.calls()[0]["answers"][0]["line"].as_str().unwrap().contains(&format!("\"optionId\":\"{option}\"")), "{answer}");
    }
    // FAKE_NO_ALWAYS: no Always allow
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec("", &[]), Turn { mcp: vec![], prompt: "FAKE_NO_ALWAYS\nFAKE_ASK Write".into(), ..turn() },
                  |_| Answer::Allow { updated_permissions: vec![] }).await;
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { suggestions, .. } if suggestions.is_empty())), "{evs:?}");
    assert_eq!(result(&evs), (false, "Write: allowed once\n\nDone.".into()));
    assert!(fake.dir.path().join("work/fake-ask.txt").is_file(), "Write ran");
}

#[tokio::test]
async fn with_the_fake_not_signed_in_fails_with_the_sign_in_line_and_a_failure_says_its_error() {
    let line = acp::ANY.sign_in_line();
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec("", &[]), Turn { mcp: vec![], prompt: "Hi FAKE_NOT_LOGGED_IN".into(), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, line.clone()));
    let evs = run(&fake, &fake.exec("", &[("FAKE_NOT_LOGGED_IN", "1")]), Turn { mcp: vec![], ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, line));
    let evs = run(&fake, &fake.exec("", &[]), Turn { mcp: vec![], prompt: "FAKE_CHAT_FAIL".into(), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, "Internal error: the fake failed".into()));
    // a lost session
    let evs = run(&fake, &fake.exec("", &[("FAKE_LOST_SESSION", "1")]), Turn { mcp: vec![], session: Some("x".into()), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, "the session couldn't be resumed: Session not found".into()));
}

#[tokio::test]
async fn with_the_fake_usage_update_says_how_full_the_context_is() {
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec("", &[]), Turn { mcp: vec![], prompt: "FAKE_CONTEXT 130000".into(), ..turn() }, |_| panic!()).await;
    assert!(evs.contains(&ChatEvent::Context { tokens: 130_000 }), "{evs:?}");
    let r = evs.iter().find(|e| matches!(e, ChatEvent::Result { .. })).unwrap();
    assert!(matches!(r, ChatEvent::Result { context_window: Some(200_000), cost_usd: Some(c), input_tokens: 1000, output_tokens: 100, .. } if (*c - 0.01).abs() < 1e-9), "{r:?}");
}

#[tokio::test]
async fn with_the_fake_stop_cancels_an_answer_that_hangs() {
    let fake = Fake::new();
    let cwd = fake.dir.path().join("work");
    std::fs::create_dir_all(&cwd).unwrap();
    let t = Turn { mcp: vec![], prompt: "FAKE_CHAT_HANG".into(), cwd: cwd.clone(), ..turn() };
    let mut h = process::spawn_exec::<ChatEvent, _>(&fake.exec("", &[]), &cwd, &fake.log(), caps(), AcpWire::new(t, acp::ANY)).unwrap();
    let mut evs = vec![];
    while let Some(e) = tokio::time::timeout(Duration::from_secs(30), h.events.recv()).await.expect("in time") {
        if matches!(&e, ChatEvent::Delta { text } if text == "Thinking about ") {
            h.stop.stop();
        }
        evs.push(e);
    }
    // Stop writes session/cancel (`Wire::stop`, checked line by line above) and then the signals at once (`process::spawn_exec`):
    // the fake ends at SIGINT, so the answer ends right after Stop, with the part written so far
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::Delta { text } if text == "Thinking about ")), "{evs:?}");
    assert!(evs.contains(&ChatEvent::Text { text: "Thinking about ".into() }), "{evs:?}");
    assert!(matches!(evs.last(), Some(ChatEvent::Other { raw_type }) if raw_type.starts_with("exit:")), "{evs:?}");
}
