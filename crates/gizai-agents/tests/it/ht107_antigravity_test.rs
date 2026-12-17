//! HT-107 QA: Antigravity's kind (`kinds::antigravity`, `agy acp`) on ACP's wire.
//! - Its row: key `antigravity`, last of the rows, runs the chat, asks with no Always allow, `agy login`, its check
//!   `agy login --status`, keeps `GEMINI_API_KEY`, starts `agy acp` for a card and a chat turn.
//! - An `initialize` with Antigravity's `_meta.antigravity.systemPrompt.append: true` (as 1.5.32 answered in Jefsev's recording):
//!   the instructions go in the session's `_meta.antigravity.systemPrompt.append`, on session/new and on a resume, never in the
//!   prompt; Hersir's server is named in `eagerMcpServers`. Without it: in front of a new session's first prompt only, and no
//!   `_meta`. Another ACP CLI never gets Antigravity's `_meta`.
//! - Hersir's tools as `mcp_hersir_<tool>` and through `call_mcp_tool` read as `mcp__hersir__<tool>` and never ask; another
//!   server's through `call_mcp_tool` asks as `mcp__<server>__<tool>`.
//! - A question with a string id ("1") and the options allow and deny alone: Allow and Deny each send their option, Always allow
//!   sends allow, and no Always allow is offered.
//! - The answer's tokens from the result's `_meta.antigravity.turnUsage` when it has no `usage`.
//! - `agy login --status`: exit 0 yes, 1 no; 1 with a keyring or D-Bus error, another exit code, or no answer: unknown, with
//!   what `agy` said (stdout and stderr) as one line without terminal colours.
//! - The recording (`tests/fixtures/antigravity-1.5.32.jsonl`) wasn't given to this card: its replay is checked only when the
//!   file is there.
use gizai_agents::chat_stream::ChatEvent;
use gizai_agents::cli::{CliSpec, Kind, TaskRun};
use gizai_agents::kinds::{self, antigravity};
use gizai_agents::process::Answer;
use gizai_agents::wire::{Asks, McpServer, Turn, Wire};
use gizai_agents::wires::acp::{self, AcpWire};
use serde_json::{Value, json};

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

/// Antigravity 1.5.32's `initialize` answer, as the card's notes on Jefsev's recording give it; `meta` false: an `agy` that
/// doesn't say it takes a system prompt.
fn agy_init(meta: bool) -> String {
    let mut caps = json!({"loadSession": true, "sessionCapabilities": {"resume": {}},
        "promptCapabilities": {"image": true, "embeddedContext": true}, "mcpCapabilities": {"http": true}});
    if meta {
        caps["_meta"] = json!({"antigravity": {"systemPrompt": {"append": true}, "tier": {"name": "<plan>", "id": "free-tier"},
            "autoReview": false, "turnUsage": true}});
    }
    json!({"jsonrpc": "2.0", "id": acp::ID_INITIALIZE, "result": {"protocolVersion": 1, "agentCapabilities": caps,
        "authMethods": [{"id": "oauth-personal", "name": "Log in with Google"}, {"id": "gemini-api-key", "name": "Use Gemini API key"},
                        {"id": "agent-platform", "name": "Agent Platform"}],
        "agentInfo": {"name": "Antigravity ACP Server", "version": "1.5.32"}}}).to_string()
}

/// A wire with Antigravity's habits for `t`, after `initialize`: what it sent then (session/new, resume or load).
fn opened(t: Turn, meta: bool) -> (AcpWire, Value) {
    let mut w = AcpWire::new(t, antigravity::HABITS);
    let first = parse(&w.open());
    assert_eq!(first[0]["method"], "initialize");
    let sent = parse(&w.line(&agy_init(meta)).write);
    assert_eq!(sent.len(), 1, "no authenticate: agy acp uses the login agy login saved: {sent:?}");
    (w, sent[0].clone())
}

/// After session/new: the prompt it sent.
fn prompted(w: &mut AcpWire) -> Value {
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1"}}).to_string());
    let sent = parse(&out.write);
    assert_eq!(sent[0]["method"], "session/prompt", "{sent:?}");
    sent[0].clone()
}

fn prompt_text(p: &Value) -> String {
    p["params"]["prompt"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
}

fn upd(u: Value) -> String {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": u}}).to_string()
}

/// Antigravity's question: a string id, allow and deny alone.
fn ask(id: &str, call: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {"sessionId": "s1", "toolCall": call,
        "options": [{"optionId": "allow", "name": "Allow", "kind": "allow_once"}, {"optionId": "deny", "name": "Deny", "kind": "reject_once"}]}})
        .to_string()
}

fn asked(out: &gizai_agents::wire::Out) -> Vec<(String, String, Vec<Value>)> {
    out.events.iter().filter_map(|e| match e {
        ChatEvent::PermissionAsk { request_id, tool, suggestions, .. } => Some((request_id.clone(), tool.clone(), suggestions.clone())),
        _ => None,
    }).collect()
}

#[test]
fn its_row_runs_the_chat_asks_without_always_allow_and_signs_in_with_agy_login() {
    assert_eq!(Kind::parse("antigravity"), Some(Kind::Antigravity));
    assert_eq!(Kind::Antigravity.key(), "antigravity");
    assert!(Kind::Antigravity.speaks_acp());
    assert_eq!(kinds::ROWS.len(), 8, "HT-107: Antigravity after Grok Build; HT-105: Muse Code after it");
    assert_eq!(kinds::ROWS[6].key, "antigravity", "before HT-105's Muse Code in Settings' order");
    let row = kinds::row(Kind::Antigravity);
    assert_eq!((row.key, row.kind), ("antigravity", Kind::Antigravity));
    assert!(row.can.chat && row.can.asks && !row.can.always_allow, "{:?}", row.can);
    assert!(kinds::can("antigravity").chat);
    assert_eq!(row.login_hint, Some("agy login"));
    assert_eq!(row.login_check, Some(&["login", "--status"][..]));
    assert_eq!(row.keeps, &["GEMINI_API_KEY"]);
    assert_eq!(antigravity::PROGRAM, "agy");
}

#[test]
fn a_cards_run_and_a_chat_turn_start_agy_acp() {
    let spec = CliSpec { kind: Kind::Antigravity, bin: "agy".into(), env: vec![("GEMINI_API_KEY".into(), "k".into())], args: "--ignored".into() };
    let run = TaskRun { prompt: "Do it".into(), ..Default::default() };
    let exec = (kinds::row(Kind::Antigravity).task)(&spec, &run);
    assert_eq!(exec.args, ["acp"], "the entry's arguments are not used");
    assert_eq!(exec.bin, std::path::PathBuf::from("agy"));
    assert!(exec.env.contains(&("GEMINI_API_KEY".into(), "k".into())));
    let chat = kinds::row(Kind::Antigravity).chat.expect("it runs the chat");
    let dir = tempfile::tempdir().unwrap();
    let chat_run = kinds::ChatRun { mcp_file: dir.path().join("mcp.json"), ..Default::default() };
    let (exec, _wire) = chat(&spec, None, &turn(), &chat_run).unwrap();
    assert_eq!(exec.args, ["acp"]);
    assert!(!dir.path().join("mcp.json").exists(), "no file is written for a turn");
}

#[test]
fn with_antigravitys_meta_the_instructions_go_in_the_sessions_meta_and_never_in_the_prompt() {
    let (mut w, new) = opened(turn(), true);
    assert_eq!(new["method"], "session/new");
    assert_eq!(new["params"]["_meta"]["antigravity"]["systemPrompt"], json!({"append": "You are the Chief."}), "{new}");
    assert_eq!(new["params"]["_meta"]["antigravity"]["eagerMcpServers"], json!(["hersir"]), "Hersir's tools from the start");
    assert!(new["params"].get("systemPrompt").is_none(), "not ACP's own systemPrompt: {new}");
    assert_eq!(new["params"]["mcpServers"][0]["name"], "hersir");
    let p = prompted(&mut w);
    assert_eq!(prompt_text(&p), "What runs?", "the prompt alone");

    // the next turn: resume, with the instructions in _meta again, the prompt alone
    let (mut w, resume) = opened(Turn { session: Some("s1".into()), ..turn() }, true);
    assert_eq!(resume["method"], "session/resume");
    assert_eq!(resume["params"]["_meta"]["antigravity"]["systemPrompt"]["append"], "You are the Chief.");
    assert_eq!(resume["params"]["_meta"]["antigravity"]["eagerMcpServers"], json!(["hersir"]));
    let sent = parse(&w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_RESUME, "result": {}}).to_string()).write);
    assert_eq!(sent[0]["method"], "session/prompt");
    assert_eq!(prompt_text(&sent[0]), "What runs?");
}

#[test]
fn without_antigravitys_meta_the_instructions_come_in_front_of_the_first_prompt_only_and_no_meta_is_sent() {
    let (mut w, new) = opened(turn(), false);
    assert!(new["params"].get("_meta").is_none(), "{new}");
    assert!(new["params"].get("systemPrompt").is_none(), "{new}");
    let p = prompted(&mut w);
    assert_eq!(prompt_text(&p), "You are the Chief.\n\nWhat runs?");
    let (mut w, resume) = opened(Turn { session: Some("s1".into()), ..turn() }, false);
    assert!(resume["params"].get("_meta").is_none(), "{resume}");
    let sent = parse(&w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_RESUME, "result": {}}).to_string()).write);
    assert_eq!(prompt_text(&sent[0]), "What runs?", "not again after a resume");
}

#[test]
fn antigravitys_meta_names_only_hersirs_server_and_is_left_out_without_instructions_or_hersir() {
    let mut t = turn();
    t.mcp.push(McpServer { name: "github".into(), command: "/x/gh-mcp".into(), args: vec![], env: vec![] });
    let (_, new) = opened(t, true);
    assert_eq!(new["params"]["_meta"]["antigravity"]["eagerMcpServers"], json!(["hersir"]), "{new}");
    // no instructions and no Hersir server: no _meta at all
    let (mut w, new) = opened(Turn { instructions: Some("  ".into()), mcp: vec![], ..turn() }, true);
    assert!(new["params"].get("_meta").is_none(), "{new}");
    assert_eq!(prompt_text(&prompted(&mut w)), "What runs?");
}

#[test]
fn another_acp_cli_never_gets_antigravitys_meta_even_with_the_same_initialize() {
    for habits in [acp::ANY, kinds::opencode::HABITS] {
        let mut w = AcpWire::new(turn(), habits);
        w.open();
        let sent = parse(&w.line(&agy_init(false)).write);
        let new = sent.iter().find(|m| m["method"] == "session/new").expect("session/new");
        assert!(new["params"].get("_meta").is_none(), "{new}");
    }
}

#[test]
fn hersirs_tools_as_mcp_hersir_or_through_call_mcp_tool_read_as_hersirs_own() {
    let own = antigravity::tool_name("mcp_hersir_get_overview", &json!({}));
    assert_eq!(own, "mcp__hersir__get_overview");
    assert_eq!(antigravity::hersir_tool(&own), Some("get_overview"));
    let call = antigravity::tool_name("call_mcp_tool", &json!({"ServerName": "hersir", "ToolName": "create_task", "Arguments": {}}));
    assert_eq!(call, "mcp__hersir__create_task");
    assert_eq!(antigravity::hersir_tool(&call), Some("create_task"));
    let other = antigravity::tool_name("call_mcp_tool", &json!({"ServerName": "github", "ToolName": "create_issue", "Arguments": {}}));
    assert_eq!(other, "mcp__github__create_issue");
    assert_eq!(antigravity::hersir_tool(&other), None, "a tool from outside Hersir");
    // odd names never become Hersir's own
    for (server, tool) in [("hersir", "__x"), ("hersir", "a__b"), ("hersir", "two words"), ("her sir", "get_overview")] {
        let n = antigravity::tool_name("call_mcp_tool", &json!({"ServerName": server, "ToolName": tool}));
        assert_eq!(antigravity::hersir_tool(&n), None, "{server}/{tool} → {n}");
    }
    // a call_mcp_tool without a server or a tool, and Antigravity's own tools, stay as they are
    assert_eq!(antigravity::tool_name("call_mcp_tool", &json!({"ToolName": "x"})), "call_mcp_tool");
    assert_eq!(antigravity::tool_name("run_command", &json!({"command": "ls -la"})), "run_command");
}

#[test]
fn on_the_wire_hersirs_tool_never_asks_another_servers_asks_and_a_string_id_is_answered_with_its_option() {
    let (mut w, _) = opened(turn(), true);
    prompted(&mut w);
    // Hersir's own as mcp_hersir_<tool>: allowed at once, never shown
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "mcp_hersir_get_overview", "kind": "other", "status": "pending", "rawInput": {}})));
    let out = w.line(&ask("1", json!({"toolCallId": "c1", "title": "mcp_hersir_get_overview", "rawInput": {}})));
    assert!(asked(&out).is_empty(), "{:?}", out.events);
    let sent = parse(&out.write);
    assert_eq!(sent[0]["id"], "1", "its string id back");
    assert_eq!(sent[0]["result"]["outcome"], json!({"outcome": "selected", "optionId": "allow"}));
    // Hersir's own through call_mcp_tool
    let input = json!({"ServerName": "hersir", "ToolName": "create_task", "Arguments": {"title": "x"}});
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c2", "title": "call_mcp_tool", "kind": "other", "status": "pending", "rawInput": input})));
    let out = w.line(&ask("2", json!({"toolCallId": "c2", "title": "call_mcp_tool", "rawInput": input})));
    assert!(asked(&out).is_empty(), "{:?}", out.events);
    assert_eq!(parse(&out.write)[0]["result"]["outcome"]["optionId"], "allow");

    // another server's, and Antigravity's run_command: asked, and each answer sends its option
    let input = json!({"ServerName": "github", "ToolName": "create_issue", "Arguments": {}});
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c3", "title": "call_mcp_tool", "kind": "other", "status": "pending", "rawInput": input})));
    let out = w.line(&ask("3", json!({"toolCallId": "c3", "title": "call_mcp_tool", "rawInput": input})));
    assert!(out.write.is_empty(), "it waits for your answer");
    let q = asked(&out);
    assert_eq!((q[0].0.as_str(), q[0].1.as_str()), ("3", "mcp__github__create_issue"));
    assert!(q[0].2.is_empty(), "no Always allow is offered: {:?}", q[0].2);
    let line = w.answer("3", Answer::Deny { message: "no".into() }).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["result"]["outcome"], json!({"outcome": "selected", "optionId": "deny"}));

    for (id, answer, option) in [("4", Answer::Allow { updated_permissions: vec![] }, "allow"),
                                 ("5", Answer::Allow { updated_permissions: vec![json!({"type": "addRules"})] }, "allow")] {
        let call = json!({"toolCallId": format!("c{id}"), "title": "run_command", "kind": "execute", "rawInput": {"command": "ls -la"}});
        let out = w.line(&ask(id, call));
        assert_eq!(asked(&out)[0].1, "run_command");
        let line = w.answer(id, answer).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], id);
        assert_eq!(v["result"]["outcome"], json!({"outcome": "selected", "optionId": option}), "Always allow sends allow without allow_always");
    }
}

#[test]
fn the_answers_tokens_come_from_its_meta_turn_usage_when_it_has_no_usage() {
    let result = |r: Value| {
        let (mut w, _) = opened(turn(), true);
        prompted(&mut w);
        w.line(&upd(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Hi."}})));
        let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_PROMPT, "result": r}).to_string());
        out.events.into_iter().find_map(|e| match e {
            ChatEvent::Result { is_error, input_tokens, output_tokens, text, .. } => Some((is_error, input_tokens, output_tokens, text)),
            _ => None,
        }).expect("a result")
    };
    let turn_usage = json!({"inputTokens": 1234, "outputTokens": 56, "totalTokens": 1290});
    assert_eq!(result(json!({"stopReason": "end_turn", "_meta": {"antigravity": {"turnUsage": turn_usage}}})),
               (false, 1234, 56, "Hi.".to_string()));
    // ACP's usage wins when it is there
    assert_eq!(result(json!({"stopReason": "end_turn", "usage": {"inputTokens": 7, "outputTokens": 8},
                             "_meta": {"antigravity": {"turnUsage": turn_usage}}})).1, 7);
    // neither: 0, and no error
    assert_eq!(result(json!({"stopReason": "end_turn"})), (false, 0, 0, "Hi.".to_string()));
}

#[test]
fn not_signed_in_says_agy_login() {
    let (mut w, _) = opened(turn(), true);
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "error": {"code": acp::AUTH_REQUIRED, "message": "Authentication required"}}).to_string());
    let text = out.events.iter().find_map(|e| match e { ChatEvent::Result { is_error: true, text, .. } => Some(text.clone()), _ => None })
        .expect("a failed result");
    assert!(text.contains("agy login"), "{text}");
}

// ---- agy login --status ----

#[test]
fn its_sign_in_check_reads_exit_0_as_yes_1_as_no_and_says_what_agy_said_when_it_cant_tell() {
    assert_eq!(antigravity::sign_in(true, Some(0), "Signed in as user\n"), kinds::SignIn { signed_in: Some(true), said: None });
    assert_eq!(antigravity::sign_in(true, Some(1), "Not signed in. Run agy login.\n"), kinds::SignIn { signed_in: Some(false), said: None });
    assert_eq!(antigravity::sign_in(true, Some(1), ""), kinds::SignIn { signed_in: Some(false), said: None });
    // no keyring (Linux without Secret Service): unknown, with its words
    let k = antigravity::sign_in(true, Some(1), "\n\u{1b}[31mError: failed to retrieve token: secret keyring is locked\u{1b}[0m\n");
    assert_eq!(k.signed_in, None);
    assert_eq!(k.said.as_deref(), Some("`agy login --status` said: Error: failed to retrieve token: secret keyring is locked"));
    let d = antigravity::sign_in(true, Some(1), "org.freedesktop.DBus.Error.ServiceUnknown: The name org.freedesktop.secrets was not provided");
    assert_eq!(d.signed_in, None, "a D-Bus error");
    assert!(d.said.as_deref().is_some_and(|s| s.contains("org.freedesktop.secrets")), "{d:?}");
    // another exit code, a signal, no answer
    assert_eq!(antigravity::sign_in(true, Some(2), "panic: boom").said.as_deref(), Some("`agy login --status` ended with exit code 2: panic: boom"));
    assert_eq!(antigravity::sign_in(true, Some(3), "").said.as_deref(), Some("`agy login --status` ended with exit code 3 and said nothing."));
    assert_eq!(antigravity::sign_in(true, None, "").said.as_deref(), Some("`agy login --status` was stopped and said nothing."));
    let hang = antigravity::sign_in(false, None, "Waiting for the keyring…");
    assert_eq!(hang.signed_in, None);
    assert_eq!(hang.said.as_deref(), Some("`agy login --status` didn't answer within 20 seconds. It said: Waiting for the keyring…"));
}

#[test]
fn what_agy_said_is_one_line_each_line_once_and_its_end_when_long() {
    assert_eq!(antigravity::said_text(""), None);
    assert_eq!(antigravity::said_text("\n  \n"), None);
    assert_eq!(antigravity::said_text("a\nb\na\n"), Some("a b".into()));
    assert_eq!(antigravity::said_text("\u{1b}]8;;https://x\u{7}link\u{1b}]8;;\u{7} ok"), Some("link ok".into()));
    let long = format!("{}END", "x".repeat(400));
    let got = antigravity::said_text(&long).unwrap();
    assert!(got.starts_with('…') && got.ends_with("END"), "{got}");
    assert_eq!(got.chars().count(), antigravity::SAID_MAX + 1);
}

/// A program in `dir` named agy that answers `login --status` with `script`'s lines (sh).
#[cfg(unix)]
fn agy(dir: &std::path::Path, script: &str) -> CliSpec {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("agy");
    std::fs::write(&path, format!("#!/bin/sh\n[ \"$1 $2\" = \"login --status\" ] || exit 9\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    CliSpec { kind: Kind::Antigravity, bin: path, env: vec![], args: String::new() }
}

#[cfg(unix)]
#[test]
fn kinds_sign_in_runs_agy_login_status_and_reads_its_stdout_and_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let check = |script: &str| kinds::sign_in(&agy(dir.path(), script), None, dir.path());
    assert_eq!(check("echo 'Signed in with Google'; exit 0"), kinds::SignIn { signed_in: Some(true), said: None });
    assert_eq!(check("echo 'Not signed in' >&2; exit 1"), kinds::SignIn { signed_in: Some(false), said: None });
    assert_eq!(kinds::signed_in(&agy(dir.path(), "exit 1"), None, dir.path()), Some(false));
    let k = check("echo 'Checking login…'; echo 'Error: failed to retrieve token: secret keyring is locked' >&2; exit 1");
    assert_eq!(k.signed_in, None);
    let said = k.said.unwrap();
    assert!(said.starts_with("`agy login --status` said: ") && said.contains("Checking login…") && said.contains("secret keyring is locked"), "{said}");
    let c = check("echo 'Segmentation fault' >&2; exit 139");
    assert_eq!(c.said.as_deref(), Some("`agy login --status` ended with exit code 139: Segmentation fault"));
    // a kind without a check: nothing to say
    let mut other = agy(dir.path(), "exit 0");
    other.kind = Kind::Acp;
    assert_eq!(kinds::sign_in(&other, None, dir.path()), kinds::SignIn::default());
}

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-acp.cjs");

#[test]
fn settings_reads_antigravitys_version_from_its_initialize_alone_and_starts_no_session() {
    let dir = tempfile::tempdir().unwrap();
    let spec = CliSpec { kind: Kind::Antigravity, bin: "node".into(), args: String::new(),
        env: [("FAKE_KIND", "antigravity"), ("FAKE_AGY_META", "1")].iter().map(|(k, v)| (k.to_string(), v.to_string()))
            .chain([("FAKE_ACP_DIR".to_string(), dir.path().display().to_string())]).collect() };
    let start = kinds::row(Kind::Antigravity).version.expect("Antigravity's row reads its version");
    let mut exec = start(&spec);
    assert_eq!(exec.args, ["acp"], "as a run starts it");
    exec.args.insert(0, FAKE.to_string());
    assert_eq!(kinds::acp::version(&exec, dir.path(), kinds::acp::VERSION_LIMIT), Ok(Some("1.5.32".into())), "agentInfo.version");
    assert!(!dir.path().join("fake-acp-calls.jsonl").exists(), "no turn of the fake was recorded");
    assert!(!dir.path().join("fake-acp-sessions.json").exists(), "no session");
}

// ---- the recording ----

const RECORDING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/antigravity-1.5.32.jsonl");

#[test]
fn antigravity_1_5_32s_recording_replays_through_the_wire_when_it_is_there() {
    let Ok(text) = std::fs::read_to_string(RECORDING) else {
        // HT-107: the recording wasn't attached to the card (Hersir refused the attachment); its replay waits for it
        eprintln!("no {RECORDING}: the replay is not checked");
        return;
    };
    let r = acp::replay(&text, antigravity::HABITS);
    assert!(r.is_ok(), "{r:?}");
}
