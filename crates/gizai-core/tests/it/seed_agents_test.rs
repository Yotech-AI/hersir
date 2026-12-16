// GA-63: a new install's first start makes five agents ready to work (on Codex when only Codex is installed), with
// their role's instructions; an install seeded before, and a new team, get none. HT-21: no agent gets a permission mode or
// allowed commands: Hersir has no tool rules of its own (the columns keep their defaults, unread).
use gizai_core::clis::{self, Cli};
use gizai_core::db::Db;
use gizai_core::model::AgentInput;
use gizai_core::seed::{ensure_seed, ensure_seed_with_agents, role_template, DEFAULT_COLUMNS};
use gizai_core::team::{self, Member, Team};

/// The five agents, by name, with where each should be: (name, role, columns).
const FIVE: [(&str, &str, &[&str]); 5] = [
    ("Chief", "lead", &[]),
    ("Backend Agent", "backend", &["To do", "In progress"]),
    ("Frontend Agent", "frontend", &["To do", "In progress"]),
    ("QA Agent", "qa", &["Testing"]),
    ("DevOps Agent", "devops", &["Deploy"]),
];

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn agents(t: &Team) -> Vec<&Member> {
    t.members.iter().filter(|m| m.kind == "agent").collect()
}

fn agent<'a>(t: &'a Team, name: &str) -> &'a Member {
    agents(t).into_iter().find(|m| m.name == name).unwrap_or_else(|| panic!("no {name}"))
}

fn columns_of(t: &Team, id: &str) -> Vec<String> {
    t.states.iter().filter(|s| s.agent_ids.iter().any(|a| a == id)).map(|s| s.name.clone()).collect()
}

fn codex() -> Cli {
    Cli { name: "Codex".into(), kind: "codex".into(), command: "/opt/codex/bin/codex".into(), ..Default::default() }
}

/// The agent's permission mode and allowed commands columns as saved (HT-21: unread, so only SQL sees them).
fn tool_columns(db: &Db, id: &str) -> (String, String) {
    db.read(|c| Ok(c.query_row("SELECT permission_mode, allowed_tools_json FROM agent_configs WHERE actor_id=?1", [id],
        |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap()
}

/// What every new agent has, whichever CLI it runs on.
fn assert_ready(db: &Db, t: &Team, name: &str, role: &str, cols: &[&str]) {
    let m = agent(t, name);
    assert_eq!(m.role_key, role, "{name}");
    assert_eq!(m.instructions_md.as_deref(), Some(role_template(role).as_str()), "{name}'s instructions are its role's");
    // HT-21: no permission mode and no allowed commands written: the columns' defaults
    assert_eq!(tool_columns(db, &m.actor_id), ("ask".to_string(), "[]".to_string()), "{name}: no tool rules of Hersir's own");
    assert_eq!((m.model.as_deref(), m.effort.as_deref()), (None, None), "{name}: its CLI's own model and effort");
    assert_eq!(m.max_runs, 1, "{name}");
    assert_eq!(m.budget_usd_micros, None, "{name}: no budget");
    assert_eq!(m.board_check_minutes, None, "{name}: no board check");
    assert_eq!(gizai_core::cli_tools::agent_cli_tools(db, &m.actor_id).unwrap(), gizai_core::cli_tools::CliTools::default(), "{name}: no CLI tools switched on");
    assert!(m.folders.is_empty(), "{name}: no folders");
    assert_eq!(m.status, "active", "{name}");
    assert_eq!((m.chat_enabled, m.is_lead), (role == "lead", role == "lead"), "{name}: only the Chief has Chat");
    assert_eq!(columns_of(t, &m.actor_id), strs(cols), "{name}'s columns");
}

#[test]
fn a_new_install_starts_with_the_workflow_and_five_agents_on_claude_code() {
    let db = Db::open_in_memory().unwrap();
    let mut asked = 0;
    let s = ensure_seed_with_agents(&db, "Sanne", || { asked += 1; None }).unwrap();
    assert_eq!(asked, 1, "Codex is looked for once, on the first start");
    let t = team::get(&db, &s.team_id).unwrap();
    assert_eq!(t.states.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), DEFAULT_COLUMNS.map(|c| c.0).to_vec());
    assert_eq!(t.labels.len(), 4);
    let mut names: Vec<&str> = agents(&t).iter().map(|m| m.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Backend Agent", "Chief", "DevOps Agent", "Frontend Agent", "QA Agent"]);
    for (name, role, cols) in FIVE {
        assert_ready(&db, &t, name, role, cols);
        let m = agent(&t, name);
        assert_eq!(m.adapter.as_deref(), Some(clis::CLAUDE_CODE), "{name} runs on Claude Code");
    }
    assert_eq!(team::chat_agent(&db).unwrap().unwrap().name, "Chief");
    assert_eq!(clis::list(&db).unwrap().len(), 1, "no coding CLI added: only the built-in Claude Code");
    // You are still the only person, and the reviewer.
    assert_eq!(t.members.iter().filter(|m| m.kind == "person").count(), 1);
}

#[test]
fn with_only_codex_installed_codex_is_added_and_runs_every_agent_and_the_chief() {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed_with_agents(&db, "Sanne", || Some(codex())).unwrap();
    let list = clis::list(&db).unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    let cx = &list[1];
    assert_eq!((cx.name.as_str(), cx.kind.as_str(), cx.command.as_str()), ("Codex", "codex", "/opt/codex/bin/codex"));
    assert!(!cx.id.is_empty() && cx.id != clis::CLAUDE_CODE, "saved with an id of its own: {cx:?}");
    let t = team::get(&db, &s.team_id).unwrap();
    for (name, role, cols) in FIVE {
        assert_ready(&db, &t, name, role, cols);
        let m = agent(&t, name);
        // HT-102: the Chief (role lead) too, as Codex runs the chat on its app server. HT-21: no sandbox saved for any:
        // a Codex run is always workspace-write (gizai-agents' cli)
        assert_eq!(m.adapter.as_deref(), Some(cx.id.as_str()), "{name} ({role})");
    }
    assert_eq!(team::chat_agent(&db).unwrap().unwrap().name, "Chief");
    // Settings → Defaults' three lines start on Codex
    let d = gizai_core::runs_on::defaults(&db).unwrap();
    assert_eq!([d.chief.cli.as_str(), d.coordinators.cli.as_str(), d.agents.cli.as_str()], [cx.id.as_str(); 3]);
}

#[test]
fn an_install_seeded_before_gets_nothing_new_and_codex_isnt_looked_for() {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Sanne").unwrap();
    // An agent made before GA-63, with instructions and a list of its own.
    let old = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: "Backend Agent".into(), role_key: "backend".into(), instructions_md: Some("Our own text.\nGIZAI_RESULT: …".into()),
        ..Default::default() }).unwrap();
    // its list as saved before HT-21, now unread
    db.write(None, |w| Ok(w.conn().execute("UPDATE agent_configs SET permission_mode='acceptEdits', allowed_tools_json='[\"Bash(npm test:*)\"]' WHERE actor_id=?1", [&old])?)).unwrap();
    let again = ensure_seed_with_agents(&db, "Someone else", || panic!("a seeded install never looks for Codex")).unwrap();
    assert_eq!((&again.org_id, &again.you_id, &again.team_id), (&s.org_id, &s.you_id, &s.team_id));
    let t = team::get(&db, &s.team_id).unwrap();
    assert_eq!(agents(&t).len(), 1, "no agents added");
    let m = agent(&t, "Backend Agent");
    assert_eq!(m.actor_id, old);
    assert_eq!(m.instructions_md.as_deref(), Some("Our own text.\nGIZAI_RESULT: …"), "its instructions are kept");
    assert_eq!(tool_columns(&db, &old), ("acceptEdits".to_string(), r#"["Bash(npm test:*)"]"#.to_string()), "its old columns are left as they were");
    assert_eq!(clis::list(&db).unwrap().len(), 1);
    assert_eq!(team::list(&db).unwrap().len(), 1);
}

#[test]
fn a_second_start_adds_nothing_and_keeps_the_agents_as_they_are() {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed_with_agents(&db, "Sanne", || None).unwrap();
    let t = team::get(&db, &s.team_id).unwrap();
    let qa = agent(&t, "QA Agent").clone();
    team::update_agent(&db, &s.you_id, &qa.actor_id, AgentInput {
        name: qa.name.clone(), role_key: qa.role_key.clone(), instructions_md: Some("Changed.".into()), ..Default::default() }).unwrap();
    let again = ensure_seed_with_agents(&db, "Sanne", || panic!("not asked again")).unwrap();
    assert_eq!(again.team_id, s.team_id);
    let t = team::get(&db, &s.team_id).unwrap();
    assert_eq!(agents(&t).len(), 5);
    let qa = agent(&t, "QA Agent");
    assert_eq!(qa.instructions_md.as_deref(), Some("Changed."));
    // Plain ensure_seed on a new install's data changes nothing either.
    ensure_seed(&db, "Sanne").unwrap();
    assert_eq!(agents(&team::get(&db, &s.team_id).unwrap()).len(), 5);
}

#[test]
fn ensure_seed_and_a_new_team_make_the_columns_without_agents() {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Sanne").unwrap();
    assert!(agents(&team::get(&db, &s.team_id).unwrap()).is_empty(), "tests and the demo data start without agents");

    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed_with_agents(&db, "Sanne", || None).unwrap();
    let other = team::add_team(&db, &s.you_id, "Mobile").unwrap();
    let t = team::get(&db, &other).unwrap();
    assert_eq!(t.states.len(), 7);
    assert!(agents(&t).is_empty(), "New team makes no agents");
    assert!(t.states.iter().all(|s| s.agent_ids.is_empty()));
    assert_eq!(agents(&team::get(&db, &s.team_id).unwrap()).len(), 5, "the first team keeps its five");
}

/// HT-21: a project's Coordinator gets no permission mode or allowed commands either, also when the Chief has a mode saved
/// from before (until HT-21 the Coordinator took the Chief's).
#[test]
fn a_coordinator_gets_no_tool_rules_and_no_longer_takes_the_chiefs_old_mode() {
    use gizai_core::{coordinator, model::ProjectInput, projects};
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed_with_agents(&db, "Sanne", || None).unwrap();
    let chief = team::chat_agent(&db).unwrap().unwrap().actor_id;
    db.write(None, |w| Ok(w.conn().execute("UPDATE agent_configs SET permission_mode='plan', allowed_tools_json='[\"Bash(ls:*)\"]' WHERE actor_id=?1", [&chief])?)).unwrap();
    let project = projects::create(&db, &s.you_id, ProjectInput { name: "Shop".into(), key: "SHOP".into(), ..Default::default() }).unwrap();
    // creating a project may make its Coordinator itself; else ensure makes it
    let id = match coordinator::of(&db, &project).unwrap() {
        Some(m) => m.actor_id,
        None => coordinator::ensure(&db, &s.you_id, &project).unwrap().expect("a Coordinator is made"),
    };
    assert_eq!(team::agent(&db, &id).unwrap().role_key, "coordinator");
    assert_eq!(tool_columns(&db, &id), ("ask".to_string(), "[]".to_string()), "no tool rules of Hersir's own");
}
