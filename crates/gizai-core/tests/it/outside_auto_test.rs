// GA-418 QA: the Chief's After the Chief uses a tool from outside Hersir: Ask for my OK (the default) or Auto, saved with
// its CLI tools as `outside_auto` (JSON `outsideAuto`, under `cli` in `mcp_extra_json`, next to `webTrusted`).
// - A new Chief and one saved before the switch existed read as Ask; Auto saves, reads back and goes back to Ask.
// - Only the Chief's switch counts (`team::outside_auto`): another agent's saved value, or none without a Chief, is Ask.
// - With Auto every chat as Hersir shows it has `outside_tool` None, in every list the window, Remote, the phone and the
//   terminal app read; `chat::outside_tool` still gives the mark, which shows again back on Ask.
use gizai_core::db::Db;
use gizai_core::mcp_servers::{self as m, CliTools};
use gizai_core::model::AgentInput;
use gizai_core::{chat, pending, seed, team};

const OTUS: &str = "mcp__otus__search";

/// The Chief (Chat on) and you: (db, you, chief, team).
fn setup() -> (Db, String, String, String) {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let id = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    (db, s.you_id, id, s.team_id)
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

fn set_auto(db: &Db, you: &str, id: &str, on: bool) -> CliTools {
    let tools = CliTools { outside_auto: on, ..team::agent(db, id).unwrap().cli_tools.tools.clone() };
    m::set_cli_tools(db, you, id, tools).unwrap()
}

#[test]
fn a_new_chief_and_one_saved_before_the_switch_read_as_ask_and_auto_saves_reads_back_and_goes_back_to_ask() {
    let (db, you, id, _) = setup();
    assert!(!CliTools::default().outside_auto, "Ask for my OK is the default");
    assert!(!team::agent(&db, &id).unwrap().cli_tools.outside_auto);
    assert!(!team::outside_auto(&db).unwrap());

    // saved before GA-418: no `outsideAuto` in the JSON, Web on Allow
    let before = r#"{"mcp":[],"cli":{"webSearch":true,"webFetch":true,"fetchDomains":[],"insecureCerts":false,"builtin":[],"slashCommands":false,
        "webTrusted":true},"screenshots":false}"#;
    raw_extra(&db, &id, before);
    let a = team::agent(&db, &id).unwrap();
    assert!(!a.cli_tools.outside_auto && a.cli_tools.web_trusted, "{:?}", a.cli_tools);
    assert!(!m::parse_cli_tools(Some(before)).outside_auto);
    assert!(!team::outside_auto(&db).unwrap());

    // Auto: saved with the rest, as `outsideAuto` next to `webTrusted`, which keeps its value
    let saved = set_auto(&db, &you, &id, true);
    assert!(saved.outside_auto && saved.web_trusted && saved.web_search);
    let x = extra(&db, &id);
    assert_eq!((&x["cli"]["outsideAuto"], &x["cli"]["webTrusted"]), (&serde_json::json!(true), &serde_json::json!(true)), "{x}");
    assert!(x["cli"].get("outside_auto").is_none(), "{x}");
    assert!(team::agent(&db, &id).unwrap().cli_tools.outside_auto);
    assert!(m::agent_cli_tools(&db, &id).unwrap().outside_auto);
    assert!(team::outside_auto(&db).unwrap());

    // back to Ask: Web's choice is as it was
    let saved = set_auto(&db, &you, &id, false);
    assert!(!saved.outside_auto && saved.web_trusted);
    assert!(!team::outside_auto(&db).unwrap());
}

#[test]
fn only_the_chiefs_switch_counts() {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    assert!(!team::outside_auto(&db).unwrap(), "no Chief: Ask");
    let backend = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    // an agent without Chat on can't have it in its form, but a value saved for it would count for nothing
    set_auto(&db, &s.you_id, &backend, true);
    assert!(!team::outside_auto(&db).unwrap(), "only the Chief's switch counts");
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    assert!(!team::outside_auto(&db).unwrap());
    set_auto(&db, &s.you_id, &chief, true);
    assert!(team::outside_auto(&db).unwrap());
}

#[test]
fn with_auto_every_chat_hersir_shows_has_no_mark_and_the_database_keeps_it_for_ask() {
    let (db, you, chief, _) = setup();
    let marked = chat::create_thread(&db, &you, &chief, "Release notes from Otus").unwrap();
    assert!(chat::mark_outside(&db, &marked, OTUS).unwrap());
    let plain = chat::create_thread(&db, &you, &chief, "Release plan").unwrap();
    chat::set_pinned(&db, &marked, true).unwrap();
    pending::keep(&db, pending::NewPending { thread_id: marked.clone(), actor_id: chief.clone(), tool: "comment_on_task".into(),
        args: serde_json::json!({"task": "KADE-1", "body_md": "Kept."}), outside_tool: OTUS.into(), ..Default::default() }).unwrap();
    // a chat the Chief starts from the marked one, marked with its tool (GA-319), waiting in the Inbox
    let (asked, _, from) = chat::start_lead_chat_from(&db, &chief, "KADE-1: export", "question", &[], "Which format?", None, Some(OTUS)).unwrap();
    assert!(from);

    // every list of chats, as Hersir shows them: (what, id, outside_tool)
    let shown = || -> Vec<(&'static str, String, Option<String>)> {
        let mut out = vec![];
        let mut add = |what: &'static str, list: Vec<chat::ChatThread>| out.extend(list.into_iter().map(|c| (what, c.id, c.outside_tool)));
        add("list", chat::list_threads(&db).unwrap());
        add("recent", chat::recent_threads(&db, 10).unwrap());
        add("pinned", chat::pinned_threads(&db).unwrap());
        add("with pending", chat::chats_with_pending(&db).unwrap());
        add("waiting", chat::waiting_lead_chats(&db).unwrap());
        add("get", [&marked, &plain, &asked].into_iter().map(|id| chat::get_thread(&db, id).unwrap()).collect());
        add("search", chat::search_threads(&db, "Release").unwrap().into_iter().map(|h| h.thread).collect());
        out
    };
    let ask = shown();
    for what in ["list", "recent", "pinned", "with pending", "waiting", "get", "search"] {
        assert!(ask.iter().any(|(w, _, tool)| *w == what && tool.as_deref() == Some(OTUS)), "{what} shows a mark on Ask: {ask:?}");
    }
    for (what, id, tool) in &ask {
        let want = (id == &marked || id == &asked).then(|| OTUS.to_string());
        assert_eq!(tool, &want, "Ask: {what} {id}");
    }

    set_auto(&db, &you, &chief, true);
    let auto = shown();
    assert_eq!(auto.len(), ask.len());
    assert!(auto.iter().all(|(_, _, tool)| tool.is_none()), "Auto: {auto:?}");
    for id in [&marked, &asked] {
        assert_eq!(chat::outside_tool(&db, id).unwrap().as_deref(), Some(OTUS), "kept in the database");
    }
    assert_eq!(chat::outside_tool(&db, &plain).unwrap(), None);
    // a chat marked during Auto keeps its first tool too
    assert!(chat::mark_outside(&db, &plain, "WebFetch").unwrap());
    assert!(!chat::mark_outside(&db, &plain, OTUS).unwrap(), "its first tool stays");
    assert_eq!(chat::get_thread(&db, &plain).unwrap().outside_tool, None);

    set_auto(&db, &you, &chief, false);
    assert_eq!(chat::get_thread(&db, &plain).unwrap().outside_tool.as_deref(), Some("WebFetch"), "back on Ask it shows");
    for (what, id, tool) in shown() {
        let want = if id == plain { Some("WebFetch".to_string()) } else { Some(OTUS.to_string()) };
        assert_eq!(tool, want, "Ask again: {what} {id}");
    }
}
