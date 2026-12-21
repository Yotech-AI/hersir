//! GA-373 QA: Hersir on your other computers (2 of 4), end to end. Two Hersirs in one test, signed in to the same account
//! of the fake Hersir Cloud, which trusts them both (HT-176: nothing pairs them), through its relay; "PC" is the host,
//! "MacBook" the device. PC runs MacBook's calls as the app does
//! (`dispatch::handler(dispatch::tauri_runner(app))` over Tauri's mock app, so the real commands run), and its notifier is
//! wrapped in `remote::events::tap`, as `open_data` wraps the app's.
//!
//! - On MacBook: list PC's cards, comment, Run, Stop, Continue, approve and discard a waiting call. Each happens on PC as
//!   if clicked there, and MacBook's window hears PC's events (`Note::Forwarded`) at once, under their own names.
//! - The Chief's chat from MacBook: the message reaches PC's Chief, and its answer streams back as `chat-events`.
//! - A run's and a chat's events come batched and in order, and nothing overtakes them (GA-396).
//! - MacBook watches the host its window shows only (`host_select`); refusals reach it with their sentences.
//! - The window's forwarding handler (`remote::forward::handler`) in a mock window: this computer's commands and the
//!   window's own run here; while the window shows PC every other command goes to PC and its answer or sentence settles
//!   the window's `invoke`; a PC that is off refuses at once.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, RemoteChange, dispatch, events, forward};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};
use tauri::test::MockRuntime;

const OFFLINE: &str = "PC is offline.";
const UNKNOWN: &str = "Update Hersir on PC to do this from here.";
const HOST_ONLY: &str = "This can only be done on PC itself.";
const FOLDER: &str = "The project's folder and setup commands can only be changed on PC.";
const BOARD: &str = "PC lets MacBook use its board and chat only: no Run, Stop, Continue or approvals.";

/// What a window heard: the event's name ("host:" before one of another computer's), and its payload.
type Heard = Arc<Mutex<Vec<(String, Value)>>>;

struct Hersir {
    st: AppState,
    id: String,
    heard: Heard,
    /// PC's mock app, which runs its devices' calls.
    app: Option<tauri::App<MockRuntime>>,
    dir: tempfile::TempDir,
}

impl Drop for Hersir {
    fn drop(&mut self) {
        for r in runs::live(&self.st) {
            runs::stop(&self.st, &r.run_id);
        }
        remote::stop(&self.st);
    }
}

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

/// A Hersir named `name`, signed in to the fake, whose window hears every event (`Note::event`), and whose devices hear
/// its events too (`events::tap`).
fn hersir(f: &FakeCloud, name: &str, battery: bool) -> Hersir {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let heard: Heard = Arc::default();
    let h = heard.clone();
    st.notify = events::tap(st.remote.clone(), Arc::new(move |n: runs::Note| {
        let forwarded = matches!(n, runs::Note::Forwarded { .. });
        let (event, payload) = n.event();
        h.lock().unwrap().push((format!("{}{event}", if forwarded { "host:" } else { "" }), payload));
    }));
    st.remote.set_battery(battery);
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    Hersir { st, id, heard, app: None, dir }
}

/// PC runs its devices' calls with the real commands, as the app does.
fn hosting(pc: &mut Hersir) {
    let app = tauri::test::mock_builder().manage(pc.st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    pc.st.remote.set_handler(dispatch::handler(dispatch::tauri_runner(app.handle().clone())));
    pc.app = Some(app);
}

fn until<T>(what: &str, secs: u64, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "timed out after {secs} s: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn start(h: &Hersir, f: &FakeCloud) {
    remote::start(&h.st);
    until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
}

fn host_state(h: &Hersir, id: &str) -> String {
    remote::host_list(&h.st).into_iter().find(|x| x.id == id).map(|x| x.state).unwrap_or_default()
}

/// PC (switch on, hosting) and MacBook, signed in to the same account (MacBook kept with `scope` on PC), their session up.
/// MacBook's own switch is off.
fn paired(f: &FakeCloud, scope: &str) -> (Hersir, Hersir) {
    let mut pc = hersir(f, "PC", false);
    let mac = hersir(f, "MacBook", true);
    hosting(&mut pc);
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    remote::set(&mac.st, RemoteChange { on: Some(false), keep_awake: None }).unwrap();
    crate::remote_account::keep_as(&pc.st, &mac.id, scope);
    start(&pc, f);
    start(&mac, f);
    // HT-176: nothing pairs them: the same account, and MacBook starts its session with PC by itself
    until("MacBook shows PC connected", 30, || (host_state(&mac, &pc.id) == "connected").then_some(()));
    until("PC shows MacBook connected", 30, || remote::status(&pc.st).devices.into_iter().find(|d| d.id == mac.id && d.connected));
    (pc, mac)
}

/// MacBook's call on PC, as its window's commands go.
fn call(mac: &Hersir, pc: &Hersir, cmd: &str, args: Value) -> Result<Value, String> {
    remote::noise::call(&mac.st, &pc.id, cmd, &args, Duration::from_secs(30))
}

/// MacBook's window shows PC, and its session watches PC's events (a call after the `watch` comes after it).
fn show(mac: &Hersir, pc: &Hersir) {
    forward::select(&mac.st, &pc.id).unwrap();
    call(mac, pc, "list_labels", json!({})).unwrap();
    mac.heard.lock().unwrap().clear();
}

/// Waits until MacBook's window heard PC's `event` with a payload that `matches`; how long it took.
fn hears(mac: &Hersir, event: &str, secs: u64, matches: impl Fn(&Value) -> bool) -> Duration {
    let t = Instant::now();
    let name = format!("host:{event}");
    until(&format!("MacBook hears PC's {event}"), secs, || mac.heard.lock().unwrap().iter().any(|(n, p)| *n == name && matches(p)).then_some(()));
    t.elapsed()
}

fn heard_from_host(mac: &Hersir) -> Vec<String> {
    mac.heard.lock().unwrap().iter().filter(|(n, _)| n.starts_with("host:")).map(|(n, _)| n.clone()).collect()
}

/// PC's project KADE with a git repository, and its card KADE-1 for the Backend Agent; the card's id.
fn pc_card(pc: &Hersir, description: &str) -> String {
    let repo = pc.dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    let task = gizai_lib::test_task(&pc.st, repo.to_str().unwrap(), "backend");
    gizai_core::tasks::update(&pc.st.db, &pc.st.you_id, &task, gizai_core::model::TaskPatch { description_md: Some(description.into()), ..Default::default() }).unwrap();
    task
}

fn log(pc: &Hersir, mac: &Hersir) -> Vec<(String, Option<String>)> {
    dispatch::device_log(&pc.st, &mac.id).unwrap().into_iter().map(|a| (a.cmd, a.target)).collect()
}

// ---- the board ----

#[test]
fn on_the_macbook_the_pcs_cards_are_listed_and_a_comment_happens_on_the_pc_and_the_macbook_hears_it_at_once() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "Export the invoices as CSV.");
    show(&mac, &pc);

    let cards = call(&mac, &pc, "list_tasks", json!({ "filter": {} })).unwrap();
    let listed: Vec<&str> = cards.as_array().unwrap().iter().map(|t| t["identifier"].as_str().unwrap()).collect();
    assert_eq!(listed, vec!["KADE-1"], "PC's cards, none of MacBook's");
    assert_eq!(call(&mac, &pc, "get_task", json!({ "id": card })).unwrap()["title"], "Export invoices as CSV");

    let id = call(&mac, &pc, "add_comment", json!({ "taskId": card, "bodyMd": "Sent from the MacBook" })).unwrap();
    let on_pc = gizai_core::comments::list(&pc.st.db, &card).unwrap();
    let c = on_pc.iter().find(|c| c.body_md == "Sent from the MacBook").expect("the comment is on PC's card");
    assert_eq!(json!(c.id), id);
    assert_eq!(c.author_id, pc.st.you_id, "as if you clicked on PC");
    let took = hears(&mac, "rows-changed", 3, |p| p["table"] == "comments");
    assert!(took < Duration::from_secs(2), "at once: {took:?}");
    // PC's own window heard it too, and MacBook's own data is untouched
    assert!(pc.heard.lock().unwrap().iter().any(|(n, p)| n == "rows-changed" && p["table"] == "comments"));
    assert!(gizai_core::tasks::list(&mac.st.db, &Default::default()).unwrap().is_empty());
    // the card moves on PC, and MacBook hears it
    let todo = call(&mac, &pc, "get_task", json!({ "id": card })).unwrap()["stateId"].clone();
    let team = gizai_core::team::list(&pc.st.db).unwrap()[0].id.clone();
    let doing = gizai_core::team::get(&pc.st.db, &team).unwrap().states.into_iter().find(|s| s.category == "in_progress").unwrap().id;
    assert_ne!(json!(doing), todo);
    call(&mac, &pc, "move_task", json!({ "id": card, "stateId": doing, "sortKey": "m" })).unwrap();
    assert_eq!(gizai_core::tasks::get(&pc.st.db, &card).unwrap().state_id, doing);
    hears(&mac, "rows-changed", 3, |p| p["table"] == "tasks");

    // PC keeps MacBook's writes, not its reads
    assert_eq!(log(&pc, &mac), vec![("move_task".into(), Some("KADE-1".into())), ("add_comment".into(), Some("KADE-1".into()))]);
}

#[test]
fn the_macbook_hears_only_the_host_its_window_shows() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    // the window shows MacBook itself: a change on PC isn't heard
    call(&mac, &pc, "add_comment", json!({ "taskId": card, "bodyMd": "one" })).unwrap();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(heard_from_host(&mac), Vec::<String>::new());
    // it shows PC: heard; and MacBook's own events are kept out of the window meanwhile
    show(&mac, &pc);
    call(&mac, &pc, "add_comment", json!({ "taskId": card, "bodyMd": "two" })).unwrap();
    hears(&mac, "rows-changed", 3, |p| p["table"] == "comments");
    assert!(forward::hides(&mac.st, &runs::Note::RowsChanged("tasks")));
    assert!(forward::hides(&mac.st, &runs::Note::RunsChanged));
    assert!(!forward::hides(&mac.st, &runs::Note::Forwarded { name: "rows-changed".into(), payload: json!({ "table": "tasks" }) }));
    assert!(!forward::hides(&mac.st, &runs::Note::HostsChanged(vec![])), "the window's own events stay");
    // back to MacBook's own: nothing more of PC's, and its own events show again
    forward::select(&mac.st, &mac.id).unwrap();
    call(&mac, &pc, "list_labels", json!({})).unwrap();
    mac.heard.lock().unwrap().clear();
    call(&mac, &pc, "add_comment", json!({ "taskId": card, "bodyMd": "three" })).unwrap();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(heard_from_host(&mac), Vec::<String>::new());
    assert!(!forward::hides(&mac.st, &runs::Note::RowsChanged("tasks")));
    assert_eq!(gizai_core::comments::list(&pc.st.db, &card).unwrap().len(), 3, "each call ran on PC");
}

#[test]
fn refusals_reach_the_macbook_with_their_sentences_and_change_nothing_on_the_pc() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "board");
    let card = pc_card(&pc, "x");
    let project = gizai_core::tasks::get(&pc.st.db, &card).unwrap().project_id.unwrap();
    assert_eq!(call(&mac, &pc, "start_run", json!({ "taskId": card, "agentId": null })).unwrap_err(), BOARD);
    assert_eq!(call(&mac, &pc, "stop_run", json!({ "runId": "r" })).unwrap_err(), BOARD);
    assert_eq!(call(&mac, &pc, "continue_run", json!({ "runId": "r", "note": null })).unwrap_err(), BOARD);
    assert_eq!(call(&mac, &pc, "approve_pending_action", json!({ "id": "p" })).unwrap_err(), BOARD);
    assert_eq!(call(&mac, &pc, "discard_pending_action", json!({ "id": "p" })).unwrap_err(), BOARD);
    assert_eq!(call(&mac, &pc, "terminal_open", json!({})).unwrap_err(), HOST_ONLY);
    assert_eq!(call(&mac, &pc, "format_disk", json!({})).unwrap_err(), UNKNOWN);
    let p = call(&mac, &pc, "get_project", json!({ "id": project })).unwrap();
    let input = json!({ "name": p["name"], "key": p["key"], "repoPath": "/home/someone/else" });
    assert_eq!(call(&mac, &pc, "save_project", json!({ "id": project, "input": input })).unwrap_err(), FOLDER);
    assert!(runs::live(&pc.st).is_empty());
    assert!(gizai_core::runs::list_for_task(&pc.st.db, &card).unwrap().is_empty());
    assert!(log(&pc, &mac).is_empty());
    // the board and the chat still work
    call(&mac, &pc, "add_comment", json!({ "taskId": card, "bodyMd": "board and chat only" })).unwrap();
    assert_eq!(log(&pc, &mac), vec![("add_comment".into(), Some("KADE-1".into()))]);
}

// ---- Run, Stop, Continue ----

#[cfg(unix)]
const FAKE_RUN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

#[cfg(unix)]
#[test]
fn run_stop_and_continue_on_the_macbook_happen_on_the_pc_and_the_macbook_hears_the_run() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    gizai_core::settings::set(&pc.st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    let card = pc_card(&pc, "FAKE_HANG");
    show(&mac, &pc);

    let run = call(&mac, &pc, "start_run", json!({ "taskId": card, "agentId": null })).unwrap();
    let run = run.as_str().unwrap().to_string();
    let live = runs::live(&pc.st);
    assert_eq!(live.iter().map(|r| r.run_id.as_str()).collect::<Vec<_>>(), vec![run.as_str()], "the run is PC's");
    assert!(runs::live(&mac.st).is_empty());
    hears(&mac, "runs-changed", 3, |_| true);
    hears(&mac, "run-events", 5, |p| p["runId"] == run.as_str() && p["events"].as_array().is_some_and(|e| !e.is_empty()));
    let listed = call(&mac, &pc, "live_runs", json!({})).unwrap();
    assert!(listed.to_string().contains(&run), "{listed}");

    call(&mac, &pc, "stop_run", json!({ "runId": run })).unwrap();
    let r = until("the run ends on PC", 30, || {
        gizai_core::runs::list_for_task(&pc.st.db, &card).unwrap().into_iter().find(|r| r.id == run && r.status != "running")
    });
    assert_eq!(r.status, "cancelled");
    hears(&mac, "runs-changed", 3, |_| true);

    mac.heard.lock().unwrap().clear();
    let again = call(&mac, &pc, "continue_run", json!({ "runId": run, "note": "Go on from the MacBook" })).unwrap();
    let again = again.as_str().unwrap().to_string();
    assert_ne!(again, run);
    let runs_now = gizai_core::runs::list_for_task(&pc.st.db, &card).unwrap();
    assert!(runs_now.iter().any(|r| r.id == again), "the run that continues is PC's");
    hears(&mac, "runs-changed", 3, |_| true);
    // the note is your comment on the card, as Continue's note on PC
    assert!(gizai_core::comments::list(&pc.st.db, &card).unwrap().iter().any(|c| c.body_md.contains("Go on from the MacBook")));
    if runs::live(&pc.st).iter().any(|r| r.run_id == again) {
        call(&mac, &pc, "stop_run", json!({ "runId": again })).unwrap();
    }
    let log = log(&pc, &mac);
    let cmds: Vec<&str> = log.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(&cmds[cmds.len() - 3..], &["continue_run", "stop_run", "start_run"]);
    assert!(log.iter().all(|(_, t)| t.as_deref() == Some("KADE-1")), "{log:?}");
}

// ---- approve and discard ----

#[test]
fn approve_and_discard_on_the_macbook_decide_the_pcs_waiting_calls_once() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    let team = gizai_core::team::list(&pc.st.db).unwrap()[0].id.clone();
    let lead = gizai_core::team::add_agent(&pc.st.db, &pc.st.you_id, &team, gizai_core::model::AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let thread = gizai_core::chat::create_thread(&pc.st.db, &pc.st.you_id, &lead, "Comment on KADE-1").unwrap();
    let keep = |body: &str| gizai_core::pending::keep(&pc.st.db, gizai_core::pending::NewPending { thread_id: thread.clone(), run_id: None,
        actor_id: lead.clone(), tool: "comment_on_task".into(), args: json!({ "task": "KADE-1", "body_md": body }),
        outside_tool: "mcp__otus__search".into(), note_key: None }).unwrap().id;
    let yes = keep("Approved on the MacBook");
    let no = keep("Discarded on the MacBook");
    show(&mac, &pc);

    let waiting = call(&mac, &pc, "pending_actions", json!({ "threadId": thread })).unwrap();
    assert_eq!(waiting.as_array().unwrap().len(), 2, "{waiting}");
    let a = call(&mac, &pc, "approve_pending_action", json!({ "id": yes })).unwrap();
    assert_eq!(a["status"], "approved", "{a}");
    let comments = gizai_core::comments::list(&pc.st.db, &card).unwrap();
    assert_eq!(comments.iter().filter(|c| c.body_md == "Approved on the MacBook").count(), 1, "the call ran on PC");
    // once: a second approval is refused with the command's own sentence
    assert!(call(&mac, &pc, "approve_pending_action", json!({ "id": yes })).is_err());
    assert_eq!(gizai_core::comments::list(&pc.st.db, &card).unwrap().len(), comments.len());

    let d = call(&mac, &pc, "discard_pending_action", json!({ "id": no })).unwrap();
    assert_eq!(d["status"], "discarded", "{d}");
    assert!(!gizai_core::comments::list(&pc.st.db, &card).unwrap().iter().any(|c| c.body_md == "Discarded on the MacBook"), "nothing ran");
    assert_eq!(gizai_core::pending::waiting(&pc.st.db, &thread).unwrap().len(), 0);
    // the chat's waiting calls changed on PC, as its own window hears it
    hears(&mac, "rows-changed", 3, |p| p["table"] == "pending_actions");
    hears(&mac, "rows-changed", 3, |p| p["table"] == "chat_threads");
    let log = log(&pc, &mac);
    assert_eq!(log.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), vec!["discard_pending_action", "approve_pending_action"]);
    assert!(log.iter().all(|(_, t)| t.as_deref() == Some("Comment on KADE-1")), "the chat's title: {log:?}");
}

// ---- the Chief's chat ----

#[cfg(unix)]
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The shim binary: target/debug/hersir-mcp (built here when missing).
#[cfg(unix)]
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

#[cfg(unix)]
#[test]
fn a_message_from_the_macbook_reaches_the_pcs_chief_and_its_answer_streams_back() {
    let f = FakeCloud::start().unwrap();
    let (mut pc, mac) = paired(&f, "board");
    // PC's Chief, with the fake Claude Code for chats and Hersir's tools over its socket
    pc.st.mcp_shim = Some(shim());
    hosting(&mut pc);
    gizai_core::settings::set(&pc.st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    gizai_core::projects::create(&pc.st.db, &pc.st.you_id, gizai_core::model::ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team = gizai_core::team::list(&pc.st.db).unwrap()[0].id.clone();
    gizai_core::team::add_agent(&pc.st.db, &pc.st.you_id, &team, gizai_core::model::AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let st = pc.st.clone();
    let _server = tauri::async_runtime::block_on(async move { gizai_lib::mcp::start(&st).unwrap() });
    show(&mac, &pc);

    // Board and chat only may chat. HT-46: the Chief's own chat turn makes no card any more (a project's Coordinator does), so
    // the message asks how things are, and the Chief answers with get_overview on PC
    let thread = call(&mac, &pc, "send_chat", json!({ "threadId": null, "text": "How are things on PC?", "cli": null, "files": null })).unwrap();
    let thread = thread.as_str().unwrap().to_string();
    assert!(gizai_core::chat::get_thread(&pc.st.db, &thread).is_ok(), "the chat is PC's");
    // the answer streams back, event by event, under the chat's id
    hears(&mac, "chat-events", 10, |p| p["threadId"] == thread.as_str());
    let answer = until("PC's Chief answers", 60, || {
        gizai_core::chat::messages(&pc.st.db, &thread).unwrap().into_iter().rev().find(|m| m.role == "agent" && m.body_md.as_deref().is_some_and(|b| b.starts_with("Here is")))
    });
    assert_eq!(answer.body_md.as_deref(), Some("Here is the overview."), "PC's Chief answered on PC");
    let read: Vec<(Option<String>, Value)> = gizai_core::chat::messages(&pc.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "tool")
        .map(|m| (m.tool_name, m.tool.unwrap_or_default()["isError"].clone())).collect();
    assert_eq!(read, [(Some("mcp__hersir__get_overview".to_string()), Value::Bool(false))], "with Hersir's tools on PC");
    hears(&mac, "chat-changed", 10, |_| true);
    let streamed: Vec<Value> = mac.heard.lock().unwrap().iter().filter(|(n, p)| n == "host:chat-events" && p["threadId"] == thread.as_str())
        .flat_map(|(_, p)| p["events"].as_array().cloned().unwrap_or_default()).collect();
    assert!(streamed.len() >= 2, "{streamed:?}");
    assert!(streamed.iter().all(|e| e["threadId"] == thread.as_str()), "each event names its chat, as on PC");
    // MacBook reads the chat as PC has it
    let messages = call(&mac, &pc, "chat_messages", json!({ "threadId": thread })).unwrap();
    assert!(messages.to_string().contains("Here is the overview."), "{messages}");
    assert_eq!(log(&pc, &mac).first().map(|(c, _)| c.as_str()), Some("send_chat"));
}

// ---- PC's events, in order ----

/// GA-396, and HT-3: a run's and a chat's events come batched, at most one message per run or chat every 250 ms, each event
/// once and in order, and what came after one of them doesn't overtake it. PC's own terminals stay PC's. The terminal app's
/// client had the test of this; devices go through the same queue, the only one since.
#[test]
fn run_events_and_chat_events_reach_the_macbook_batched_and_in_order_and_nothing_overtakes_them() {
    use gizai_lib::chat::ChatUiEvent;
    use gizai_lib::runs::{Note, SeqEvent};
    const N: u64 = 40;
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    show(&mac, &pc);
    let started = Instant::now();
    for i in 0..N {
        for run in ["run-a", "run-b"] {
            (pc.st.notify)(Note::RunEvents { run_id: run.into(), events: vec![SeqEvent { seq: i,
                event: gizai_agents::stream::RunEvent::Text { text: format!("{run} {i}") } }] });
        }
        (pc.st.notify)(Note::ChatEvents { thread_id: "chat-x".into(), events: vec![ChatUiEvent::Delta { text: format!("x{i}"), seq: i }] });
        if i == 20 {
            (pc.st.notify)(Note::TerminalsChanged(vec![]));
            (pc.st.notify)(Note::RowsChanged("labels"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let has = |p: &Value, seq: u64| p["events"].as_array().is_some_and(|e| e.iter().any(|e| e["seq"] == seq));
    for (event, key, id) in [("run-events", "runId", "run-a"), ("run-events", "runId", "run-b"), ("chat-events", "threadId", "chat-x")] {
        hears(&mac, event, 20, |p| p[key] == id && has(p, N - 1));
    }
    let most = (started.elapsed().as_millis() / 250 + 2) as usize;
    let heard = mac.heard.lock().unwrap().clone();
    for (event, key, id) in [("host:run-events", "runId", "run-a"), ("host:run-events", "runId", "run-b"), ("host:chat-events", "threadId", "chat-x")] {
        let messages: Vec<&Value> = heard.iter().filter(|(n, p)| n == event && p[key] == id).map(|(_, p)| p).collect();
        let seqs: Vec<u64> = messages.iter().flat_map(|p| p["events"].as_array().unwrap()).map(|e| e["seq"].as_u64().unwrap()).collect();
        assert_eq!(seqs, (0..N).collect::<Vec<_>>(), "{id}: each event once, in order");
        assert!(messages.len() >= 2 && messages.len() <= most, "{id}: {} messages, at most {most}", messages.len());
    }
    let at = |ok: &dyn Fn(&str, &Value) -> bool| heard.iter().position(|(n, p)| ok(n, p)).unwrap();
    let rows = at(&|n, p| n == "host:rows-changed" && p["table"] == "labels");
    let twenty = at(&|n, p| n == "host:run-events" && p["runId"] == "run-a" && has(p, 20));
    assert!(rows > twenty, "rows-changed at {rows}, run-a's event 20 at {twenty}");
    assert!(!heard.iter().any(|(n, _)| n == "host:terminals-changed"), "PC's terminals are PC's own");
}

// ---- the window's forwarding handler (remote::forward::handler) ----

/// A command of MacBook's own window that PC doesn't have.
#[tauri::command]
fn local_probe() -> &'static str {
    "ran on this computer"
}

fn invoke(w: &tauri::WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    tauri::test::get_ipc_response(w, tauri::webview::InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.to_string(),
    }).map(|b| b.deserialize::<Value>().unwrap())
}

fn logs_folder(v: &Value) -> PathBuf {
    PathBuf::from(v["folder"].as_str().or_else(|| v["dir"].as_str()).unwrap_or_else(|| panic!("a logs folder in {v}")))
}

fn under(p: &Path, dir: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    p.starts_with(dir) || canon(p).starts_with(canon(dir))
}

#[test]
fn the_windows_commands_go_to_the_host_it_shows_and_its_own_stay_here() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    // MacBook's window: the app's handler around a few commands of its own
    let app = tauri::test::mock_builder().manage(mac.st.clone())
        .invoke_handler(forward::handler(tauri::generate_handler![
            local_probe, gizai_lib::logs::get_logs_info, gizai_lib::remote::remote_status, gizai_lib::remote::forward::host_select,
        ]))
        .build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let w = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();

    // this computer's workspace: here
    assert_eq!(invoke(&w, "local_probe", json!({})), Ok(json!("ran on this computer")));
    let logs = invoke(&w, "get_logs_info", json!({})).unwrap();
    assert!(under(&logs_folder(&logs), mac.dir.path()), "MacBook's own: {logs}");
    assert_eq!(forward::destination(&mac.st, "list_tasks"), None);

    // the window shows PC (host_select is the window's own)
    assert_eq!(invoke(&w, "host_select", json!({ "hostId": pc.id })), Ok(Value::Null));
    assert_eq!(forward::shown(&mac.st), Some(pc.id.clone()));
    assert_eq!(forward::destination(&mac.st, "list_tasks"), Some(pc.id.clone()));
    let logs = invoke(&w, "get_logs_info", json!({})).unwrap();
    assert!(under(&logs_folder(&logs), pc.dir.path()), "PC's: {logs}");
    // commands MacBook's handler doesn't even have run on PC, with the window's payload
    let cards = invoke(&w, "list_tasks", json!({ "filter": {} })).unwrap();
    assert_eq!(cards[0]["id"], card.as_str(), "{cards}");
    invoke(&w, "add_comment", json!({ "taskId": card, "bodyMd": "From MacBook's window" })).unwrap();
    assert!(gizai_core::comments::list(&pc.st.db, &card).unwrap().iter().any(|c| c.body_md == "From MacBook's window"));
    // PC's sentences settle the window's invoke
    assert_eq!(invoke(&w, "terminal_open", json!({})), Err(json!(HOST_ONLY)));
    assert_eq!(invoke(&w, "local_probe", json!({})), Err(json!(UNKNOWN)), "every command but the window's own goes to PC");
    // the window's own stay here: MacBook's own switch is off, PC's is on
    for cmd in ["app_info", "exit_app", "selftest_report", "tour_steps", "set_unsaved_edits", "close_answer", "glass_support",
                "onboarding_pending", "finish_onboarding", "skip_onboarding", "dismiss_unexpected_end", "remote_status", "remote_set",
                "hosts", "host_select", "repo_elsewhere", "cloud_computers", "cloud_open_account"] {
        assert!(forward::window_own(cmd), "{cmd}");
        assert_eq!(forward::destination(&mac.st, cmd), None, "{cmd}");
    }
    for cmd in ["list_tasks", "start_run", "send_chat", "get_settings", "save_settings", "terminal_open", "cloud_status", "remote_device_logx"] {
        assert_eq!(forward::window_own(cmd), cmd.starts_with("remote_"), "{cmd}");
    }
    assert_eq!(invoke(&w, "remote_status", json!({})).unwrap()["on"], false, "MacBook's own status");
    assert_eq!(remote::status(&pc.st).on, true);
    assert!(log(&pc, &mac).iter().any(|(c, t)| c == "add_comment" && t.as_deref() == Some("KADE-1")));

    // PC goes off: the window's command is refused at once, and nothing waits
    remote::stop(&pc.st);
    until("MacBook shows PC offline", 60, || (host_state(&mac, &pc.id) == "offline").then_some(()));
    let t = Instant::now();
    assert_eq!(invoke(&w, "list_tasks", json!({ "filter": {} })), Err(json!(OFFLINE)));
    assert!(t.elapsed() < Duration::from_secs(2), "at once: {:?}", t.elapsed());
    assert_eq!(invoke(&w, "local_probe", json!({})), Err(json!(OFFLINE)));
    // the window's own still work, and back on MacBook's own workspace everything runs here again
    assert_eq!(invoke(&w, "host_select", json!({ "hostId": mac.id })), Ok(Value::Null));
    assert_eq!(forward::shown(&mac.st), None);
    assert_eq!(invoke(&w, "local_probe", json!({})), Ok(json!("ran on this computer")));
    let logs = invoke(&w, "get_logs_info", json!({})).unwrap();
    assert!(under(&logs_folder(&logs), mac.dir.path()), "{logs}");
    assert_eq!(invoke(&w, "host_select", json!({ "hostId": "not-a-computer-of-the-account" })),
               Err(json!("That computer isn't signed in to your Hersir Cloud account.")));
}

#[test]
fn the_window_own_list_is_the_same_as_window_own_in_src_api_ts() {
    let api = include_str!("../../../src/api.ts");
    let line = api.lines().find(|l| l.starts_with("const WINDOW_OWN = /^(")).expect("WINDOW_OWN in src/api.ts");
    let inner = &line["const WINDOW_OWN = /^(".len()..line.rfind(")/").unwrap()];
    let mut exact = vec![];
    let mut prefix = vec![];
    for alt in inner.split('|') {
        match alt.strip_suffix('$') {
            Some(e) => exact.push(e.to_string()),
            None => prefix.push(alt.to_string()),
        }
    }
    // on every command, the window's regex (a prefix unless it ends with $) and forward::window_own agree
    let names: Vec<String> = dispatch::ALLOWED.iter().chain(dispatch::HOST_ONLY).map(|s| s.to_string()).collect();
    let differ: Vec<&String> = names.iter().filter(|n| {
        let ts = exact.iter().any(|e| *n == e) || prefix.iter().any(|p| n.starts_with(p.as_str()));
        ts != forward::window_own(n)
    }).collect();
    assert!(differ.is_empty(), "WINDOW_OWN and forward::window_own differ on {differ:?}");
}

#[test]
fn tauri_stays_pinned_to_its_minor_version_for_the_forwarding_handler() {
    let toml = include_str!("../../Cargo.toml");
    let line = toml.lines().find(|l| l.starts_with("tauri = {")).expect("tauri in Cargo.toml");
    assert!(line.contains("version = \"~2.12\""), "{line}");
    let lock = include_str!("../../../Cargo.lock");
    let at = lock.find("\nname = \"tauri\"\n").expect("tauri in Cargo.lock");
    let version = lock[at..].lines().nth(2).unwrap();
    assert!(version.starts_with("version = \"2.12."), "{version}");
}
