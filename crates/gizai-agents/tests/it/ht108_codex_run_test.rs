//! HT-108 QA: a card's run on Codex goes through Codex's app server, with the node fake (fake-codex-app-server.cjs) started as a
//! card's run starts it (`cli::task_exec`, read and written by `cli::Parser::for_run`):
//! - it starts `codex app-server` without one `-c`;
//! - `thread/start` gets `approvalPolicy: "on-request"`, `sandbox: "workspace-write"` and the run's web search and push settings as
//!   dotted `config` keys; `turn/start` the `workspaceWrite` sandbox policy with the run's writable roots (never the git folder
//!   itself, GA-263) and the network;
//! - a question waits for the answer, and Deny lets the run go on to its result;
//! - a continued run resumes its thread (`thread/resume`).
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_agents::cli::{self, CliSpec, Kind, Parser, TaskRun};
use gizai_agents::process::{self, Answer, Caps};
use gizai_agents::stream::RunEvent;
use serde_json::Value;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-codex-app-server.cjs");

fn spec(dir: &Path) -> CliSpec {
    CliSpec { kind: Kind::Codex, bin: "node".into(), env: vec![("FAKE_CODEX_DIR".into(), dir.display().to_string())], args: String::new() }
}

fn task(prompt: &str) -> TaskRun {
    TaskRun {
        prompt: prompt.into(),
        session_id: "S-1".into(),
        writable_dirs: vec!["/repo/.git/objects".into(), "/repo/.git/refs".into(), "/repo/.git/worktrees/card".into()],
        ..Default::default()
    }
}

fn caps() -> Caps {
    Caps { max_time: Duration::from_secs(60), max_tool_calls: 100, after_result: Duration::from_secs(10) }
}

fn calls(dir: &Path) -> Vec<Value> {
    std::fs::read_to_string(dir.join("fake-codex-calls.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn request<'a>(call: &'a Value, method: &str) -> &'a Value {
    &call["requests"].as_array().unwrap().iter().find(|r| r["method"] == method).unwrap_or_else(|| panic!("no {method}: {call}"))["params"]
}

/// A card's run on the fake, to its end: its events, each question answered with `answer`.
async fn run(dir: &Path, run: &TaskRun, answer: Answer) -> Vec<RunEvent> {
    let cwd: PathBuf = dir.join("work");
    std::fs::create_dir_all(&cwd).unwrap();
    let spec = spec(dir);
    let mut exec = cli::task_exec(&spec, run);
    assert_eq!(exec.args, ["app-server"], "a card's run starts `codex app-server` and nothing else");
    assert!(!exec.args.iter().any(|a| a == "-c"), "{:?}", exec.args);
    exec.args.insert(0, FAKE.to_string());
    let wire = Parser::for_run(&spec, run, &cwd);
    let mut h = process::spawn_exec::<RunEvent, _>(&exec, &cwd, &dir.join("run.jsonl"), caps(), wire).unwrap();
    let mut evs = vec![];
    while let Some(e) = tokio::time::timeout(Duration::from_secs(30), h.events.recv()).await.expect("the fake answered in time") {
        if let RunEvent::PermissionAsk { request_id, .. } = &e {
            h.answer(request_id, answer.clone()).unwrap();
        }
        evs.push(e);
    }
    evs
}

fn result(evs: &[RunEvent]) -> (bool, String) {
    evs.iter().find_map(|e| match e { RunEvent::Result { is_error, text, .. } => Some((*is_error, text.clone())), _ => None }).expect("a result")
}

#[tokio::test]
async fn a_codex_card_run_starts_the_app_server_without_c_in_its_workspace_write_sandbox_and_ends_with_its_result() {
    let dir = tempfile::tempdir().unwrap();
    let evs = run(dir.path(), &task("Do the card. End with a HERSIR_RESULT line."), deny()).await;
    let (is_error, text) = result(&evs);
    assert!(!is_error, "{evs:?}");
    assert!(text.contains("HERSIR_RESULT: {\"outcome\":\"ready_for_testing\""), "{text}");
    let c = calls(dir.path());
    assert_eq!(c.len(), 1, "{c:?}");
    let argv: Vec<&str> = c[0]["argv"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(argv, ["app-server"]);
    let start = request(&c[0], "thread/start");
    assert_eq!(start["approvalPolicy"], "on-request", "{start}");
    assert_eq!(start["sandbox"], "workspace-write", "{start}");
    assert_eq!(start["config"]["web_search"], "disabled", "{start}");
    let turn = request(&c[0], "turn/start");
    let policy = &turn["sandboxPolicy"];
    assert_eq!(policy["type"], "workspaceWrite", "{turn}");
    assert_eq!(policy["networkAccess"], true, "{turn}");
    let roots: Vec<&str> = policy["writableRoots"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(roots, ["/repo/.git/objects", "/repo/.git/refs", "/repo/.git/worktrees/card"]);
    assert!(!roots.contains(&"/repo/.git"), "never the git folder itself (GA-263)");
}

#[tokio::test]
async fn a_codex_card_runs_question_waits_and_deny_lets_it_go_on_to_its_result() {
    let dir = tempfile::tempdir().unwrap();
    let evs = run(dir.path(), &task("FAKE_ASK Bash\nDo the card. End with a HERSIR_RESULT line."), deny()).await;
    let asks: Vec<&RunEvent> = evs.iter().filter(|e| matches!(e, RunEvent::PermissionAsk { .. })).collect();
    assert_eq!(asks.len(), 1, "{evs:?}");
    let (is_error, text) = result(&evs);
    assert!(!is_error, "{evs:?}");
    assert!(text.contains("HERSIR_RESULT"), "{text}");
    let c = calls(dir.path());
    let answers = c[0]["answers"].as_array().unwrap();
    assert_eq!(answers.len(), 1, "{c:?}");
    assert!(answers[0]["line"].as_str().unwrap().contains("decline"), "Deny sends decline: {answers:?}");
}

#[tokio::test]
async fn a_continued_codex_card_run_resumes_its_thread() {
    let dir = tempfile::tempdir().unwrap();
    let evs = run(dir.path(), &task("Do the card."), deny()).await;
    let thread = evs.iter().find_map(|e| match e { RunEvent::Init { session_id, .. } => Some(session_id.clone()), _ => None }).expect("an Init");
    assert!(!thread.is_empty());
    let again = TaskRun { resume: true, session_id: thread.clone(), ..task("Go on. End with a HERSIR_RESULT line.") };
    let evs = run(dir.path(), &again, deny()).await;
    assert!(!result(&evs).0, "{evs:?}");
    let c = calls(dir.path());
    assert_eq!(c.len(), 2);
    let resume = request(&c[1], "thread/resume");
    assert_eq!(resume["threadId"], thread.as_str(), "{resume}");
    assert!(request(&c[1], "turn/start")["sandboxPolicy"]["type"] == "workspaceWrite", "a continued run keeps its sandbox");
}

fn deny() -> Answer {
    Answer::Deny { message: "The user said no.".into() }
}
