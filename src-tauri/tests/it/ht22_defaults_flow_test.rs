//! HT-22 QA, in the app, with the fake Claude Code only:
//! - Changing the agents' line (Settings → Defaults) changes the `--model` and `--effort` of the next card run of an agent on
//!   "Default", and not of one with its own model; a project's own line and a card's own pick reach Claude Code the same way.
//! - Changing the Coordinators' line changes the `--model` and `--effort` of the next turn of a Coordinator on "Default", and
//!   not of one with its own model.
//! - The status bar: a project without a live run shows its own line, else the agents' default.
//! - The Chief's create_agent and update_agent take runs_on "Default", and refuse a model or effort beside it.
// Linux and macOS only: the fake programs are shell and Python scripts, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_core::clis::{self, Cli};
use gizai_core::model::*;
use gizai_core::runs_on::{self, Defaults, RunsOn};
use gizai_core::{coordinator, projects, settings, team};
use gizai_lib::{AppState, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

fn agent_of(st: &AppState, role: &str) -> team::Member {
    team::all_agents(&st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.role_key == role).unwrap_or_else(|| panic!("no {role} agent"))
}

/// The `--model` and `--effort` the fake Claude Code got for this card's next run.
async fn run_flags(st: &AppState, task: &str) -> (Option<String>, Option<String>) {
    let s = gizai_lib::runs::run_once(st, task, None, Some(FAKE.into())).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    let stderr = std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap();
    let after = |flag: &str| stderr.split_whitespace().skip_while(|w| *w != flag).nth(1).map(str::to_string);
    (after("--model"), after("--effort"))
}

fn some(m: &str, e: &str) -> (Option<String>, Option<String>) {
    (Some(m.into()), Some(e.into()))
}

#[tokio::test]
async fn changing_the_agents_line_changes_the_next_card_run_of_an_agent_on_default_and_not_of_one_with_its_own_model() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let repo = repo.to_str().unwrap();
    // the cards are started here, one at a time: Hersir's own pull would start the next waiting one by itself
    settings::set(&st.db, "agents_paused", &true).unwrap();
    // the Backend Agent on Default; the QA Agent on a model of its own
    let t1 = gizai_lib::test_task(&st, repo, "backend");
    let be = agent_of(&st, "backend");
    team::update_agent(&st.db, &st.you_id, &be.actor_id, AgentInput { name: be.name.clone(), role_key: be.role_key.clone(),
        adapter: be.adapter.clone().unwrap_or_default(), runs_on_default: Some(true), ..Default::default() }).unwrap();
    let q1 = gizai_lib::test_task(&st, repo, "qa");
    let qa = agent_of(&st, "qa");
    team::update_agent(&st.db, &st.you_id, &qa.actor_id, AgentInput { name: qa.name.clone(), role_key: qa.role_key.clone(),
        model: Some("haiku".into()), effort: Some("low".into()), ..Default::default() }).unwrap();
    assert!(agent_of(&st, "backend").runs_on_default && !agent_of(&st, "qa").runs_on_default);

    runs_on::set_defaults(&st.db, &st.you_id, Defaults { agents: line("claude_code", Some("opus"), Some("max")), ..Default::default() }).unwrap();
    assert_eq!(run_flags(&st, &t1).await, some("opus", "max"), "the agent on Default runs on the agents' line");
    assert_eq!(run_flags(&st, &q1).await, some("haiku", "low"), "its own model and effort stay");

    runs_on::set_defaults(&st.db, &st.you_id, Defaults { agents: line("claude_code", Some("sonnet"), Some("medium")), ..Default::default() }).unwrap();
    let t2 = gizai_lib::test_task(&st, repo, "backend");
    let q2 = gizai_lib::test_task(&st, repo, "qa");
    assert_eq!(run_flags(&st, &t2).await, some("sonnet", "medium"), "its next run follows the changed line");
    assert_eq!(run_flags(&st, &q2).await, some("haiku", "low"), "still its own");

    // the project's own line, then a card's own pick, win in their turn
    let kade = projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
    runs_on::set_project(&st.db, &st.you_id, &kade, Some(line("claude_code", Some("fable"), Some("high")))).unwrap();
    let t3 = gizai_lib::test_task(&st, repo, "backend");
    assert_eq!(run_flags(&st, &t3).await, some("fable", "high"), "the project's line for an agent on Default");
    let q3 = gizai_lib::test_task(&st, repo, "qa");
    assert_eq!(run_flags(&st, &q3).await, some("haiku", "low"), "the agent's own line over the project's");
    let t4 = gizai_lib::test_task(&st, repo, "qa");
    runs_on::set_card(&st.db, &st.you_id, &t4, Some(line("claude_code", Some("opus"), Some("xhigh")))).unwrap();
    assert_eq!(run_flags(&st, &t4).await, some("opus", "xhigh"), "the card's own pick over the agent's own line");
}

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// The value after `name` in the last start of the fake chat CLI.
fn last_flag(st: &AppState, name: &str) -> Option<String> {
    let calls = std::fs::read_to_string(st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default();
    let last: Value = serde_json::from_str(calls.lines().last().expect("a start of Claude Code")).unwrap();
    let argv: Vec<String> = serde_json::from_value(last["argv"].clone()).unwrap();
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1).cloned())
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_the_coordinators_line_changes_the_next_turn_of_a_coordinator_on_default_and_not_of_one_with_its_own_model() {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let _server = mcp::start(&st).unwrap();
    let make = |key: &str| {
        let p = projects::create(&st.db, &st.you_id, ProjectInput { name: format!("Project {key}"), key: key.into(), team_id: Some(team_id.clone()),
            ..Default::default() }).unwrap();
        coordinator::ensure(&st.db, &st.you_id, &p).unwrap().expect("its Coordinator");
        p
    };
    let (ht, ga) = (make("HT"), make("GA"));
    let ga_c = coordinator::of(&st.db, &ga).unwrap().unwrap();
    team::update_agent(&st.db, &st.you_id, &ga_c.actor_id, AgentInput { name: ga_c.name.clone(), role_key: ga_c.role_key.clone(),
        adapter: ga_c.adapter.clone().unwrap_or_default(), model: Some("claude-sonnet-4-5".into()), effort: Some("low".into()),
        instructions_md: ga_c.instructions_md.clone(), ..Default::default() }).unwrap();
    assert!(coordinator::of(&st.db, &ht).unwrap().unwrap().runs_on_default && !coordinator::of(&st.db, &ga).unwrap().unwrap().runs_on_default);
    let turn = |project: String, text: &'static str| {
        let (st, chief) = (&st, &chief);
        async move {
            let sent = gizai_lib::coordinator::send(st, &project, text, chief).await.unwrap();
            let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
            assert_eq!(s.status, "succeeded", "{s:?}");
            (last_flag(st, "--model"), last_flag(st, "--effort"))
        }
    };

    runs_on::set_defaults(&st.db, &st.you_id, Defaults { coordinators: line("claude_code", Some("claude-opus-4-1"), Some("high")), ..Default::default() }).unwrap();
    assert_eq!(turn(ht.clone(), "Plan the export").await, some("claude-opus-4-1", "high"), "HT's Coordinator runs on the Coordinators' line");
    assert_eq!(turn(ga.clone(), "Plan the import").await, some("claude-sonnet-4-5", "low"), "GA's keeps its own model");

    runs_on::set_defaults(&st.db, &st.you_id, Defaults { coordinators: line("claude_code", Some("claude-haiku-4-5"), Some("medium")), ..Default::default() }).unwrap();
    assert_eq!(turn(ht.clone(), "And the invoices").await, some("claude-haiku-4-5", "medium"), "its next turn follows the changed line");
    assert_eq!(turn(ga.clone(), "And the payments").await, some("claude-sonnet-4-5", "low"), "still its own");
    // the agents' line or a project's own line doesn't move a Coordinator
    runs_on::set_project(&st.db, &st.you_id, &ht, Some(line("claude_code", Some("claude-fable-5-2"), None))).unwrap();
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { coordinators: line("claude_code", Some("claude-haiku-4-5"), Some("medium")),
        agents: line("claude_code", Some("claude-opus-5-5"), Some("max")), ..Default::default() }).unwrap();
    assert_eq!(turn(ht.clone(), "One more").await, some("claude-haiku-4-5", "medium"));
}

#[tokio::test]
async fn the_status_bar_shows_an_idle_projects_own_line_else_the_agents_default() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let saved = clis::save(&st.db, vec![Cli { name: "Claude 2".into(), kind: "claude_code".into(), command: "claude".into(), ..Default::default() }]).unwrap();
    let claude2 = saved.iter().find(|c| c.name == "Claude 2").unwrap().id.clone();
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { agents: line("claude_code", Some("claude-sonnet-5-5"), Some("medium")), ..Default::default() }).unwrap();
    runs_on::set_project(&st.db, &st.you_id, &ht, Some(line(&claude2, Some("claude-opus-5-5"), Some("high")))).unwrap();
    let bar = gizai_lib::status_bar::status_bar(&st).unwrap();
    let chip = |name: &str| bar.iter().find(|s| s.project.name == name).unwrap_or_else(|| panic!("no chip for {name}"));
    let h = chip("Hersir trimmed");
    assert_eq!((h.state.as_str(), h.account.as_deref(), h.cli_kind.as_deref(), h.model.as_deref(), h.effort.as_deref()),
               ("idle", Some("Claude 2"), Some("claude_code"), Some("claude-opus-5-5"), Some("high")), "its own line");
    let g = chip("Gizai");
    assert_eq!((g.state.as_str(), g.account.as_deref(), g.model.as_deref(), g.effort.as_deref()),
               ("idle", Some("Claude Code"), Some("claude-sonnet-5-5"), Some("medium")), "the agents' default");
    // back on Default: the agents' line
    runs_on::set_project(&st.db, &st.you_id, &ht, None).unwrap();
    let bar = gizai_lib::status_bar::status_bar(&st).unwrap();
    let h = bar.iter().find(|s| s.project.name == "Hersir trimmed").unwrap();
    assert_eq!((h.account.as_deref(), h.model.as_deref()), (Some("Claude Code"), Some("claude-sonnet-5-5")));
}

#[tokio::test]
async fn the_chiefs_create_agent_and_update_agent_take_runs_on_default() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let by_name = |n: &str| team::all_agents(&st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == n).unwrap();
    // no runs_on, model or effort: on Default; runs_on "Default" too
    tools::call(&st, &chief, "create_agent", json!({"name": "Docs Agent", "role": "docs"})).await.unwrap();
    assert!(by_name("Docs Agent").runs_on_default);
    tools::call(&st, &chief, "create_agent", json!({"name": "Ops Agent", "role": "devops", "runs_on": "default"})).await.unwrap();
    assert!(by_name("Ops Agent").runs_on_default);
    // a model of its own: not on Default
    tools::call(&st, &chief, "create_agent", json!({"name": "Data Agent", "role": "data", "model": "opus"})).await.unwrap();
    assert!(!by_name("Data Agent").runs_on_default);
    // "Default" with a model or an effort is refused
    let e = tools::call(&st, &chief, "create_agent", json!({"name": "Bad Agent", "role": "qa", "runs_on": "Default", "effort": "high"})).await.unwrap_err();
    assert!(e.contains("runs_on Default takes the model and effort of Settings → Defaults"), "{e}");
    // update_agent: a model of its own takes it off Default, runs_on Default puts it back
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { agents: line("claude_code", Some("sonnet"), Some("medium")), ..Default::default() }).unwrap();
    tools::call(&st, &chief, "update_agent", json!({"agent": "Docs Agent", "model": "haiku"})).await.unwrap();
    let d = by_name("Docs Agent");
    assert!(!d.runs_on_default);
    assert_eq!((d.model.as_deref(), d.effort.as_deref()), (Some("haiku"), Some("medium")), "it starts from the line it ran on");
    tools::call(&st, &chief, "update_agent", json!({"agent": "Docs Agent", "runs_on": "Default"})).await.unwrap();
    assert!(by_name("Docs Agent").runs_on_default);
    let e = tools::call(&st, &chief, "update_agent", json!({"agent": "Docs Agent", "runs_on": "Default", "model": "opus"})).await.unwrap_err();
    assert!(e.contains("leave model and effort out"), "{e}");
    // list_agents shows an agent on Default with its default line's model
    let v = tools::call(&st, &chief, "list_agents", json!({})).await.unwrap();
    let list = v["agents"].as_array().or_else(|| v.as_array()).cloned().unwrap_or_default();
    let docs = list.iter().find(|a| a["name"] == "Docs Agent").expect("Docs Agent listed");
    assert_eq!((docs["runs_on_default"].as_bool(), docs["model"].as_str(), docs["effort"].as_str()), (Some(true), Some("sonnet"), Some("medium")), "{docs}");
}
