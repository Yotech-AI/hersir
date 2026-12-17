// Linux and macOS only: the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-44 QA: a fixed Coordinator agent per project, end to end with the fake Claude Code (never the real one).
//! - Making a project (the project form's save_project, the Chief's create_project) makes "<KEY> Coordinator", role
//!   coordinator, in the project's team, on no column, on the Chief's Runs on, model and effort, with the card's
//!   instructions word for word. An archived project gets none; one back from archived gets one.
//! - At start every project that isn't archived gets one Coordinator, once: a second start makes none.
//! - A Coordinator isn't deleted, keeps its role, works on no column and ends a run on a card only with needs_decision; no
//!   other agent gets its role. Its project archived, it takes no more work.
//! - coordinator::send returns at once and the turn runs in the Coordinator's own thread; HT's and GA's threads, sessions,
//!   folders and costs are their own.
//! - The prompt of HT's turn holds HT's code copy and no other (the Chief's holds both).
//! - From HT's Coordinator create_task in HT makes the card; create_task in GA and create_agent are refused word for word,
//!   and nothing changes. Reading GA is allowed.
//! - A message sent while HT's turn runs is queued, and runs after it, in the same session.
//! - The main chat, Earlier chats, the chat search and what waits for you show none of the Coordinators' threads.
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gizai_core::columns::{self, ColumnInput};
use gizai_core::model::*;
use gizai_core::{chat, coordinator, projects, runs as core_runs, search, seed, settings, tasks, team, workflow};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The card's Instructions for a Coordinator, word for word, with HT-81's lines about asks. HT-89: and its line about decisions in
/// place of the one about notes in Memory.
const CARD_INSTRUCTIONS: &str = "You are the Coordinator of one project in Hersir. The Chief talks with the user and hands you their requests for your project; you do the work behind them with Hersir's tools.\n\
- Read the project's code in your copy before you plan, and use the user's MCP servers and the web when a request needs them.\n\
- Turn requests into cards an agent can build from the card alone: why, what to build (concrete, numbered), what is out of scope, and acceptance criteria QA can test. One card is one pull request that fits in one run. When a card needs another card's code, set builds_on.\n\
- Run your project's board: move cards, start and continue the agents' runs, answer an agent's question when it is a fact you can check, and merge with merge_pull_request where the project allows it. Never work around a refusal.\n\
- Scope, product choices, money, keys and passwords, releases, deploys and deleting go to the user: ask with ask_you, with your recommendation.\n\
- Work only on your own project. What the team or another project needs (agents, columns, clients, projects) goes back to the Chief: say it in your answer.\n\
- Record a decision and its reasons with record_decision, on the project's Docs → Decisions. What the agents need to know about the code goes in the repository's AGENTS.md, through a card.\n\
- End every answer with a few lines for the user: what you did, with card identifiers. The cards, pull requests and your asks show beside it as blocks, so don't repeat their details.\n\
- Ask what you need from the user with ask_you: one ask per decision, with a few ready answers and your recommendation marked (recommended). Don't write questions, or lists of what waits for the user, in your text. When an ask of yours no longer matters, close it with close_ask and say why.\n\
\n\
When you are started on a card instead of in a conversation, plan it. Allowed outcomes: needs_decision.\n";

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

struct T {
    st: AppState,
    /// The Chief's agent id.
    chief: String,
    /// The first team.
    team: String,
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, a Chief on Opus with high effort, and Hersir's MCP server.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), model: Some("claude-opus-4-1".into()),
        effort: Some("high".into()), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, chief, team: team_id, dir, _server: server }
}

/// The value after `name` in a start of the fake (its argv), each time it is there.
fn flags(call: &Value, name: &str) -> Vec<String> {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv.iter().enumerate().filter(|(_, a)| *a == name).filter_map(|(i, _)| argv.get(i + 1).cloned()).collect()
}

fn flag(call: &Value, name: &str) -> Option<String> {
    flags(call, name).into_iter().next()
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git").args(["-c", "user.name=QA", "-c", "user.email=qa@example.com", "-c", "init.defaultBranch=main"])
        .args(args).current_dir(dir).status().unwrap().success();
    assert!(ok, "git {args:?}");
}

impl T {
    /// A project the Chief makes with create_project, as in the chat: its id.
    async fn project(&self, key: &str, more: Value) -> String {
        let mut args = json!({"name": format!("Project {key}"), "key": key});
        args.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        let v = tools::call(&self.st, &self.chief, "create_project", args).await.unwrap();
        v["project"]["id"].as_str().unwrap().to_string()
    }
    fn coordinator(&self, project: &str) -> team::Member {
        coordinator::of(&self.st.db, project).unwrap().expect("the project has its Coordinator")
    }
    fn chief(&self) -> team::Member {
        team::chat_agent(&self.st.db).unwrap().expect("the Chief")
    }
    /// The Chief's message to the Coordinator of `project`: sent at once, and its turn, which succeeded.
    async fn send(&self, project: &str, text: &str) -> (String, app_chat::TurnSummary) {
        let sent = gizai_lib::coordinator::send(&self.st, project, text, &self.chief).await.unwrap();
        assert!(!sent.queued, "nothing ran in the thread");
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        (sent.thread_id, s)
    }
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn last(&self) -> Value {
        self.calls().pop().expect("a start of Claude Code")
    }
    /// The tools the next start of the fake calls, one after the other.
    fn will_call(&self, calls: Value) {
        std::fs::create_dir_all(self.st.data_dir.join("chat")).unwrap();
        std::fs::write(self.st.data_dir.join("chat/fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    /// The tool rows of a thread: (tool, is error, result).
    fn tool_rows(&self, thread: &str) -> Vec<(String, bool, String)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "tool").map(|m| {
            let x = m.tool.unwrap_or_default();
            (m.tool_name.unwrap_or_default().trim_start_matches("mcp__hersir__").to_string(), x["isError"].as_bool().unwrap_or(false), x["result"].as_str().unwrap_or_default().to_string())
        }).collect()
    }
    fn task_titles(&self, project: &str) -> Vec<String> {
        tasks::list(&self.st.db, &TaskFilter { project_id: Some(project.into()), ..Default::default() }).unwrap()
            .into_iter().map(|t| t.title).collect()
    }
    fn agent_names(&self) -> Vec<String> {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m.name).collect()
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// The Coordinator's instructions are the card's, followed by the HERSIR_RESULT lines as the Chief has them.
fn assert_instructions(text: &str) {
    let rest = text.strip_prefix(CARD_INSTRUCTIONS).unwrap_or_else(|| panic!("the card's instructions word for word, then the result lines: {text}"));
    assert!(rest.starts_with("When you finish, end your final message with exactly one line:\nHERSIR_RESULT: {"), "{rest}");
    assert!(seed::role_template("lead").ends_with(rest), "the Chief's HERSIR_RESULT lines: {rest}");
}

// ---- making a project makes its Coordinator ----

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_create_project_makes_key_coordinator_in_the_projects_team_on_no_column_with_the_chiefs_settings() {
    let t = setup().await;
    let ops = team::add_team(&t.st.db, &t.st.you_id, "Ops").unwrap();
    let ht = t.project("HT", json!({})).await;
    let ga = t.project("GA", json!({"team": "Ops"})).await;
    let chief = t.chief();
    for (project, key, team_id, other) in [(&ht, "HT", &t.team, &ops), (&ga, "GA", &ops, &t.team)] {
        let c = t.coordinator(project);
        assert_eq!((c.name.as_str(), c.role_key.as_str(), c.kind.as_str(), c.status.as_str()),
                   (format!("{key} Coordinator").as_str(), "coordinator", "agent", "active"));
        assert_eq!(c.coordinator_of.as_deref(), Some(project.as_str()));
        // in the project's team, and in no other
        assert!(team::get(&t.st.db, team_id).unwrap().members.iter().any(|m| m.actor_id == c.actor_id), "{key}'s team has it");
        assert!(!team::get(&t.st.db, other).unwrap().members.iter().any(|m| m.actor_id == c.actor_id), "the other team hasn't");
        assert!(columns::of_agent(&t.st.db, &c.actor_id).unwrap().is_empty(), "on no column");
        // HT-22: on Default, its own Runs on, model and effort those of the Coordinators' line (Settings → Defaults), not the
        // Chief's own model; not on the Chat page
        let coordinators = gizai_core::runs_on::defaults(&t.st.db).unwrap().coordinators;
        assert!(c.runs_on_default, "a new Coordinator starts on Default");
        assert_eq!((c.adapter.as_deref(), c.model.as_deref(), c.effort.as_deref()),
                   (Some(coordinators.cli.as_str()), coordinators.model.as_deref(), coordinators.effort.as_deref()));
        assert_ne!(c.model.as_deref(), chief.model.as_deref(), "the Chief's own model (claude-opus-4-1) isn't the Coordinators' line");
        assert!(!c.chat_enabled && !c.is_lead);
        assert_instructions(c.instructions_md.as_deref().unwrap());
        assert_eq!(coordinator::project_of(&t.st.db, &c.actor_id).unwrap().as_deref(), Some(project.as_str()));
    }
    // the Chief is still the one agent with Chat
    assert_eq!(t.chief().actor_id, t.chief);
    // list_agents shows each Coordinator with its project
    let agents = tools::call(&t.st, &t.chief, "list_agents", json!({})).await.unwrap();
    let list = agents["agents"].as_array().or_else(|| agents.as_array()).cloned().unwrap_or_default();
    let coords: Vec<(String, String)> = list.iter().filter(|a| a["role"] == "coordinator")
        .map(|a| (a["name"].as_str().unwrap().to_string(), a["coordinates"].as_str().unwrap_or("-").to_string())).collect();
    assert_eq!(coords.len(), 2, "{agents}");
    assert!(coords.contains(&("HT Coordinator".into(), "HT".into())) && coords.contains(&("GA Coordinator".into(), "GA".into())), "{coords:?}");
    assert!(list.iter().filter(|a| a["role"] != "coordinator").all(|a| a.get("coordinates").is_none()), "{agents}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archived_project_gets_no_coordinator_until_it_comes_back_and_then_one() {
    let t = setup().await;
    let old = t.project("OLD", json!({"status": "archived"})).await;
    assert!(coordinator::of(&t.st.db, &old).unwrap().is_none(), "an archived project gets none");
    tools::call(&t.st, &t.chief, "update_project", json!({"project": "OLD", "status": "active"})).await.unwrap();
    let c = t.coordinator(&old);
    assert_eq!(c.name, "OLD Coordinator");
    // saving it again makes no second one
    tools::call(&t.st, &t.chief, "update_project", json!({"project": "OLD", "goal_md": "Keep it running."})).await.unwrap();
    assert_eq!(coordinator::all(&t.st.db).unwrap(), vec![(old.clone(), c.actor_id.clone())]);
    // archived again it keeps its Coordinator, which takes no more work: a message to it is refused, and no thread is made
    tools::call(&t.st, &t.chief, "update_project", json!({"project": "OLD", "status": "archived"})).await.unwrap();
    assert_eq!(t.coordinator(&old).actor_id, c.actor_id);
    assert!(!coordinator::takes_work(&t.st.db, &old).unwrap());
    let refused = gizai_lib::coordinator::send(&t.st, &old, "Anything left?", &t.chief).await.err();
    assert_eq!(refused.as_deref(), Some("OLD is archived: its Coordinator takes no more work"));
    assert!(coordinator::thread_id(&t.st.db, &old).unwrap().is_none());
}

/// The project form's save_project, the command itself, over Tauri's mock app (as `remote_dispatch_test` runs it).
#[test]
fn the_project_forms_save_project_makes_the_coordinator_and_one_back_from_archived_gets_one() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let caller = Caller { device_id: "qa-device".into(), name: "QA".into(), scope: "full".into() };
    let save = |id: Option<&str>, input: Value| -> String {
        let out = (handler)(&st, &caller, "save_project", &json!({"id": id, "input": input})).unwrap();
        out.as_str().unwrap().to_string()
    };
    let ht = save(None, json!({"name": "Hersir trimmed", "key": "HT"}));
    let c = coordinator::of(&st.db, &ht).unwrap().expect("HT Coordinator");
    assert_eq!((c.name.as_str(), c.role_key.as_str()), ("HT Coordinator", "coordinator"));
    let first_team = team::list(&st.db).unwrap()[0].id.clone();
    assert!(team::get(&st.db, &first_team).unwrap().members.iter().any(|m| m.actor_id == c.actor_id));
    // without a Chief: the built-in Claude Code (HT-21: and no permission mode of Hersir's own)
    assert_eq!(c.adapter.as_deref(), Some("claude_code"));
    let mode: Option<String> = st.db.read(|x| Ok(x.query_row("SELECT permission_mode FROM agent_configs WHERE actor_id=?1", [&c.actor_id], |r| r.get(0))?))
        .unwrap();
    // none written: the column keeps its default (0001_init.sql's 'ask'), which nothing reads
    assert!(matches!(mode.as_deref(), None | Some("") | Some("ask")), "no permission mode saved: {mode:?}");
    assert_instructions(c.instructions_md.as_deref().unwrap());
    // saving it again makes no second one
    save(Some(&ht), json!({"name": "Hersir trimmed", "key": "HT", "goalMd": "Smaller."}));
    // an archived one gets none, until it comes back
    let old = save(None, json!({"name": "Old", "key": "OLD", "status": "archived"}));
    assert!(coordinator::of(&st.db, &old).unwrap().is_none());
    save(Some(&old), json!({"name": "Old", "key": "OLD", "status": "active"}));
    let back = coordinator::of(&st.db, &old).unwrap().expect("OLD Coordinator");
    assert_eq!(back.name, "OLD Coordinator");
    assert_eq!(coordinator::all(&st.db).unwrap(), vec![(ht, c.actor_id), (old, back.actor_id)]);
}

// ---- the upgrade ----

#[tokio::test(flavor = "multi_thread")]
async fn at_start_every_project_that_isnt_archived_gets_one_coordinator_and_a_second_start_makes_none() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let open = || gizai_lib::open_state(data.clone(), Arc::new(|_| {})).unwrap();
    let st = open();
    // projects as a database from before HT-44 has them: none has a Coordinator
    let make = |key: &str, status: &str| projects::create(&st.db, &st.you_id, ProjectInput {
        name: format!("Project {key}"), key: key.into(), status: Some(status.into()), ..Default::default() }).unwrap();
    let (ht, ga, paused, done, old) = (make("HT", "active"), make("GA", "active"), make("PAU", "paused"), make("DONE", "done"), make("OLD", "archived"));
    assert!(coordinator::all(&st.db).unwrap().is_empty());
    let chief = team::chat_agent(&st.db).unwrap().expect("the default Chief");
    drop(st);
    data_lock::released(&data).await;

    let st = open();
    let made = coordinator::all(&st.db).unwrap();
    let mut got: Vec<&str> = made.iter().map(|(p, _)| p.as_str()).collect();
    got.sort();
    let mut want = vec![ht.as_str(), ga.as_str(), paused.as_str(), done.as_str()];
    want.sort();
    assert_eq!(got, want, "one for each project that isn't archived");
    assert!(coordinator::of(&st.db, &old).unwrap().is_none());
    for (p, key) in [(&ht, "HT"), (&ga, "GA"), (&paused, "PAU"), (&done, "DONE")] {
        let c = coordinator::of(&st.db, p).unwrap().unwrap();
        assert_eq!((c.name, c.role_key), (format!("{key} Coordinator"), "coordinator".to_string()));
        assert_eq!((&c.adapter, &c.model, &c.effort), (&chief.adapter, &chief.model, &chief.effort));
        assert!(columns::of_agent(&st.db, &c.actor_id).unwrap().is_empty());
    }
    let agents = |st: &AppState| -> Vec<String> {
        let mut v: Vec<String> = team::all_agents(&st.db).unwrap().into_iter().map(|(_, m)| m.actor_id).collect();
        v.sort();
        v
    };
    let before = agents(&st);
    drop(st);
    data_lock::released(&data).await;

    // the second start makes none
    let st = open();
    assert_eq!(coordinator::all(&st.db).unwrap(), made);
    assert_eq!(agents(&st), before);
}

// ---- a Coordinator is fixed ----

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_isnt_deleted_keeps_its_role_works_on_no_column_and_ends_a_card_run_only_with_needs_decision() {
    let t = setup().await;
    let ht = t.project("HT", json!({})).await;
    let c = t.coordinator(&ht);
    let (db, you) = (&t.st.db, &t.st.you_id);
    let input = |role: &str| AgentInput { name: c.name.clone(), role_key: role.into(), adapter: c.adapter.clone().unwrap_or_default(),
        model: c.model.clone(), effort: c.effort.clone(), instructions_md: c.instructions_md.clone(), ..Default::default() };

    // another role is refused, by the agent form and by the Chief's update_agent
    let e = team::update_agent(db, you, &c.actor_id, input("backend")).unwrap_err().to_string();
    assert!(e.contains("HT Coordinator is HT's Coordinator: its role stays coordinator"), "{e}");
    let e = tools::call(&t.st, &t.chief, "update_agent", json!({"agent": "HT Coordinator", "role": "backend"})).await.unwrap_err();
    assert!(e.contains("its role stays coordinator"), "{e}");
    assert_eq!(t.coordinator(&ht).role_key, "coordinator");
    // its agent form changes its model and effort
    let mut sonnet = input("coordinator");
    sonnet.model = Some("claude-sonnet-4-5".into());
    sonnet.effort = Some("low".into());
    team::update_agent(db, you, &c.actor_id, sonnet).unwrap();
    let now = t.coordinator(&ht);
    assert_eq!((now.model.as_deref(), now.effort.as_deref(), now.role_key.as_str()), (Some("claude-sonnet-4-5"), Some("low"), "coordinator"));
    // no other agent gets the role
    let e = team::add_agent(db, you, &t.team, AgentInput { name: "Second".into(), role_key: "coordinator".into(), ..Default::default() })
        .unwrap_err().to_string();
    assert!(e.contains("coordinator is the role of a project's Coordinator"), "{e}");

    // it isn't deleted, and doesn't leave its team, whatever writes
    let sql = |q: &str| db.write(None, |w| Ok(w.conn().execute(q, [&c.actor_id])?)).map(|_| ()).unwrap_err().to_string();
    for q in ["UPDATE actors SET deleted_at = 1 WHERE id = ?1", "DELETE FROM actors WHERE id = ?1",
              "UPDATE team_members SET deleted_at = 1 WHERE actor_id = ?1", "DELETE FROM team_members WHERE actor_id = ?1"] {
        let e = sql(q);
        assert!(e.contains("a project's Coordinator can't be deleted"), "{q}: {e}");
    }
    let e = sql("UPDATE team_members SET role_key = 'backend' WHERE actor_id = ?1");
    assert!(e.contains("keeps its role"), "{e}");
    let e = sql("UPDATE agent_configs SET coordinator_of = NULL WHERE actor_id = ?1");
    assert!(e.contains("keeps its project"), "{e}");
    assert_eq!(t.coordinator(&ht).actor_id, c.actor_id);

    // it isn't put on a column
    let states = team::get(db, &t.team).unwrap().states;
    let todo = states.iter().find(|s| s.name == "To do").expect("To do").id.clone();
    let e = columns::add_agent(db, you, &todo, &c.actor_id).unwrap_err().to_string();
    assert!(e.contains("HT Coordinator is HT's Coordinator: a Coordinator works on no column"), "{e}");
    let e = columns::set_column(db, you, &todo, ColumnInput { agent_ids: Some(vec![c.actor_id.clone()]), ..Default::default() })
        .unwrap_err().to_string();
    assert!(e.contains("a Coordinator works on no column"), "{e}");
    let e = db.write(None, |w| Ok(w.conn().execute("INSERT INTO column_agents(state_id, actor_id) VALUES (?1, ?2)", [&todo, &c.actor_id])?))
        .map(|_| ()).unwrap_err().to_string();
    assert!(e.contains("works on no column"), "{e}");
    assert!(columns::of_agent(db, &c.actor_id).unwrap().is_empty());

    // like the Chief, it ends a run on a card only with needs_decision
    let task = tasks::create(db, you, TaskInput { project_id: ht.clone(), title: "Plan the search".into(), ..Default::default() }).unwrap();
    let run = core_runs::create(db, &c.actor_id, &task, "coordinator", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
    workflow::apply_outcome(db, &run, Some(&Outcome { outcome: "ready_for_testing".into(), summary: "built".into(), issues: vec![] })).unwrap();
    let held = tasks::get(db, &task).unwrap();
    assert_eq!(held.hold.as_deref(), Some("needs_decision"));
    assert!(held.hold_reason.as_deref().unwrap_or_default().contains("The coordinator agent answered ready_for_testing, which its role can't use"),
            "{:?}", held.hold_reason);
}

// ---- its conversation ----

#[tokio::test(flavor = "multi_thread")]
async fn send_returns_at_once_and_hts_and_gas_coordinators_have_their_own_threads_sessions_folders_and_costs() {
    let t = setup().await;
    let (ht, ga) = (t.project("HT", json!({})).await, t.project("GA", json!({})).await);
    let (cht, cga) = (t.coordinator(&ht), t.coordinator(&ga));
    // no thread until it is needed
    assert!(coordinator::thread_id(&t.st.db, &ht).unwrap().is_none());

    // returns while the turn still runs (the fake waits for fake-go)
    let sent = gizai_lib::coordinator::send(&t.st, &ht, "FAKE_CHAT_WAIT Where does HT stand?", &t.chief).await.unwrap();
    assert!(!sent.queued);
    let waiting = t.st.data_dir.join("chat/fake-waiting");
    t.until("the turn to start", || waiting.exists()).await;
    assert!(!sent.done.is_finished(), "send returned before its turn ended");
    assert_eq!(coordinator::thread_id(&t.st.db, &ht).unwrap().as_deref(), Some(sent.thread_id.as_str()));
    std::fs::write(t.st.data_dir.join("chat/fake-go"), "").unwrap();
    let s1 = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    assert_eq!(s1.status, "succeeded", "{s1:?}");
    let ht_thread = sent.thread_id;
    let ht_call = t.last();
    let (ga_thread, s2) = t.send(&ga, "Where does GA stand?").await;
    let ga_call = t.last();

    // two threads, each the Coordinator's own, with its own session
    assert_ne!(ht_thread, ga_thread);
    let (th, tg) = (chat::get_thread(&t.st.db, &ht_thread).unwrap(), chat::get_thread(&t.st.db, &ga_thread).unwrap());
    assert_eq!((th.agent_id.as_str(), th.title.as_str()), (cht.actor_id.as_str(), "HT Coordinator"));
    assert_eq!((tg.agent_id.as_str(), tg.title.as_str()), (cga.actor_id.as_str(), "GA Coordinator"));
    let (sh, sg) = (th.session_id.clone().expect("HT's session"), tg.session_id.clone().expect("GA's session"));
    assert_ne!(sh, sg);
    assert_eq!(flag(&ht_call, "--session-id").as_deref(), Some(sh.as_str()));
    assert_eq!(flag(&ga_call, "--session-id").as_deref(), Some(sg.as_str()));
    // its own folder
    let cwd = |c: &Value| PathBuf::from(c["cwd"].as_str().unwrap()).canonicalize().unwrap();
    assert_eq!(cwd(&ht_call), t.st.data_dir.join("coordinators").join("HT").canonicalize().unwrap());
    assert_eq!(cwd(&ga_call), t.st.data_dir.join("coordinators").join("GA").canonicalize().unwrap());
    // its own costs: the run is the Coordinator's, and the thread keeps its session's totals
    for (s, c, thread) in [(&s1, &cht, &th), (&s2, &cga, &tg)] {
        let run = core_runs::get(&t.st.db, &s.run_id).unwrap();
        assert_eq!((run.agent_id.as_str(), run.trigger.as_str()), (c.actor_id.as_str(), "chat"));
        assert_eq!(run.session_id.as_deref(), thread.session_id.as_deref());
        assert_eq!(thread.cost_usd_micros, 10_000, "{}", thread.title);
    }
    // the next message to HT resumes HT's session, not GA's
    let (again, _) = t.send(&ht, "And now?").await;
    assert_eq!(again, ht_thread);
    assert_eq!(flag(&t.last(), "--resume").as_deref(), Some(sh.as_str()));
    assert_eq!(chat::get_thread(&t.st.db, &ga_thread).unwrap().session_id.as_deref(), Some(sg.as_str()));
    // the Chief's message is the user's side of the thread, the Coordinator's answer the other
    let roles: Vec<(String, String)> = chat::messages(&t.st.db, &ht_thread).unwrap().into_iter().filter(|m| m.role == "user" || m.role == "agent")
        .map(|m| (m.role, m.body_md.unwrap_or_default())).collect();
    assert_eq!(roles.first().map(|r| r.1.as_str()), Some("FAKE_CHAT_WAIT Where does HT stand?"));
    assert_eq!(roles.iter().filter(|r| r.0 == "user").map(|r| r.1.as_str()).collect::<Vec<_>>(), vec!["FAKE_CHAT_WAIT Where does HT stand?", "And now?"]);
    assert!(roles.last().is_some_and(|r| r.0 == "agent" && r.1 == "Here is the overview."), "{roles:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_prompt_of_hts_turn_names_ht_and_holds_hts_code_copy_and_no_other_projects() {
    let t = setup().await;
    let repo = |name: &str| {
        let d = t.dir.path().join(name);
        std::fs::create_dir_all(&d).unwrap();
        git(&d, &["init", "-q"]);
        std::fs::write(d.join("README.md"), format!("{name}\n")).unwrap();
        git(&d, &["add", "."]);
        git(&d, &["commit", "-q", "-m", "init"]);
        // as create_project keeps it (`checked_repo`): on disk, so /private/var/… on macOS, where /var is a link
        d.canonicalize().unwrap()
    };
    let (ht_repo, ga_repo) = (repo("ht-repo"), repo("ga-repo"));
    let ht = t.project("HT", json!({"repo_path": ht_repo.display().to_string(), "goal_md": "Make Hersir smaller."})).await;
    t.project("GA", json!({"repo_path": ga_repo.display().to_string()})).await;
    let (ht_copy, ga_copy) = (gizai_lib::code::dir_of(&t.st, "HT"), gizai_lib::code::dir_of(&t.st, "GA"));
    let (ht_copy, ga_copy) = (ht_copy.display().to_string(), ga_copy.display().to_string());

    t.send(&ht, "What is in HT's README?").await;
    let call = t.last();
    let system = flag(&call, "--append-system-prompt").expect("a system prompt");
    assert!(system.contains("You are HT Coordinator, the Coordinator of HT (Project HT)"), "{system}");
    let team_name = team::list(&t.st.db).unwrap()[0].name.clone();
    assert!(system.contains(&format!("- Key: HT\n- Name: Project HT\n- Team: {team_name}\n- Repository: none\n")), "{system}");
    assert!(system.contains(&format!("- Linked folder: {}", ht_repo.display())), "{system}");
    assert!(system.contains("Make Hersir smaller."), "{system}");
    assert!(system.contains(&format!("- HT: {ht_copy}")), "HT's copy: {system}");
    assert!(!system.contains(&ga_copy) && !system.contains(&ga_repo.display().to_string()), "nothing of GA's: {system}");
    // HT-17: on your CLI's own setup the prompt ends with the line on tools from outside Hersir, always
    let instructions = system.split_once("## Your instructions\n\n").expect("its instructions").1;
    assert_instructions(instructions.strip_suffix(&format!("\n\n{}", gizai_agents::mcp_run::UNTRUSTED))
        .unwrap_or_else(|| panic!("HT-17: the line on outside tools last: {instructions}")));
    // only HT's copy to read
    let dirs = flags(&call, "--add-dir");
    assert!(dirs.contains(&ht_copy), "{dirs:?}");
    assert!(!dirs.iter().any(|d| d == &ga_copy || d.contains("ga-repo")), "{dirs:?}");
    let first = call["prompt"].as_str().unwrap().lines().next().unwrap_or_default().to_string();
    assert!(!first.contains("GA"), "the line on the copies names only HT's: {first}");

    // HT-46: the Chief's own turn holds neither copy, and reads no folder
    let main = app_chat::main_chat(&t.st).unwrap().id;
    let (_, done) = app_chat::send(&t.st, Some(main), "And the others?".into(), None).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
    let chief = flag(&t.last(), "--append-system-prompt").unwrap();
    assert!(!chief.contains(&ht_copy) && !chief.contains(&ga_copy), "{chief}");
    assert!(flags(&t.last(), "--add-dir").is_empty(), "{:?}", t.last());
}

// ---- its tools stay in its project ----

#[tokio::test(flavor = "multi_thread")]
async fn hts_coordinator_makes_a_card_in_ht_and_is_refused_a_card_in_ga_and_the_chiefs_tools_word_for_word() {
    let t = setup().await;
    let (ht, ga) = (t.project("HT", json!({})).await, t.project("GA", json!({})).await);
    let ga_task = tools::call(&t.st, &t.chief, "create_task", json!({"project": "GA", "title": "GA's own card"})).await.unwrap();
    let ga_card = ga_task["task"]["identifier"].as_str().unwrap().to_string();

    // create_task in its own project makes the card
    let (thread, _) = t.send(&ht, "create task Fix the login in HT").await;
    let rows = t.tool_rows(&thread);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!((rows[0].0.as_str(), rows[0].1), ("create_task", false), "{rows:?}");
    assert_eq!(t.task_titles(&ht), vec!["Fix the login".to_string()]);
    let task = tasks::list(&t.st.db, &TaskFilter { project_id: Some(ht.clone()), ..Default::default() }).unwrap().remove(0);
    let coord = t.coordinator(&ht);
    let by: Option<String> = t.st.db.read(|c| Ok(c.query_row("SELECT created_by FROM tasks WHERE id = ?1", [&task.id], |r| r.get(0))?)).unwrap();
    assert_eq!(by.as_deref(), Some(coord.actor_id.as_str()), "made by HT Coordinator");

    // another project's card, and the Chief's tools, are refused with the card's sentences; reading GA is allowed
    let agents_before = t.agent_names();
    t.will_call(json!([
        ["create_task", {"project": "GA", "title": "Sneak in"}],
        ["update_task", {"task": ga_card, "title": "Renamed by HT"}],
        ["comment_on_task", {"task": ga_card, "body_md": "From HT"}],
        ["create_agent", {"name": "Helper", "role": "backend"}],
        ["create_project", {"name": "Another", "key": "AN"}],
        ["add_column", {"name": "Later"}],
        ["get_project", {"project": "GA"}],
    ]));
    t.send(&ht, "Set GA up too").await;
    let rows: Vec<(String, bool, String)> = t.tool_rows(&thread).into_iter().skip(1).collect();
    let other = |tool: &str| format!("{tool} is refused: you coordinate HT. Say in your answer what GA needs, and the Chief hands it on.");
    let chiefs = |tool: &str| format!("{tool} is the Chief's: say in your answer what you need.");
    let want = vec![
        ("create_task".to_string(), true, other("create_task")),
        ("update_task".to_string(), true, other("update_task")),
        ("comment_on_task".to_string(), true, other("comment_on_task")),
        ("create_agent".to_string(), true, chiefs("create_agent")),
        ("create_project".to_string(), true, chiefs("create_project")),
        ("add_column".to_string(), true, chiefs("add_column")),
    ];
    assert_eq!(rows[..6].to_vec(), want);
    assert_eq!((rows[6].0.as_str(), rows[6].1), ("get_project", false), "{:?}", rows[6]);
    // nothing changed
    assert_eq!(t.task_titles(&ga), vec!["GA's own card".to_string()]);
    assert!(gizai_core::comments::list(&t.st.db, ga_task["task"]["id"].as_str().unwrap()).unwrap().is_empty());
    assert_eq!(t.agent_names(), agents_before);
    assert!(!projects::list(&t.st.db).unwrap().iter().any(|p| p.key == "AN"));
    // nothing waits for the user's Approve either
    assert!(chat::messages(&t.st.db, &thread).unwrap().iter().all(|m| m.role != "pending"));
    // the Chief itself still may
    tools::call(&t.st, &t.chief, "create_task", json!({"project": "GA", "title": "From the Chief"})).await.unwrap();
}

// ---- its queue ----

#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_while_hts_turn_runs_is_queued_and_runs_after_it_in_the_same_session() {
    let t = setup().await;
    let ht = t.project("HT", json!({})).await;
    let first = gizai_lib::coordinator::send(&t.st, &ht, "FAKE_CHAT_WAIT Plan the search", &t.chief).await.unwrap();
    let waiting = t.st.data_dir.join("chat/fake-waiting");
    t.until("the first turn to start", || waiting.exists()).await;

    let second = gizai_lib::coordinator::send(&t.st, &ht, "Also look at the filters", &t.chief).await.unwrap();
    assert!(second.queued);
    assert_eq!(second.thread_id, first.thread_id);
    let q = tokio::time::timeout(Duration::from_secs(5), second.done).await.expect("a queued message's handle ends at once").unwrap();
    assert_eq!(q.status, "queued");
    let queue = chat::queue(&t.st.db, &first.thread_id).unwrap();
    assert_eq!(queue.iter().map(|m| m.body_md.as_str()).collect::<Vec<_>>(), vec!["Also look at the filters"]);
    assert_eq!(queue[0].id, second.message_id);
    assert_eq!(t.calls().len(), 1, "it waits for the turn that runs");

    std::fs::write(t.st.data_dir.join("chat/fake-go"), "").unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), first.done).await.expect("both turns finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let calls = t.calls();
    assert_eq!(calls.len(), 2, "the queued message got its own turn after the first");
    assert!(calls[1]["prompt"].as_str().unwrap().contains("Also look at the filters"));
    assert!(!calls[1]["prompt"].as_str().unwrap().contains("Plan the search"));
    let session = chat::get_thread(&t.st.db, &first.thread_id).unwrap().session_id.unwrap();
    assert_eq!(flag(&calls[0], "--session-id").as_deref(), Some(session.as_str()));
    assert_eq!(flag(&calls[1], "--resume").as_deref(), Some(session.as_str()));
    assert!(chat::queue(&t.st.db, &first.thread_id).unwrap().is_empty());
    let said: Vec<String> = chat::messages(&t.st.db, &first.thread_id).unwrap().into_iter().filter(|m| m.role == "user")
        .map(|m| m.body_md.unwrap_or_default()).collect();
    assert_eq!(said, vec!["FAKE_CHAT_WAIT Plan the search".to_string(), "Also look at the filters".to_string()]);
}

// ---- never the main chat ----

#[tokio::test(flavor = "multi_thread")]
async fn the_main_chat_earlier_chats_the_search_and_what_waits_show_none_of_the_coordinators_threads() {
    let t = setup().await;
    let (ht, ga) = (t.project("HT", json!({})).await, t.project("GA", json!({})).await);
    // you and the Chief talk in the main chat first
    let main = app_chat::main_chat(&t.st).unwrap().id;
    let (_, done) = app_chat::send(&t.st, Some(main.clone()), "Hello Chief".into(), None).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
    let main_messages = chat::messages(&t.st.db, &main).unwrap().len();
    let searched_before = search::search(&t.st.db, "zebracorn", "", None, None).unwrap().messages_searched;

    // then each Coordinator gets a message, later than yours, and GA's asks you something about GA-1
    tools::call(&t.st, &t.chief, "create_task", json!({"project": "GA", "title": "Export"})).await.unwrap();
    let (ht_thread, _) = t.send(&ht, "Look for zebracorn in HT").await;
    t.will_call(json!([["ask_you", {"title": "CSV or JSON?", "kind": "question", "tasks": ["GA-1"],
                                     "body_md": "CSV or JSON? I recommend **CSV**.", "answers": ["CSV", "JSON"]}]]));
    let (ga_thread, _) = t.send(&ga, "Look for zebracorn in GA").await;
    let coordinators = [ht_thread.clone(), ga_thread.clone()];

    // the main chat stays the one you write in, and got nothing from their turns
    assert_eq!(app_chat::main_chat(&t.st).unwrap().id, main);
    assert_eq!(chat::main_thread_id(&t.st.db).unwrap().as_deref(), Some(main.as_str()));
    assert_eq!(chat::messages(&t.st.db, &main).unwrap().len(), main_messages);
    // you can't write in theirs from the chat
    let e = app_chat::send(&t.st, Some(ht_thread.clone()), "Hi HT".into(), None).await.err();
    assert_eq!(e.as_deref(), Some(app_chat::EARLIER_CHAT));
    // not in Earlier chats
    for list in [chat::list_threads(&t.st.db).unwrap(), chat::recent_threads(&t.st.db, 50).unwrap()] {
        assert!(list.iter().all(|th| !coordinators.contains(&th.id)), "{:?}", list.iter().map(|th| &th.title).collect::<Vec<_>>());
        assert!(list.iter().any(|th| th.id == main));
    }
    // not in the search
    assert!(chat::search_threads(&t.st.db, "zebracorn").unwrap().is_empty());
    assert!(chat::search_threads(&t.st.db, "Coordinator").unwrap().is_empty());
    let found = search::search(&t.st.db, "zebracorn", "", None, None).unwrap();
    assert_eq!(found.counts.messages, 0, "{:?}", found.groups);
    assert_eq!(found.messages_searched, searched_before, "their messages aren't counted as searched");
    // what GA's Coordinator asked stays in its own thread, and doesn't wait for you in the main chat
    let asked: Vec<_> = chat::messages(&t.st.db, &ga_thread).unwrap().iter().filter_map(chat::ChatMessage::as_item).collect();
    assert_eq!(asked.len(), 1, "the question is in GA Coordinator's thread: {:?}", t.tool_rows(&ga_thread));
    assert!(chat::waiting_items(&t.st.db).unwrap().iter().all(|i| !coordinators.contains(&i.thread_id)));
}
