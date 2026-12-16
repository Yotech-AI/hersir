//! HT-105 QA: Muse Code's kind (`kinds::muse`, `muse acp`) on ACP's wire.
//! - Its row: key `muse`, last of the rows, runs the chat, asks with Always allow, signs in with `muse` (its docs name no
//!   `muse login`), its check is its ACP mode itself, keeps no key (`META_API_KEY` stays out of its runs), starts `muse acp` for
//!   a card and a chat turn. How this run works says it is on Muse Code.
//! - Its question's options `allow_once`, `allow_session` and `abort`: Always allow is offered, and Allow, Always allow and Deny
//!   send `allow_once`, `allow_session` and `abort`; Hersir's own tool is allowed at once and never shown. ACP's own kinds keep
//!   winning where a CLI has them.
//! - Not signed in: the real `muse acp`'s answer to `session/new` without a login, -32000 "log in to Muse before opening a
//!   session", fails the answer with the sign-in line that says `muse` (`wires::acp::needs_sign_in`).
//! - Its sign-in check (`kinds::sign_in`, `kinds::acp::session_opens`): yes when a session opens, no when it says to log in
//!   (also with `META_API_KEY` set), unknown when it ended, answered another error, or didn't answer; no prompt is sent, and the
//!   session is closed and deleted where the CLI has that.
//! - No recording of the real CLI was given to the card (Jefsev has no Muse account): no replay is checked.
use gizai_agents::chat_stream::ChatEvent;
use gizai_agents::cli::{CliSpec, Kind, TaskRun};
use gizai_agents::kinds::{self, muse};
use gizai_agents::process::{Answer, Exec};
use gizai_agents::prompt::{self, RunRules, rules_section};
use gizai_agents::wire::{Asks, McpServer, Turn, Wire};
use gizai_agents::wires::acp::{self, AcpWire};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-acp.cjs");
const MUSE_ERROR: &str = "log in to Muse before opening a session";
const SIGN_IN: &str = "Not signed in: run `muse` in a terminal, then try again.";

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

/// An `initialize` answer as Muse Code's docs describe its ACP mode: loadSession, a system prompt, no close or delete.
fn muse_init() -> String {
    json!({"jsonrpc": "2.0", "id": acp::ID_INITIALIZE, "result": {"protocolVersion": 1,
        "agentCapabilities": {"loadSession": true, "sessionCapabilities": {"systemPrompt": {}}, "promptCapabilities": {"embeddedContext": true}},
        "authMethods": [], "agentInfo": {"name": "muse", "title": "Muse Code", "version": "1.4.28"}}}).to_string()
}

/// A wire with Muse Code's habits, after `initialize`: what it sent then.
fn opened(t: Turn) -> (AcpWire, Value) {
    let mut w = AcpWire::new(t, muse::HABITS);
    assert_eq!(parse(&w.open())[0]["method"], "initialize");
    let sent = parse(&w.line(&muse_init()).write);
    assert_eq!(sent.len(), 1, "no authenticate: {sent:?}");
    (w, sent[0].clone())
}

fn prompted(w: &mut AcpWire) {
    let sent = parse(&w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1"}}).to_string()).write);
    assert_eq!(sent[0]["method"], "session/prompt", "{sent:?}");
}

fn upd(u: Value) -> String {
    json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": u}}).to_string()
}

/// Muse Code's question: allow_once, allow_session and abort.
fn ask(id: i64, call: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {"sessionId": "s1", "toolCall": call,
        "options": [{"optionId": "allow_once", "name": "Allow once", "kind": "allow_once"},
                    {"optionId": "allow_session", "name": "Allow for this session", "kind": "allow_session"},
                    {"optionId": "abort", "name": "Abort", "kind": "abort"}]}}).to_string()
}

/// The question an output asked: its request id and its suggestions (Always allow's option).
fn asked(out: &gizai_agents::wire::Out) -> (String, Vec<Value>) {
    out.events.iter().find_map(|e| match e {
        ChatEvent::PermissionAsk { request_id, suggestions, .. } => Some((request_id.clone(), suggestions.clone())),
        _ => None,
    }).unwrap_or_else(|| panic!("a question: {:?}", out.events))
}

fn failed_text(out: &gizai_agents::wire::Out) -> String {
    out.events.iter().find_map(|e| match e { ChatEvent::Result { is_error: true, text, .. } => Some(text.clone()), _ => None })
        .unwrap_or_else(|| panic!("a failed result: {:?}", out.events))
}

#[test]
fn its_row_runs_the_chat_asks_with_always_allow_signs_in_with_muse_and_keeps_no_key() {
    assert_eq!(Kind::parse("muse"), Some(Kind::Muse));
    assert_eq!(Kind::Muse.key(), "muse");
    assert!(Kind::Muse.speaks_acp());
    assert_eq!(kinds::ROWS.len(), 8, "HT-105: Muse Code after Antigravity");
    assert_eq!(kinds::ROWS[7].key, "muse", "last in Settings' order");
    let row = kinds::row(Kind::Muse);
    assert_eq!((row.key, row.kind), ("muse", Kind::Muse));
    assert!(row.can.chat && row.can.asks && row.can.always_allow && row.can.context, "{:?}", row.can);
    assert!(!row.can.models && !row.can.limits && !row.can.cost, "{:?}", row.can);
    assert!(kinds::can("muse").chat);
    // the coordinator's note (15 Dec): Muse Code's docs name no `muse login`; you sign in on its first start
    assert_eq!(row.login_hint, Some("muse"));
    assert_eq!(row.login_check, Some(&["acp"][..]), "its ACP mode itself answers whether you are signed in");
    assert!(row.keeps.is_empty(), "{:?}", row.keeps);
    assert!(row.version.is_some());
    assert_eq!(muse::PROGRAM, "muse");
}

#[test]
fn meta_api_key_from_hersirs_environment_stays_out_of_its_runs() {
    let from = [("META_API_KEY", "k"), ("XAI_API_KEY", "x"), ("PATH", "/bin")].map(|(k, v)| (k.into(), v.into()));
    let out = gizai_agents::run_env::left_out(from.clone(), Some(Kind::Muse), &[]);
    assert!(out.iter().any(|k| k == "META_API_KEY") && out.iter().any(|k| k == "XAI_API_KEY"), "{out:?}");
    assert!(!out.iter().any(|k| k == "PATH"));
    // a line of its own in Settings → Coding CLIs still goes in
    let out = gizai_agents::run_env::left_out(from, Some(Kind::Muse), &[("META_API_KEY".into(), "mine".into())]);
    assert!(!out.iter().any(|k| k == "META_API_KEY"), "{out:?}");
}

#[test]
fn a_cards_run_and_a_chat_turn_start_muse_acp() {
    let spec = CliSpec { kind: Kind::Muse, bin: "muse".into(), env: vec![("FOO".into(), "1".into())], args: "--ignored".into() };
    let exec = (kinds::row(Kind::Muse).task)(&spec, &TaskRun { prompt: "Do it".into(), ..Default::default() });
    assert_eq!(exec.args, ["acp"], "the entry's arguments are not used");
    assert_eq!(exec.bin, std::path::PathBuf::from("muse"));
    assert!(exec.env.contains(&("FOO".into(), "1".into())));
    let chat = kinds::row(Kind::Muse).chat.expect("it runs the chat");
    let dir = tempfile::tempdir().unwrap();
    let chat_run = kinds::ChatRun { mcp_file: dir.path().join("mcp.json"), ..Default::default() };
    let (exec, _wire) = chat(&spec, None, &turn(), &chat_run).unwrap();
    assert_eq!(exec.args, ["acp"]);
    assert!(!dir.path().join("mcp.json").exists(), "no file is written for a turn");
    // the Chief's instructions go in session/new's systemPrompt when its initialize says it takes one
    let (_, new) = opened(turn());
    assert_eq!(new["method"], "session/new");
    assert_eq!(new["params"]["mcpServers"][0]["name"], "hersir");
    assert!(new["params"]["systemPrompt"].to_string().contains("You are the Chief."), "{new}");
}

#[test]
fn how_this_run_works_says_it_is_on_muse_code_and_asks_in_the_chat() {
    let r = RunRules { kind: Kind::Muse, mode: String::new(), folders: vec![], temp_dir: Some("/w/KADE-1/.gizai-tmp".into()), agents_md: None };
    let s = rules_section(&r);
    assert!(s.contains(prompt::MUSE_SETUP), "{s}");
    assert!(s.contains(prompt::CLAUDE_ASKS), "{s}");
    assert!(s.contains("/w/KADE-1/.gizai-tmp"), "{s}");
    assert!(prompt::MUSE_SETUP.contains("never write in ~/.config/muse"));
    assert!(!s.contains(prompt::ANTIGRAVITY_SETUP));
}

#[test]
fn its_question_offers_always_allow_and_each_answer_sends_allow_once_allow_session_or_abort() {
    let (mut w, _) = opened(turn());
    prompted(&mut w);
    // Hersir's own tool: allowed once at once, never shown
    w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": "c0", "title": "mcp__hersir__get_overview", "kind": "other", "status": "pending", "rawInput": {}})));
    let out = w.line(&ask(100, json!({"toolCallId": "c0", "title": "mcp__hersir__get_overview", "rawInput": {}})));
    assert!(!out.events.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { .. })), "{:?}", out.events);
    assert_eq!(parse(&out.write)[0]["result"]["outcome"], json!({"outcome": "selected", "optionId": "allow_once"}));

    for (id, answer, option) in [(101, Answer::Allow { updated_permissions: vec![] }, "allow_once"),
                                 (102, Answer::Allow { updated_permissions: vec![json!({"kind": "allow_session"})] }, "allow_session"),
                                 (103, Answer::Deny { message: "no".into() }, "abort")] {
        let call = json!({"toolCallId": format!("c{id}"), "title": "Bash", "kind": "execute", "rawInput": {"command": "npm test"}});
        w.line(&upd(json!({"sessionUpdate": "tool_call", "toolCallId": format!("c{id}"), "title": "Bash", "kind": "execute", "status": "pending", "rawInput": {"command": "npm test"}})));
        let out = w.line(&ask(id, call));
        assert!(out.write.is_empty(), "it waits for your answer");
        let (request_id, suggestions) = asked(&out);
        assert_eq!(suggestions.len(), 1, "Always allow is offered: {suggestions:?}");
        assert_eq!(suggestions[0]["kind"], "allow_session");
        let line = w.answer(&request_id, answer).expect("an answer line");
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], id);
        assert_eq!(v["result"]["outcome"], json!({"outcome": "selected", "optionId": option}), "{line}");
    }
}

#[test]
fn acps_own_option_kinds_still_win_where_a_cli_has_them() {
    // allow_always and reject_once next to allow_session and abort: ACP's own are picked
    let mut w = AcpWire::new(turn(), acp::ANY);
    w.open();
    w.line(&muse_init());
    prompted(&mut w);
    let options = json!([{"optionId": "o", "kind": "allow_once"}, {"optionId": "s", "kind": "allow_session"}, {"optionId": "a", "kind": "allow_always"},
                         {"optionId": "x", "kind": "abort"}, {"optionId": "r", "kind": "reject_once"}]);
    for (id, answer, option) in [(1, Answer::Allow { updated_permissions: vec![] }, "o"),
                                 (2, Answer::Allow { updated_permissions: vec![json!({})] }, "a"),
                                 (3, Answer::Deny { message: "no".into() }, "r")] {
        let q = json!({"jsonrpc": "2.0", "id": 200 + id, "method": "session/request_permission", "params": {"sessionId": "s1",
            "toolCall": {"toolCallId": format!("t{id}"), "title": "Bash", "rawInput": {"command": "ls"}}, "options": options}});
        let out = w.line(&q.to_string());
        let (request_id, suggestions) = asked(&out);
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0]["kind"], "allow_always", "allow_always, not allow_session");
        let v: Value = serde_json::from_str(&w.answer(&request_id, answer).unwrap()).unwrap();
        assert_eq!(v["result"]["outcome"]["optionId"], option);
    }
    // only allow_once and abort: Always allow is Allow, and none is offered
    let q = json!({"jsonrpc": "2.0", "id": 300, "method": "session/request_permission", "params": {"sessionId": "s1",
        "toolCall": {"toolCallId": "t9", "title": "Bash", "rawInput": {"command": "ls"}},
        "options": [{"optionId": "o", "kind": "allow_once"}, {"optionId": "x", "kind": "abort"}]}});
    let (request_id, suggestions) = asked(&w.line(&q.to_string()));
    assert!(suggestions.is_empty(), "{suggestions:?}");
    let v: Value = serde_json::from_str(&w.answer(&request_id, Answer::Allow { updated_permissions: vec![json!({})] }).unwrap()).unwrap();
    assert_eq!(v["result"]["outcome"]["optionId"], "o");
}

#[test]
fn not_signed_in_muses_own_error_fails_the_answer_with_the_sign_in_line() {
    // the exact error the real `muse acp` answered session/new without a login
    let (mut w, new) = opened(turn());
    assert_eq!(new["id"], acp::ID_NEW);
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "error": {"code": -32000, "message": MUSE_ERROR}}).to_string());
    assert_eq!(failed_text(&out), SIGN_IN);
    // and on a session that is loaded again
    let mut w = AcpWire::new(Turn { session: Some("s1".into()), ..turn() }, muse::HABITS);
    w.open();
    let sent = parse(&w.line(&muse_init()).write);
    assert_eq!(sent[0]["method"], "session/load", "{sent:?}");
    let out = w.line(&json!({"jsonrpc": "2.0", "id": acp::ID_LOAD, "error": {"code": -32000, "message": MUSE_ERROR}}).to_string());
    let text = failed_text(&out);
    assert!(text.ends_with(SIGN_IN), "{text}");
}

#[test]
fn needs_sign_in_reads_muses_words_and_not_other_errors() {
    let e = |code: i64, m: &str| json!({"code": code, "message": m});
    assert!(acp::needs_sign_in(&e(-32000, MUSE_ERROR)));
    assert!(acp::needs_sign_in(&e(-32000, "Authentication required")));
    assert!(acp::needs_sign_in(&e(-32603, "You are not logged in")));
    assert!(!acp::needs_sign_in(&e(-32002, "Session not found")));
    assert!(!acp::needs_sign_in(&e(-32603, "Internal error: the fake failed")));
    assert!(!acp::needs_sign_in(&e(-32000, "Rate limited, try again later")));
    assert!(!acp::needs_sign_in(&json!({})));
}

// ---- its sign-in check: `muse acp` itself ----

/// A program `muse` in `dir` that starts `script` (sh) with its arguments: the node fake, or a stand-in.
#[cfg(unix)]
fn program(dir: &std::path::Path, script: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("muse");
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn env(dir: &std::path::Path, more: &[(&str, &str)]) -> Vec<(String, String)> {
    [("FAKE_KIND", "muse")].iter().chain(more).map(|(k, v)| (k.to_string(), v.to_string()))
        .chain([("FAKE_ACP_DIR".to_string(), dir.display().to_string())]).collect()
}

fn calls(dir: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(dir.join("fake-acp-calls.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// The fake's sessions, by id: {turns: [{prompt, answer}]}.
fn sessions(dir: &std::path::Path) -> serde_json::Map<String, Value> {
    std::fs::read_to_string(dir.join("fake-acp-sessions.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

#[cfg(unix)]
#[test]
fn kinds_sign_in_asks_muse_acp_yes_when_a_session_opens_no_when_it_says_to_log_in_also_with_meta_api_key() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let bin = program(dir.path(), &format!("exec node '{FAKE}' \"$@\""));
    let spec = |more: &[(&str, &str)]| CliSpec { kind: Kind::Muse, bin: bin.clone(), env: env(&fake, more), args: String::new() };

    assert_eq!(kinds::sign_in(&spec(&[]), None, dir.path()), kinds::SignIn { signed_in: Some(true), said: None });
    // (the check ends the fake before its stdin closes, so it records no call: its sessions show what happened)
    assert!(calls(&fake).is_empty(), "no turn");
    let kept = sessions(&fake);
    assert_eq!(kept.len(), 1, "one session opened; Muse Code has no close or delete, so it stays: {kept:?}");
    assert_eq!(kept.values().next().unwrap()["turns"], json!([]), "no prompt was sent: {kept:?}");

    // no account login: its session/new says to log in first, also with only META_API_KEY
    for more in [&[("FAKE_NOT_LOGGED_IN", "1")][..], &[("FAKE_NOT_LOGGED_IN", "1"), ("META_API_KEY", "k")][..]] {
        assert_eq!(kinds::sign_in(&spec(more), None, dir.path()), kinds::SignIn { signed_in: Some(false), said: None }, "{more:?}");
    }
    assert_eq!(kinds::signed_in(&spec(&[("FAKE_NOT_LOGGED_IN", "1")]), None, dir.path()), Some(false));

    // it ends at once, or answers with another error: unknown
    let gone = CliSpec { bin: program(dir.path(), "exit 3"), ..spec(&[]) };
    assert_eq!(kinds::sign_in(&gone, None, dir.path()), kinds::SignIn::default());
}

/// A stand-in for a CLI in its ACP mode, in node: answers initialize as `init` says and session/new with `new` (a JSON-RPC
/// result or error object as text), or nothing when `new` is empty.
fn stand_in(dir: &std::path::Path, init: &str, new: &str) -> Exec {
    let path = dir.join("stand-in.cjs");
    std::fs::write(&path, format!(r#"
const rl = require("readline").createInterface({{ input: process.stdin }});
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
rl.on("line", (l) => {{
  const m = JSON.parse(l);
  if (m.method === "initialize") return out({{ jsonrpc: "2.0", id: m.id, {init} }});
  if (m.method === "session/new" && {new_set}) return out({{ jsonrpc: "2.0", id: m.id, {new} }});
}});
rl.on("close", () => process.exit(0));
"#, new_set = !new.is_empty(), new = if new.is_empty() { "result: {}" } else { new })).unwrap();
    Exec { bin: "node".into(), args: vec![path.display().to_string()], kind: Some(Kind::Muse), ..Exec::default() }
}

#[test]
fn session_opens_reads_errors_and_time_as_it_should() {
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let ok_init = r#"result: { protocolVersion: 1, agentCapabilities: {} }"#;
    let check = |init: &str, new: &str, limit: u64| kinds::acp::session_opens(&stand_in(dir.path(), init, new), dir.path(), Duration::from_secs(limit));
    assert_eq!(check(ok_init, r#"result: { sessionId: "s" }"#, 10), Ok(true));
    assert_eq!(check(ok_init, &format!(r#"error: {{ code: -32000, message: "{MUSE_ERROR}" }}"#), 10), Ok(false));
    // a sign-in error already on initialize
    assert_eq!(check(r#"error: { code: -32000, message: "Authentication required" }"#, "", 10), Ok(false));
    let other = check(ok_init, r#"error: { code: -32603, message: "Internal error" }"#, 10);
    assert_eq!(other, Err("it answered session/new with an error: Internal error".into()));
    let init_err = check(r#"error: { code: -32601, message: "Method not found" }"#, "", 10);
    assert_eq!(init_err, Err("it answered initialize with an error: Method not found".into()));
    let silent = check(ok_init, "", 1);
    assert_eq!(silent, Err("it didn't answer session/new within 1 seconds".into()));
}

#[test]
fn session_opens_closes_and_deletes_the_session_where_the_cli_has_that() {
    let dir = tempfile::tempdir().unwrap();
    // the fake with every ability (FAKE_KIND ""): close and delete
    let exec = Exec { bin: "node".into(), args: vec![FAKE.into(), "acp".into()], kind: Some(Kind::Acp),
                      env: vec![("FAKE_ACP_DIR".into(), dir.path().display().to_string())], ..Exec::default() };
    assert_eq!(kinds::acp::session_opens(&exec, dir.path(), kinds::acp::VERSION_LIMIT), Ok(true));
    assert!(dir.path().join("fake-acp-sessions.json").exists(), "a session was opened");
    assert!(sessions(dir.path()).is_empty(), "and deleted: {:?}", sessions(dir.path()));
}

#[test]
fn settings_reads_muses_version_from_its_initialize() {
    let dir = tempfile::tempdir().unwrap();
    let spec = CliSpec { kind: Kind::Muse, bin: "node".into(), args: String::new(), env: env(dir.path(), &[]) };
    let start = kinds::row(Kind::Muse).version.expect("Muse Code's row reads its version");
    let mut exec = start(&spec);
    assert_eq!(exec.args, ["acp"], "as a run starts it");
    exec.args.insert(0, FAKE.to_string());
    assert_eq!(kinds::acp::version(&exec, dir.path(), kinds::acp::VERSION_LIMIT), Ok(Some("0.0.1".into())), "agentInfo.version");
    assert!(!dir.path().join("fake-acp-sessions.json").exists(), "no session");
}
