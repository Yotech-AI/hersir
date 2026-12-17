//! GA-96 QA end to end: agents that share one memory folder. The Team Lead's get_agent shows the folder an agent's notes
//! are in (HT-90: none for an agent, Chief/ for the Chief, as Memory is the Chief's); HT-49: create_agent and update_agent refuse shares_memory_with, and sharing saved before stays as it is. And
//! task runs on the fake Claude Code: HT-89, a Backend Agent 2 run sharing the Backend Agent's folder gets no Memory section
//! (GA-96 gave it the group's notes) and what it learned is shown on the run, not saved there; nor does the Backend Agent's
//! next run get any.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::{Path, PathBuf};

use gizai_core::clis::Cli;
use gizai_core::cli_tools::{self as core_tools, CliTools};
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{clients, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, tools};
use serde_json::{Value, json};

const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

// ---- The Team Lead's tools ----

struct T {
    st: AppState,
    lead: String,
    _dir: tempfile::TempDir,
}

/// A Team Lead with Chat on, and Claude Code's model list from the fake.
fn lead_setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "claude_bin", &FAKE_CLAUDE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    T { st, lead, _dir: dir }
}

impl T {
    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.lead, name, args).await
    }
    async fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, args).await.unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }
    async fn agent(&self, name: &str) -> Value {
        self.ok("get_agent", json!({"agent": name})).await["agent"].clone()
    }
    fn id(&self, name: &str) -> String {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == name).unwrap_or_else(|| panic!("no {name}")).actor_id
    }
    fn shares(&self, name: &str) -> Option<String> {
        team::agent(&self.st.db, &self.id(name)).unwrap().shares_memory_with
    }
}

/// An agent that shares `owner`'s memory folder, as saved before HT-49 (the agent form and the tools no longer set it).
fn saved_sharing(t: &T, name: &str, owner: &str) -> String {
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: name.into(), role_key: "backend".into(),
        shares_memory_with: Some(t.id(owner)), ..Default::default() }).unwrap()
}

#[tokio::test]
async fn get_agent_shows_the_memory_folder_and_create_agent_and_update_agent_refuse_shares_memory_with_leaving_saved_sharing_as_it_is() {
    let t = lead_setup();
    let gone = "Hersir's agents have no shares_memory_with any more.";
    // HT-49: the tools no longer offer it
    for d in tools::catalog().iter().filter(|d| d.name == "create_agent" || d.name == "update_agent") {
        assert!(d.input_schema["properties"].get("shares_memory_with").is_none(), "{}: {}", d.name, d.input_schema);
    }
    t.ok("create_agent", json!({"name": "Backend Agent", "role": "backend"})).await;
    let be = t.agent("Backend Agent").await;
    // HT-90: Memory is the Chief's: an agent has no memory folder
    assert_eq!(be["memory_folder"], json!(null), "{be}");
    for k in ["shares_memory_with", "shared_by", "use_memory"] {
        assert!(be.get(k).is_none(), "{k}: {be}");
    }

    // create_agent: refused, and no agent is added
    for owner in ["Backend Agent", "none", "Team Lead"] {
        let e = t.call("create_agent", json!({"name": "Backend Agent 2", "role": "backend", "shares_memory_with": owner})).await.unwrap_err();
        assert_eq!(e, gone);
    }
    assert!(!team::all_agents(&t.st.db).unwrap().into_iter().any(|(_, m)| m.name == "Backend Agent 2"));

    // sharing saved before stays (HT-90: and does nothing: no folder)
    saved_sharing(&t, "Backend Agent 2", "Backend Agent");
    assert_eq!(t.shares("Backend Agent 2"), Some(t.id("Backend Agent")));
    assert_eq!(t.agent("Backend Agent 2").await["memory_folder"], json!(null));
    // update_agent: refused, and nothing changes, not even the other fields given
    for owner in ["none", "Backend Agent", "Nobody", "Team Lead"] {
        let e = t.call("update_agent", json!({"agent": "Backend Agent 2", "title": "Second account", "shares_memory_with": owner})).await.unwrap_err();
        assert_eq!(e, gone);
        let m = team::agent(&t.st.db, &t.id("Backend Agent 2")).unwrap();
        assert_eq!((m.title.as_deref().unwrap_or(""), m.shares_memory_with), ("", Some(t.id("Backend Agent"))), "{owner}");
    }
    // the Chief keeps its own notes
    assert_eq!(t.call("update_agent", json!({"agent": "Team Lead", "shares_memory_with": "Backend Agent"})).await.unwrap_err(), gone);
    assert_eq!(t.agent("Team Lead").await["memory_folder"], json!("Chief/"));
    // a change to another field keeps it
    t.ok("update_agent", json!({"agent": "Backend Agent 2", "title": "Second account"})).await;
    assert_eq!(t.shares("Backend Agent 2"), Some(t.id("Backend Agent")));
    assert_eq!(t.agent("Backend Agent 2").await["memory_folder"], json!(null));
    // and a new agent gets no folder either (HT-90)
    t.ok("create_agent", json!({"name": "Backend Agent 3", "role": "backend"})).await;
    assert_eq!(t.shares("Backend Agent 3"), None);
    assert_eq!(t.agent("Backend Agent 3").await["memory_folder"], json!(null));
    let paths: Vec<String> = memory::list(&t.st.db, &Who::Person(t.st.you_id.clone())).unwrap().into_iter().map(|n| n.path).collect();
    assert!(paths.iter().all(|p| !p.starts_with("Agents/")), "{paths:?}");
}

/// GA-99, where GA-93 meets GA-96: get_agent shows Slash commands and skills; update_agent still refuses slash_commands,
/// and HT-49 shares_memory_with too, changing neither. The agent form's two saves, the agent (since HT-49 without Shares
/// memory with: null) and its Tools (with the switch), each keep the other's field and the sharing as saved.
#[tokio::test]
async fn slash_commands_and_saved_sharing_side_by_side_in_get_agent_update_agent_and_the_agent_forms_saves() {
    let t = lead_setup();
    t.ok("create_agent", json!({"name": "Backend Agent", "role": "backend"})).await;
    let be2 = saved_sharing(&t, "Backend Agent 2", "Backend Agent");
    let be = t.id("Backend Agent");
    let both = |v: &Value| (v["slash_commands"].clone(), v["memory_folder"].clone());
    let slash = || core_tools::agent_cli_tools(&t.st.db, &be2).unwrap().slash_commands;
    assert_eq!(both(&t.agent("Backend Agent 2").await), (json!(false), json!(null)));

    // you switch it on in its form → Tools (saved as it was)
    gizai_lib::cli_tools::save(&t.st, &be2, CliTools { slash_commands: true, ..Default::default() }).unwrap();
    assert_eq!(both(&t.agent("Backend Agent 2").await), (json!(true), json!(null)));

    // slash_commands and shares_memory_with are refused, alone or together, and neither changes
    for args in [json!({"agent": "Backend Agent 2", "slash_commands": false}),
                 json!({"agent": "Backend Agent 2", "shares_memory_with": "none"}),
                 json!({"agent": "Backend Agent 2", "shares_memory_with": "none", "slash_commands": false})] {
        let e = t.call("update_agent", args.clone()).await.unwrap_err();
        assert!(e.contains("can't be switched from chat") || e == "Hersir's agents have no shares_memory_with any more.", "{args}: {e}");
        assert_eq!(both(&t.agent("Backend Agent 2").await), (json!(true), json!(null)), "{args}");
        assert_eq!(t.shares("Backend Agent 2"), Some(be.clone()));
    }

    // the agent form's save (what `inputFrom` sends since HT-49: no shared folder, null) keeps the switch and the sharing ...
    let m = team::agent(&t.st.db, &be2).unwrap();
    team::update_agent(&t.st.db, &t.st.you_id, &be2, AgentInput { name: m.name, role_key: m.role_key, adapter: m.adapter.unwrap_or_default(),
        model: Some("sonnet".into()), shares_memory_with: None, ..Default::default() }).unwrap();
    assert_eq!((t.shares("Backend Agent 2"), slash()), (Some(be.clone()), true));
    // ... and saving its Tools with the switch off keeps the sharing
    gizai_lib::cli_tools::save(&t.st, &be2, CliTools::default()).unwrap();
    assert_eq!((t.shares("Backend Agent 2"), slash()), (Some(be.clone()), false));
    assert_eq!(both(&t.agent("Backend Agent 2").await), (json!(false), json!(null)));
}

// ---- Task runs ----

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// Adds a CLI in Settings → Coding CLIs and returns its id.
fn add_cli(st: &AppState, name: &str, kind: &str, command: &str, env: &[&str]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.iter().map(|e| e.to_string()).collect(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

/// Puts agent `agent` on CLI `cli` (Shares memory with left as it is).
fn put_on(st: &AppState, agent: &str, cli: &str) {
    let m = team::agent(&st.db, agent).unwrap();
    team::update_agent(&st.db, &st.you_id, agent, AgentInput { name: m.name, role_key: m.role_key, adapter: cli.into(), ..Default::default() }).unwrap();
}

/// The prompt the fake CLI was given (it writes it to stderr with FAKE_TEMP=1).
fn prompt_of(run: &Run) -> String {
    let err = std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap();
    let start = err.find("prompt>>").unwrap_or_else(|| panic!("no prompt in {err}")) + "prompt>>".len();
    let end = err[start..].find("<<prompt").unwrap() + start;
    err[start..end].to_string()
}

fn today() -> String {
    gizai_lib::tools::ymd(gizai_core::ids::now_ms())
}

#[tokio::test]
async fn ht89_a_backend_agent_2_run_sharing_the_backend_agents_folder_gets_no_memory_and_saves_nothing_it_learned() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let acme = clients::create(&st.db, &st.you_id, ClientInput { name: "Acme".into(), ..Default::default() }).unwrap();
    let globex = clients::create(&st.db, &st.you_id, ClientInput { name: "Globex".into(), ..Default::default() }).unwrap();
    let kade = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), client_id: Some(acme),
        repo_path: Some(repo.to_string_lossy().into()), ..Default::default() }).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Globex portal".into(), key: "GX".into(), client_id: Some(globex), ..Default::default() }).unwrap();
    let team = team::get(&st.db, &team::list(&st.db).unwrap()[0].id).unwrap();
    for s in &team.states {
        gizai_core::columns::set_column(&st.db, &st.you_id, &s.id, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
    }
    let add = |name: &str, with: Option<String>| team::add_agent(&st.db, &st.you_id, &team.id, AgentInput {
        name: name.into(), role_key: "backend".into(), shares_memory_with: with, ..Default::default() }).unwrap();
    let be = add("Backend Agent", None);
    let be2 = add("Backend Agent 2", Some(be.clone()));
    let cli = add_cli(&st, "Claude Code (prints its prompt)", "claude_code", FAKE_CLAUDE, &["FAKE_TEMP=1"]);
    put_on(&st, &be, &cli);
    put_on(&st, &be2, &cli);
    assert_eq!(team::agent(&st.db, &be2).unwrap().shares_memory_with, Some(be.clone()), "putting it on a CLI kept the setting");
    // HT-90: what the group kept before is in the Chief's archive: its notes and a note about another client
    let you = Who::Person(st.you_id.clone());
    let archived = |path: &str, body: &str| {
        let at = format!("Chief/Archiving {}", path.replace('/', " - "));
        memory::write(&st.db, &you, &at, body, None, None).unwrap();
        memory::move_note(&st.db, &you, &at, &format!("Chief/Archive/{path}"), false).unwrap();
    };
    archived("Agents/Backend Agent/Notes", &format!("# Notes\n\n## Learned\n\n- {} (KADE-0): The Backend Agent's own lesson.\n", today()));
    archived("Agents/Backend Agent/Globex gotchas", "---\nclient: Globex\n---\nGlobex needs a VPN.");
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let card = |title: &str, description: &str, agent: &str| tasks::create(&st.db, &st.you_id, TaskInput { project_id: kade.clone(), title: title.into(),
        description_md: description.into(), state_id: Some(todo.clone()), assignee_id: Some(agent.to_string()), ..Default::default() }).unwrap();
    let run = |task: String| {
        let st = &st;
        async move {
            let s = gizai_lib::runs::run_once(st, &task, None, None).await.unwrap();
            assert_eq!((s.status.as_str(), s.outcome.as_deref(), s.error.as_deref()), ("succeeded", Some("ready_for_testing"), None));
            core_runs::get(&st.db, &s.run_id).unwrap()
        }
    };
    let notes = || memory::find(&st.db, "Chief/Archive/Agents/Backend Agent/Notes").unwrap().unwrap();
    let before = notes();

    // HT-89: the Backend Agent 2's run gets no Memory section, not the group's notes either: Memory is the Chief's
    let task = card("Export invoices as CSV", "Export invoices as CSV. FAKE_LEARNED", &be2);
    let r2 = run(task).await;
    assert_eq!(r2.agent_id, be2);
    let prompt = prompt_of(&r2);
    assert!(!prompt.contains("\n## Memory\n") && !prompt.contains("Notes from Hersir's Memory"), "no Memory section: {prompt}");
    assert!(!prompt.contains("The Backend Agent's own lesson.") && !prompt.contains("Globex"), "no notes: {prompt}");
    assert!(r2.memory.is_empty(), "{:?}", r2.memory);
    // what it learned shows on the run and is saved nowhere: not in the owner's folder, not in one of its own
    let said: Vec<String> = gizai_lib::runs::events_for(&st, &r2.id).into_iter()
        .filter_map(|e| match e.event { gizai_agents::stream::RunEvent::Note { text } => Some(text), _ => None }).collect();
    assert!(said.iter().any(|n| n.starts_with(gizai_lib::runs::LEARNED_NOT_KEPT) && n.contains("- Excel NL needs semicolons in a CSV.")), "{said:?}");
    assert_eq!(notes().current_version, before.current_version);
    assert!(memory::find(&st.db, "Agents/Backend Agent/KADE").unwrap().is_none(), "not in the owner's folder");
    assert!(memory::find(&st.db, "Agents/Backend Agent 2/Notes").unwrap().is_none(), "no folder of its own");
    assert!(memory::find(&st.db, "Agents/Backend Agent 2/KADE").unwrap().is_none());

    // the Backend Agent's next run: no Memory section either
    let r1 = run(card("Import invoices", "Import invoices.", &be)).await;
    assert_eq!(r1.agent_id, be);
    let prompt = prompt_of(&r1);
    assert!(!prompt.contains("\n## Memory\n") && !prompt.contains("The Backend Agent's own lesson."), "{prompt}");
    assert!(r1.memory.is_empty());
}

#[tokio::test]
async fn when_gizai_starts_a_group_whose_owner_was_removed_goes_on_with_its_next_agent() {
    let tmp = tempfile::tempdir().unwrap();
    let (be, be2) = {
        let st = gizai_lib::test_state(tmp.path());
        let team_id = team::list(&st.db).unwrap()[0].id.clone();
        let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
        let be2 = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent 2".into(), role_key: "backend".into(),
            shares_memory_with: Some(be.clone()), ..Default::default() }).unwrap();
        // removed (as another device's sync or an older Gizai might leave it)
        st.db.write(None, |w| { w.conn().execute("UPDATE actors SET deleted_at = 5 WHERE id = ?1", [&be])?; Ok(()) }).unwrap();
        assert_eq!(team::agent(&st.db, &be2).unwrap().shares_memory_with.as_deref(), Some(be.as_str()));
        (be, be2)
    };
    data_lock::released(&tmp.path().join("data")).await;
    let st = gizai_lib::test_state(tmp.path());
    assert_eq!(team::agent(&st.db, &be2).unwrap().shares_memory_with, None, "the Backend Agent 2 owns the folder now");
    assert_eq!(Who::of(&st.db, &be2).unwrap(), Who::Agent(be2.clone()));
    // HT-90: only the setting changes: agents have no folders, so no note is made or moved
    assert!(memory::find(&st.db, "Agents/Backend Agent 2/Notes").unwrap().is_none());
    assert!(memory::find(&st.db, "Agents/Backend Agent/Notes").unwrap().is_none());
    let paths: Vec<String> = memory::list(&st.db, &Who::Person(st.you_id.clone())).unwrap().into_iter().map(|n| n.path).collect();
    assert!(paths.iter().all(|p| p.starts_with("Chief/")), "{paths:?}");
    assert_ne!(be, be2);
}
