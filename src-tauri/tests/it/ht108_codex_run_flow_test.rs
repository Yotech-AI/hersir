//! HT-108 QA: a Codex card's run asks in the chat as a Claude Code run does (HT-19), end to end with the fake Codex app server
//! (`fake_codex`), never the real one.
//! - A command Codex's sandbox asks about waits under Waiting for you as "<agent> asks to run a command", with the command;
//!   the run waits for the answer.
//! - Allow sends `accept`, Always allow `acceptForSession` and Deny `decline`; after Deny the run goes on and ends with its
//!   HERSIR_RESULT line.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gizai_core::clis::Cli;
use gizai_core::model::{AgentInput, Run, TaskPatch};
use serde_json::Value;

use crate::fake_codex::{self, FAKE_CODEX};

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// Adds the fake Codex in Settings → Coding CLIs, with its own folder `fake`, and puts the backend agent on it. Returns the
/// agent's name.
fn on_fake_codex(st: &gizai_lib::AppState, fake: &Path) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: "Codex (fake)".into(), kind: "codex".into(), command: FAKE_CODEX.into(),
                    env: vec![fake_codex::dir_line(fake)], ..Default::default() });
    let cli = gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == "Codex (fake)").unwrap().cli.id;
    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: cli, ..AgentInput::default() }).unwrap();
    agent.name
}

/// A card for the backend agent on `repo`, with `text` as its description.
fn card(st: &gizai_lib::AppState, repo: &Path, text: &str) -> String {
    let task = gizai_lib::test_task(st, repo.to_str().unwrap(), "backend");
    gizai_core::tasks::update(&st.db, &st.you_id, &task, TaskPatch { description_md: Some(text.into()), ..Default::default() }).unwrap();
    task
}

fn stderr_of(run: &Run) -> String {
    std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap_or_default()
}

/// Waits until the live runs have `n` questions that wait for your answer.
async fn asks(st: &gizai_lib::AppState, n: usize) -> Vec<gizai_lib::runs::OpenAsk> {
    let t0 = Instant::now();
    loop {
        let open = gizai_lib::runs::open_asks(st);
        if open.len() >= n {
            return open;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "{n} questions expected, {} came", open.len());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The decisions the fake heard, in order (its `answers`).
fn decisions(call: &Value) -> Vec<String> {
    call["answers"].as_array().unwrap().iter().map(|a| {
        let line: Value = serde_json::from_str(a["line"].as_str().unwrap()).unwrap();
        line["result"]["decision"].as_str().unwrap_or_default().to_string()
    }).collect()
}

#[tokio::test]
async fn a_codex_runs_command_question_waits_in_the_chat_and_allow_lets_it_go_on_to_its_result() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let fake = fake_codex::folder(tmp.path());
    let task = card(&st, &repo, "Run the tests.\nFAKE_ASK Bash\n");
    let agent = on_fake_codex(&st, &fake);

    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, None, "manual").await.unwrap();
    let open = asks(&st, 1).await;
    let a = &open[0];
    assert_eq!((a.run_id.as_str(), a.task_id.as_str(), a.agent_name.as_str()), (run_id.as_str(), task.as_str(), agent.as_str()));
    assert_eq!(a.ask.tool, gizai_agents::wires::codex::SHELL);
    assert_eq!(a.ask.command().as_deref(), Some("npm test"), "Codex's Shell is a command, as Claude Code's Bash");

    // under Waiting for you, as a Claude Code run's question
    let entries = gizai_lib::waiting::entries(&st, true).unwrap();
    let w = entries.iter().find(|w| w.kind == "permission").unwrap_or_else(|| panic!("no permission entry in {entries:?}"));
    assert_eq!(w.title, format!("{agent} asks to run a command"));
    assert_eq!(w.commands.as_deref(), Some(&["npm test".to_string()][..]));

    // the run waits for the answer
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!done.is_finished(), "the run waits for your answer");
    assert!(gizai_lib::runs::live(&st).iter().any(|l| l.run_id == run_id));
    assert_eq!(gizai_lib::runs::open_asks(&st).len(), 1);

    gizai_lib::waiting::answer_permission(&st, &run_id, &a.ask.request_id, "allow").unwrap();
    assert!(gizai_lib::runs::open_asks(&st).is_empty());
    let s = done.await.unwrap();
    let run = gizai_core::runs::get(&st.db, &run_id).unwrap();
    assert_eq!((s.status.as_str(), run.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?} {}", run.error, stderr_of(&run));
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    assert_eq!(decisions(&fake_codex::last(&fake)), ["accept"], "Allow sends accept");
    // once the run has ended its question can't be answered any more
    assert!(gizai_lib::runs::answer(&st, &run_id, &a.ask.request_id, "allow").is_err());
}

#[tokio::test]
async fn deny_lets_a_codex_run_go_on_without_it_and_always_allow_sends_accept_for_session() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let fake = fake_codex::folder(tmp.path());
    let task = card(&st, &repo, "Two things.\nFAKE_ASK Bash\nFAKE_ASK Bash\n");
    on_fake_codex(&st, &fake);

    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, None, "manual").await.unwrap();
    let first = asks(&st, 1).await.remove(0);
    gizai_lib::runs::answer(&st, &run_id, &first.ask.request_id, "deny").unwrap();
    // after Deny the run goes on: the next question comes
    let t0 = Instant::now();
    let second = loop {
        let open = gizai_lib::runs::open_asks(&st);
        if let Some(a) = open.into_iter().find(|a| a.ask.request_id != first.ask.request_id) {
            break a;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "the run went on after Deny");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    gizai_lib::runs::answer(&st, &run_id, &second.ask.request_id, "always").unwrap();
    let s = done.await.unwrap();
    let run = gizai_core::runs::get(&st.db, &run_id).unwrap();
    assert_eq!((s.status.as_str(), run.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?} {}", run.error, stderr_of(&run));
    assert_eq!(decisions(&fake_codex::last(&fake)), ["decline", "acceptForSession"], "Deny sends decline, Always allow acceptForSession");
}
