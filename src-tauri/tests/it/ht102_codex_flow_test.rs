//! HT-102 QA: Codex (kind `codex`), saved through save_clis (`clis::save`) as the node fake of its app server
//! (crates/gizai-agents/tests/fake-codex-app-server.cjs, started by a `codex` script, so on Linux and macOS), runs the Chief's
//! chat and the heartbeat, end to end with Hersir's own MCP server (the hersir-mcp shim):
//! - Settings reads its version and whether you are signed in (`codex login status`); an old Codex says so in its row and
//!   can't be picked for the chat.
//! - An answer streams, calls a tool of Hersir's with no question shown, and ends; the next message resumes the thread.
//! - A question shows under Waiting for you; Allow, Always allow and Deny send accept, acceptForSession and decline.
//! - A message written during an answer goes in with `turn/steer`.
//! - The heartbeat (a run nobody watches) denies at once, on an ephemeral thread.
//! - An answer that filled more than 60% of the context makes the next message start a new thread with a hand-over.
//! - Not signed in: the answer fails with "`codex login`".
//! - Usage → Subscription shows Codex's limits after a chat turn.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, limits, team};
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-codex-app-server.cjs");

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp")).with_extension(std::env::consts::EXE_EXTENSION);
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// A program `codex` in `dir` that starts the fake with its arguments.
fn codex_command(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("codex");
    std::fs::write(&path, format!("#!/bin/sh\nexec node '{FAKE}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

struct T {
    st: AppState,
    chief: String,
    main: String,
    fake: PathBuf,
    cli: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the Chief on Codex (the fake, its lines `env`), saved through save_clis, project KADE, Hersir's MCP server and the
/// main chat.
async fn setup(env: &[&str]) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    let mut e = vec![format!("FAKE_CODEX_DIR={}", fake.display())];
    e.extend(env.iter().map(|s| s.to_string()));
    list.push(Cli { name: "Codex (fake)".into(), kind: "codex".into(), command: codex_command(dir.path()), env: e, ..Default::default() });
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let codex = saved.iter().find(|c| c.cli.kind == "codex").expect("saved");
    assert!(codex.can.chat, "{:?}", codex.can);
    let cli = codex.cli.id.clone();
    gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), adapter: cli.clone(), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, fake, cli, _dir: dir, _server: server }
}

impl T {
    async fn send(&self, text: &str) -> tokio::task::JoinHandle<app_chat::TurnSummary> {
        app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap().1
    }
    async fn turn(&self, text: &str) -> app_chat::TurnSummary {
        let done = self.send(text).await;
        tokio::time::timeout(Duration::from_secs(60), done).await.expect("turn finished").unwrap()
    }
    async fn ok(&self, text: &str) -> app_chat::TurnSummary {
        let s = self.turn(text).await;
        assert_eq!(s.status, "succeeded", "{s:?}");
        s
    }
    /// One line per start of the fake's app server: {argv, requests, prompts, answers, steers, thread, ephemeral, mcp, …}.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.fake.join("fake-codex-calls.jsonl")).unwrap_or_default().lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()).filter(|c| c["argv"][0] == "app-server" && c["thread"].is_string()).collect()
    }
    fn last(&self) -> Value {
        self.calls().pop().expect("a turn on the fake")
    }
    fn session(&self) -> Option<String> {
        chat::get_thread(&self.st.db, &self.main).unwrap().session_id
    }
    fn answer(&self) -> String {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter().rev().find(|m| m.role == "agent").and_then(|m| m.body_md).unwrap_or_default()
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn methods(call: &Value) -> Vec<String> {
    call["requests"].as_array().unwrap().iter().map(|r| r["method"].as_str().unwrap().to_string()).collect()
}

fn request<'a>(call: &'a Value, method: &str) -> &'a Value {
    &call["requests"].as_array().unwrap().iter().find(|r| r["method"] == method).unwrap_or_else(|| panic!("{method} in {call}"))["params"]
}

#[tokio::test]
async fn settings_reads_codexs_version_and_login_and_an_old_codex_is_greyed_out_for_the_chat() {
    let t = setup(&[]).await;
    let row = gizai_lib::clis::list(&t.st).unwrap().into_iter().find(|c| c.cli.id == t.cli).unwrap();
    assert_eq!((row.problem.as_deref(), row.version.as_deref()), (None, Some("0.175.0")), "{row:?}");
    assert_eq!((row.login, row.login_hint), ("no", Some("codex login")), "Not logged in");
    assert!(app_chat::clis(&t.st).unwrap().iter().any(|c| c.id == t.cli && c.problem.is_none()));

    let t = setup(&["FAKE_LOGGED_IN=1"]).await;
    let row = gizai_lib::clis::list(&t.st).unwrap().into_iter().find(|c| c.cli.id == t.cli).unwrap();
    assert_eq!(row.login, "yes");

    let t = setup(&["FAKE_CODEX_OLD=v1"]).await;
    let row = gizai_lib::clis::list(&t.st).unwrap().into_iter().find(|c| c.cli.id == t.cli).unwrap();
    assert_eq!(row.problem.as_deref(), Some("Codex 0.40.0 is too old for the chat: update Codex"), "{row:?}");
    let c = app_chat::clis(&t.st).unwrap().into_iter().find(|c| c.id == t.cli).unwrap();
    assert!(c.problem.as_deref().is_some_and(|p| p.contains("update Codex")), "greyed out in the chat's pills: {:?}", c.problem);
}

#[tokio::test]
async fn a_chat_answer_streams_calls_hersirs_tool_without_a_question_and_the_next_message_resumes_its_thread() {
    let t = setup(&[]).await;
    t.ok("What is on the board?").await;
    let msgs = chat::messages(&t.st.db, &t.main).unwrap();
    assert_eq!(msgs.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), ["user", "agent", "tool", "agent"]);
    assert_eq!(msgs[1].body_md.as_deref(), Some("Sure, on it."));
    assert_eq!(msgs[2].tool_name.as_deref(), Some("mcp__hersir__get_overview"), "as Hersir names it");
    assert!(t.answer().starts_with("Here is the overview."), "{}", t.answer());
    let one = t.last();
    assert_eq!(one["argv"], json!(["app-server"]));
    assert_eq!(one["mcp"], json!(["hersir"]), "{one}");
    let start = request(&one, "thread/start");
    assert_eq!((&start["approvalPolicy"], &start["sandbox"]), (&json!("on-request"), &json!("workspace-write")));
    assert!(start["developerInstructions"].as_str().is_some_and(|i| i.contains("Chief")), "{start}");
    assert_eq!(one["answers"], json!([]), "no question about Hersir's tool: {one}");
    assert!(gizai_lib::asks::open(&t.st).is_empty());
    let session = t.session().expect("the thread is kept");
    assert_eq!(one["thread"].as_str(), Some(session.as_str()));

    t.ok("And now?").await;
    let two = t.last();
    let m = methods(&two);
    assert!(m.contains(&"thread/resume".to_string()) && !m.contains(&"thread/start".to_string()), "{m:?}");
    assert_eq!(request(&two, "thread/resume")["threadId"].as_str(), Some(session.as_str()));
    assert_eq!(t.session().as_deref(), Some(session.as_str()));
    assert!(two["prompts"][0].as_str().unwrap().ends_with("And now?"), "{}", two["prompts"][0]);
}

#[tokio::test]
async fn a_question_shows_under_waiting_for_you_and_allow_always_allow_and_deny_each_send_their_decision() {
    let t = setup(&[]).await;
    for (answer, decision, said) in [("allow", "accept", "Bash: allowed once"), ("always", "acceptForSession", "Bash: allowed for the session"),
                                     ("deny", "decline", "Bash: denied")] {
        let done = t.send("Run the tests\nFAKE_ASK Bash").await;
        t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
        let open = gizai_lib::asks::open(&t.st);
        assert_eq!(open.len(), 1);
        let a = &open[0];
        assert_eq!(&a.ask.input["command"], &json!("npm test"), "{:?}", a.ask);
        assert_eq!(a.ask.suggestions.len(), 1, "Always allow is offered: {:?}", a.ask.suggestions);
        gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        let last = t.last();
        let line = last["answers"][0]["line"].as_str().unwrap();
        assert!(line.contains(&format!("\"decision\":\"{decision}\"")), "{answer}: {line}");
        assert!(t.answer().starts_with(said), "{answer}: {}", t.answer());
    }
}

#[tokio::test]
async fn a_message_written_during_an_answer_goes_in_with_turn_steer() {
    let t = setup(&[]).await;
    let done = t.send("Look around\nFAKE_STEER").await;
    t.until("the answer's first message", || chat::messages(&t.st.db, &t.main).unwrap().iter().any(|m| m.role == "agent")).await;
    let (_, later) = app_chat::send(&t.st, Some(t.main.clone()), "One more thing".into(), None).await.unwrap();
    let later = tokio::time::timeout(Duration::from_secs(10), later).await.unwrap().unwrap();
    assert_eq!(later.status, "sent", "into the answer under way: {later:?}");
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let one = t.last();
    assert_eq!(one["steers"], json!(["One more thing"]), "{one}");
    assert!(t.answer().contains("Heard: One more thing"), "{}", t.answer());
    assert_eq!(t.calls().len(), 1, "no turn of its own");
}

#[tokio::test]
async fn the_heartbeat_denies_a_question_at_once_on_an_ephemeral_thread() {
    let t = setup(&[]).await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.\nFAKE_ASK Bash".into(), vec![], vec![]).unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap();
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = t.last();
    assert!(call["answers"][0]["line"].as_str().unwrap().contains("\"decision\":\"decline\""), "denied at once: {call}");
    assert_eq!(request(&call, "thread/start")["ephemeral"], true, "{call}");
}

#[tokio::test]
async fn an_answer_that_filled_more_than_60_percent_of_the_context_makes_the_next_message_start_fresh() {
    let t = setup(&[]).await;
    t.ok("Look around FAKE_CONTEXT 110000").await;
    let first = t.session().unwrap();
    let s = chat::session_state(&t.st.db, &t.main).unwrap();
    assert_eq!((s.context_tokens, s.window), (Some(110_000), Some(200_000)), "from thread/tokenUsage/updated");
    t.ok("Next").await;
    assert!(methods(&t.last()).contains(&"thread/resume".to_string()));
    assert_eq!(t.session().as_deref(), Some(first.as_str()));

    t.ok("Even more FAKE_CONTEXT 130000").await;
    assert_eq!(chat::session_state(&t.st.db, &t.main).unwrap().context_tokens, Some(130_000));
    t.ok("Next again").await;
    let call = t.last();
    let m = methods(&call);
    assert!(m.contains(&"thread/start".to_string()) && !m.contains(&"thread/resume".to_string()), "{m:?}");
    assert_ne!(t.session().as_deref(), Some(first.as_str()));
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("(This chat goes on in a new session, as the last session's context was more than 60% full"), "{prompt}");
    assert!(prompt.ends_with("Next again"), "{prompt}");
}

#[tokio::test]
async fn not_signed_in_the_answer_fails_with_codex_login() {
    let t = setup(&[]).await;
    let s = t.turn("Hi FAKE_NOT_LOGGED_IN").await;
    assert_eq!(s.status, "failed", "{s:?}");
    assert_eq!(s.error.as_deref(), Some("Codex (fake): Not signed in: run `codex login` in a terminal, then try again."), "{s:?}");
}

#[tokio::test]
async fn usage_subscription_shows_codexs_limits_after_a_chat_turn() {
    let t = setup(&["FAKE_LOGGED_IN=1"]).await;
    let numbers = |t: &T| -> Vec<(String, Option<f64>, Option<String>)> {
        let block = gizai_lib::limits::subscription(&t.st).unwrap().into_iter().find(|b| b.cli_id == t.cli).expect("a block for Codex");
        block.limits.iter().filter_map(|l| l.reading.as_ref().map(|r| (l.key.clone(), r.used_percent, r.run_id.clone()))).collect()
    };
    assert!(numbers(&t).is_empty(), "no reading before a turn");
    // the answer to account/rateLimits/read, asked once per turn: the fake's plan is at 12% and 40%
    let s = t.ok("How much is left?").await;
    assert_eq!(numbers(&t), vec![(limits::PRIMARY.to_string(), Some(12.0), Some(s.run_id.clone())),
                                 (limits::SECONDARY.to_string(), Some(40.0), Some(s.run_id.clone()))]);
    // the next turn's readings replace them (the fake answers its read after its own update, with the same 12% and 40%)
    let s = t.ok("And now? FAKE_LIMITS 37 64").await;
    assert!(numbers(&t).iter().all(|(_, _, run)| run.as_deref() == Some(s.run_id.as_str())), "{:?}", numbers(&t));
    // not signed in: no plan limits are read, and the turn still answers
    let t = setup(&[]).await;
    t.ok("How much is left?").await;
    assert!(numbers(&t).is_empty(), "{:?}", numbers(&t));
}
