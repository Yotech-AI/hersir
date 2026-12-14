// GA-55: where an agent's own CLI tools are kept (Web and Built-in tools, as the agent form had them before HT-20): under
// `cli` in mcp_extra_json, off until switched on; and the built-in browser's setting (pinned, only an exact version).
// HT-20: Hersir keeps no list of MCP servers (`gizai_core::cli_tools`): the agent's MCP switches from before stay in the
// same JSON, unread, and saving the CLI tools leaves them alone.
use gizai_core::cli_tools::{self as m, BrowserEntry, CliTools};
use gizai_core::db::Db;
use gizai_core::model::AgentInput;
use gizai_core::{seed, team};

fn setup() -> (Db, String, String, String) {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let id = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    (db, s.you_id, s.team_id, id)
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// HT-21: an agent's CLI tools as saved, read apart from its settings (`team::Member` no longer has them).
fn saved_of(db: &Db, id: &str) -> m::SavedCliTools {
    m::agent_saved(db, id, &team::agent(db, id).unwrap().role_key).unwrap()
}

fn extra_json(db: &Db, id: &str) -> serde_json::Value {
    let raw: Option<String> = db.read(|c| Ok(c.query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [id], |r| r.get(0))?)).unwrap();
    serde_json::from_str(&raw.unwrap_or_else(|| "{}".into())).unwrap()
}

#[test]
fn everything_is_off_for_a_new_agent_and_when_the_json_is_unreadable() {
    let (db, _, _, id) = setup();
    let none = CliTools::default();
    assert!(!none.web_search && !none.web_fetch && !none.insecure_certs && none.fetch_domains.is_empty() && none.builtin.is_empty() && !none.web_on());
    assert!(!none.web_trusted && !none.outside_auto, "Ask for my OK until chosen");
    assert_eq!(m::agent_cli_tools(&db, &id).unwrap(), none);
    assert_eq!(saved_of(&db, &id), none);
    for raw in [None, Some(""), Some("not json"), Some(r#"{"mcp":[]}"#), Some(r#"{"cli":5}"#), Some(r#"[1,2]"#)] {
        assert_eq!(m::parse_cli_tools(raw), none, "{raw:?}");
    }
    assert!(m::agent_cli_tools(&db, "no-such-agent").is_err());
}

#[test]
fn the_web_and_built_in_switches_are_saved_cleaned_and_leave_the_mcp_switches_from_before_ht20_alone() {
    let (db, you, _, id) = setup();
    // an agent's MCP switches as saved before HT-20 (agent form → Tools): they stay in the JSON, unread
    let old_mcp = serde_json::json!([{"serverId": "s-otus", "on": true, "toolsOff": ["delete_note"]}, {"serverId": "chrome-devtools", "on": true, "toolsOff": []}]);
    let raw = serde_json::json!({"mcp": old_mcp, "screenshots": true}).to_string();
    db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![id, raw])?;
        Ok(())
    }).unwrap();

    let saved = m::set_cli_tools(&db, &you, &id, CliTools {
        web_search: true, web_fetch: true, insecure_certs: true,
        fetch_domains: strs(&[" https://Docs.rs/ ", "docs.rs", "*.laravel.com", "", "http://kade.test"]),
        builtin: strs(&["FancyNewTool", " FancyNewTool ", "AnotherTool", ""]), slash_commands: true, web_trusted: false, outside_auto: true,
    }).unwrap();
    assert_eq!(saved.fetch_domains, ["docs.rs", "*.laravel.com", "kade.test"], "lower case, no scheme or slash, each once");
    assert_eq!(saved.builtin, ["AnotherTool", "FancyNewTool"]);
    assert!(saved.slash_commands, "Slash commands and skills is saved with the rest");
    assert!(saved.outside_auto, "the Chief's Auto (Permissions, HT-20) is saved with the rest");
    assert!(saved.web_on());
    assert_eq!(m::agent_cli_tools(&db, &id).unwrap(), saved);
    assert_eq!(saved_of(&db, &id), saved);
    let json = extra_json(&db, &id);
    assert_eq!(json["mcp"], old_mcp, "the MCP switches from before HT-20 are as they were");
    assert_eq!(json["screenshots"], serde_json::json!(true), "Take screenshots too");

    // and everything off again
    assert_eq!(m::set_cli_tools(&db, &you, &id, CliTools::default()).unwrap(), CliTools::default());
    assert_eq!(saved_of(&db, &id), CliTools::default());
    assert_eq!(extra_json(&db, &id)["mcp"], old_mcp);
}

/// GA-93: Slash commands and skills is off for every agent, those saved before it existed too, and saved on its own.
#[test]
fn slash_commands_and_skills_is_off_for_existing_and_new_agents_until_switched_on() {
    let (db, you, _, id) = setup();
    assert!(!CliTools::default().slash_commands);
    assert!(!m::agent_cli_tools(&db, &id).unwrap().slash_commands, "a new agent");
    // an agent's switches as saved before GA-93: no slashCommands key
    let old = r#"{"mcp":[],"cli":{"webSearch":true,"webFetch":false,"fetchDomains":[],"insecureCerts":false,"builtin":["FancyNewTool"]}}"#;
    let parsed = m::parse_cli_tools(Some(old));
    assert!(parsed.web_search && !parsed.slash_commands, "{parsed:?}");
    db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![id, old])?;
        Ok(())
    }).unwrap();
    assert!(!m::agent_cli_tools(&db, &id).unwrap().slash_commands, "an existing agent");
    assert!(!saved_of(&db, &id).slash_commands);
    // switched on, kept with the other switches as they were; and off again
    let on = m::set_cli_tools(&db, &you, &id, CliTools { slash_commands: true, ..parsed.clone() }).unwrap();
    assert!(on.slash_commands && on.web_search && on.builtin == ["FancyNewTool"], "{on:?}");
    assert_eq!(m::agent_cli_tools(&db, &id).unwrap(), on);
    assert_eq!(m::parse_cli_tools(Some(r#"{"cli":{"slashCommands":true}}"#)), CliTools { slash_commands: true, ..Default::default() });
    assert_eq!(m::set_cli_tools(&db, &you, &id, parsed.clone()).unwrap(), parsed);
    assert!(!saved_of(&db, &id).slash_commands);
}

#[test]
fn a_domain_or_tool_name_that_cant_be_used_is_refused_and_nothing_changes() {
    let (db, you, _, id) = setup();
    let before = m::set_cli_tools(&db, &you, &id, CliTools { web_fetch: true, fetch_domains: strs(&["docs.rs"]), ..Default::default() }).unwrap();
    for bad in ["docs.rs/api", "localhost", "docs rs", "docs.rs:8080", "*.", ".docs.rs", "docs.rs.", "https://", "user@docs.rs", "docs.rs?x=1"] {
        let e = m::set_cli_tools(&db, &you, &id, CliTools { web_fetch: true, fetch_domains: strs(&[bad]), ..Default::default() }).unwrap_err().to_string();
        assert!(e.contains("isn't a domain"), "{bad}: {e}");
    }
    for bad in ["mcp__chrome-devtools", "mcp__otus__search", "Bash(npm:*)", "WebFetch(domain:docs.rs)", "bad name", &"x".repeat(65)] {
        let e = m::set_cli_tools(&db, &you, &id, CliTools { builtin: strs(&[bad]), ..Default::default() }).unwrap_err().to_string();
        assert!(e.contains("isn't the name"), "{bad}: {e}");
    }
    assert_eq!(m::agent_cli_tools(&db, &id).unwrap(), before, "nothing changed");
    assert!(m::set_cli_tools(&db, &you, "no-such-agent", CliTools::default()).is_err());
}

#[test]
fn the_built_in_browser_starts_pinned_and_reads_only_an_exact_version_as_one() {
    let (db, ..) = setup();
    let b = m::browser(&db).unwrap();
    assert_eq!(b, BrowserEntry { version: m::BROWSER_VERSION.into(), program: String::new() });
    assert_eq!(m::BROWSER_VERSION, "1.10.1");
    assert_eq!(m::BROWSER, "chrome-devtools");
    assert!(m::exact_version(&b.version));
    for ok in ["1.10.1", "1.11.0-beta.2", "10.0.0"] {
        assert!(m::exact_version(ok), "{ok}");
    }
    for bad in ["latest", "^1.10.1", "~1.10.1", "1.10", "", "next", "1.x", ">=1.0.0", "1.10.1-", "v1.10.1"] {
        assert!(!m::exact_version(bad), "{bad}");
    }
    // HT-20: the setting stays (Hersir's own browser), as it was saved before
    gizai_core::settings::set(&db, "mcp_browser", &BrowserEntry { version: "1.11.0".into(), program: "/usr/bin/chromium".into() }).unwrap();
    assert_eq!(m::browser(&db).unwrap(), BrowserEntry { version: "1.11.0".into(), program: "/usr/bin/chromium".into() });
}

// ---- GA-318 (GA-270 #3, CWE-88): a built-in tool's name starts with a letter ----

#[test]
fn a_built_in_tool_whose_name_doesnt_start_with_a_letter_is_refused_with_a_sentence_and_nothing_changes() {
    let (db, you, _, id) = setup();
    let before = m::set_cli_tools(&db, &you, &id, CliTools { builtin: strs(&["FancyNewTool"]), ..Default::default() }).unwrap();
    for bad in ["--dangerously-skip-permissions", "-x", "--permission-mode", "_Tool", "9Tool", "-"] {
        assert!(!m::valid_builtin_name(bad), "{bad}");
        let e = m::set_cli_tools(&db, &you, &id, CliTools { builtin: strs(&["AnotherTool", bad]), ..Default::default() }).unwrap_err().to_string();
        assert_eq!(e, format!("\"{bad}\" isn't the name of one of the CLI's own tools: a tool's name starts with a letter"), "{bad}");
    }
    assert_eq!(m::agent_cli_tools(&db, &id).unwrap(), before, "nothing changed");
    for ok in ["FancyNewTool", "Read", "a-b_c", "Z9"] {
        assert!(m::valid_builtin_name(ok), "{ok}");
    }
}
