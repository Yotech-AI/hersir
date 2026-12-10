// Linux and macOS only: a Python script stands in for Claude Code and Codex in a pseudo-terminal.
#![cfg(unix)]
//! GA-431 QA: several sessions of the Chief in the terminal at once (`hersir chief <name>`), each with its own chat, end to
//! end. GA-408's harness (`ga408_chief_terminal_hook_test`) stands in for Claude Code and Codex: a fake CLI in a real
//! Hersir terminal, which runs Hersir's real hook and status line from `--settings` and calls Hersir's tools through the
//! real `hersir-mcp` shim.
//!
//! - `chief_terminal_open`, `chief_terminal_thread` and `chief_terminal_list` through `LOCAL`, as the terminal app calls
//!   them, answer C2's JSON with `name`; the default is `name: null`, `""` and missing too.
//! - A named session: its own terminal (`Chief · DSO`), chat (`Chief in the terminal · DSO`, marked, with its note, kept
//!   in `chief_terminal_chats` by its name in lower case), session, key and MCP config; `dso` is the session `DSO` made.
//! - Per session: opening it again answers it (`resumed`); `fresh` or another CLI for it is refused and leaves the others
//!   as they were; after it ends, it continues its own session.
//! - A call with one session's key acts in that session's chat (kept calls wait there, its usage counts in that chat's
//!   run); the GA-408 hook marks and asks only in the session it was asked from.
//! - Ending one revokes only its key and removes only its MCP config; Hersir quitting ends every one.
//! - Names: `DSO`, `yo-2`, `a.b_c` and 24 characters are names; 25 characters, `DSO login`, `start`, `Stop` … are not.
//! - GA-439: the default and a named session, new and continued, each get Hersir's one `--settings` with `disableAgentView`,
//!   and nothing is written in Claude Code's own settings files.
//! - Nine at most; on Codex one at a time; the named session's system prompt; the named chat refuses a message with its
//!   name; a Remote device gets `host_only` for `chief_terminal_list`.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use gizai_core::model::ProjectInput;
use gizai_core::{chat, projects, tokens};
use gizai_lib::chief_terminal::{self, ChiefThread, Opened};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::{AppState, chat as app_chat, pending, terminal};
use serde_json::{Value, json};

use super::ga407_chief_terminal_test::assert_hersirs_settings_only;
use super::ga408_chief_terminal_hook_test::{CLAUDE, CODEX, T, after, create, kept, note, ran, reason, setup, status_input, until};

const BAD_NAME: &str = "A session's name is 1 to 24 letters, digits, -, _ or ., and not open, resume, start, stop or new.";
const NINE_RUN: &str = "Nine sessions of the Chief run already: end one first.";
const ALREADY_ON_CLAUDE: &str = "The Chief already runs in a terminal on Claude Code (test): end that session first.";

/// `chief_terminal_open` for the session `name` (None: the default), off the async runtime as the command runs it.
async fn open(t: &T, name: Option<&str>, runs_on: Option<&str>, fresh: bool) -> Result<Opened, String> {
    let (st, r, n) = (t.st.clone(), runs_on.map(String::from), name.map(String::from));
    tokio::task::spawn_blocking(move || chief_terminal::open_named(&st, 120, 40, r.as_deref(), fresh, n.as_deref())).await.unwrap()
}

fn thread(t: &T, name: Option<&str>) -> ChiefThread {
    chief_terminal::thread_named(&t.st, name).unwrap()
}

/// The names of the sessions that run, as `chief_terminal_list` lists them.
fn running(t: &T) -> Vec<Option<String>> {
    chief_terminal::list(&t.st).into_iter().map(|s| s.name).collect()
}

/// Waits until Hersir has ended the session `name`.
async fn ended(t: &T, name: Option<&str>) {
    until(&format!("the session {name:?} ended"), || thread(t, name).terminal_id.is_none().then_some(())).await;
}

/// Types exit in the terminal `id` of the session `name`; waits until Hersir has ended it.
async fn exit(t: &T, id: &str, name: Option<&str>) {
    t.st.terminals.input(id, "exit\r", false).unwrap();
    ended(t, name).await;
}

/// How many times the fake CLI started.
fn starts(t: &T) -> usize {
    t.records().iter().filter(|r| r["start"] == true).count()
}

/// Claude Code's MCP config (`--mcp-config`) and the key in it.
fn claude_key(start: &Value) -> (PathBuf, String) {
    let config = PathBuf::from(after(&start["argv"], "--mcp-config").expect("--mcp-config"));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    (config, v["mcpServers"]["hersir"]["env"]["HERSIR_TOKEN"].as_str().unwrap().to_string())
}

fn prompt(start: &Value) -> String {
    after(&start["argv"], "--append-system-prompt").expect("--append-system-prompt")
}

/// The name `terminal_list` shows for the terminal `id`.
fn terminal_name(t: &T, id: &str) -> String {
    t.st.terminals.list().into_iter().find(|x| x.id == id).map(|x| x.name).unwrap_or_else(|| panic!("{id} not in terminal_list"))
}

/// The chats of the named sessions, as Hersir keeps them (`chief_terminal_chats`).
fn named_chats(t: &T) -> BTreeMap<String, String> {
    gizai_core::settings::get(&t.st.db, chat::TERMINAL_CHATS).unwrap().unwrap_or_default()
}

/// What the chat runs of `thread` cost, and how many there are.
fn chat_runs(t: &T, thread: &str) -> (i64, i64) {
    t.st.db.read(|c| Ok(c.query_row("SELECT count(*), COALESCE(sum(cost_usd_micros), 0) FROM runs WHERE chat_thread_id = ?1",
                                    [thread], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap()
}

// ---- the terminal app's calls (LOCAL) and a device's ----

struct Mock {
    _app: tauri::App<tauri::test::MockRuntime>,
    terminal: dispatch::TerminalHandler,
    device: gizai_lib::remote::Handler,
}

fn mock(st: &AppState) -> Mock {
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let terminal = dispatch::terminal_handler(dispatch::terminal_runner(app.handle().clone()));
    let device = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    Mock { _app: app, terminal, device }
}

/// The terminal app's call, as Hersir runs it for its connection (off the async runtime).
fn local(m: &Mock, st: &AppState, cmd: &str, args: Value) -> Result<Value, (String, String)> {
    let (handler, st, cmd) = (m.terminal.clone(), st.clone(), cmd.to_string());
    std::thread::spawn(move || handler(&st, &cmd, &args)).join().unwrap()
}

fn opening(name: Value) -> Value {
    json!({"cols": 120, "rows": 40, "runsOn": null, "fresh": false, "name": name})
}

#[tokio::test(flavor = "multi_thread")]
async fn dso_opens_beside_the_default_in_a_terminal_and_chat_of_its_own_and_dso_in_any_case_answers_that_one() {
    let t = setup().await;
    let m = mock(&t.st);
    // the default, without name, as today
    let def = local(&m, &t.st, "chief_terminal_open", json!({"cols": 120, "rows": 40, "runsOn": null, "fresh": false})).unwrap();
    let (def_id, def_thread) = (def["id"].as_str().unwrap().to_string(), def["threadId"].as_str().unwrap().to_string());
    assert_eq!(def, json!({"id": def_id, "threadId": def_thread, "runsOn": CLAUDE, "resumed": false, "name": null}));
    t.started(1).await;

    // DSO while the default runs: a second terminal, in a new chat
    let dso = local(&m, &t.st, "chief_terminal_open", opening(json!("DSO"))).unwrap();
    let (dso_id, dso_thread) = (dso["id"].as_str().unwrap().to_string(), dso["threadId"].as_str().unwrap().to_string());
    assert_eq!(dso, json!({"id": dso_id, "threadId": dso_thread, "runsOn": CLAUDE, "resumed": false, "name": "DSO"}));
    t.started(2).await;
    assert_ne!(dso_id, def_id);
    assert_ne!(dso_thread, def_thread);
    assert_eq!(terminal_name(&t, &def_id), "Chief");
    assert_eq!(terminal_name(&t, &dso_id), "Chief · DSO");
    let listed = local(&m, &t.st, "terminal_list", json!({})).unwrap();
    let mut shown: Vec<&str> = listed.as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
    shown.sort();
    assert_eq!(shown, ["Chief", "Chief · DSO"]);

    // its chat: titled with its name, on the Chat page, marked and noted as the default's, kept by its name in lower case
    assert_eq!(chat::get_thread(&t.st.db, &def_thread).unwrap().title, "Chief in the terminal");
    assert_eq!(chat::get_thread(&t.st.db, &dso_thread).unwrap().title, "Chief in the terminal · DSO");
    for th in [&def_thread, &dso_thread] {
        let c = chat::list_threads(&t.st.db).unwrap().into_iter().find(|c| &c.id == th).expect("on the Chat page");
        assert_eq!(c.outside_tool.as_deref(), Some(chief_terminal::TERMINAL_TOOLS), "marked from the start: {th}");
        let notes = chat::messages(&t.st.db, th).unwrap().iter().filter(|m| m.body_md.as_deref() == Some(chief_terminal::NOTE)).count();
        assert_eq!(notes, 1, "its one note: {th}");
        assert!(chief_terminal::is_its_chat(&t.st, th) && chief_terminal::approves_each(&t.st, th));
    }
    assert_eq!(named_chats(&t), BTreeMap::from([("dso".to_string(), dso_thread.clone())]));
    assert_eq!(chat::terminal_thread_id(&t.st.db).unwrap().as_deref(), Some(def_thread.as_str()), "the default keeps its own");

    // dso while DSO runs: that terminal, spelled as it was first
    let again = local(&m, &t.st, "chief_terminal_open", opening(json!("dso"))).unwrap();
    assert_eq!(again, json!({"id": dso_id, "threadId": dso_thread, "runsOn": CLAUDE, "resumed": true, "name": "DSO"}));
    // and the default again: that one
    let def_again = local(&m, &t.st, "chief_terminal_open", opening(json!(""))).unwrap();
    assert_eq!(def_again, json!({"id": def_id, "threadId": def_thread, "runsOn": CLAUDE, "resumed": true, "name": null}));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(starts(&t), 2, "nothing else started");

    // chief_terminal_thread by name: that session's chat, terminal and CLI
    assert_eq!(local(&m, &t.st, "chief_terminal_thread", json!({"name": "dso"})).unwrap(),
               json!({"threadId": dso_thread, "terminalId": dso_id, "runsOn": CLAUDE, "name": "DSO"}));
    for args in [json!({}), json!({"name": null}), json!({"name": ""})] {
        assert_eq!(local(&m, &t.st, "chief_terminal_thread", args.clone()).unwrap(),
                   json!({"threadId": def_thread, "terminalId": def_id, "runsOn": CLAUDE, "name": null}), "{args}");
    }
    // chief_terminal_list: the two that run
    assert_eq!(local(&m, &t.st, "chief_terminal_list", json!({})).unwrap(), json!([
        {"name": null, "threadId": def_thread, "terminalId": def_id, "runsOn": CLAUDE},
        {"name": "DSO", "threadId": dso_thread, "terminalId": dso_id, "runsOn": CLAUDE},
    ]));
}

#[tokio::test(flavor = "multi_thread")]
async fn chief_terminal_list_lists_the_default_first_then_as_opened_and_not_the_ones_that_ended() {
    let t = setup().await;
    let m = mock(&t.st);
    assert_eq!(local(&m, &t.st, "chief_terminal_list", json!({})).unwrap(), json!([]), "none runs yet");
    let mut opened = vec![];
    for (i, name) in [Some("yo-2"), Some("DSO"), None, Some("a.b_c")].into_iter().enumerate() {
        let o = open(&t, name, None, false).await.unwrap();
        assert_eq!((o.name.as_deref(), o.resumed), (name, false));
        t.started(i + 1).await;
        opened.push(o);
    }
    let names = |v: &Value| v.as_array().unwrap().iter().map(|s| s["name"].clone()).collect::<Vec<_>>();
    let listed = local(&m, &t.st, "chief_terminal_list", json!({})).unwrap();
    assert_eq!(names(&listed), [Value::Null, json!("yo-2"), json!("DSO"), json!("a.b_c")]);
    for (s, o) in listed.as_array().unwrap().iter().zip([&opened[2], &opened[0], &opened[1], &opened[3]]) {
        assert_eq!(s, &json!({"name": o.name, "threadId": o.thread_id, "terminalId": o.id, "runsOn": CLAUDE}));
    }
    for o in &opened {
        let want = o.name.as_ref().map(|n| format!("Chief · {n}")).unwrap_or_else(|| "Chief".into());
        assert_eq!(terminal_name(&t, &o.id), want);
    }

    // DSO is closed, yo-2's CLI exits: neither is listed, the others run on
    local(&m, &t.st, "terminal_close", json!({"id": opened[1].id})).unwrap();
    ended(&t, Some("DSO")).await;
    assert_eq!(names(&local(&m, &t.st, "chief_terminal_list", json!({})).unwrap()), [Value::Null, json!("yo-2"), json!("a.b_c")]);
    exit(&t, &opened[0].id, Some("yo-2")).await;
    assert_eq!(running(&t), [None, Some("a.b_c".to_string())]);
    assert_eq!(thread(&t, Some("a.b_c")).terminal_id.as_deref(), Some(opened[3].id.as_str()));
    assert_eq!(thread(&t, None).terminal_id.as_deref(), Some(opened[2].id.as_str()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_isnt_valid_is_refused_with_c2s_sentence_and_an_empty_one_opens_the_default() {
    let t = setup().await;
    let m = mock(&t.st);
    assert_eq!(chief_terminal::BAD_NAME, BAD_NAME);
    let long = "abcdefghijklmnopqrstuvwxy";
    assert_eq!(long.chars().count(), 25);
    for bad in [long, "DSO login", "start", "Stop", "open", "RESUME", "New", "dso/x", "dso!", " DSO"] {
        assert_eq!(open(&t, Some(bad), None, false).await.unwrap_err(), BAD_NAME, "{bad:?}");
        assert_eq!(chief_terminal::thread_named(&t.st, Some(bad)).unwrap_err(), BAD_NAME, "{bad:?}");
    }
    for (cmd, args) in [("chief_terminal_open", opening(json!("Stop"))), ("chief_terminal_thread", json!({"name": "DSO login"}))] {
        assert_eq!(local(&m, &t.st, cmd, args).unwrap_err().0, BAD_NAME, "{cmd}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(starts(&t), 0, "nothing started");
    assert!(t.st.terminals.list().is_empty());
    assert!(named_chats(&t).is_empty(), "no chat made");

    // 24 characters, DSO, yo-2 and a.b_c are names
    let max = "abcdefghijklmnopqrstuvwx";
    for (i, name) in [max, "DSO", "yo-2", "a.b_c"].into_iter().enumerate() {
        let o = open(&t, Some(name), None, false).await.unwrap();
        assert_eq!(o.name.as_deref(), Some(name));
        t.started(i + 1).await;
    }
    // an empty name opens the default: its chat, its terminal named Chief, name null
    let def = open(&t, Some(""), None, false).await.unwrap();
    assert_eq!((def.name.as_deref(), def.resumed), (None, false));
    t.started(5).await;
    assert_eq!(chat::get_thread(&t.st.db, &def.thread_id).unwrap().title, "Chief in the terminal");
    assert_eq!(terminal_name(&t, &def.id), "Chief");
    assert_eq!(open(&t, None, None, false).await.unwrap(), Opened { resumed: true, ..def.clone() });
    assert_eq!(local(&m, &t.st, "chief_terminal_open", opening(Value::Null)).unwrap()["id"], def.id.as_str());
}

#[tokio::test(flavor = "multi_thread")]
async fn fresh_or_another_cli_for_dso_while_it_runs_is_refused_and_leaves_the_default_as_it_was() {
    let t = setup().await;
    let def = open(&t, None, None, false).await.unwrap();
    let s1 = t.started(1).await;
    let (def_config, def_key) = claude_key(&s1);
    let dso = open(&t, Some("DSO"), None, false).await.unwrap();
    let s2 = t.started(2).await;
    let before = chat::get_thread(&t.st.db, &def.thread_id).unwrap().session_id;

    assert_eq!(chief_terminal::already_runs(CLAUDE), ALREADY_ON_CLAUDE);
    assert_eq!(open(&t, Some("DSO"), None, true).await.unwrap_err(), ALREADY_ON_CLAUDE);
    assert_eq!(open(&t, Some("dso"), Some(CODEX), false).await.unwrap_err(), ALREADY_ON_CLAUDE);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(starts(&t), 2, "nothing started");

    // the default as it was: its terminal, chat, session, key and MCP config
    assert_eq!(thread(&t, None), ChiefThread { thread_id: def.thread_id.clone(), terminal_id: Some(def.id.clone()), runs_on: Some(CLAUDE.into()), name: None });
    assert_eq!(chat::get_thread(&t.st.db, &def.thread_id).unwrap().session_id, before);
    assert!(def_config.is_file());
    assert!(tokens::verify(&t.st.db, &def_key).unwrap().is_some());
    assert!(ran(&t.direct(&def.id, "list_tasks", json!({})).await), "its key still works");
    assert_eq!(open(&t, None, None, false).await.unwrap(), Opened { resumed: true, ..def.clone() });
    // and DSO as it was
    let (dso_config, dso_key) = claude_key(&s2);
    assert!(dso_config.is_file() && tokens::verify(&t.st.db, &dso_key).unwrap().is_some());
    assert_eq!(open(&t, Some("DSO"), Some(CLAUDE), false).await.unwrap(), Opened { resumed: true, ..dso.clone() });
    assert_eq!(running(&t), [None, Some("DSO".to_string())]);
    // the default's own: fresh is refused for it too, and DSO runs on
    assert_eq!(open(&t, None, None, true).await.unwrap_err(), ALREADY_ON_CLAUDE);
    assert_eq!(thread(&t, Some("DSO")).terminal_id.as_deref(), Some(dso.id.as_str()));
}

#[tokio::test(flavor = "multi_thread")]
async fn after_dso_ends_opening_it_again_continues_its_own_session_not_the_defaults() {
    let t = setup().await;
    let def = open(&t, None, None, false).await.unwrap();
    let a = t.started(1).await["session"].as_str().unwrap().to_string();
    assert_eq!(t.send(&def.id, "save").await["saved"], a.as_str());
    let dso = open(&t, Some("DSO"), None, false).await.unwrap();
    let b = t.started(2).await["session"].as_str().unwrap().to_string();
    assert_ne!(a, b, "a session of its own");
    assert_eq!(t.send(&dso.id, "save").await["saved"], b.as_str());
    assert_eq!(chat::get_thread(&t.st.db, &def.thread_id).unwrap().session_id.as_deref(), Some(a.as_str()));
    assert_eq!(chat::get_thread(&t.st.db, &dso.thread_id).unwrap().session_id.as_deref(), Some(b.as_str()));

    exit(&t, &dso.id, Some("DSO")).await;
    assert_eq!(thread(&t, None).terminal_id.as_deref(), Some(def.id.as_str()), "the default runs on");
    // opened again (as dso): its own chat and session
    let dso2 = open(&t, Some("dso"), None, false).await.unwrap();
    assert_eq!((dso2.resumed, dso2.name.as_deref(), dso2.thread_id.as_str()), (false, Some("DSO"), dso.thread_id.as_str()));
    assert_ne!(dso2.id, dso.id);
    assert_eq!(terminal_name(&t, &dso2.id), "Chief · DSO");
    let s3 = t.started(3).await;
    assert_eq!(after(&s3["argv"], "--resume").as_deref(), Some(b.as_str()));
    assert!(after(&s3["argv"], "--session-id").is_none());

    // the default, ended and opened again, continues its own
    exit(&t, &def.id, None).await;
    open(&t, None, None, false).await.unwrap();
    let s4 = t.started(4).await;
    assert_eq!(after(&s4["argv"], "--resume").as_deref(), Some(a.as_str()));
}

/// GA-439: `←` on an empty prompt and `/bg` would move a session to Claude Code's background service, away from Hersir's tools:
/// every session of the Chief on Claude Code has its agent view off, through `--settings` only.
#[tokio::test(flavor = "multi_thread")]
async fn ga439_the_default_and_a_named_session_new_and_continued_have_claude_codes_agent_view_off() {
    let t = setup().await;
    let mut n = 0;
    for name in [None, Some("DSO")] {
        let mut session = String::new();
        for continued in [false, true] {
            let o = open(&t, name, None, false).await.unwrap();
            n += 1;
            let s = t.started(n).await;
            let what = format!("{name:?}, continued: {continued}");
            let args: Vec<String> = serde_json::from_value(s["argv"].clone()).unwrap();
            assert_eq!(args.iter().any(|a| a == "--resume"), continued, "{what}: {args:?}");
            assert_eq!(args.iter().filter(|a| a.starts_with("--settings")).count(), 1, "{what}: {args:?}");
            assert_hersirs_settings_only(&after(&s["argv"], "--settings").expect("--settings"));
            if continued {
                assert_eq!(after(&s["argv"], "--resume").as_deref(), Some(session.as_str()), "{what}");
            } else {
                session = s["session"].as_str().unwrap().to_string();
                assert_eq!(t.send(&o.id, "save").await["saved"], session.as_str(), "{what}");
            }
            exit(&t, &o.id, name).await;
        }
    }
    // Claude Code's own settings files stay as they were: in the account's folder, and in the folder the Chief runs in
    let (account, lead) = (t.dir.path().join("claude-account"), t.st.data_dir.join("lead"));
    for p in [account.join(".claude.json"), account.join("settings.json"), account.join("settings.local.json"), lead.join(".claude")] {
        assert!(!p.exists(), "{}", p.display());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_two_claude_code_sessions_each_keys_calls_wait_in_its_own_chat_and_its_usage_counts_in_its_own_chats_run() {
    let t = setup().await;
    let def = open(&t, None, None, false).await.unwrap();
    t.started(1).await;
    let dso = open(&t, Some("DSO"), None, false).await.unwrap();
    t.started(2).await;

    // a call the hook didn't ask about waits for Approve in its own session's chat, with chat-changed
    t.notes.lock().unwrap().clear();
    let a = t.direct(&dso.id, "create_task", create("From DSO")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.waiting(&dso.thread_id), [("create_task".to_string(), chief_terminal::TERMINAL_TOOLS.to_string())]);
    assert!(t.waiting(&def.thread_id).is_empty(), "nothing waits in the default's chat");
    assert!(t.notes.lock().unwrap().iter().any(|n| n == "chat-changed"), "with chat-changed (C2)");
    let a = t.direct(&def.id, "create_task", create("From the default")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.waiting(&def.thread_id).len(), 1);
    assert_eq!(t.waiting(&dso.thread_id).len(), 1);
    // approving DSO's runs DSO's call
    let w = pending::list(&t.st, &dso.thread_id).unwrap();
    pending::approve(&t.st, &w[0].action.id).await.unwrap();
    assert_eq!((t.titled("From DSO"), t.titled("From the default")), (1, 0));

    // usage: each status line counts in its own chat's run
    assert_eq!((chat_runs(&t, &dso.thread_id), chat_runs(&t, &def.thread_id)), ((0, 0), (0, 0)));
    t.send(&dso.id, &format!("status {}", status_input(0.5))).await;
    t.send(&def.id, &format!("status {}", status_input(0.25))).await;
    until("each session's usage in its own chat", || {
        (chat_runs(&t, &dso.thread_id) == (1, 500_000) && chat_runs(&t, &def.thread_id) == (1, 250_000)).then_some(())
    }).await;
    // DSO ends: counted once more in its own chat's run, the default's stays
    t.send(&dso.id, &format!("status {}", status_input(0.75))).await;
    exit(&t, &dso.id, Some("DSO")).await;
    until("DSO counted as it ended", || (chat_runs(&t, &dso.thread_id) == (1, 750_000)).then_some(())).await;
    assert_eq!(chat_runs(&t, &def.thread_id), (1, 250_000));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_ga408_hook_marks_and_asks_only_in_the_session_it_was_asked_from() {
    let t = setup().await;
    let def = open(&t, None, None, false).await.unwrap();
    t.started(1).await;
    let dso = open(&t, Some("DSO"), None, false).await.unwrap();
    t.started(2).await;

    // WebFetch in DSO: DSO's chat gets the note, the default's none
    let u = t.using(&dso.id, true, "WebFetch", json!({"url": "https://example.com"})).await;
    assert_eq!(u.decision, None);
    assert_eq!(t.outside_notes(&dso.thread_id), [note("fetching a web page")]);
    assert!(t.outside_notes(&def.thread_id).is_empty(), "{:?}", t.outside_notes(&def.thread_id));
    // DSO's next acting call asks; the default's runs at once
    let u = t.using(&dso.id, false, "mcp__hersir__create_task", create("Asked in DSO")).await;
    assert_eq!((u.decision.as_deref(), u.reason), (Some("ask"), Some(reason("fetching a web page"))));
    assert_eq!(t.titled("Asked in DSO"), 0);
    let u = t.using(&def.id, true, "mcp__hersir__create_task", create("At once in the default")).await;
    assert_eq!(u.decision, None, "the default's session isn't marked");
    assert!(ran(&u.answer), "{}", u.answer);
    // the call DSO's hook asked about doesn't run from the default's session: it waits in the default's chat
    let a = t.direct(&def.id, "create_task", create("Asked in DSO")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.titled("Asked in DSO"), 0);
    assert_eq!(t.waiting(&def.thread_id).len(), 1);
    assert!(t.waiting(&dso.thread_id).is_empty());

    // Bash in the default marks the default, with its own tool; DSO keeps its own
    t.using(&def.id, true, "Bash", json!({"command": "ls"})).await;
    assert_eq!(t.outside_notes(&def.thread_id), [note("Bash")]);
    assert_eq!(t.outside_notes(&dso.thread_id), [note("fetching a web page")]);
    assert_eq!(t.using(&def.id, false, "mcp__hersir__create_task", create("x")).await.reason, Some(reason("Bash")));
    assert_eq!(t.using(&dso.id, false, "mcp__hersir__create_task", create("y")).await.reason, Some(reason("fetching a web page")));
}

#[tokio::test(flavor = "multi_thread")]
async fn ending_one_session_revokes_only_its_key_and_removes_only_its_mcp_config() {
    let t = setup().await;
    let def = open(&t, None, None, false).await.unwrap();
    let (def_config, def_key) = claude_key(&t.started(1).await);
    let dso = open(&t, Some("DSO"), None, false).await.unwrap();
    let (dso_config, dso_key) = claude_key(&t.started(2).await);
    assert_ne!(def_config, dso_config);
    assert_ne!(def_key, dso_key);
    for (c, k) in [(&def_config, &def_key), (&dso_config, &dso_key)] {
        assert!(c.is_file() && tokens::verify(&t.st.db, k).unwrap().is_some());
    }

    t.st.terminals.close(&dso.id).unwrap();
    ended(&t, Some("DSO")).await;
    assert!(!dso_config.exists(), "DSO's MCP config is gone");
    assert!(tokens::verify(&t.st.db, &dso_key).unwrap().is_none(), "DSO's key is revoked");
    assert!(def_config.is_file(), "the default's MCP config stays");
    assert!(tokens::verify(&t.st.db, &def_key).unwrap().is_some(), "the default's key stays");
    assert!(ran(&t.direct(&def.id, "list_tasks", json!({})).await), "and works");
    assert_eq!(running(&t), [None]);
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_hersir_ends_every_session_and_revokes_every_key() {
    let t = setup().await;
    let mut given = vec![];
    for (i, name) in [None, Some("DSO"), Some("yo-2")].into_iter().enumerate() {
        open(&t, name, None, false).await.unwrap();
        given.push(claude_key(&t.started(i + 1).await));
    }
    assert_eq!(running(&t).len(), 3);
    terminal::end_all(&t.st);
    until("every session ended", || running(&t).is_empty().then_some(())).await;
    for name in [None, Some("DSO"), Some("yo-2")] {
        assert!(thread(&t, name).terminal_id.is_none(), "{name:?}");
    }
    for (config, key) in &given {
        assert!(tokens::verify(&t.st.db, key).unwrap().is_none(), "revoked: {config:?}");
        assert!(!config.exists(), "{config:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tenth_session_is_refused_while_nine_run() {
    let t = setup().await;
    assert_eq!(chief_terminal::NINE_RUN, NINE_RUN);
    let mut opened = vec![open(&t, None, None, false).await.unwrap()];
    for i in 1..=8 {
        let name = format!("s{i}");
        opened.push(open(&t, Some(name.as_str()), None, false).await.unwrap());
    }
    t.started(9).await;
    assert_eq!(running(&t).len(), 9);
    assert_eq!(open(&t, Some("s9"), None, false).await.unwrap_err(), NINE_RUN);
    assert!(chat::terminal_thread_id_for(&t.st.db, Some("s9")).unwrap().is_none(), "no chat made for it");
    // one that runs still answers
    assert_eq!(open(&t, Some("S3"), None, false).await.unwrap(), Opened { resumed: true, ..opened[3].clone() });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(starts(&t), 9);

    // one ends: the tenth opens
    t.st.terminals.close(&opened[1].id).unwrap();
    ended(&t, Some("s1")).await;
    let tenth = open(&t, Some("s9"), None, false).await.unwrap();
    assert!(!tenth.resumed);
    t.started(10).await;
    assert_eq!(running(&t).last().cloned().flatten().as_deref(), Some("s9"));
}

#[tokio::test(flavor = "multi_thread")]
async fn on_codex_one_session_runs_at_a_time_and_claude_code_still_opens() {
    let t = setup().await;
    let dso = open(&t, Some("DSO"), Some(CODEX), false).await.unwrap();
    assert_eq!(dso.runs_on, CODEX);
    t.started(1).await;
    let in_dso = "The Chief already runs on Codex in the session DSO: on Codex one session runs at a time, so end that one first.";
    assert_eq!(chief_terminal::codex_runs("DSO"), in_dso);
    assert_eq!(open(&t, None, Some(CODEX), false).await.unwrap_err(), in_dso);
    assert_eq!(open(&t, Some("YO"), Some(CODEX), false).await.unwrap_err(), in_dso);
    // DSO itself again: that one
    assert_eq!(open(&t, Some("dso"), Some(CODEX), false).await.unwrap(), Opened { resumed: true, ..dso.clone() });
    // on Claude Code a session still opens
    let def = open(&t, None, None, false).await.unwrap();
    assert_eq!((def.runs_on.as_str(), def.resumed), (CLAUDE, false));
    let yo = open(&t, Some("YO"), Some(CLAUDE), false).await.unwrap();
    assert_eq!((yo.runs_on.as_str(), yo.resumed), (CLAUDE, false));
    t.started(3).await;
    assert_eq!(starts(&t), 3);

    // DSO ends: Codex is free for another session; the default on Codex is named Chief in the sentence
    exit(&t, &dso.id, Some("DSO")).await;
    exit(&t, &def.id, None).await;
    let def = open(&t, None, Some(CODEX), false).await.unwrap();
    assert_eq!(def.runs_on, CODEX);
    t.started(4).await;
    assert_eq!(open(&t, Some("DSO"), Some(CODEX), false).await.unwrap_err(),
               "The Chief already runs on Codex in the session Chief: on Codex one session runs at a time, so end that one first.");
    assert_eq!(running(&t), [None, Some("YO".to_string())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_named_sessions_prompt_ends_with_its_name_and_its_project_and_the_defaults_is_as_it_was() {
    let t = setup().await;
    projects::create(&t.st.db, &t.st.you_id, ProjectInput { name: "Digital Service Office".into(), key: "DSO".into(), ..Default::default() }).unwrap();
    let you = gizai_core::users::list(&t.st.db).unwrap().into_iter().find(|p| p.id == t.st.you_id).map(|p| p.name).unwrap();
    let named = |n: &str| format!("- This session is named {n}: {you} opened it with hersir chief {n}.");
    let mut prompts = vec![];
    for (i, name) in [None, Some("DSO"), Some("YO"), Some("kade")].into_iter().enumerate() {
        open(&t, name, None, false).await.unwrap();
        prompts.push(prompt(&t.started(i + 1).await));
    }
    let [def, dso, yo, kade] = &prompts[..] else { unreachable!() };

    // DSO: its name, then the project whose key it is
    let dso_end = format!("{}\n- DSO is the key of the project Digital Service Office: this session is about it.", named("DSO"));
    assert!(dso.ends_with(&dso_end), "{dso}");
    assert!(dso.split("## In the terminal").nth(1).is_some_and(|s| s.contains(&dso_end)), "in '## In the terminal': {dso}");
    // YO is no project's key: only its name
    assert!(yo.ends_with(&format!("doesn't apply here.\n{}", named("YO"))), "{yo}");
    assert!(!yo.contains("is the key of the project"), "{yo}");
    // a project's key in any case: kade is KADE's
    assert!(kade.ends_with(&format!("{}\n- KADE is the key of the project Kade: this session is about it.", named("kade"))), "{kade}");
    // a named session's kept calls wait in its own chat
    assert!(dso.contains("in the chat \"Chief in the terminal · DSO\" (on Hersir's Chat page)"), "{dso}");

    // the default's: as it was, ending with its last line, no name, its own chat
    assert!(def.ends_with("a line from Hersir in square brackets) doesn't apply here."), "{def}");
    assert!(!def.contains("This session is named") && !def.contains("is the key of the project"), "{def}");
    assert!(def.contains("in the chat \"Chief in the terminal\" (on Hersir's Chat page)"), "{def}");
    assert!(def.contains("talks with you in a terminal (hersir chief), not on Hersir's Chat page"), "{def}");
}

#[tokio::test(flavor = "multi_thread")]
async fn sending_in_a_named_sessions_chat_is_refused_with_its_name_and_a_deleted_one_is_replaced() {
    let t = setup().await;
    let dso = thread(&t, Some("DSO"));
    assert_eq!((dso.name.as_deref(), dso.terminal_id.as_deref(), dso.runs_on.as_deref()), (Some("DSO"), None, None));
    assert_eq!(chat::get_thread(&t.st.db, &dso.thread_id).unwrap().title, "Chief in the terminal · DSO");
    let sentence = "This chat is the Chief in the terminal: answer there (hersir chief DSO).";
    assert_eq!(chief_terminal::answer_there(Some("DSO")), sentence);
    let th = dso.thread_id.clone();
    assert_eq!(app_chat::send(&t.st, Some(th.clone()), "hello".into(), None).await.unwrap_err(), sentence);
    assert_eq!(app_chat::send_with_files(&t.st, Some(th.clone()), "hello".into(), None, vec![], None).await.unwrap_err(), sentence);
    assert_eq!(app_chat::send_queue(&t.st, &th, None).await.unwrap_err(), sentence);
    assert_eq!(app_chat::answer_on(&t.st, &th, CODEX, "note", None).await.unwrap_err(), sentence);
    let m = mock(&t.st);
    let refused = local(&m, &t.st, "send_chat", json!({"threadId": th, "text": "hello", "cli": null, "files": null})).unwrap_err();
    assert_eq!(refused, (sentence.to_string(), "failed".to_string()));
    assert!(chat::messages(&t.st.db, &th).unwrap().iter().all(|m| m.role != "user"), "nothing was sent");
    // asked as dso: the same chat, spelled as it was first
    assert_eq!(thread(&t, Some("dso")), dso);
    // the default's sentence stays as it was
    let def = thread(&t, None).thread_id;
    assert_ne!(def, th);
    assert_eq!(app_chat::send(&t.st, Some(def.clone()), "hello".into(), None).await.unwrap_err(), chief_terminal::ANSWER_THERE);
    // a normal chat isn't one of them
    let lead = gizai_core::team::chat_agent(&t.st.db).unwrap().unwrap().actor_id;
    let normal = chat::create_thread(&t.st.db, &t.st.you_id, &lead, "Plan the export").unwrap();
    assert!(!chief_terminal::is_its_chat(&t.st, &normal) && !chief_terminal::approves_each(&t.st, &normal));
    assert!(chief_terminal::not_its_chat(&t.st, &normal).is_ok());

    // DSO's chat deleted since: opening DSO makes a new one, marked and noted, under the same name
    t.st.db.write(Some(&t.st.you_id), |w| { w.conn().execute("UPDATE chat_threads SET deleted_at = 1 WHERE id = ?1", [&th])?; Ok(()) }).unwrap();
    let o = open(&t, Some("DSO"), None, false).await.unwrap();
    t.started(1).await;
    assert_ne!(o.thread_id, th);
    assert_eq!(o.name.as_deref(), Some("DSO"));
    assert_eq!(chat::get_thread(&t.st.db, &o.thread_id).unwrap().title, "Chief in the terminal · DSO");
    assert_eq!(named_chats(&t), BTreeMap::from([("dso".to_string(), o.thread_id.clone())]));
    assert_eq!(app_chat::send(&t.st, Some(o.thread_id.clone()), "hello".into(), None).await.unwrap_err(), sentence);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_remote_device_gets_host_only_for_chief_terminal_list_and_the_named_calls_and_nothing_starts() {
    let t = setup().await;
    let m = mock(&t.st);
    for scope in ["full", "board"] {
        let caller = Caller { device_id: "0198c0de-0000-7000-8000-00000000a11c".into(), name: "MacBook".into(), scope: scope.into() };
        for (cmd, args) in [("chief_terminal_list", json!({})), ("chief_terminal_open", opening(json!("DSO"))),
                            ("chief_terminal_thread", json!({"name": "DSO"}))] {
            let r = (m.device)(&t.st, &caller, cmd, &args);
            assert_eq!(r.as_ref().map_err(|(_, kind)| kind.as_str()), Err("host_only"), "{cmd} ({scope}): {r:?}");
        }
    }
    assert!(dispatch::LOCAL.contains(&"chief_terminal_list") && dispatch::HOST_ONLY.contains(&"chief_terminal_list"));
    assert!(t.st.terminals.list().is_empty(), "nothing started");
    assert!(named_chats(&t).is_empty(), "no chat made");
    assert_eq!(starts(&t), 0);
}
