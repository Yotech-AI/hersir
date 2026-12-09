//! hersir-tui on the fake Hersir (`hersir::open`, the real `Source`), drawn on a test screen as the program's loop does it
//! (`pump`: what Hersir says goes to the app, it loads again what changed, one draw): the real board within a second, a
//! card moved shows without a key press and loads only what the window loads again, two at once, "Reconnecting…" and
//! back on the same view, waiting longer each time, a refused call's sentence, and the status bar's counts. Runs (GA-409):
//! At work changes within a second as runs start and end, a live run's events show within a second in order and once,
//! and after Hersir restarts during a live run its log goes on without missing or doubled events.
use crate::fake::{self, FakeHersir, HOST, Hello, KEY, NOT_THE_KEY, wait_until};
use crate::layout::card_at;
use crate::runs::{GFW_1, GFW_1_LIVE, count, demo_by, open_run, step, step_text, whole_log};
use crate::support::{NOW, Screen, demo_json, no_color};
use hersir_tui::client;
use hersir_tui::hersir::{self, HersirSource, Options, Stop};
use hersir_tui::live::Live;
use serde_json::{Value, json};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const SECOND: Duration = Duration::from_secs(1);
const IN_PROGRESS: &str = "01a1b19a-2be3-7530-93d0-5b42ffde2a7a";
const TESTING: &str = "01a1b19a-2be3-7530-93d0-5b4361a1d108";
const CONNECTED: &str = "Hersir on fake-pc";

/// Opens the fake Hersir as the program does (without starting one): the source, and what it tells the app.
fn open(fake: &FakeHersir) -> (HersirSource, Receiver<Live>) {
    let (tx, rx) = mpsc::channel();
    let options = Options { data_dir: fake.dir.clone(), start: false };
    match hersir::open(options, &|_| {}, move |live| {
        let _ = tx.send(live);
    }) {
        Ok(source) => (source, rx),
        Err(Stop(why)) => panic!("hersir-tui didn't connect: {why}"),
    }
}

pub fn screen(fake: &FakeHersir, w: u16, h: u16) -> (Screen, Receiver<Live>) {
    let (source, rx) = open(fake);
    (Screen::with(Box::new(source), no_color(), w, h), rx)
}

/// The program's loop, until `done` or `within`: what Hersir said goes to the app, what changed loads again once, then
/// one draw. Whether `done` came.
pub fn pump(s: &mut Screen, rx: &Receiver<Live>, within: Duration, done: impl Fn(&Screen) -> bool) -> bool {
    let end = Instant::now() + within;
    loop {
        if done(s) {
            return true;
        }
        let now = Instant::now();
        if now >= end {
            return false;
        }
        match rx.recv_timeout((end - now).min(Duration::from_millis(50))) {
            Ok(live) => {
                s.app.live(live);
                while let Ok(more) = rx.try_recv() {
                    s.app.live(more);
                }
                s.app.refresh();
                s.app.data.now = NOW;
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
        s.draw();
    }
}

#[track_caller]
pub fn pump_until(s: &mut Screen, rx: &Receiver<Live>, within: Duration, what: &str, done: impl Fn(&Screen) -> bool) {
    assert!(pump(s, rx, within, done), "waited {within:?} for {what}:\n{}", s.text());
}

/// The rows with the Chief's session blanked, below its pane's header.
fn without_session(s: &Screen) -> Vec<String> {
    let a = s.app.areas[0];
    let inside = |x: usize, y: usize| a.width > 0 && y as u16 > a.y && (y as u16) < a.y + a.height && x as u16 >= a.x && (x as u16) < a.x + a.width;
    s.rows().iter().enumerate().map(|(y, r)| r.chars().enumerate().map(|(x, c)| if inside(x, y) { ' ' } else { c }).collect()).collect()
}

fn task(identifier: &str) -> Value {
    demo_json("get_task")["$answers"].as_object().unwrap().values().find(|t| t["identifier"] == identifier).unwrap().clone()
}

fn open_card(s: &mut Screen, id: &str) {
    let (x, y) = card_at(s, id).unwrap_or_else(|| panic!("{id} on the board:\n{}", s.text()));
    s.click(x, y);
    s.click(x, y);
    assert_eq!(s.view(), "card", "{id} opened");
}

#[test]
fn the_real_board_shows_within_a_second_with_the_same_cards_as_the_window() {
    let fake = FakeHersir::start();
    let t = Instant::now();
    let (mut s, rx) = screen(&fake, 160, 30);
    let took = t.elapsed();
    assert!(took < SECOND, "the board took {took:?}");
    // the fake answers with the demo data: every row the same as the same data shown without Hersir, but the connection
    // and the Chief's session below its pane's header (GA-413: the fake's terminal says only "hello")
    let demo = Screen::new(160, 30);
    assert_eq!(without_session(&s)[..29], without_session(&demo)[..29], "\n{}", s.text());
    // the Chief's pane opened its session (C2) on the Chief's own Runs on, attached (C1), and its output shows and is
    // acknowledged, without waiting for an answer
    let b = s.app.areas[0];
    assert!(fake.calls().contains(&("chief_terminal_open".to_string(), json!({"cols": b.width, "rows": b.height - 1, "runsOn": null, "fresh": false, "name": null}))),
        "{:?}", fake.calls());
    assert!(fake.requests().iter().any(|r| r["method"] == "attach" && r["params"]["id"] == "demo-chief-terminal"), "{:?}", fake.requests());
    pump_until(&mut s, &rx, SECOND, "the Chief's output", |s| s.row(1).starts_with("hello"));
    assert!(wait_until(SECOND, || fake.calls().contains(&("terminal_ack".to_string(), json!({"id": "demo-chief-terminal", "bytes": 5})))),
        "{:?}", fake.calls());
    let ack = fake.requests().into_iter().find(|r| r["params"]["cmd"] == "terminal_ack").unwrap();
    assert!(ack.get("id").is_none(), "an acknowledgement is a notification, with no answer to wait for: {ack}");
    let bar = s.row(29);
    assert!(bar.contains("◆ 8 need you") && bar.contains("● 3 at work") && bar.contains(CONNECTED), "{bar}");
    // it said hello with the key, and watches what it shows
    assert_eq!(fake.hellos().len(), 1);
    assert_eq!(fake.hellos()[0]["token"], KEY);
    // (a live run's new events too, for At work and a run's log: GA-409; the chats' events for the Inbox: GA-410)
    assert_eq!(fake.watches(), vec![hersir_tui::live::WATCH.iter().map(|e| e.to_string()).collect::<Vec<_>>()]);
    // (the Chief's terminals: GA-413; and Settings' backups, restores and updates: GA-415)
    assert_eq!(
        hersir_tui::live::WATCH,
        [
            "rows-changed",
            "runs-changed",
            "run-events",
            "chat-events",
            "chat-changed",
            "terminals-changed",
            "backups-changed",
            "restore-changed",
            "update-changed"
        ]
    );
    // with the window's commands and arguments
    let calls = fake.calls();
    for (cmd, args) in [
        ("you_id", json!({})),
        ("list_teams", json!({})),
        ("list_projects", json!({})),
        ("list_tasks", json!({"filter": {"projectId": null, "openOnly": false}})),
        ("live_runs", json!({})),
        ("list_chat_threads", json!({"limit": null})),
        ("get_team", json!({"id": null})),
    ] {
        assert!(calls.contains(&(cmd.to_string(), args.clone())), "{cmd} {args} not called: {calls:?}");
    }
}

#[test]
fn a_card_moved_in_the_window_shows_without_a_key_press_and_loads_only_what_the_window_loads() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 160, 30);
    s.assert_shows("Backlog 3");
    s.assert_shows("In progress 3");
    let before = fake.calls().len();
    // the window moves KADE-4 to In progress: Hersir writes the card and says so
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-4", IN_PROGRESS, "in_progress"));
    let t = Instant::now();
    assert_eq!(fake.emit("rows-changed", json!({"table": "tasks"})), 1);
    pump_until(&mut s, &rx, SECOND, "the card in its new column", |s| s.shows("Backlog 2") && s.shows("In progress 4"));
    assert!(t.elapsed() < SECOND, "{:?}", t.elapsed());
    // as the window: the reads that show the tasks table, once (the cards, and the Inbox's chats); not the team, the
    // projects or the runs
    // (the Chief's pane acknowledging its terminal's output, GA-413, isn't a read)
    let mut called: Vec<String> = fake.called_since(before).into_iter().filter(|c| !c.starts_with("terminal_")).collect();
    called.sort();
    assert_eq!(called, ["list_chat_threads", "list_tasks"]);
    // a run starts: the runs at work, only
    let before = fake.calls().len();
    fake.answer("live_runs", json!([{"runId": "r1", "taskId": "t1", "agentId": "a1"}]));
    assert_eq!(fake.emit("runs-changed", json!({"id": "r1"})), 1);
    pump_until(&mut s, &rx, SECOND, "one at work", |s| s.row(29).contains("● 1 at work"));
    assert_eq!(fake.called_since(before), ["live_runs"]);
    // a write of a table nothing here shows: nothing loads
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "docs"}));
    pump(&mut s, &rx, Duration::from_millis(300), |_| false);
    assert_eq!(fake.called_since(before), Vec::<String>::new());
    // a write that doesn't name its table: everything, as the window does
    fake.emit("rows-changed", json!({}));
    pump(&mut s, &rx, Duration::from_millis(300), |_| false);
    assert!(fake.called_since(before).contains(&"list_tasks".to_string()));
    // no polling: nothing is asked while nothing changes
    let before = fake.calls().len();
    pump(&mut s, &rx, Duration::from_millis(700), |_| false);
    assert_eq!(fake.called_since(before), Vec::<String>::new());
}

#[test]
fn the_board_keeps_its_card_selected_and_an_open_card_loads_again_by_its_id() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 160, 30);
    // GFW-1 selected, under KADE-1 in In progress; KADE-1 moves to Testing
    let (x, y) = card_at(&s, "GFW-1").unwrap();
    s.click(x, y);
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-1", TESTING, "testing"));
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "KADE-1 in Testing", |s| s.shows("In progress 2") && s.shows("Testing 2"));
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-1");
    // the card is renamed: it loads again by its id, where it was
    let gfw1 = task("GFW-1");
    let mut renamed = gfw1.clone();
    renamed["title"] = json!("Mollie webhook: renamed in the window");
    fake.answer("get_task", renamed);
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "the new title", |s| s.shows("renamed in the window"));
    assert_eq!(s.view(), "card");
    let calls = fake.calls();
    assert!(calls[before..].contains(&("get_task".to_string(), json!({"id": gfw1["id"]}))), "{:?}", &calls[before..]);
    // a comment: its comments only, of this card
    let before = fake.calls().len();
    fake.emit("rows-changed", json!({"table": "comments"}));
    pump(&mut s, &rx, Duration::from_millis(300), |_| false);
    assert_eq!(fake.calls()[before..], [("list_comments".to_string(), json!({"taskId": gfw1["id"]}))]);
}

#[test]
fn two_at_once_both_stay_live() {
    let fake = FakeHersir::start();
    let (mut a, rx_a) = screen(&fake, 160, 30);
    let (mut b, rx_b) = screen(&fake, 120, 30);
    assert_eq!(fake.connections(), 2);
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-4", IN_PROGRESS, "in_progress"));
    assert_eq!(fake.emit("rows-changed", json!({"table": "tasks"})), 2);
    pump_until(&mut a, &rx_a, SECOND, "the move in the first", |s| s.shows("Backlog 2"));
    pump_until(&mut b, &rx_b, SECOND, "the move in the second", |s| s.shows("Backlog 2"));
    fake.answer("live_runs", json!([]));
    assert_eq!(fake.emit("runs-changed", json!({})), 2);
    pump_until(&mut a, &rx_a, SECOND, "no agent at work in the first", |s| s.shows("No agent at work"));
    pump_until(&mut b, &rx_b, SECOND, "no agent at work in the second", |s| s.shows("No agent at work"));
}

#[test]
fn hersir_quitting_shows_reconnecting_and_its_start_brings_back_the_same_view() {
    let mut fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 160, 30);
    open_card(&mut s, "GFW-1");
    s.assert_shows(CONNECTED);
    fake.quit();
    pump_until(&mut s, &rx, 2 * SECOND, "Reconnecting…", |s| s.row(29).contains("Reconnecting…"));
    s.assert_hides(CONNECTED);
    // a call meanwhile says so, and nothing ends
    let e = s.app.source.call("you_id", json!({})).unwrap_err();
    assert_eq!(e.0, hersir::NOT_CONNECTED);
    s.keys("j k");
    assert!(!s.app.quit);
    // what changed while Hersir was away shows once it is back, on the same card
    let mut renamed = task("GFW-1");
    renamed["title"] = json!("Mollie webhook: renamed while Hersir was away");
    fake.answer("get_task", renamed);
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-4", IN_PROGRESS, "in_progress"));
    let hellos = fake.hellos().len();
    std::thread::sleep(Duration::from_millis(300));
    let before = fake.calls().len();
    fake.listen();
    pump_until(&mut s, &rx, 10 * SECOND, "back on the card", |s| s.row(29).contains(CONNECTED) && s.shows("renamed while Hersir was away"));
    assert_eq!(s.view(), "card");
    assert!(fake.hellos().len() > hellos);
    assert_eq!(fake.watches().len(), 2, "it watches again");
    // everything loads again, as nothing was heard meanwhile
    let called = fake.called_since(before);
    for cmd in ["you_id", "list_teams", "list_projects", "list_tasks", "live_runs", "list_chat_threads", "get_team", "get_task"] {
        assert!(called.iter().any(|c| c == cmd), "{cmd} not loaded again: {called:?}");
    }
    s.keys("Esc");
    s.assert_shows("Backlog 2");
    // a restart (the connection ends, Hersir listens on): back by itself, live again
    fake.drop_all();
    pump_until(&mut s, &rx, 2 * SECOND, "Reconnecting… after a restart", |s| s.row(29).contains("Reconnecting…"));
    pump_until(&mut s, &rx, 5 * SECOND, "back after a restart", |s| s.row(29).contains(CONNECTED));
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-4", TESTING, "testing"));
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "live after the restart", |s| s.shows("Testing 2"));
    // q closes hersir-tui only: Hersir keeps running
    s.keys("q");
    assert!(s.app.quit);
    assert!(client::answers(&fake.socket()));
}

#[test]
fn reconnecting_waits_longer_each_time_and_says_why_when_hersir_refuses() {
    assert_eq!(hersir::RETRY_FIRST, Duration::from_millis(250));
    assert_eq!(hersir::RETRY_MAX, Duration::from_secs(5));
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 160, 30);
    // Hersir answers no hello (it is quitting): each try waits twice as long as the one before
    fake.set_hello(Hello::Close);
    let n = fake.hellos().len();
    let lost = Instant::now();
    fake.drop_all();
    assert!(wait_until(6 * SECOND, || fake.hellos().len() >= n + 4), "{} tries", fake.hellos().len() - n);
    let times = fake.hello_times()[n..n + 4].to_vec();
    let first = times[0] - lost;
    assert!(first >= Duration::from_millis(200) && first < Duration::from_millis(700), "first try after {first:?}");
    let gaps: Vec<Duration> = times.windows(2).map(|w| w[1] - w[0]).collect();
    for (gap, want) in gaps.iter().zip([500u64, 1000, 2000]) {
        let want = Duration::from_millis(want);
        assert!(*gap >= want.mul_f32(0.8) && *gap < want + Duration::from_millis(600), "gaps {gaps:?}");
    }
    // a key Hersir refuses (it made a new one): its sentence in the status line, and it tries on
    fake::keychain(&fake.dir, Some("a key Hersir replaced"));
    fake.set_hello(Hello::welcome());
    pump_until(&mut s, &rx, 6 * SECOND, "Hersir's sentence", |s| s.row(29).contains("That isn't Hersir's terminal key"));
    assert!(s.row(29).contains("Reconnecting…"), "{}", s.row(29));
    assert!(NOT_THE_KEY.starts_with("That isn't Hersir's terminal key"));
    // the keychain has the new key: back
    fake::keychain(&fake.dir, Some(KEY));
    pump_until(&mut s, &rx, 8 * SECOND, "back with the new key", |s| s.row(29).contains(CONNECTED));
}

#[test]
fn a_refused_call_shows_hersirs_sentence_until_the_next_key_and_hersir_tui_goes_on() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 160, 30);
    let sentence = "You can't open this card: it moved to another team.";
    fake.refuse("get_task", sentence, "refused");
    open_card(&mut s, "GFW-1");
    let bar = s.row(29);
    assert!(bar.contains(sentence), "{bar}");
    assert!(bar.contains(CONNECTED), "{bar}");
    // the next key: the counts again
    s.keys("Esc");
    assert!(!s.app.quit);
    assert_eq!(s.view(), "board");
    let bar = s.row(29);
    assert!(!bar.contains(sentence) && bar.contains("◆ 8 need you"), "{bar}");
    // still live
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-4", IN_PROGRESS, "in_progress"));
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "live after a refusal", |s| s.shows("Backlog 2"));
}

/// The window's Inbox count (src/lib/inbox.ts, `inboxCount`), written again here from its rules: the open cards on hold
/// whose question isn't with the Chief, and those in Review or Deploy on you; and the chats that wait for you.
fn inbox_count(tasks: &Value, chats: &Value, you: &str) -> usize {
    let needs = |t: &Value| {
        let cat = t["stateCategory"].as_str().unwrap_or_default();
        if cat == "done" || cat == "cancelled" {
            return false;
        }
        let hold = t["hold"].as_str().is_some_and(|h| !h.is_empty());
        let with_lead = t["withLead"].as_bool().unwrap_or(false);
        (hold && !with_lead) || ((cat == "review" || cat == "deploy") && t["assigneeId"] == you)
    };
    let waits = |c: &Value| {
        let kind = c["kind"].as_str().is_some_and(|k| !k.is_empty());
        (kind && c["waiting"].as_bool().unwrap_or(false)) || c["pendingActions"].as_i64().unwrap_or(0) > 0
    };
    tasks.as_array().unwrap().iter().filter(|t| needs(t)).count() + chats.as_array().unwrap().iter().filter(|c| waits(c)).count()
}

#[test]
fn the_status_bar_counts_as_the_windows_inbox_and_live_runs() {
    let fake = FakeHersir::start();
    let chats = json!([
        {"id": "a", "kind": "question", "waiting": true, "updatedAt": 1, "pendingActions": 0},
        {"id": "b", "kind": "approval", "waiting": false, "updatedAt": 2, "pendingActions": 0},
        {"id": "c", "kind": null, "waiting": true, "updatedAt": 3, "pendingActions": 0},
        {"id": "d", "kind": null, "waiting": false, "updatedAt": 4, "pendingActions": 2},
        {"id": "e", "kind": "approval", "waiting": true, "updatedAt": 5, "pendingActions": 1},
        {"id": "f", "kind": "", "waiting": true, "updatedAt": 6}
    ]);
    fake.answer("list_chat_threads", chats.clone());
    // two runs of one agent: two at work, as live_runs has them
    let runs = json!([
        {"runId": "r1", "taskId": "t1", "agentId": "same"},
        {"runId": "r2", "taskId": "t2", "agentId": "same"},
        {"runId": "r3", "taskId": "t3", "agentId": "other"}
    ]);
    fake.answer("live_runs", runs);
    let (mut s, rx) = screen(&fake, 160, 30);
    let tasks = demo_json("list_tasks");
    let want = inbox_count(&tasks, &chats, fake::YOU);
    assert_eq!(want, 6 + 3);
    assert_eq!(s.app.data.needs_count(), want);
    let bar = s.row(29);
    assert!(bar.contains(&format!("◆ {want} need you")) && bar.contains("● 3 at work") && bar.contains(&format!("Hersir on {HOST}")), "{bar}");
    // a chat answered: one less, once the chats load again
    let mut fewer = chats.clone();
    fewer[0]["waiting"] = json!(false);
    fake.answer("list_chat_threads", fewer.clone());
    fake.emit("rows-changed", json!({"table": "chat_threads"}));
    let want = inbox_count(&tasks, &fewer, fake::YOU);
    pump_until(&mut s, &rx, SECOND, "one need less", |s| s.row(29).contains(&format!("◆ {want} need you")));
    // a card put on hold: one more
    let mut held = tasks.clone();
    let kade4 = held.as_array_mut().unwrap().iter_mut().find(|t| t["identifier"] == "KADE-4").unwrap();
    kade4["hold"] = json!("needs_decision");
    fake.answer("list_tasks", held.clone());
    fake.emit("rows-changed", json!({"table": "tasks"}));
    let want = inbox_count(&held, &fewer, fake::YOU);
    pump_until(&mut s, &rx, SECOND, "one need more", |s| s.row(29).contains(&format!("◆ {want} need you")));
}

// Runs (GA-409): At work and a run's log on the fake Hersir, live.

/// Whether row `y` of the screen holds `text`.
fn row_has(s: &Screen, y: u16, text: &str) -> bool {
    s.row(y).contains(text)
}

#[test]
fn at_work_changes_within_a_second_when_a_run_starts_or_ends() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 120, 30);
    s.keys("w");
    assert_eq!(s.view(), "work");
    s.assert_shows("At work 3");
    s.assert_shows("Mollie webhook: retry failed payment updates");
    // GFW-1's run ends: the window's live_runs has two
    let live = demo_json("live_runs");
    let fewer: Vec<Value> = live.as_array().unwrap().iter().filter(|r| r["runId"] != GFW_1_LIVE).cloned().collect();
    fake.answer("live_runs", Value::Array(fewer));
    let t = Instant::now();
    fake.emit("runs-changed", json!({}));
    pump_until(&mut s, &rx, SECOND, "GFW-1's run gone from At work", |s| s.shows("At work 2") && !s.shows("Mollie webhook"));
    assert!(t.elapsed() < SECOND, "{:?}", t.elapsed());
    assert!(s.row(29).contains("● 2 at work"));
    // and one starts
    fake.answer("live_runs", live);
    let t = Instant::now();
    fake.emit("runs-changed", json!({}));
    pump_until(&mut s, &rx, SECOND, "GFW-1's run back in At work", |s| s.shows("At work 3") && s.shows("Mollie webhook: retry failed payment updates"));
    assert!(t.elapsed() < SECOND, "{:?}", t.elapsed());
    // its last line follows its log
    let t = Instant::now();
    fake.emit("run-events", json!({"runId": GFW_1_LIVE, "events": [step(24)]}));
    pump_until(&mut s, &rx, SECOND, "GFW-1's last line", |s| s.shows(&step_text(24)));
    assert!(t.elapsed() < SECOND, "{:?}", t.elapsed());
}

#[test]
fn a_live_runs_new_events_show_within_a_second_in_order_and_once() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 120, 30);
    s.keys("w G Enter");
    assert_eq!(s.view(), "run");
    assert!(s.row(0).contains("● GFW-1 · Backend Agent · Running"), "{}", s.row(0));
    // following: each new event at the end (the pane's last row) within a second, without a key
    for seq in 24..32 {
        let t = Instant::now();
        fake.emit("run-events", json!({"runId": GFW_1_LIVE, "events": [step(seq)]}));
        pump_until(&mut s, &rx, SECOND, "the new event at the end", |s| row_has(s, 28, &step_text(seq)));
        assert!(t.elapsed() < SECOND, "{seq}: {:?}", t.elapsed());
    }
    // a batch, as Hersir sends them at most every 250 ms, and one it has already
    fake.emit("run-events", json!({"runId": GFW_1_LIVE, "events": [step(31), step(32), step(33), step(34)]}));
    pump_until(&mut s, &rx, SECOND, "the batch", |s| row_has(s, 28, &step_text(34)));
    // another run's events don't show here
    fake.emit("run-events", json!({"runId": "demo-run-kade-6-1", "events": [{"seq": 50, "event": {"kind": "tool_use", "name": "Bash", "summary": "not-this-run"}}]}));
    pump(&mut s, &rx, Duration::from_millis(300), |_| false);
    let lines = whole_log(&mut s);
    for seq in 24..=34 {
        assert_eq!(count(&lines, &step_text(seq)), 1, "{seq} once:\n{}", lines.join("\n"));
    }
    let at = |seq: u64| lines.iter().position(|l| l.contains(&step_text(seq))).unwrap();
    assert!((24..34).all(|seq| at(seq) < at(seq + 1)), "in order:\n{}", lines.join("\n"));
    assert_eq!(count(&lines, "not-this-run"), 0);
    // nothing was missing: it never asked for the events after one
    let after: Vec<Value> = fake.calls().iter().filter(|(c, _)| c == "run_events").map(|(_, a)| a["afterSeq"].clone()).collect();
    assert!(after.iter().all(Value::is_null), "{after:?}");
}

#[test]
fn after_hersir_restarts_during_a_live_run_its_log_goes_on_without_missing_or_doubled_events() {
    let mut fake = FakeHersir::start();
    let mut log: Vec<Value> = demo_by("run_events", GFW_1_LIVE).as_array().unwrap().clone();
    fake.run_log(GFW_1_LIVE, log.clone());
    let (mut s, rx) = screen(&fake, 120, 30);
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    // two events come live
    log.extend([step(24), step(25)]);
    fake.run_log(GFW_1_LIVE, log.clone());
    fake.emit("run-events", json!({"runId": GFW_1_LIVE, "events": [step(24), step(25)]}));
    pump_until(&mut s, &rx, SECOND, "25 at the end", |s| row_has(s, 28, &step_text(25)));
    // Hersir restarts (the connection ends, it listens on); the run goes on meanwhile
    fake.drop_all();
    pump_until(&mut s, &rx, 2 * SECOND, "Reconnecting…", |s| s.row(29).contains("Reconnecting…"));
    log.extend((26..=30).map(step));
    fake.run_log(GFW_1_LIVE, log.clone());
    let before = fake.calls().len();
    pump_until(&mut s, &rx, 5 * SECOND, "back, with what came meanwhile", |s| s.row(29).contains(CONNECTED) && row_has(s, 28, &step_text(30)));
    let asked = |fake: &FakeHersir, from: usize| -> Vec<Value> {
        fake.calls()[from..].iter().filter(|(c, a)| c == "run_events" && a["runId"] == GFW_1_LIVE).map(|(_, a)| a["afterSeq"].clone()).collect()
    };
    assert_eq!(asked(&fake, before), vec![json!(25)], "it asks from the last event it had");
    // the next batch overlaps what it got meanwhile
    log.extend((31..=32).map(step));
    fake.run_log(GFW_1_LIVE, log.clone());
    fake.emit("run-events", json!({"runId": GFW_1_LIVE, "events": [step(29), step(30), step(31), step(32)]}));
    pump_until(&mut s, &rx, SECOND, "32 at the end", |s| row_has(s, 28, &step_text(32)));
    // Hersir quits, and starts again later
    fake.quit();
    pump_until(&mut s, &rx, 2 * SECOND, "Reconnecting… after a quit", |s| s.row(29).contains("Reconnecting…"));
    log.extend((33..=36).map(step));
    fake.run_log(GFW_1_LIVE, log.clone());
    std::thread::sleep(Duration::from_millis(300));
    let before = fake.calls().len();
    fake.listen();
    pump_until(&mut s, &rx, 10 * SECOND, "back after a quit, with what came meanwhile", |s| s.row(29).contains(CONNECTED) && row_has(s, 28, &step_text(36)));
    assert_eq!(asked(&fake, before), vec![json!(32)]);
    // live again
    log.push(step(37));
    fake.run_log(GFW_1_LIVE, log.clone());
    fake.emit("run-events", json!({"runId": GFW_1_LIVE, "events": [step(37)]}));
    pump_until(&mut s, &rx, SECOND, "37 at the end", |s| row_has(s, 28, &step_text(37)));
    // every event once, in order
    let lines = whole_log(&mut s);
    for seq in 24..=37 {
        assert_eq!(count(&lines, &step_text(seq)), 1, "{seq} once:\n{}", lines.join("\n"));
    }
    let at = |seq: u64| lines.iter().position(|l| l.contains(&step_text(seq))).unwrap();
    assert!((24..37).all(|seq| at(seq) < at(seq + 1)), "in order:\n{}", lines.join("\n"));
    assert_eq!(count(&lines, "Read resources/views/admin/orders/index.blade.php"), 1, "the demo's last event once");
    assert_eq!(count(&lines, "I'll pick up where the last run stopped"), 1, "the demo's first text once");
}

/// GA-423, on the real client: Hersir's `terminal-taken` for the Chief's terminal makes the pane say where the Chief is,
/// `terminals-changed` keeps that right while it shows elsewhere, and Enter in the pane attaches again.
#[test]
fn the_chiefs_pane_hears_terminal_taken_and_terminals_changed_from_hersir_and_enter_attaches_again() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 160, 30);
    let attaches = || fake.requests().iter().filter(|r| r["method"] == "attach").count();
    pump_until(&mut s, &rx, SECOND, "the Chief's pane attached", |_| attaches() == 1);
    let id = hersir_tui::demo::DEMO_TERMINAL;
    fake.take(id, "window");
    pump_until(&mut s, &rx, SECOND, "the window's sentence", |s| s.shows("The Chief is shown in the window."));
    assert!(s.shows("Enter: show it here"), "{}", s.text());
    fake.emit("terminals-changed", json!([{"id": id, "name": "Chief", "ended": null, "attachedTo": null}]));
    pump_until(&mut s, &rx, SECOND, "nowhere", |s| s.shows("The Chief isn't shown anywhere."));
    fake.emit("terminals-changed", json!([{"id": id, "name": "Chief", "ended": null, "attachedTo": "hersir-tui"}]));
    pump_until(&mut s, &rx, SECOND, "another hersir-tui", |s| s.shows("The Chief is shown in another hersir-tui."));
    assert_eq!(attaches(), 1, "none of it takes the Chief back");
    s.keys("Tab");
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    let calls = fake.calls().len();
    s.keys("Enter");
    pump_until(&mut s, &rx, SECOND, "attached again", |s| attaches() == 2 && !s.shows("Enter: show it here"));
    let after: Vec<String> = fake.calls()[calls..].iter().map(|(c, _)| c.clone()).collect();
    assert!(after.iter().any(|c| c == "terminal_resize"), "the pane's size after it: {after:?}");
    assert!(!after.iter().any(|c| c == "terminal_input"), "Enter isn't typed into the CLI: {after:?}");
}
