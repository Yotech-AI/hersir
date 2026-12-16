//! HT-102 QA: Codex's app server as the chat's wire (`wires::codex`), with the node fake (fake-codex-app-server.cjs, Linux, macOS
//! and Windows) started as a CLI (`process::spawn_exec`), as the chat starts it (`kinds::codex::app_server`):
//! - an answer streams as it is written, calls Hersir's tool (a stand-in MCP server here) without a question, and ends; the
//!   thread gets Hersir's server in `config`, the instructions as `developerInstructions`, `approvalPolicy: "on-request"` and
//!   `sandbox: "workspace-write"`; the next turn resumes the thread (`thread/resume`), without the instructions;
//! - a question with Allow, Always allow and Deny sends `accept`, `acceptForSession` and `decline`;
//! - a question about Hersir's own tool (FAKE_MCP_ASKS) is answered by the wire and never shown (A5);
//! - a board check's thread is `ephemeral`; not signed in fails with "`codex login`"; a lost thread can't be resumed;
//! - a message during an answer goes in with `turn/steer`; Stop sends `turn/interrupt`;
//! - the plan's limits come as `ChatEvent::Limits`, in the shape `gizai_core::limits::codex_snapshot` reads;
//! - a saved `minimal` runs as `low`; `probe` lists the models with their own efforts, and says when a Codex is too old.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_agents::chat_stream::ChatEvent;
use gizai_agents::cli::{CliSpec, Kind};
use gizai_agents::kinds;
use gizai_agents::process::{self, Answer, Caps, Exec};
use gizai_agents::wire::{Asks, McpServer, Turn};
use gizai_agents::wires::codex::{self, CodexWire};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-codex-app-server.cjs");

struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    fn new() -> Fake {
        Fake { dir: tempfile::tempdir().unwrap() }
    }
    fn env(&self, env: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut e = vec![("FAKE_CODEX_DIR".to_string(), self.dir.path().display().to_string())];
        e.extend(env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        e
    }
    /// The app server as the chat starts it (`kinds::codex::app_server`), the fake's path in front of its arguments.
    fn exec(&self, env: &[(&str, &str)]) -> Exec {
        let spec = CliSpec { kind: Kind::Codex, bin: "node".into(), env: self.env(env), args: String::new() };
        let mut exec = kinds::codex::app_server(&spec, None);
        assert_eq!(exec.args, ["app-server"], "the chat starts `codex app-server`");
        exec.args.insert(0, FAKE.to_string());
        exec
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.path().join("fake-codex-calls.jsonl")).unwrap_or_default().lines()
            .map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn log(&self) -> PathBuf {
        self.dir.path().join("run.jsonl")
    }
    fn cwd(&self) -> PathBuf {
        let cwd = self.dir.path().join("work");
        std::fs::create_dir_all(&cwd).unwrap();
        cwd
    }
}

fn turn() -> Turn {
    Turn {
        prompt: "What is on the board?".into(), session: None, instructions: Some("You are the Chief.".into()), model: None, effort: None,
        cwd: "/w".into(), dirs: vec![], mcp: vec![], asks: Asks::Chat, ephemeral: false,
    }
}

fn caps() -> Caps {
    Caps { max_time: Duration::from_secs(60), max_tool_calls: 100, after_result: Duration::from_secs(10) }
}

/// A turn of the fake, to its end: its events, each question answered with `answer` as it comes.
async fn run(fake: &Fake, exec: &Exec, t: Turn, answer: impl Fn(&str) -> Answer) -> Vec<ChatEvent> {
    let cwd = fake.cwd();
    let t = Turn { cwd: cwd.clone(), ..t };
    let mut h = process::spawn_exec::<ChatEvent, _>(exec, &cwd, &fake.log(), caps(), CodexWire::new(t)).unwrap();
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

fn asks(evs: &[ChatEvent]) -> Vec<(String, Vec<Value>)> {
    evs.iter().filter_map(|e| match e { ChatEvent::PermissionAsk { tool, suggestions, .. } => Some((tool.clone(), suggestions.clone())), _ => None }).collect()
}

fn methods(call: &Value) -> Vec<String> {
    call["requests"].as_array().unwrap().iter().map(|r| r["method"].as_str().unwrap().to_string()).collect()
}

fn request<'a>(call: &'a Value, method: &str) -> &'a Value {
    &call["requests"].as_array().unwrap().iter().find(|r| r["method"] == method).unwrap_or_else(|| panic!("no {method}: {call}"))["params"]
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
    McpServer { name: "hersir".into(), command: "node".into(), args: vec![path.display().to_string()], env: vec![("HERSIR_TOKEN".into(), "t1".into())] }
}

#[tokio::test]
async fn an_answer_streams_uses_hersirs_tool_without_a_question_ends_and_the_next_turn_resumes_the_thread() {
    let fake = Fake::new();
    let exec = fake.exec(&[]);
    let t = Turn { mcp: vec![mcp_server(fake.dir.path())], ..turn() };
    let evs = run(&fake, &exec, t.clone(), |tool| panic!("asked about {tool}")).await;
    assert_eq!(result(&evs), (false, "Here is the overview.".into()), "{evs:?}");
    // as it is written: the text comes in parts before the result
    let deltas: Vec<&str> = evs.iter().filter_map(|e| match e { ChatEvent::Delta { text } => Some(text.as_str()), _ => None }).collect();
    assert_eq!(deltas.concat(), "Sure, on it.Here is the overview.");
    assert!(deltas.len() >= 4, "in parts: {deltas:?}");
    let at = |f: &dyn Fn(&ChatEvent) -> bool| evs.iter().position(f).unwrap();
    assert!(at(&|e| matches!(e, ChatEvent::Delta { .. })) < at(&|e| matches!(e, ChatEvent::Result { .. })));
    // Hersir's tool, as Hersir names it, ran without a question
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::ToolUse { name, .. } if name == "mcp__hersir__get_overview")), "{evs:?}");
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::ToolResult { text, is_error: false, .. } if text == "the board: 3 cards")), "{evs:?}");
    assert!(asks(&evs).is_empty());
    let ChatEvent::Init { session_id, mcp_status, .. } = evs.iter().find(|e| matches!(e, ChatEvent::Init { .. })).unwrap().clone() else { unreachable!() };
    assert_eq!(mcp_status.as_deref(), Some("connected"));
    // the answer's own tokens: 1000 in (200 from the cache), 100 out, of a 200000 window
    assert!(matches!(evs.iter().find(|e| matches!(e, ChatEvent::Result { .. })).unwrap(),
                     ChatEvent::Result { input_tokens: 1000, output_tokens: 100, cache_read_tokens: 200, context_window: Some(200_000), cost_usd: None, .. }), "{evs:?}");

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    let start = request(&calls[0], "thread/start");
    assert_eq!(start["approvalPolicy"], "on-request");
    assert_eq!(start["sandbox"], "workspace-write");
    assert_eq!(start["developerInstructions"], "You are the Chief.");
    assert!(start.get("ephemeral").is_none_or(|e| e == false), "a chat answer keeps its thread: {start}");
    let hersir = &start["config"]["mcp_servers"]["hersir"];
    assert_eq!(hersir["default_tools_approval_mode"], "approve", "A5: Hersir's tools need no question: {start}");
    assert_eq!(hersir["env"]["HERSIR_TOKEN"], "t1");
    assert_eq!(calls[0]["mcp"], json!(["hersir"]), "it got Hersir's server");
    assert_eq!(calls[0]["prompts"][0], "What is on the board?", "the instructions went as developerInstructions");
    let m = methods(&calls[0]);
    assert!(m.contains(&"account/rateLimits/read".to_string()), "the limits are asked once per turn: {m:?}");
    assert_eq!(m.iter().filter(|x| *x == "account/rateLimits/read").count(), 1);

    // the next message: the same thread again, with Hersir's server and its new token, the prompt alone
    let server = McpServer { env: vec![("HERSIR_TOKEN".into(), "t2".into())], ..mcp_server(fake.dir.path()) };
    let evs = run(&fake, &exec, Turn { session: Some(session_id.clone()), prompt: "And now?".into(), mcp: vec![server], ..t }, |_| panic!()).await;
    assert_eq!(result(&evs).0, false, "{evs:?}");
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::Init { session_id: s, .. } if *s == session_id)), "{evs:?}");
    let calls = fake.calls();
    let m = methods(&calls[1]);
    assert!(m.contains(&"thread/resume".to_string()) && !m.contains(&"thread/start".to_string()), "{m:?}");
    let resume = request(&calls[1], "thread/resume");
    assert_eq!(resume["threadId"], json!(session_id));
    assert_eq!(resume["config"]["mcp_servers"]["hersir"]["env"]["HERSIR_TOKEN"], "t2");
    assert!(resume.get("developerInstructions").is_none(), "no instructions after a resume: {resume}");
    assert_eq!(calls[1]["prompts"][0], "And now?");
    // the resumed thread's total grew: the answer still counts its own tokens only
    assert!(matches!(evs.iter().find(|e| matches!(e, ChatEvent::Result { .. })).unwrap(),
                     ChatEvent::Result { input_tokens: 1000, output_tokens: 100, .. }), "{evs:?}");
}

#[tokio::test]
async fn a_question_waits_for_your_answer_and_allow_always_allow_and_deny_send_accept_accept_for_session_and_decline() {
    for (answer, said, decision) in [("allow", "allowed once", "accept"), ("always", "allowed for the session", "acceptForSession"),
                                     ("deny", "denied", "decline")] {
        for (tool, shown) in [("Bash", codex::SHELL), ("Write", codex::EDIT)] {
            let fake = Fake::new();
            let evs = run(&fake, &fake.exec(&[]), Turn { prompt: format!("Test it\nFAKE_ASK {tool}"), ..turn() }, |t| {
                assert_eq!(t, shown);
                match answer {
                    "allow" => Answer::Allow { updated_permissions: vec![] },
                    "always" => Answer::Allow { updated_permissions: vec![json!({"decision": "acceptForSession"})] },
                    _ => Answer::Deny { message: "no".into() },
                }
            }).await;
            let asked = asks(&evs);
            assert_eq!(asked.len(), 1, "{answer} {tool}: {evs:?}");
            assert_eq!(asked[0].1.len(), 1, "Always allow offered");
            assert_eq!(result(&evs), (false, format!("{tool}: {said}\n\nDone.")), "{answer} {tool}");
            let line = fake.calls()[0]["answers"][0]["line"].as_str().unwrap().to_string();
            assert!(line.contains(&format!("\"decision\":\"{decision}\"")), "{answer} {tool}: {line}");
            assert_eq!(fake.dir.path().join("work/fake-ask.txt").is_file(), tool == "Write" && answer != "deny", "{answer} {tool}");
        }
    }
}

#[tokio::test]
async fn a_question_about_hersirs_own_tool_is_answered_by_the_wire_and_never_shown() {
    let fake = Fake::new();
    let t = Turn { mcp: vec![mcp_server(fake.dir.path())], ..turn() };
    let evs = run(&fake, &fake.exec(&[("FAKE_MCP_ASKS", "1")]), t, |tool| panic!("asked about {tool}")).await;
    assert_eq!(result(&evs), (false, "Here is the overview.".into()), "{evs:?}");
    assert!(asks(&evs).is_empty());
    let answers = fake.calls()[0]["answers"].clone();
    assert_eq!(answers[0]["tool"], "mcp__hersir__get_overview", "it did ask: {answers}");
    assert!(answers[0]["line"].as_str().unwrap().contains("\"action\":\"accept\""), "{answers}");
}

#[tokio::test]
async fn a_board_checks_thread_is_ephemeral_and_a_denied_question_says_so() {
    let fake = Fake::new();
    let t = Turn { prompt: "Check the board\nFAKE_ASK Bash".into(), ephemeral: true, asks: Asks::Deny, ..turn() };
    let evs = run(&fake, &fake.exec(&[]), t, |_| Answer::Deny { message: "nobody watches".into() }).await;
    assert_eq!(result(&evs), (false, "Bash: denied\n\nDone.".into()), "{evs:?}");
    let calls = fake.calls();
    assert_eq!(request(&calls[0], "thread/start")["ephemeral"], true);
    assert_eq!(calls[0]["ephemeral"], true);
}

#[tokio::test]
async fn not_signed_in_fails_with_codex_login_and_a_lost_thread_and_a_failure_say_so() {
    assert!(codex::sign_in_line().contains("`codex login`"), "{}", codex::sign_in_line());
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec(&[]), Turn { prompt: "Hi FAKE_NOT_LOGGED_IN".into(), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, codex::sign_in_line()), "{evs:?}");
    let evs = run(&fake, &fake.exec(&[("FAKE_NOT_LOGGED_IN", "1")]), turn(), |_| panic!()).await;
    assert_eq!(result(&evs), (true, codex::sign_in_line()), "{evs:?}");
    let evs = run(&fake, &fake.exec(&[]), Turn { prompt: "FAKE_CHAT_FAIL".into(), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, "the fake failed".into()), "{evs:?}");
    let evs = run(&fake, &fake.exec(&[]), Turn { session: Some("gone".into()), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs), (true, "the session couldn't be resumed: no rollout found for thread id gone".into()), "{evs:?}");
    assert!(!evs.iter().any(|e| matches!(e, ChatEvent::Init { .. })), "no Init: the chat starts a new session with a hand-over");
}

#[tokio::test]
async fn how_full_the_context_is_comes_with_each_answer() {
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec(&[]), Turn { prompt: "FAKE_CONTEXT 130000".into(), ..turn() }, |_| panic!()).await;
    assert!(evs.contains(&ChatEvent::Context { tokens: 130_000 }), "{evs:?}");
    assert!(matches!(evs.iter().find(|e| matches!(e, ChatEvent::Result { .. })).unwrap(), ChatEvent::Result { context_window: Some(200_000), .. }));
}

#[tokio::test]
async fn a_message_during_the_answer_goes_in_with_turn_steer() {
    let fake = Fake::new();
    let cwd = fake.cwd();
    let t = Turn { prompt: "FAKE_STEER".into(), cwd: cwd.clone(), ..turn() };
    let mut h = process::spawn_exec::<ChatEvent, _>(&fake.exec(&[]), &cwd, &fake.log(), caps(), CodexWire::new(t)).unwrap();
    let mut evs = vec![];
    let mut said = false;
    while let Some(e) = tokio::time::timeout(Duration::from_secs(30), h.events.recv()).await.expect("in time") {
        if !said && matches!(&e, ChatEvent::Text { text } if text == "Sure, on it.") {
            h.answers.say("u-1", "Also look at HT-7").unwrap();
            said = true;
        }
        evs.push(e);
    }
    assert!(said, "{evs:?}");
    assert!(evs.contains(&ChatEvent::Replayed { uuid: Some("u-1".into()), text: "Also look at HT-7".into() }), "{evs:?}");
    // no tool call between its two messages: the result is both
    assert_eq!(result(&evs), (false, "Sure, on it.\n\nHeard: Also look at HT-7\n\nDone.".into()), "{evs:?}");
    let calls = fake.calls();
    assert_eq!(calls[0]["steers"], json!(["Also look at HT-7"]));
    let steer = request(&calls[0], "turn/steer");
    assert_eq!(steer["clientUserMessageId"], "u-1");
    assert!(steer["expectedTurnId"].as_str().is_some_and(|t| !t.is_empty()), "{steer}");
}

#[tokio::test]
async fn stop_sends_turn_interrupt_and_the_answer_ends_as_stopped() {
    let fake = Fake::new();
    let cwd = fake.cwd();
    let t = Turn { prompt: "FAKE_CHAT_HANG".into(), cwd: cwd.clone(), ..turn() };
    let mut h = process::spawn_exec::<ChatEvent, _>(&fake.exec(&[]), &cwd, &fake.log(), caps(), CodexWire::new(t)).unwrap();
    let mut evs = vec![];
    while let Some(e) = tokio::time::timeout(Duration::from_secs(30), h.events.recv()).await.expect("in time") {
        if matches!(&e, ChatEvent::Delta { text } if text == "Thinking about ") {
            h.stop.stop();
        }
        evs.push(e);
    }
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::Delta { text } if text == "Thinking about ")), "{evs:?}");
    assert!(evs.contains(&ChatEvent::Text { text: "Thinking about ".into() }), "{evs:?}");
}

#[tokio::test]
async fn the_plans_limits_come_with_the_turn_and_read_as_codexs_two_windows() {
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec(&[("FAKE_LOGGED_IN", "1")]), Turn { prompt: "FAKE_LIMITS".into(), ..turn() }, |_| panic!()).await;
    let limits: Vec<&Value> = evs.iter().filter_map(|e| match e { ChatEvent::Limits { info } => Some(info), _ => None }).collect();
    assert!(limits.len() >= 2, "the answer to account/rateLimits/read and the update: {evs:?}");
    for info in &limits {
        // the snapshot as gizai_core::limits::codex_snapshot reads it: the plan's two windows under codexRateLimits
        let snap = &info[codex::LIMITS_KEY];
        assert!(snap["primary"]["usedPercent"].is_number() && snap["secondary"]["windowDurationMins"] == 10080, "{info}");
    }
    let pct: Vec<i64> = limits.iter().filter_map(|i| i.pointer(&format!("/{}/primary/usedPercent", codex::LIMITS_KEY)).and_then(Value::as_i64)).collect();
    assert!(pct.contains(&12) && pct.contains(&37), "the read and the update: {pct:?}");
    // not signed in: no plan limits, and the turn still answers
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec(&[]), turn(), |_| panic!()).await;
    assert_eq!(result(&evs).0, false);
    assert!(!evs.iter().any(|e| matches!(e, ChatEvent::Limits { .. })), "{evs:?}");
}

#[tokio::test]
async fn a_saved_minimal_runs_as_low_and_an_effort_the_model_doesnt_take_is_left_out() {
    assert_eq!(kinds::codex::effort("minimal"), "low");
    assert_eq!(kinds::codex::effort("high"), "high");
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec(&[]), Turn { effort: Some("minimal".into()), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs).0, false, "{evs:?}");
    assert_eq!(request(&fake.calls()[0], "turn/start")["effort"], "low");
    // gpt-fake-luna takes low, medium and high: ultra is refused, and the turn goes on with the model's own
    let fake = Fake::new();
    let evs = run(&fake, &fake.exec(&[]), Turn { model: Some("gpt-fake-luna".into()), effort: Some("ultra".into()), ..turn() }, |_| panic!()).await;
    assert_eq!(result(&evs).0, false, "{evs:?}");
    let call = &fake.calls()[0];
    assert_eq!(request(call, "thread/start")["model"], "gpt-fake-luna");
    assert_eq!(call["effort"], Value::Null, "{call}");
}

#[test]
fn probe_lists_codexs_own_models_with_their_own_efforts_and_says_when_a_codex_is_too_old() {
    let fake = Fake::new();
    let p = kinds::codex::probe(&fake.exec(&[]), &fake.cwd(), kinds::codex::PROBE_LIMIT).unwrap();
    assert!(p.v2);
    assert_eq!(p.version.as_deref(), Some("0.175.0"));
    let models: Vec<(&str, Vec<&str>)> = p.models.iter().map(|m| (m.value.as_str(), m.effort_levels.iter().map(String::as_str).collect())).collect();
    assert_eq!(models, [("gpt-fake-sol", vec!["low", "medium", "high", "xhigh", "max", "ultra"]), ("gpt-fake-luna", vec!["low", "medium", "high"])],
               "both pages, the default first, the hidden one left out");
    assert!(fake.calls().iter().all(|c| !methods(c).contains(&"thread/start".to_string())), "no thread, nothing sent to a model");

    // the first protocol only: too old
    let p = kinds::codex::probe(&fake.exec(&[("FAKE_CODEX_OLD", "v1")]), &fake.cwd(), kinds::codex::PROBE_LIMIT).unwrap();
    assert!(!p.v2 && p.models.is_empty(), "{p:?}");
    assert_eq!(p.version.as_deref(), Some("0.40.0"));
    assert_eq!(kinds::codex::old_line(p.version.as_deref()), "Codex 0.40.0 is too old for the chat: update Codex");
    // no app server at all: too old
    let p = kinds::codex::probe(&fake.exec(&[("FAKE_CODEX_OLD", "no-app-server")]), &fake.cwd(), kinds::codex::PROBE_LIMIT).unwrap();
    assert!(!p.v2, "{p:?}");
}

#[cfg(unix)]
#[test]
fn whether_you_are_signed_in_is_asked_with_codex_login_status() {
    use std::os::unix::fs::PermissionsExt;
    let fake = Fake::new();
    let row = kinds::row(Kind::Codex);
    assert_eq!(row.login_hint, Some("codex login"));
    assert_eq!(row.login_check, Some(&["login", "status"][..]));
    // the fake as a program of its own, as Settings finds `codex`
    let bin = fake.dir.path().join("codex");
    std::fs::write(&bin, format!("#!/bin/sh\nexec node '{FAKE}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let spec = |env: &[(&str, &str)]| CliSpec { kind: Kind::Codex, bin: bin.clone(), env: fake.env(env), args: String::new() };
    assert_eq!(kinds::signed_in(&spec(&[]), None, &fake.cwd()), Some(false), "Not logged in, exit 1");
    assert_eq!(kinds::signed_in(&spec(&[("FAKE_LOGGED_IN", "1")]), None, &fake.cwd()), Some(true));
}
