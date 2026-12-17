// Linux and macOS only: this test runs a shell script as a fake CLI, which Windows can't start.
#![cfg(unix)]
//! HT-99: a CLI an older Hersir saved as Gemini (a kind Hersir no longer has), with an agent, the agents' Defaults line
//! and a card's pick on it. Hersir starts with it, Settings → Coding CLIs lists it as Other with the arguments to run as
//! plain text, a card on it runs on the fake CLI (crates/gizai-agents/tests/fake-cli.sh) as plain text, saving the list
//! works and writes it as Other, and a card runs on it after that too.
#[path = "../support/data_lock.rs"]
mod data_lock;

use gizai_core::clis::{self, Cli};
use gizai_core::model::AgentInput;
use gizai_core::runs_on::{self, Defaults, RunsOn};
use serde_json::{Value, json};

const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
/// The arguments the card names for an entry saved as Gemini without arguments of its own.
const AS_TEXT: &str = "-p {prompt} --output-format text -m {model}";

fn git_repo(dir: &std::path::Path) -> std::path::PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

fn stderr_of(run: &gizai_core::model::Run) -> String {
    std::fs::read_to_string(std::path::Path::new(&run.log_path).with_extension("stderr.log")).unwrap()
}

/// The `clis` setting as an older Hersir saved it: one Gemini entry, without arguments. Its program is the fake CLI, whose
/// output for a kind it doesn't know is plain text, as Gemini's is with `--output-format text`.
fn saved_by_an_older_hersir() -> Value {
    json!([{"id": "g1", "name": "Gemini", "kind": "gemini", "command": FAKE_CLI, "env": ["FAKE_KIND=gemini"], "args": "", "shell": false}])
}

fn raw(st: &gizai_lib::AppState) -> Value {
    gizai_core::settings::get::<Value>(&st.db, "clis").unwrap().unwrap()
}

#[tokio::test]
async fn an_agent_on_a_cli_saved_as_gemini_runs_its_cards_on_it_as_plain_text() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let repo = git_repo(tmp.path());
    let pick = RunsOn { cli: "g1".into(), model: Some("gemini-2.5-pro".into()), effort: None };

    // What an older Hersir left: the entry, the backend agent on it, the agents' Defaults line on it, and a card's pick.
    let (task, agent, name) = {
        let st = gizai_lib::test_state(tmp.path());
        gizai_core::settings::set(&st.db, "clis", &saved_by_an_older_hersir()).unwrap();
        let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
        let agent = gizai_core::tasks::get(&st.db, &task).unwrap().assignee_id.unwrap();
        let name = gizai_core::team::agent(&st.db, &agent).unwrap().name;
        gizai_core::team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name: name.clone(), role_key: "backend".into(),
            adapter: "g1".into(), ..Default::default() }).unwrap();
        runs_on::set_defaults(&st.db, &st.you_id, Defaults { agents: RunsOn { cli: "g1".into(), model: None, effort: None },
            ..Default::default() }).unwrap();
        runs_on::set_card(&st.db, &st.you_id, &task, Some(pick.clone())).unwrap();
        // HT-94: only the runs this test starts run, not the queue's
        gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
        drop(st);
        (task, agent, name)
    };

    // Hersir starts with it.
    data_lock::released(&data).await;
    let st = gizai_lib::test_state(tmp.path());

    // Settings → Coding CLIs lists it as Other, with its id, name, program, environment line and the text arguments.
    let listed = gizai_lib::clis::list(&st).unwrap();
    let g = listed.iter().find(|c| c.cli.id == "g1").expect("the entry saved as Gemini is listed");
    assert_eq!(g.cli, Cli { id: "g1".into(), name: "Gemini".into(), kind: "other".into(), command: FAKE_CLI.into(),
        env: vec!["FAKE_KIND=gemini".into()], args: AS_TEXT.into(), shell: false, claude_setup: false });
    assert_eq!(g.problem, None, "its program is found");
    assert!(g.agents.contains(&name), "{name} runs on it: {:?}", g.agents);
    // Reading wrote nothing; the agent, the Defaults line and the card's pick keep it.
    assert_eq!(raw(&st), saved_by_an_older_hersir());
    assert_eq!(gizai_core::team::agent(&st.db, &agent).unwrap().adapter.as_deref(), Some("g1"));
    assert_eq!(runs_on::defaults(&st.db).unwrap().agents.cli, "g1");
    assert_eq!(runs_on::card(&st.db, &task).unwrap(), Some(pick));

    // The card runs on it as plain text: the prompt as an argument, the card's model after -m, the result line read.
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some("g1"));
    assert_eq!(run.summary_md.as_deref(), Some("done on other"));
    let err = stderr_of(&run);
    assert!(err.contains("argv: -p ") && err.contains(" --output-format text -m gemini-2.5-pro\n") && err.contains("prompt chars: 0"),
            "the prompt is an argument, not stdin, and the card's model follows -m: {err}");
    let evs: Vec<_> = gizai_lib::runs::events_for(&st, &run.id).into_iter().map(|e| e.event).collect();
    assert!(evs.contains(&gizai_agents::stream::RunEvent::Text { text: "Working on it".into() }), "read as plain text: {evs:?}");

    // Saving the list as Settings sends it (without the built-in Claude Code) works, and writes it as Other.
    let shown: Vec<Cli> = listed.into_iter().map(|c| c.cli).filter(|c| c.id != clis::CLAUDE_CODE).collect();
    let saved = gizai_lib::clis::save(&st, shown).unwrap();
    assert_eq!(saved.iter().find(|c| c.cli.id == "g1").map(|c| c.cli.kind.as_str()), Some("other"));
    let stored = raw(&st);
    assert_eq!((stored[0]["id"].as_str(), stored[0]["kind"].as_str(), stored[0]["args"].as_str()), (Some("g1"), Some("other"), Some(AS_TEXT)));
    assert_eq!(gizai_core::team::agent(&st.db, &agent).unwrap().adapter.as_deref(), Some("g1"));

    // A card without a pick runs on the agent's line: no model, so -m {model} is left out.
    let task2 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let s = gizai_lib::runs::run_once(&st, &task2, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some("g1"));
    let err = stderr_of(&run);
    assert!(err.contains("argv: -p ") && err.contains(" --output-format text\n") && !err.contains("--output-format text -m"), "{err}");
}
