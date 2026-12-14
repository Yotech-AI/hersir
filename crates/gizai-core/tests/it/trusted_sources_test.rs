// GA-271: After the Chief uses it, Ask for my OK (the default) or Allow, for Web (`web_trusted`, JSON `webTrusted`), saved
// with the other CLI tools (`set_cli_tools`); data saved before has no such field, so it reads as Ask.
// HT-20: Hersir keeps no list of MCP servers, so no server (nor the browser) has a choice of its own any more: their
// switches from before stay in the JSON, unread, and saving the CLI tools leaves them alone.
use gizai_core::cli_tools::{self as m, CliTools};
use gizai_core::db::Db;
use gizai_core::model::AgentInput;
use gizai_core::{seed, team};

/// The Chief (Chat on) and you: (db, you, chief).
fn setup() -> (Db, String, String) {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let id = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    (db, s.you_id, id)
}

fn raw_extra(db: &Db, id: &str, json: &str) {
    db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![id, json])?;
        Ok(())
    }).unwrap();
}

fn extra(db: &Db, id: &str) -> serde_json::Value {
    let raw: String = db.read(|c| Ok(c.query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [id], |r| r.get(0))?)).unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[test]
fn a_new_agent_and_one_saved_before_this_choice_read_as_ask_for_web() {
    let (db, _, id) = setup();
    assert!(!CliTools::default().web_trusted, "Ask for my OK is the default");
    assert!(!m::agent_cli_tools(&db, &id).unwrap().web_trusted);

    // saved before GA-271: no `webTrusted` in the JSON, Otus, the browser and Web all on
    let before = r#"{"mcp":[{"serverId":"s-otus","on":true,"toolsOff":["delete_note"]},{"serverId":"chrome-devtools","on":true,"toolsOff":[]}],
        "cli":{"webSearch":true,"webFetch":true,"fetchDomains":["docs.rs"],"insecureCerts":false,"builtin":[],"slashCommands":false},"screenshots":false}"#;
    raw_extra(&db, &id, before);
    let a = m::agent_cli_tools(&db, &id).unwrap();
    assert!(a.web_search && a.web_fetch && !a.web_trusted, "{:?}", a);
    assert!(!m::parse_cli_tools(Some(before)).web_trusted);
}

#[test]
fn allow_for_web_saves_reads_back_and_ask_again_removes_it_leaving_the_mcp_switches_from_before_alone() {
    let (db, you, id) = setup();
    // switches saved before HT-20, a server on Allow among them
    let old_mcp = serde_json::json!([{"serverId": "s-otus", "on": true, "toolsOff": [], "trusted": true}]);
    raw_extra(&db, &id, &serde_json::json!({"mcp": old_mcp}).to_string());

    let web = m::set_cli_tools(&db, &you, &id, CliTools { web_search: true, web_trusted: true, ..Default::default() }).unwrap();
    assert!(web.web_trusted);
    // read back as the app reads it (HT-21: cli_tools::agent_cli_tools, as team::Member no longer has them; after a restart too), with the JSON names the UI uses
    let a = m::agent_cli_tools(&db, &id).unwrap();
    assert!(a.web_trusted && a.web_search);
    let x = extra(&db, &id);
    assert_eq!(x["cli"]["webTrusted"], true, "{x}");
    assert!(x["cli"].get("web_trusted").is_none(), "{x}");
    assert_eq!(x["mcp"], old_mcp, "the MCP switches from before stay as they were: {x}");

    // Ask again
    m::set_cli_tools(&db, &you, &id, CliTools { web_search: true, ..Default::default() }).unwrap();
    let a = m::agent_cli_tools(&db, &id).unwrap();
    assert!(!a.web_trusted, "Web is on Ask again");
    assert_eq!(extra(&db, &id)["mcp"], old_mcp);
}
