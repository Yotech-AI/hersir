use gizai_core::{db::Db, seed::ensure_seed, team};

#[test]
fn team_has_members_states_labels_and_no_agents_on_its_columns() {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let t = team::get(&db, &s.team_id).unwrap();
    assert_eq!(t.members.len(), 1, "only the user");
    assert_eq!(t.members[0].kind, "person");
    assert_eq!(t.states.len(), 7);
    assert_eq!(t.labels.len(), 4);
    assert!(t.states.iter().all(|s| s.agent_ids.is_empty()), "no agents on the columns until Jeffrey puts them there");
    assert_eq!(team::list(&db).unwrap().len(), 1);
}

#[test]
fn an_agent_takes_one_card_at_a_time_unless_told_more() {
    let db = gizai_core::db::Db::open_in_memory().unwrap();
    let s = gizai_core::seed::ensure_seed(&db, "Jeffrey").unwrap();
    let input = gizai_core::model::AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() };
    let id = gizai_core::team::add_agent(&db, &s.you_id, &s.team_id, input.clone()).unwrap();
    assert_eq!(gizai_core::team::agent(&db, &id).unwrap().max_runs, 1);
    gizai_core::team::update_agent(&db, &s.you_id, &id, gizai_core::model::AgentInput { max_runs: Some(6), ..input.clone() }).unwrap();
    assert_eq!(gizai_core::team::agent(&db, &id).unwrap().max_runs, 6);
    gizai_core::team::update_agent(&db, &s.you_id, &id, input.clone()).unwrap();
    assert_eq!(gizai_core::team::agent(&db, &id).unwrap().max_runs, 6, "unchanged when not given");
    for bad in [0, 11] {
        let e = gizai_core::team::update_agent(&db, &s.you_id, &id, gizai_core::model::AgentInput { max_runs: Some(bad), ..input.clone() }).unwrap_err();
        assert!(e.to_string().contains("1 and 10"), "{e}");
    }
}

// ---- HT-21: Hersir has no tool rules of its own (GA-262's and GA-318's one rule per allowed command went with them) ----

#[test]
fn the_sentence_that_refuses_a_tool_rule_is_word_for_word_the_cards() {
    assert_eq!(team::NO_TOOL_RULES, "Hersir has no tool rules of its own. Set them in your CLI.");
}

#[test]
fn an_agent_saved_with_a_permission_mode_or_allowed_commands_from_an_older_client_saves_neither() {
    // The window's agent form sends neither since HT-21; an older client's JSON still may: the fields are unknown and left
    // out, so the agent saves, and nothing goes into the old columns (their defaults stay, unread).
    use gizai_core::model::AgentInput;
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let input: AgentInput = serde_json::from_value(serde_json::json!({"name": "Backend Agent", "roleKey": "backend",
        "permissionMode": "bypassPermissions", "allowedTools": ["Bash(*)"]})).unwrap();
    let cols = |id: &str| -> (String, String) { db.read(|c| Ok(c.query_row(
        "SELECT permission_mode, allowed_tools_json FROM agent_configs WHERE actor_id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap() };
    let id = team::add_agent(&db, &s.you_id, &s.team_id, input.clone()).unwrap();
    assert_eq!(cols(&id), ("ask".to_string(), "[]".to_string()));
    team::update_agent(&db, &s.you_id, &id, input).unwrap();
    assert_eq!(cols(&id), ("ask".to_string(), "[]".to_string()));
    let json = serde_json::to_value(team::agent(&db, &id).unwrap()).unwrap();
    assert!(json.get("permissionMode").is_none() && json.get("allowedTools").is_none(), "an agent's settings have neither: {json}");
}

// ---- GA-318 (GA-270 #3, CWE-88): a tool's or an MCP server's name starts with a letter ----

#[test]
fn a_name_that_doesnt_start_with_a_letter_is_refused() {
    for bad in ["--dangerously-skip-permissions", "-x", "--permission-mode=bypassPermissions", "_Bash(ls:*)", "9Read", "-Bash(npm test:*)"] {
        assert!(!team::starts_with_letter(bad), "{bad}");
    }
    for ok in ["Bash(npm test:*)", "Read", "mcp__otus", "a-b_c", "Z9"] {
        assert!(team::starts_with_letter(ok), "{ok}");
    }
}
