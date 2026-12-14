// HT-20 QA: Hersir keeps no list of MCP servers. What it kept goes once (`servers_gone`): the setting `mcp_servers` names
// the servers and their secrets' keychain keys, `finish` puts one note in the chat when there were servers, and deletes the
// list's settings in the same write, so a second start finds nothing to do. `mcp_browser` (Hersir's own browser) stays.
use gizai_core::db::Db;
use gizai_core::model::AgentInput;
use gizai_core::servers_gone::{self as g, Had};
use gizai_core::{chat, seed, settings, team};
use serde_json::{Value, json};

const NOTE: &str = "Hersir no longer keeps a list of MCP servers. It had: otus, linear. Add the ones you still want to your CLI, for example \
                    with claude mcp add.";

/// A new install with the Chief and one chat: (db, chat's id).
fn setup() -> (Db, String) {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let thread = chat::create_thread(&db, &s.you_id, &chief, "Hello").unwrap();
    (db, thread)
}

/// Every setting the list kept, as an older Hersir saved them, with the browser's own setting next to them.
fn settings_before(db: &Db, servers: Value) {
    settings::set(db, "mcp_servers", &servers).unwrap();
    settings::set(db, "mcp_tools", &json!({"s-otus": {"tools": [{"name": "search"}]}})).unwrap();
    settings::set(db, "mcp_last_run", &json!({"agent-1": {"otus": "connected"}})).unwrap();
    settings::set(db, "cli_tools_seen", &json!({"agent-1": {"cliId": "claude-code", "tools": ["Read"], "at": 1}})).unwrap();
    settings::set(db, "cli_tools_asked", &json!({"claude-code": {"tools": ["Read"], "at": 1}})).unwrap();
    settings::set(db, "mcp_browser", &json!({"version": "1.11.0", "program": "/usr/bin/chromium"})).unwrap();
}

fn setting(db: &Db, key: &str) -> Option<Value> {
    settings::get::<Value>(db, key).unwrap()
}

fn two_servers() -> Value {
    json!([
        {"id": "s-otus", "name": "otus", "transport": "stdio", "command": "/opt/otus", "envNames": ["OTUS_TOKEN", "OTUS_ORG"]},
        {"id": "s-linear", "name": "linear", "transport": "http", "url": "https://mcp.linear.example/mcp", "headerNames": ["Authorization"]},
    ])
}

fn notes(db: &Db, thread: &str) -> Vec<chat::ChatMessage> {
    chat::messages_page(db, thread, None, None, None).unwrap().messages.into_iter()
        .filter(|m| m.meta.as_ref().and_then(|v| v.get("kind")).and_then(Value::as_str) == Some(g::NOTE_KIND)).collect()
}

#[test]
fn the_settings_that_go_are_the_lists_and_the_browser_stays() {
    assert_eq!(g::KEYS, ["mcp_servers", "mcp_tools", "mcp_last_run", "cli_tools_seen", "cli_tools_asked"]);
    assert!(!g::KEYS.contains(&"mcp_browser"));
    assert_eq!(g::NOTE_KIND, "servers_gone");
}

#[test]
fn had_reads_the_list_in_its_order_and_is_none_once_it_is_gone() {
    let (db, _) = setup();
    assert_eq!(g::had(&db).unwrap(), None, "a new install never had a list: nothing to do");
    settings::set(&db, "mcp_servers", &json!([])).unwrap();
    assert_eq!(g::had(&db).unwrap(), Some(vec![]), "an empty list is still there to remove");
    // an entry that can't be read is left out; the rest keep their order
    settings::set(&db, "mcp_servers", &json!([{"id": "s-b", "name": "beta"}, 5, "x", {"id": "s-a", "name": "alpha", "envNames": ["K"]}])).unwrap();
    let had = g::had(&db).unwrap().unwrap();
    assert_eq!(had.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["beta", "alpha"]);
    assert_eq!(had[1].env_names, ["K"]);
    // a list that isn't a list reads as none, and still goes
    settings::set(&db, "mcp_servers", &json!({"not": "a list"})).unwrap();
    assert_eq!(g::had(&db).unwrap(), Some(vec![]));
}

#[test]
fn a_servers_secrets_are_its_env_and_header_lines_and_its_sign_in_by_id() {
    let h = Had { id: "s-otus".into(), name: "otus".into(), env_names: vec!["OTUS_TOKEN".into()], header_names: vec!["Authorization".into(), "X-Org".into()] };
    assert_eq!(h.secrets(), ["mcp/s-otus/env/OTUS_TOKEN", "mcp/s-otus/header/Authorization", "mcp/s-otus/header/X-Org", "mcp/s-otus/oauth"]);
    assert_eq!(Had { id: "s-x".into(), ..Default::default() }.secrets(), ["mcp/s-x/oauth"], "a sign-in may be saved for any server");
    assert!(Had { id: "  ".into(), name: "nameless".into(), env_names: vec!["K".into()], ..Default::default() }.secrets().is_empty(),
            "nothing was saved under a server without an id");
    // never anything outside the servers' own keys
    let one = Had { id: "s-1".into(), env_names: vec!["A".into()], header_names: vec!["B".into()], ..Default::default() };
    for key in one.secrets() {
        assert!(key.starts_with("mcp/s-1/"), "{key}");
    }
}

#[test]
fn the_notes_names_are_each_server_once_in_order_without_empty_ones() {
    let had = |names: &[&str]| names.iter().map(|n| Had { name: n.to_string(), ..Default::default() }).collect::<Vec<_>>();
    assert_eq!(g::names(&had(&["otus", " linear ", "", "otus", "  "])), ["otus", "linear"]);
    assert!(g::names(&had(&["", " "])).is_empty());
    assert_eq!(g::note(&["otus".into(), "linear".into()]), NOTE);
    assert!(!g::note(&["otus".into()]).contains('`'), "plain text, as the chat shows a note");
}

#[test]
fn finish_puts_one_note_in_the_chat_and_deletes_the_lists_settings_so_it_happens_once() {
    let (db, thread) = setup();
    settings_before(&db, two_servers());
    let had = g::had(&db).unwrap().unwrap();
    let names = g::names(&had);
    assert_eq!(names, ["otus", "linear"]);

    let id = g::finish(&db, Some(&thread), &names).unwrap().expect("a note");
    let m = chat::message(&db, &id).unwrap();
    assert_eq!((m.thread_id.as_str(), m.role.as_str(), m.body_md.as_deref()), (thread.as_str(), "system", Some(NOTE)));
    assert_eq!(m.meta, Some(json!({"kind": "servers_gone", "servers": ["otus", "linear"]})));
    assert_eq!(notes(&db, &thread).len(), 1);
    for key in g::KEYS {
        assert_eq!(setting(&db, key), None, "{key} is gone");
    }
    assert_eq!(setting(&db, "mcp_browser"), Some(json!({"version": "1.11.0", "program": "/usr/bin/chromium"})), "the browser's setting stays");

    // the next start: nothing left to do, so no second note
    assert_eq!(g::had(&db).unwrap(), None);
    assert_eq!(notes(&db, &thread).len(), 1);
}

#[test]
fn without_servers_there_is_no_note_and_the_settings_still_go() {
    let (db, thread) = setup();
    settings_before(&db, json!([]));
    let names = g::names(&g::had(&db).unwrap().unwrap());
    assert!(names.is_empty());
    assert_eq!(g::finish(&db, Some(&thread), &names).unwrap(), None);
    assert!(notes(&db, &thread).is_empty(), "no note without servers");
    for key in g::KEYS {
        assert_eq!(setting(&db, key), None, "{key} is gone");
    }
    // a list whose servers have no names: no note either
    settings::set(&db, "mcp_servers", &json!([{"id": "s-1", "name": " "}])).unwrap();
    let names = g::names(&g::had(&db).unwrap().unwrap());
    assert_eq!(g::finish(&db, Some(&thread), &names).unwrap(), None);
    assert!(notes(&db, &thread).is_empty());
    assert_eq!(g::had(&db).unwrap(), None);
}

#[test]
fn without_a_chat_the_settings_go_and_no_note_is_saved() {
    let (db, thread) = setup();
    settings_before(&db, two_servers());
    assert_eq!(g::finish(&db, None, &["otus".into(), "linear".into()]).unwrap(), None);
    assert!(notes(&db, &thread).is_empty());
    assert_eq!(g::had(&db).unwrap(), None);
}

#[test]
fn an_orgs_own_setting_of_the_same_name_is_left_alone() {
    let (db, thread) = setup();
    settings_before(&db, two_servers());
    db.write(None, |w| {
        w.conn().execute("INSERT INTO settings(key, org_id, value_json, updated_at) VALUES ('mcp_servers', 'org-1', '[]', 1)", [])?;
        Ok(())
    }).unwrap();
    g::finish(&db, Some(&thread), &["otus".into()]).unwrap();
    let left: i64 = db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM settings WHERE key='mcp_servers' AND org_id='org-1'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(left, 1, "only this computer's app-wide list goes");
}

/// HT-20 round 2: `left` says whether any of the settings is still there, also without the list (every run and chat turn
/// kept `cli_tools_seen` and `mcp_last_run` before HT-20, also when you never added a server). An org's own setting of the
/// same name doesn't count, and the browser's setting isn't one of them.
#[test]
fn left_is_true_while_any_of_the_settings_is_there_and_false_once_finish_deleted_them() {
    let (db, thread) = setup();
    assert!(!g::left(&db).unwrap(), "a new install has none");
    settings::set(&db, "mcp_browser", &json!({"version": "1.11.0", "program": ""})).unwrap();
    assert!(!g::left(&db).unwrap(), "the browser is Hersir's own");
    db.write(None, |w| {
        w.conn().execute("INSERT INTO settings(key, org_id, value_json, updated_at) VALUES ('cli_tools_seen', 'org-1', '{}', 1)", [])?;
        Ok(())
    }).unwrap();
    assert!(!g::left(&db).unwrap(), "an org's own setting isn't this computer's");
    for key in g::KEYS {
        settings::set(&db, key, &json!({})).unwrap();
        assert!(g::left(&db).unwrap(), "{key} alone counts");
        assert_eq!(g::finish(&db, Some(&thread), &[]).unwrap(), None, "no names, no note");
        assert!(!g::left(&db).unwrap(), "{key} went");
    }
    assert!(notes(&db, &thread).is_empty());
    assert_eq!(setting(&db, "mcp_browser"), Some(json!({"version": "1.11.0", "program": ""})));
    let org: i64 = db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM settings WHERE org_id='org-1'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(org, 1, "the org's own setting stays");
}
