//! HT-20: at the first start after the update, once (`servers_gone::at_start`): the secrets Hersir kept for its MCP servers
//! leave the keychain, the list's settings go, and when there were servers, the chat gets one note that names them. The
//! state's keychain is one in memory here, set by the test itself: never the system's, never the QA file.
use std::sync::Arc;

use gizai_agents::secrets::MemoryKeychain;
use gizai_core::model::AgentInput;
use gizai_core::servers_gone::{KEYS, NOTE_KIND};
use gizai_core::{chat, settings, team};
use gizai_lib::AppState;
use gizai_lib::servers_gone::{Gone, at_start};
use serde_json::{Value, json};

const NOTE: &str = "Hersir no longer keeps a list of MCP servers. It had: otus, linear, notion. Add the ones you still want to your CLI, \
                    for example with claude mcp add.";

/// A state with a keychain in memory, and a Chief with Chat on when `chief`.
fn state(dir: &std::path::Path, chief: bool) -> AppState {
    let mut st = gizai_lib::test_state(dir);
    st.keychain = Arc::new(MemoryKeychain::default());
    if chief {
        let team_id = team::list(&st.db).unwrap()[0].id.clone();
        team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
            name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    }
    st
}

/// Otus (a command with a token), Linear (an address with a header) and Notion (signed in), as Hersir saved them, with
/// their secrets; the other settings of the list; the browser's entry, which stays; and secrets that aren't the list's.
fn had_before(st: &AppState) -> Vec<String> {
    settings::set(&st.db, "mcp_servers", &json!([
        {"id": "s-otus", "name": "otus", "transport": "stdio", "command": "/opt/otus/otus-mcp", "envNames": ["OTUS_TOKEN", "OTUS_ORG"]},
        {"id": "s-linear", "name": "linear", "transport": "http", "url": "https://mcp.linear.example/mcp", "headerNames": ["Authorization"]},
        {"id": "s-notion", "name": "notion", "transport": "http", "url": "https://mcp.notion.example/mcp"},
    ])).unwrap();
    settings::set(&st.db, "mcp_tools", &json!({"s-otus": ["search"]})).unwrap();
    settings::set(&st.db, "mcp_last_run", &json!({"a-1": {"otus": {"status": "connected", "at": 1}}})).unwrap();
    settings::set(&st.db, "cli_tools_seen", &json!({"a-1": {"cliId": "c-1", "tools": ["Read"], "at": 1}})).unwrap();
    settings::set(&st.db, "cli_tools_asked", &json!({"c-1": {"cliId": "c-1", "tools": ["Read"], "at": 1}})).unwrap();
    settings::set(&st.db, "mcp_browser", &json!({"version": "1.10.1", "program": ""})).unwrap();
    let secrets: Vec<String> = ["mcp/s-otus/env/OTUS_TOKEN", "mcp/s-otus/env/OTUS_ORG", "mcp/s-linear/header/Authorization", "mcp/s-notion/oauth"]
        .iter().map(|s| s.to_string()).collect();
    for (i, key) in secrets.iter().enumerate() {
        st.keychain.set(key, &format!("secret-{i}")).unwrap();
    }
    for key in ["mcp/s-gone/env/X", "cloud/refresh", "cli/c-1/env/ANTHROPIC_API_KEY"] {
        st.keychain.set(key, "not the list's").unwrap();
    }
    secrets
}

fn setting(st: &AppState, key: &str) -> Option<Value> {
    settings::get::<Value>(&st.db, key).unwrap()
}

/// Every note of Hersir's about the servers, in any chat: (thread, text, meta).
fn notes(st: &AppState) -> Vec<(String, String, Value)> {
    st.db.read(|c| {
        let mut q = c.prepare("SELECT thread_id, body_md, meta_json FROM chat_messages WHERE role='system'")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }).unwrap().into_iter().filter_map(|(t, b, m)| {
        let meta: Value = m.and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default();
        (meta["kind"] == NOTE_KIND).then(|| (t, b.unwrap_or_default(), meta))
    }).collect()
}

#[test]
fn at_start_deletes_the_secrets_puts_one_note_in_the_chiefs_chat_and_the_list_goes_once() {
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), true);
    let secrets = had_before(&st);
    let gone = at_start(&st).expect("the list was there");
    let main = gizai_lib::chat::main_chat(&st).unwrap();
    assert_eq!(gone.servers, ["otus", "linear", "notion"]);
    assert!(gone.secrets_left.is_empty(), "{gone:?}");
    for key in &secrets {
        assert_eq!(st.keychain.get(key).unwrap(), None, "{key} is still in the keychain");
    }
    for key in ["mcp/s-gone/env/X", "cloud/refresh", "cli/c-1/env/ANTHROPIC_API_KEY"] {
        assert_eq!(st.keychain.get(key).unwrap().as_deref(), Some("not the list's"), "{key} isn't one of the list's secrets");
    }
    for key in KEYS {
        assert_eq!(setting(&st, key), None, "{key} is still there");
    }
    assert_eq!(setting(&st, "mcp_browser"), Some(json!({"version": "1.10.1", "program": ""})), "the browser is Hersir's own");
    let n = notes(&st);
    assert_eq!(n.len(), 1, "{n:?}");
    assert_eq!(n[0].0, main.id, "in the chat you write in");
    assert_eq!(n[0].1, NOTE);
    assert_eq!(n[0].2["servers"], json!(["otus", "linear", "notion"]));
    assert_eq!(gone.note.as_deref(), chat::messages(&st.db, &main.id).unwrap().iter().find(|m| m.role == "system").map(|m| m.id.as_str()));
    for secret in ["secret-0", "secret-1", "secret-2", "secret-3", "/opt/otus", "mcp.linear.example"] {
        assert!(!n[0].1.contains(secret) && !n[0].2.to_string().contains(secret), "{secret} in the note");
    }

    // the next start finds nothing to do: no second note
    assert_eq!(at_start(&st), None);
    assert_eq!(notes(&st).len(), 1);
}

#[test]
fn without_servers_the_settings_go_and_no_note_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), true);
    had_before(&st);
    // the list emptied in Settings → MCP servers before the update, or entries without a name
    settings::set(&st.db, "mcp_servers", &json!([{"id": "s-x", "name": " ", "envNames": ["T"]}])).unwrap();
    st.keychain.set("mcp/s-x/env/T", "t").unwrap();
    assert_eq!(at_start(&st), Some(Gone { servers: vec![], note: None, secrets_left: vec![] }));
    assert_eq!(st.keychain.get("mcp/s-x/env/T").unwrap(), None);
    assert!(notes(&st).is_empty());
    for key in KEYS {
        assert_eq!(setting(&st, key), None, "{key}");
    }
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), true);
    settings::set(&st.db, "mcp_servers", &json!([])).unwrap();
    assert_eq!(at_start(&st), Some(Gone::default()));
    assert!(notes(&st).is_empty() && setting(&st, "mcp_servers").is_none());
}

/// No Chief yet, so no chat to put the note in: the secrets and the settings go all the same, and no chat is made.
#[test]
fn without_a_chief_the_secrets_and_settings_go_and_no_chat_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), false);
    assert!(team::chat_agent(&st.db).unwrap().is_none(), "the test state has no Chief");
    let secrets = had_before(&st);
    let gone = at_start(&st).unwrap();
    assert_eq!((gone.servers.len(), gone.note), (3, None));
    for key in &secrets {
        assert_eq!(st.keychain.get(key).unwrap(), None, "{key}");
    }
    assert!(notes(&st).is_empty());
    assert_eq!(setting(&st, "mcp_servers"), None);
    assert_eq!(at_start(&st), None);
}

/// The card: the settings mcp_servers, mcp_tools, cli_tools_seen and cli_tools_asked go. Before HT-20 every run and chat
/// turn kept cli_tools_seen and mcp_last_run, also when you never added a server, so the setting mcp_servers was never
/// written: those go at the first start too, and as there were no servers, no note comes.
#[test]
fn the_settings_every_run_kept_go_also_when_hersir_never_had_a_list_of_servers() {
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), true);
    settings::set(&st.db, "mcp_last_run", &json!({"a-1": {}})).unwrap();
    settings::set(&st.db, "cli_tools_seen", &json!({"a-1": {"cliId": "c-1", "tools": ["Read"], "at": 1}})).unwrap();
    settings::set(&st.db, "cli_tools_asked", &json!({"c-1": {"cliId": "c-1", "tools": ["Read"], "at": 1}})).unwrap();
    settings::set(&st.db, "mcp_browser", &json!({"version": "1.10.1", "program": ""})).unwrap();
    st.keychain.set("cloud/refresh", "not the list's").unwrap();
    assert_eq!(at_start(&st), Some(Gone::default()), "something went: no servers, no note, no secret left");
    let left: Vec<&str> = KEYS.into_iter().filter(|k| setting(&st, k).is_some()).collect();
    assert!(left.is_empty(), "settings Hersir no longer uses stay for good: {left:?}");
    assert!(notes(&st).is_empty());
    assert_eq!(setting(&st, "mcp_browser"), Some(json!({"version": "1.10.1", "program": ""})), "the browser is Hersir's own");
    assert_eq!(st.keychain.get("cloud/refresh").unwrap().as_deref(), Some("not the list's"), "no secret was touched");

    // the next start finds nothing to do, and no note comes then either
    assert_eq!(at_start(&st), None);
    assert!(notes(&st).is_empty());

    // only one of them left (mcp_last_run, which every run kept): it goes too
    settings::set(&st.db, "mcp_last_run", &json!({"a-2": {}})).unwrap();
    assert_eq!(at_start(&st), Some(Gone::default()));
    assert_eq!(setting(&st, "mcp_last_run"), None);
    assert_eq!(at_start(&st), None);
}

/// A new install, or a start after the clean-up: none of the settings is there, so nothing happens and nothing is written.
#[test]
fn a_start_with_none_of_the_settings_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), true);
    st.keychain.set("mcp/s-otus/env/OTUS_TOKEN", "kept").unwrap();
    assert_eq!(at_start(&st), None);
    assert!(notes(&st).is_empty());
    assert_eq!(st.keychain.get("mcp/s-otus/env/OTUS_TOKEN").unwrap().as_deref(), Some("kept"), "no list names it, so it stays");
}

/// An org's own setting of the same name (not this computer's app-wide one) is no leftover: it neither starts the clean-up
/// nor goes.
#[test]
fn an_orgs_own_setting_of_the_same_name_is_no_leftover() {
    let dir = tempfile::tempdir().unwrap();
    let st = state(dir.path(), true);
    st.db.write(None, |w| {
        w.conn().execute("INSERT INTO settings(key, org_id, value_json, updated_at) VALUES ('cli_tools_seen', 'org-1', '{}', 1)", [])?;
        Ok(())
    }).unwrap();
    assert_eq!(at_start(&st), None);
    let n: i64 = st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM settings WHERE key='cli_tools_seen' AND org_id='org-1'", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(n, 1);
}
