// GA-418 QA: the Chief's After the Chief uses a tool from outside Hersir: Ask for my OK (the default) or Auto, saved with
// its CLI tools as `outside_auto` (JSON `outsideAuto`, under `cli` in `mcp_extra_json`, next to `webTrusted`).
// - A new Chief and one saved before the switch existed read as Ask; Auto saves, reads back and goes back to Ask.
// - Only the Chief's switch counts (`team::outside_auto`): another agent's saved value, or none without a Chief, is Ask.
// - HT-18: a tool from outside Hersir counts per answer, so no chat as Hersir shows it carries a mark, on Ask or Auto, in
//   every list the window, Remote and the phone read; the column `chat_threads.outside_tool` stays, unread (A8).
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
fn ht18_no_chat_hersir_shows_carries_a_mark_on_ask_or_auto_and_the_column_stays_unread() {
    let (db, you, chief, _) = setup();
    let marked = chat::create_thread(&db, &you, &chief, "Release notes from Otus").unwrap();
    // a mark a build before HT-18 left in the column, which stays (A8) and is read no more
    db.write(None, |w| {
        w.conn().execute("UPDATE chat_threads SET outside_tool=?2 WHERE id=?1", rusqlite::params![marked, OTUS])?;
        Ok(())
    }).unwrap();
    let plain = chat::create_thread(&db, &you, &chief, "Release plan").unwrap();
    pending::keep(&db, pending::NewPending { thread_id: marked.clone(), actor_id: chief.clone(), tool: "comment_on_task".into(),
        args: serde_json::json!({"task": "KADE-1", "body_md": "Kept."}), outside_tool: OTUS.into(), ..Default::default() }).unwrap();
    // a chat the Chief starts, waiting (GA-319's mark from the chat it asked from went with HT-18)
    let (asked, new) = chat::start_lead_chat(&db, &chief, "KADE-1: export", "question", &[], "Which format?", None).unwrap();
    assert!(new);

    // every list of chats, as Hersir shows them: (what, id, the chat as the window, Remote and the phone get it)
    let shown = || -> Vec<(&'static str, String, serde_json::Value)> {
        let mut out = vec![];
        let mut add = |what: &'static str, list: Vec<chat::ChatThread>| {
            out.extend(list.into_iter().map(|c| (what, c.id.clone(), serde_json::to_value(&c).unwrap())))
        };
        add("list", chat::list_threads(&db).unwrap());
        add("recent", chat::recent_threads(&db, 10).unwrap());
        add("with pending", chat::chats_with_pending(&db).unwrap());
        add("waiting", chat::waiting_lead_chats(&db).unwrap());
        add("get", [&marked, &plain, &asked].into_iter().map(|id| chat::get_thread(&db, id).unwrap()).collect());
        add("search", chat::search_threads(&db, "Release").unwrap().into_iter().map(|h| h.thread).collect());
        out
    };
    for auto in [false, true, false] {
        set_auto(&db, &you, &chief, auto);
        let all = shown();
        for what in ["list", "recent", "with pending", "waiting", "get", "search"] {
            assert!(all.iter().any(|(w, _, _)| *w == what), "auto {auto}: {what} lists a chat: {all:?}");
        }
        for (what, id, c) in &all {
            assert!(c.get("outsideTool").is_none() && c.get("outside_tool").is_none(), "auto {auto}: {what} {id} carries no mark: {c}");
        }
        assert!(all.iter().any(|(_, id, _)| id == &marked), "the chat with a mark in the column still reads");
    }
    let column = |id: &str| -> Option<String> {
        db.read(|c| Ok(c.query_row("SELECT outside_tool FROM chat_threads WHERE id=?1", [id], |r| r.get(0))?)).unwrap()
    };
    assert_eq!((column(&marked).as_deref(), column(&plain), column(&asked)), (Some(OTUS), None, None), "the column keeps what it had");
}
