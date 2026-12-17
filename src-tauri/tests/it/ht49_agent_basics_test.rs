//! HT-49 QA: agents keep only the basics.
//! - create_agent refuses monthly_budget_usd, shares_memory_with, board_check_minutes (and Chat, Use memory and folders)
//!   with "Hersir's agents have no <field> any more.", and nothing changes; update_agent refuses the same, but still takes
//!   board_check_minutes for the Chief: its heartbeat.
//! - get_agent and list_agents no longer show the fields that went; the Chief's get_agent keeps board_check_minutes.
//! - An agent that shared a memory folder before still shares it, after update_agent and after a save from the agent form.
//! - Memory follows Settings → Runs for every agent: one saved with Use memory off uses it again.
//! - An agent with a monthly budget it used up still starts runs, and its saved folders don't reach its runs.
use gizai_core::model::*;
use gizai_core::{memory, settings, team};
use gizai_lib::{AppState, tools};
use serde_json::{Value, json};

struct T {
    st: AppState,
    chief: String,
    _dir: tempfile::TempDir,
}

/// A Chief (role lead, Chat on) with its heartbeat every 5 minutes, as Hersir sets it up today.
fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(5), ..Default::default() }).unwrap();
    T { st, chief, _dir: dir }
}

impl T {
    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.chief, name, args).await
    }
    async fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, args).await.unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }
    fn agents(&self) -> Vec<team::Member> {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m).collect()
    }
    fn named(&self, name: &str) -> team::Member {
        self.agents().into_iter().find(|m| m.name == name).unwrap_or_else(|| panic!("no {name}"))
    }
    fn add(&self, name: &str, role: &str, input: AgentInput) -> String {
        let team_id = team::list(&self.st.db).unwrap()[0].id.clone();
        team::add_agent(&self.st.db, &self.st.you_id, &team_id, AgentInput { name: name.into(), role_key: role.into(), ..input }).unwrap()
    }
}

const GONE: [&str; 6] = ["monthly_budget_usd", "shares_memory_with", "chat", "use_memory", "folders", "shared_by"];

#[tokio::test]
async fn create_agent_refuses_a_setting_agents_no_longer_have_and_nothing_changes() {
    let t = setup();
    t.add("Backend Agent", "backend", AgentInput::default());
    let before = t.agents().len();
    for (field, value) in [
        ("monthly_budget_usd", json!(20)), ("shares_memory_with", json!("Backend Agent")), ("board_check_minutes", json!(15)),
        ("folders", json!([{"path": "/srv/shared", "access": "read"}])), ("use_memory", json!(false)), ("chat", json!(true)),
    ] {
        let mut args = json!({"name": "Docs Agent", "role": "docs"});
        args[field] = value;
        let e = t.call("create_agent", args).await.unwrap_err();
        assert!(e.contains(&format!("Hersir's agents have no {field} any more.")), "{field}: {e}");
        assert_eq!(t.agents().len(), before, "{field}: no agent added");
        assert!(t.agents().iter().all(|m| m.name != "Docs Agent"), "{field}");
    }
    // without them it works; HT-90: Memory is the Chief's, so the new agent has no memory folder
    t.ok("create_agent", json!({"name": "Docs Agent", "role": "docs"})).await;
    let docs = t.named("Docs Agent");
    assert_eq!((docs.shares_memory_with.as_deref(), docs.budget_usd_micros, docs.board_check_minutes), (None, None, None));
    let v = t.ok("get_agent", json!({"agent": "Docs Agent"})).await;
    assert_eq!(v["agent"]["memory_folder"], json!(null), "{v}");
}

#[tokio::test]
async fn update_agent_on_the_chief_with_board_check_minutes_still_sets_its_heartbeat_and_another_agent_is_refused() {
    let t = setup();
    let be = t.add("Backend Agent", "backend", AgentInput { budget_usd_micros: Some(7_000_000), ..Default::default() });
    assert_eq!(t.named("Chief").board_check_minutes, Some(5));
    t.ok("update_agent", json!({"agent": "Chief", "board_check_minutes": 10})).await;
    assert_eq!(t.named("Chief").board_check_minutes, Some(10));
    // 0 turns it off
    t.ok("update_agent", json!({"agent": "Chief", "board_check_minutes": 0})).await;
    assert_eq!(t.named("Chief").board_check_minutes, None);
    // outside 5 to 1440 is refused
    assert!(t.call("update_agent", json!({"agent": "Chief", "board_check_minutes": 2})).await.is_err());
    // a board agent has no heartbeat
    let e = t.call("update_agent", json!({"agent": "Backend Agent", "board_check_minutes": 10})).await.unwrap_err();
    assert!(e.contains("Hersir's agents have no board_check_minutes any more."), "{e}");
    assert_eq!(team::agent(&t.st.db, &be).unwrap().board_check_minutes, None);
    // and update_agent refuses the settings that went, on any agent, and nothing changes
    for (field, value) in [("monthly_budget_usd", json!(50)), ("shares_memory_with", json!("none")), ("use_memory", json!(false)),
                           ("folders", json!([])), ("chat", json!(true)), ("chat_enabled", json!(false))] {
        for who in ["Backend Agent", "Chief"] {
            let e = t.call("update_agent", json!({"agent": who, field: value, "cards_at_once": 3})).await.unwrap_err();
            assert!(e.contains(&format!("Hersir's agents have no {field} any more.")), "{who} {field}: {e}");
        }
    }
    let m = team::agent(&t.st.db, &be).unwrap();
    assert_eq!((m.max_runs, m.budget_usd_micros), (1, Some(7_000_000)), "nothing changed; the saved budget stays as saved");
    assert!(t.named("Chief").chat_enabled, "the Chief keeps Chat");
    // an update without them keeps the saved budget as it is
    t.ok("update_agent", json!({"agent": "Backend Agent", "cards_at_once": 2})).await;
    let m = team::agent(&t.st.db, &be).unwrap();
    assert_eq!((m.max_runs, m.budget_usd_micros), (2, Some(7_000_000)));
}

#[tokio::test]
async fn get_agent_list_agents_and_the_tools_no_longer_show_the_settings_that_went_and_the_chief_keeps_its_heartbeat() {
    let t = setup();
    t.add("Backend Agent", "backend", AgentInput { budget_usd_micros: Some(5_000_000), use_memory: Some(false), ..Default::default() });
    let be = t.named("Backend Agent").actor_id;
    t.add("Backend Agent 2", "backend", AgentInput { shares_memory_with: Some(be), ..Default::default() });
    for name in ["Chief", "Backend Agent", "Backend Agent 2"] {
        let v = t.ok("get_agent", json!({"agent": name})).await["agent"].clone();
        for k in GONE {
            assert!(v.get(k).is_none(), "get_agent {name} shows {k}: {v}");
        }
        assert_eq!(v.get("board_check_minutes").is_some(), name == "Chief", "{name}: {v}");
    }
    let chief = t.ok("get_agent", json!({"agent": "Chief"})).await["agent"].clone();
    assert_eq!(chief["board_check_minutes"], json!(5), "{chief}");
    let list = t.ok("list_agents", json!({})).await;
    let list = list["agents"].as_array().unwrap().clone();
    assert_eq!(list.len(), 3);
    for a in &list {
        for k in GONE {
            assert!(a.get(k).is_none(), "list_agents shows {k}: {a}");
        }
        assert_eq!(a.get("board_check_minutes").is_some(), a["name"] == "Chief", "{a}");
    }
    // The tools offer none of them; only update_agent takes board_check_minutes
    let cat = tools::catalog();
    let props = |n: &str| cat.iter().find(|d| d.name == n).unwrap().input_schema["properties"].clone();
    for k in ["monthly_budget_usd", "shares_memory_with", "chat", "chat_enabled", "use_memory", "folders"] {
        assert!(props("create_agent").get(k).is_none(), "create_agent offers {k}");
        assert!(props("update_agent").get(k).is_none(), "update_agent offers {k}");
    }
    assert!(props("create_agent").get("board_check_minutes").is_none());
    assert!(props("update_agent").get("board_check_minutes").is_some());
}

#[tokio::test]
async fn an_agent_that_shared_memory_before_still_shares_it_after_update_agent_and_after_the_agent_forms_save() {
    let t = setup();
    let be = t.add("Backend Agent", "backend", AgentInput::default());
    let be2 = t.add("Backend Agent 2", "backend", AgentInput { shares_memory_with: Some(be.clone()), ..Default::default() });
    assert_eq!(team::agent(&t.st.db, &be2).unwrap().shares_memory_with.as_deref(), Some(be.as_str()));
    // update_agent from chat
    t.ok("update_agent", json!({"agent": "Backend Agent 2", "cards_at_once": 2, "title": "Backend, second account"})).await;
    assert_eq!(team::agent(&t.st.db, &be2).unwrap().shares_memory_with.as_deref(), Some(be.as_str()));
    // the agent form's save: what `inputFrom` sends since HT-49 (Chat, board check, folders, Use memory and the shared
    // folder left as saved: null)
    let m = team::agent(&t.st.db, &be2).unwrap();
    team::update_agent(&t.st.db, &t.st.you_id, &be2, AgentInput {
        name: m.name.clone(), role_key: m.role_key.clone(), adapter: m.adapter.clone().unwrap_or_default(), model: Some("sonnet".into()),
        budget_usd_micros: m.budget_usd_micros, max_runs: Some(3), chat_enabled: None, board_check_minutes: None, folders: None,
        use_memory: None, shares_memory_with: None, runs_on_default: Some(false), ..Default::default() }).unwrap();
    let m = team::agent(&t.st.db, &be2).unwrap();
    assert_eq!((m.shares_memory_with.as_deref(), m.max_runs), (Some(be.as_str()), 3));
    // HT-90: Memory is the Chief's: no memory folder for an agent, sharing or not
    let v = t.ok("get_agent", json!({"agent": "Backend Agent 2"})).await["agent"].clone();
    assert_eq!(v["memory_folder"], json!(null), "{v}");
}

#[tokio::test]
async fn memory_follows_settings_for_every_agent_also_one_saved_with_use_memory_off() {
    let t = setup();
    let off = t.add("Backend Agent", "backend", AgentInput { use_memory: Some(false), ..Default::default() });
    let on = t.add("QA Agent", "qa", AgentInput::default());
    assert!(!team::agent(&t.st.db, &off).unwrap().use_memory, "saved off, as before HT-49");
    assert!(memory::agent_uses(&t.st.db, &off));
    assert!(memory::agent_uses(&t.st.db, &on));
    memory::set_enabled(&t.st.db, false).unwrap();
    assert!(!memory::agent_uses(&t.st.db, &off));
    assert!(!memory::agent_uses(&t.st.db, &on));
    assert_eq!(settings::get::<bool>(&t.st.db, "memory_on").unwrap(), Some(false));
}

// The runs use the fake Claude Code, a shell script, which Windows can't start.
#[cfg(unix)]
mod runs {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use gizai_core::model::*;

    const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

    fn git_repo(dir: &Path) -> PathBuf {
        let repo = dir.join("repo");
        std::fs::create_dir(&repo).unwrap();
        for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
            assert!(Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
        }
        repo
    }

    #[tokio::test]
    async fn an_agent_that_had_a_monthly_budget_starts_runs_without_it_and_its_saved_folders_stay_out() {
        let tmp = tempfile::tempdir().unwrap();
        let st = gizai_lib::test_state(tmp.path());
        let repo = git_repo(tmp.path());
        let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
        let agent = gizai_core::team::all_agents(&st.db).unwrap()[0].1.clone();
        let shared = tmp.path().join("shared-notes");
        std::fs::create_dir(&shared).unwrap();
        // saved before HT-49: a budget of $0.50 and a folder of its own
        gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput {
            name: agent.name.clone(), role_key: agent.role_key.clone(), budget_usd_micros: Some(500_000),
            folders: Some(vec![gizai_core::folders::Folder { path: shared.display().to_string(), access: "read".into() }]),
            ..Default::default() }).unwrap();
        let saved = gizai_core::team::agent(&st.db, &agent.actor_id).unwrap();
        assert_eq!((saved.budget_usd_micros, saved.folders.len()), (Some(500_000), 1));
        // $0.42 a run: the third starts over the old budget
        for _ in 0..3 {
            let s = gizai_lib::runs::run_once(&st, &task, Some(agent.actor_id.clone()), Some(FAKE.into())).await
                .unwrap_or_else(|e| panic!("a run over the old budget starts: {e}"));
            let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
            let stderr = std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap();
            assert!(!stderr.contains(&shared.display().to_string()), "the saved folder reached the run: {stderr}");
        }
        let spent = gizai_core::runs::agent_spend_since(&st.db, &agent.actor_id, 0).unwrap();
        assert!(spent >= 500_000, "it spent past the old budget: {spent}");
        // and the board check finds no card waiting for a budget
        let found = gizai_lib::board::findings(&st, gizai_core::ids::now_ms()).unwrap();
        assert!(found.iter().all(|f| f.code != "budget"), "{:?}", found.iter().map(|f| (&f.kind, &f.code)).collect::<Vec<_>>());
    }
}
