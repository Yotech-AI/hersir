//! Runs (card 6): At work (every run going now, with its card, agent, column, time and last line, live), a run's log (as
//! the window's run panel shows it: text, tool calls with their results folded, refused calls, notes, the end and the
//! outcome; following its end as `tail -f`; events in `seq` order once each, asking again after a gap or a reconnect;
//! the last 500 kept; a long log scrolls fast), a card's runs (newest first, Enter opens one), their keys, and their
//! layout at 160, 120, 80 and 60 columns. On the demo data, or a source that answers like Hersir (`Scripted`); the fake
//! Hersir's tests (live events within a second, a restart during a live run) are in live.rs.
use crate::support::{NOW, Screen, demo_json, no_color, snapshot};
use hersir_tui::demo::DemoSource;
use hersir_tui::keys::{GLOBAL, KeyHelp};
use hersir_tui::live::Live;
use hersir_tui::source::{Answer, Connection, Source};
use hersir_tui::theme::{Colors, Mode, Theme};
use hersir_tui::ui::MOUSE;
use hersir_tui::views::{self, Ctx, Route, VIEWS};
use ratatui::crossterm::event::{KeyModifiers, MouseEventKind};
use ratatui::style::Modifier;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const GFW_1: &str = "01a1b19a-2beb-73fc-aa11-bdbd64248494";
/// GFW-1's run that works now, and its earlier one (2,400 events, the last 500 given).
pub const GFW_1_LIVE: &str = "demo-run-gfw-1-2";
const GFW_1_DONE: &str = "demo-run-gfw-1-1";
const GFW_2: &str = "01a1b19a-2bec-7456-b39c-26558476a7aa";
const GFW_8: &str = "demo-task-gfw-8";
const GFW_8_QA: &str = "demo-run-gfw-8-2";
const KADE_6_LIVE: &str = "demo-run-kade-6-1";
const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

/// The runs at work in the demo, newest first: card, title, agent, column, time and last line.
const AT_WORK: &[[&str; 6]] = &[
    ["KADE-6", "Invoice PDF: client logo and IBAN in the footer", "Frontend Agent", "In progress", "2 min", "Read resources/views/pdf/invoice.blade.php"],
    ["KADE-2", "Rate limit the public tracking endpoint", "QA Agent", "Testing", "6 min", "Bash npx playwright test tests/tracking.spec.ts"],
    ["GFW-1", "Mollie webhook: retry failed payment updates", "Backend Agent", "In progress", "14 min", "Read resources/views/admin/orders/index.blade.php"],
];

// ---------------------------------------------------------------------------------------------------------------------
// What the tests share

/// What `Scripted` answers instead of the demo data, and every call it got.
#[derive(Default)]
pub struct Script {
    pub calls: Vec<(String, Value)>,
    pub live_runs: Option<Value>,
    /// A run's whole log (`{seq, event}`, oldest first): `run_events` answers from it as Hersir does (after `afterSeq`,
    /// at most the last 500).
    pub logs: HashMap<String, Vec<Value>>,
    /// `list_runs` for a card.
    pub runs: HashMap<String, Value>,
}

/// The demo data, with what the script says instead.
pub struct Scripted {
    demo: DemoSource,
    pub script: Arc<Mutex<Script>>,
}

impl Source for Scripted {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        let mut s = self.script.lock().unwrap();
        s.calls.push((cmd.to_string(), args.clone()));
        match cmd {
            "live_runs" if s.live_runs.is_some() => return Ok(s.live_runs.clone().unwrap()),
            "run_events" => {
                if let Some(log) = s.logs.get(args["runId"].as_str().unwrap_or_default()) {
                    return Ok(Value::Array(events_after(log, args["afterSeq"].as_u64())));
                }
            }
            "list_runs" => {
                if let Some(runs) = s.runs.get(args["taskId"].as_str().unwrap_or_default()) {
                    return Ok(runs.clone());
                }
            }
            _ => {}
        }
        drop(s);
        self.demo.call(cmd, args)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }
}

/// Hersir's `run_events`: the events numbered after `after` (all for None), at most the last 500.
pub fn events_after(log: &[Value], after: Option<u64>) -> Vec<Value> {
    let mut out: Vec<Value> = log.iter().filter(|e| after.is_none_or(|a| e["seq"].as_u64().unwrap() > a)).cloned().collect();
    let cut = out.len().saturating_sub(500);
    out.split_off(cut)
}

fn scripted(w: u16, h: u16, script: Script) -> (Screen, Arc<Mutex<Script>>) {
    let script = Arc::new(Mutex::new(script));
    let source = Scripted { demo: DemoSource::at(NOW), script: script.clone() };
    (Screen::with(Box::new(source), no_color(), w, h), script)
}

/// The demo's answer for `cmd` by its `$by` value.
pub fn demo_by(cmd: &str, key: &str) -> Value {
    demo_json(cmd)["$answers"][key].clone()
}

/// The `run_events` calls a script got, by their `afterSeq` (None for all).
fn asked_after(script: &Arc<Mutex<Script>>, run: &str) -> Vec<Option<u64>> {
    script.lock().unwrap().calls.iter().filter(|(c, a)| c == "run_events" && a["runId"] == run).map(|(_, a)| a["afterSeq"].as_u64()).collect()
}

/// Opens `route` in the board's pane, focused, as a key or a click there does.
pub fn open(s: &mut Screen, route: Route) {
    let view = {
        let app = &s.app;
        let ctx = Ctx { source: &*app.source, data: &app.data, theme: &app.theme, focused: true };
        views::open(&route, &ctx).expect("the view opens")
    };
    s.app.panes[1].stack.push(view);
    s.app.focus = 1;
    s.draw();
}

pub fn open_run(s: &mut Screen, task: &str, run: &str) {
    open(s, Route::item("run", format!("{task}/{run}")));
    assert_eq!(s.view(), "run");
}

pub fn ev(seq: u64, event: Value) -> Value {
    json!({ "seq": seq, "event": event })
}

pub fn tool(name: &str, summary: &str) -> Value {
    json!({ "kind": "tool_use", "name": name, "summary": summary })
}

fn result(preview: &str, is_error: bool) -> Value {
    json!({ "kind": "tool_result", "is_error": is_error, "preview": preview })
}

/// A tool call that names its `seq`, so each shows once with its number: `Bash step 00042 done`.
pub fn step(seq: u64) -> Value {
    ev(seq, tool("Bash", &format!("step {seq:05} done")))
}

pub fn step_text(seq: u64) -> String {
    format!("Bash step {seq:05} done")
}

/// Hersir says a live run has new events (`run-events`), and the app takes it as the program's loop does.
pub fn push_events(s: &mut Screen, run: &str, events: Vec<Value>) {
    push(s, Live::Event { name: "run-events".into(), payload: json!({ "runId": run, "events": events }) });
}

/// As the program's loop: what Hersir said goes to the app, what changed loads, one draw (at the tests' time).
fn push(s: &mut Screen, live: Live) {
    s.app.live(live);
    s.app.refresh();
    s.app.data.now = NOW;
    s.draw();
}

/// The rows of the focused pane, each without its trailing spaces.
pub fn pane_lines(s: &Screen) -> Vec<String> {
    let a = s.app.areas[s.app.focus];
    let buf = s.term.backend().buffer();
    (a.y..a.y + a.height)
        .map(|y| (a.x..a.x + a.width).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string())
        .collect()
}

/// A run's whole log (the lines under its header), drawn once on a screen tall enough for all of it, then back at this
/// size.
pub fn whole_log(s: &mut Screen) -> Vec<String> {
    let (w, h) = (s.width(), s.height());
    s.resize(w, 3000);
    let lines = pane_lines(s);
    let rule = lines.iter().position(|l| l.starts_with("────")).expect("the header's rule");
    let mut log: Vec<String> = lines[rule + 1..].to_vec();
    while log.last().is_some_and(|l| l.is_empty()) {
        log.pop();
    }
    s.resize(w, h);
    log
}

/// The row of the focused pane with the selection's fill (no colour: reversed).
fn cursor_row(s: &Screen) -> Option<u16> {
    let a = s.app.areas[s.app.focus];
    (a.y..a.y + a.height).find(|&y| s.cell(a.x + 1, y).modifier.contains(Modifier::REVERSED))
}

fn selected_text(s: &Screen) -> Vec<String> {
    let a = s.app.areas[s.app.focus];
    let lines = pane_lines(s);
    (a.y..a.y + a.height).filter(|&y| s.cell(a.x + 1, y).modifier.contains(Modifier::REVERSED)).map(|y| lines[(y - a.y) as usize].trim().to_string()).collect()
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Each of `wanted` in `text`, in this order, each after the one before.
#[track_caller]
fn in_order(text: &str, wanted: &[String]) {
    let mut from = 0;
    for w in wanted {
        match text[from..].find(w.as_str()) {
            Some(at) => from += at + w.len(),
            None => panic!("{w:?} isn't in the log after where the one before it is (at {from}):\n{}", &text[from.saturating_sub(300)..(from + 1500).min(text.len())]),
        }
    }
}

/// How often `needle` is in the lines.
pub fn count(lines: &[String], needle: &str) -> usize {
    lines.iter().map(|l| l.matches(needle).count()).sum()
}

/// The window's line for a run's event (`lineOf` in src/components/RunPanel.tsx), as text; None for one it doesn't show.
/// A result that went well shows nothing there (here: folded under its call, so the test doesn't look for it); an error
/// shows its output (here: folded to its first line, `Error: …`).
fn window_line(e: &Value) -> Option<String> {
    let s = |k: &str| e[k].as_str().unwrap_or_default().to_string();
    Some(match s("kind").as_str() {
        "init" if s("model").is_empty() => "Started".into(),
        "init" => format!("Started · {}", s("model")),
        "text" => {
            let text = s("text");
            let t: Vec<&str> = text.lines().filter(|l| !l.starts_with("HERSIR_RESULT:") && !l.starts_with("GIZAI_RESULT:")).collect::<Vec<_>>();
            let t = t.join("\n").trim().replace('`', "").replace("**", "");
            if t.is_empty() {
                return None;
            }
            t
        }
        "tool_use" => format!("{} {}", s("name"), s("summary")),
        "tool_result" if e["is_error"] == true => {
            let first = s("preview").lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_string();
            format!("Error: {}", first.chars().take(40).collect::<String>())
        }
        "tool_result" => return None,
        "result" => {
            let n = e["num_turns"].as_i64().unwrap();
            let turns = if n == 1 { "1 turn".to_string() } else { format!("{n} turns") };
            if e["is_error"] == true { format!("Ended with {} · {turns}", s("subtype")) } else { format!("Done · {turns}") }
        }
        "note" => s("text"),
        "refused" => {
            let reason = s("reason");
            format!("Refused: {} {}{}", s("tool"), s("input"), if reason.is_empty() { String::new() } else { format!(" ({reason})") })
        }
        "mcp_servers" => {
            let list: Vec<String> = e["servers"].as_array().unwrap().iter().map(|x| {
                let st = x["status"].as_str().unwrap_or_default();
                format!("{} ({})", x["name"].as_str().unwrap(), if st == "connected" { "connected" } else if st.is_empty() { "failed" } else { st })
            }).collect();
            format!("MCP servers: {}", list.join(", "))
        }
        "other" if s("raw_type").starts_with("cap_exceeded") => {
            let r = s("raw_type");
            if r.ends_with(":time") { "Stopped at the time limit" } else if r.ends_with(":tools") { "Stopped at the tool-call limit" } else { "Stopped at the time or tool-call limit" }.into()
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// At work

/// The rows of each run in At work (2 from 90 columns, else 3), from its card's id.
fn work_rows(s: &Screen, id: &str) -> Vec<String> {
    let lines = pane_lines(s);
    let at = lines.iter().position(|l| l.starts_with(&format!(" ● {id} "))).unwrap_or_else(|| panic!("{id} in At work:\n{}", s.text()));
    let per = if s.app.areas[s.app.focus].width >= 90 { 2 } else { 3 };
    lines[at..at + per].to_vec()
}

#[test]
fn at_work_lists_every_run_at_work_with_its_card_agent_column_time_and_last_line() {
    // the same runs as the window's: live_runs
    let live = demo_json("live_runs");
    let tasks = demo_json("list_tasks");
    let ids: Vec<String> = live.as_array().unwrap().iter().map(|r| {
        tasks.as_array().unwrap().iter().find(|t| t["id"] == r["taskId"]).unwrap()["identifier"].as_str().unwrap().to_string()
    }).collect();
    let mut listed: Vec<String> = AT_WORK.iter().map(|r| r[0].to_string()).collect();
    listed.sort();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(listed, sorted, "the demo's runs at work");

    for &(w, h) in SIZES {
        let mut s = Screen::new(w, h);
        s.keys("w");
        assert_eq!(s.view(), "work", "w opens At work at {w}");
        let lines = pane_lines(&s);
        assert_eq!(lines[0].trim(), format!("At work {}", ids.len()), "at {w}");
        assert!(s.row(h - 1).contains(&format!("● {} at work", ids.len())), "the status bar counts as many at {w}");
        let mut ys = Vec::new();
        for [id, title, agent, column, took, last] in AT_WORK {
            let rows = work_rows(&s, id);
            let all = rows.join("\n");
            for part in [agent, column, took, last] {
                assert!(all.contains(part), "{id}'s {part:?} at {w}:\n{all}");
            }
            // the title whole, or a start of it and …
            let first = &rows[0];
            let from = first.find(id).unwrap() + id.len();
            let shown = first[from..].trim_start();
            if !shown.starts_with(title) {
                let cut = shown.split('…').next().unwrap();
                assert!(shown.contains('…') && title.starts_with(cut.trim_end()), "{id}'s title at {w}: {shown:?}");
            }
            ys.push(lines.iter().position(|l| l.starts_with(&format!(" ● {id} "))).unwrap());
        }
        assert!(ys.windows(2).all(|p| p[0] < p[1]), "newest first at {w}: {ys:?}");
        // from 90 columns the agent, column and time are on the card's line, apart from the title
        if s.app.areas[s.app.focus].width >= 90 {
            for [id, _, agent, column, took, _] in AT_WORK {
                let first = &work_rows(&s, id)[0];
                for part in [agent, column, took] {
                    assert!(first.contains(&format!(" {part}")), "{id}'s {part} on its first line at {w}: {first:?}");
                }
            }
        }
        // Esc goes back to the board
        s.keys("Esc");
        assert_eq!(s.view(), "board");
    }
}

#[test]
fn w_opens_at_work_from_every_view_but_not_while_typing_and_esc_goes_back() {
    let mut s = Screen::new(120, 30);
    let board = s.text();
    s.keys("w");
    assert_eq!(s.view(), "work");
    // w again: the same At work, not another one
    let depth = s.app.panes[1].stack.len();
    s.keys("w");
    assert_eq!(s.app.panes[1].stack.len(), depth);
    s.keys("Esc");
    assert_eq!(s.view(), "board");
    assert_eq!(s.text(), board, "back on the board as it was");
    // from a card, and back to it
    s.keys("l l j Enter");
    assert_eq!(s.view(), "card");
    s.keys("w");
    assert_eq!(s.view(), "work");
    s.keys("Esc");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-1");
    s.keys("Esc");
    // not while typing a search, on the board or in a card
    s.keys("/ w");
    assert_eq!(s.view(), "board");
    s.keys("Esc Esc");
    s.keys("l l j Enter / w");
    assert_eq!(s.view(), "card");
    s.keys("Esc Esc");
    // from the Chief's pane, its session open, w is its CLI's (GA-413); >runs opens At work in the board's pane, which
    // gets the focus
    s.keys("Tab");
    assert_eq!(s.app.focus, 0);
    s.keys("w");
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "w in the Chief's pane goes to its CLI");
    s.keys("Enter >").typed("runs").keys("Enter");
    assert_eq!(s.app.focus, 1);
    assert_eq!(s.view(), "work");
    // narrow, with the Chief's pane shown: the board's pane shows, with At work
    let mut s = Screen::new(80, 24);
    s.keys("Tab");
    s.assert_shows("Split GA-403's plan into cards");
    s.keys(">").typed("runs").keys("Enter");
    assert_eq!(s.view(), "work");
    s.assert_shows("At work 3");
    s.assert_hides("Split GA-403's plan into cards");
}

#[test]
fn a_click_on_the_status_bars_at_work_count_opens_at_work() {
    for (w, h, label) in [(160, 30, "● 3 at work"), (120, 30, "● 3 at work"), (80, 24, "● 3 at work"), (60, 24, "● 3 at work"), (40, 12, "● 3")] {
        let mut s = Screen::new(w, h);
        // what needs you isn't it (8 in the demo since the Inbox's data, GA-410)
        let (x, y) = s.find("◆ 8").unwrap();
        s.click(x, y);
        assert_eq!(s.view(), "board", "a click on what needs you at {w}");
        let (x, y) = s.find(label).unwrap_or_else(|| panic!("{label} at {w}:\n{}", s.text()));
        assert_eq!(y, h - 1, "on the status bar");
        s.click(x + 2, y);
        assert_eq!(s.view(), "work", "a click on {label:?} at {w}");
        s.assert_shows("At work 3");
        // and on it again: the same At work
        let depth = s.app.panes[1].stack.len();
        s.click(x, y);
        assert_eq!(s.app.panes[1].stack.len(), depth);
    }
}

#[test]
fn at_work_keys_and_clicks_select_a_run_and_enter_opens_its_log() {
    let mut s = Screen::new(120, 30);
    s.keys("w");
    let header = |s: &Screen| pane_lines(s)[0].clone();
    for (keys, id) in [("Enter", "KADE-6"), ("j Enter", "KADE-2"), ("j Enter", "GFW-1"), ("j Enter", "GFW-1"), ("g Enter", "KADE-6"), ("G Enter", "GFW-1"), ("k Enter", "KADE-2"), ("Home Enter", "KADE-6"), ("End Enter", "GFW-1")] {
        s.keys(keys);
        assert_eq!(s.view(), "run", "{keys}");
        assert!(header(&s).contains(&format!("● {id} · ")), "{keys} opens {id}'s run: {}", header(&s));
        s.keys("Esc");
        assert_eq!(s.view(), "work");
    }
    // the selected run has the fill
    s.keys("g");
    assert!(selected_text(&s).iter().any(|l| l.contains("KADE-6")), "{:?}", selected_text(&s));
    // a click selects a run; a click on the selected run opens it
    s.click_on("Mollie webhook: retry");
    assert_eq!(s.view(), "work");
    assert!(selected_text(&s).iter().any(|l| l.contains("GFW-1")), "{:?}", selected_text(&s));
    s.click_on("Mollie webhook: retry");
    assert_eq!(s.view(), "run");
    assert!(header(&s).contains("GFW-1 · Backend Agent · Running"), "{}", header(&s));
    // the wheel moves the selection
    s.keys("Esc");
    s.mouse(MouseEventKind::ScrollUp, 60, 5, KeyModifiers::NONE);
    s.keys("Enter");
    assert!(header(&s).contains("KADE-2"), "{}", header(&s));
}

#[test]
fn at_work_changes_as_runs_start_and_end_and_shows_their_last_lines() {
    let live = demo_json("live_runs");
    let without_gfw1: Vec<Value> = live.as_array().unwrap().iter().filter(|r| r["runId"] != GFW_1_LIVE).cloned().collect();
    let (mut s, script) = scripted(120, 30, Script::default());
    s.keys("w j");
    // KADE-2 is selected; GFW-1's run ends
    script.lock().unwrap().live_runs = Some(Value::Array(without_gfw1));
    push(&mut s, Live::Event { name: "runs-changed".into(), payload: json!({}) });
    s.assert_shows("At work 2");
    s.assert_hides("GFW-1");
    assert!(s.row(29).contains("● 2 at work"));
    assert!(selected_text(&s).iter().any(|l| l.contains("KADE-2")), "the selection stays on its run: {:?}", selected_text(&s));
    // and starts again
    script.lock().unwrap().live_runs = Some(live.clone());
    push(&mut s, Live::Event { name: "runs-changed".into(), payload: json!({}) });
    s.assert_shows("At work 3");
    s.assert_shows("Mollie webhook: retry failed payment updates");
    assert!(selected_text(&s).iter().any(|l| l.contains("KADE-2")), "{:?}", selected_text(&s));
    // its last line follows its log: a tool call, a note; a result that went well doesn't count
    push_events(&mut s, KADE_6_LIVE, vec![ev(10, tool("Bash", "composer test -- --filter=InvoicePdf"))]);
    assert!(work_rows(&s, "KADE-6").last().unwrap().contains("Bash composer test -- --filter=InvoicePdf"), "{}", s.text());
    push_events(&mut s, KADE_6_LIVE, vec![ev(11, result("OK (12 tests)", false))]);
    assert!(work_rows(&s, "KADE-6").last().unwrap().contains("Bash composer test"), "{}", s.text());
    push_events(&mut s, KADE_6_LIVE, vec![ev(12, json!({"kind": "text", "text": "The footer has the logo.\n\nNow the IBAN."}))]);
    assert!(work_rows(&s, "KADE-6").last().unwrap().contains("Now the IBAN."), "the text's last line: {}", s.text());
    // an older event that comes late doesn't take its place
    push_events(&mut s, KADE_6_LIVE, vec![ev(9, tool("Read", "an-older-file.php"))]);
    s.assert_hides("an-older-file.php");
    // events of a run that isn't at work show nowhere
    push_events(&mut s, GFW_1_DONE, vec![ev(5000, tool("Bash", "not-at-work"))]);
    s.assert_hides("not-at-work");
    // when none works
    script.lock().unwrap().live_runs = Some(json!([]));
    push(&mut s, Live::Event { name: "runs-changed".into(), payload: json!({}) });
    s.assert_shows("At work 0");
    s.assert_shows("No agent at work.");
    s.keys("j Enter");
    assert_eq!(s.view(), "work", "Enter with no run does nothing");
    s.keys("Esc");
    assert_eq!(s.view(), "board");
}

// ---------------------------------------------------------------------------------------------------------------------
// A run's log

/// The demo's GFW-1 run at work, its header: card, agent, state, then the title, then start, minutes, tokens and cost.
#[test]
fn a_runs_header_shows_its_card_agent_state_start_minutes_tokens_and_cost() {
    for &(w, h) in SIZES {
        let mut s = Screen::new(w, h);
        open_run(&mut s, GFW_1, GFW_1_LIVE);
        let lines = pane_lines(&s);
        let head = collapse(&lines[..lines.iter().position(|l| l.starts_with("────")).unwrap()].join(" "));
        for part in ["● GFW-1 · Backend Agent · Running", "Mollie webhook: retry failed payment updates", "Started 14m ago", "14 min", "410k in · 5k out", "$0.62"] {
            assert!(head.contains(part), "{part:?} in the header at {w}: {head}");
        }
    }
    // a run that ended: its tokens and cost from the run; no ●
    let mut s = Screen::new(120, 30);
    open_run(&mut s, GFW_8, GFW_8_QA);
    let head = collapse(&pane_lines(&s)[..4].join(" "));
    for part in ["GFW-8 · QA Agent · QA passed", "Mollie refunds from the order page", "21 min", "1.1M in · 10k out", "$1.30"] {
        assert!(head.contains(part), "{part:?} in the header: {head}");
    }
    assert!(!head.contains('●'), "{head}");
}

/// Every kind of event, as the window's `lineOf` shows it, in order, then the outcome and its summary.
#[test]
fn a_finished_runs_log_shows_what_the_windows_run_panel_shows() {
    let events = vec![
        ev(0, json!({"kind": "note", "text": "The folder ~/shared isn't there, so this run goes without it."})),
        ev(1, json!({"kind": "init", "session_id": "s", "model": "claude-opus-5-5"})),
        ev(2, json!({"kind": "mcp_servers", "servers": [{"name": "chrome-devtools", "status": "connected"}, {"name": "figma", "status": "needs-auth"}, {"name": "otus", "status": ""}]})),
        ev(3, json!({"kind": "limits", "info": {"five_hour": 12}})),
        ev(4, json!({"kind": "text", "text": "I'll test the refund button first."})),
        ev(5, tool("Bash", "php artisan test --filter=Refund")),
        ev(6, result("FAILED  Tests\\Feature\\RefundTest > it refunds\n  Expected: 200\n  Received: 500", true)),
        ev(7, json!({"kind": "refused", "tool": "Bash", "input": "curl https://api.mollie.com/v2/refunds", "reason": "not in the agent's allowed commands"})),
        ev(8, json!({"kind": "refused", "tool": "WebFetch", "input": "https://docs.mollie.com", "reason": ""})),
        ev(9, tool("Read", "app/Http/Controllers/Admin/OrderRefundController.php")),
        ev(10, result("<?php\n\nclass OrderRefundController\n{\n}", false)),
        ev(11, json!({"kind": "something_new", "x": 1})),
        ev(12, json!({"kind": "other", "raw_type": "system"})),
        ev(13, json!({"kind": "other", "raw_type": "cap_exceeded:time"})),
        ev(14, json!({"kind": "text", "text": "QA passed.\nGIZAI_RESULT: {\"outcome\":\"qa_pass\",\"summary\":\"QA passed\"}"})),
        // GA-434: the result line agents end with now, and (above) the one an older run ended with
        ev(15, json!({"kind": "text", "text": "HERSIR_RESULT: {\"outcome\":\"qa_pass\"}"})),
        ev(16, json!({"kind": "result", "is_error": false, "subtype": "success", "text": "", "cost_usd": 1.3, "input_tokens": 1, "output_tokens": 1, "num_turns": 1})),
        ev(17, json!({"kind": "result", "is_error": true, "subtype": "error_max_turns", "text": "", "cost_usd": 1.3, "input_tokens": 1, "output_tokens": 1, "num_turns": 600})),
        ev(18, json!({"kind": "note", "text": "Hersir pushed gizai/gfw-8 (3 commits)."})),
    ];
    let script = Script { logs: HashMap::from([(GFW_8_QA.to_string(), events.clone())]), ..Script::default() };
    let (mut s, _) = scripted(119, 40, script);
    open_run(&mut s, GFW_8, GFW_8_QA);
    let log = whole_log(&mut s);
    let text = collapse(&log.join("\n"));
    let mut wanted: Vec<String> = events.iter().filter_map(|e| window_line(&e["event"])).map(|l| collapse(&l)).collect();
    assert_eq!(wanted.len(), 14, "{wanted:#?}");
    wanted.extend(["QA passed".to_string(), "QA passed: a refund shows in Mollie and in the order's history.".to_string()]);
    in_order(&text, &wanted);
    // what the window doesn't show: the result line (HERSIR_RESULT, or GIZAI_RESULT before GA-434), the limits, a kind it
    // doesn't know, a line of the CLI's
    for hidden in ["HERSIR_RESULT", "GIZAI_RESULT", "five_hour", "something_new", "system"] {
        assert!(!text.contains(hidden), "{hidden} shows:\n{}", log.join("\n"));
    }
    // a result that went well, folded under its call
    let read = log.iter().position(|l| l.contains("Read app/Http/Controllers/Admin/OrderRefundController.php")).unwrap();
    assert_eq!(log[read + 1].trim(), "▸ <?php …", "{log:#?}");
    // the error, folded to its first line
    let bash = log.iter().position(|l| l.contains("Bash php artisan test --filter=Refund")).unwrap();
    assert!(log[bash + 1].trim().starts_with("▸ Error: FAILED  Tests\\Feature\\RefundTest > it refunds …"), "{:?}", log[bash + 1]);
    assert!(!text.contains("Received: 500"), "folded");
    // ended: no "No output", no ● in the header
    assert!(!text.contains("No output"));
}

/// The demo's run that hit its limit: its last 500 events (of 2,400), each as the window shows it, then why it ended.
#[test]
fn a_long_finished_run_shows_its_last_500_events_as_the_window_does() {
    let events = demo_by("run_events", GFW_1_DONE);
    let events = events.as_array().unwrap();
    assert_eq!(events.len(), 500);
    let mut s = Screen::new(119, 40);
    open_run(&mut s, GFW_1, GFW_1_DONE);
    // it opens at its end
    let lines = pane_lines(&s);
    assert!(lines[0].contains("GFW-1 · Backend Agent · Failed"), "{}", lines[0]);
    assert!(lines[0].trim_end().ends_with(&format!("of {}", whole_log(&mut s).len())), "{}", lines[0]);
    assert!(lines.iter().rev().find(|l| !l.is_empty()).unwrap().contains("The run hit its limit of 600 tool calls"), "{}", s.text());
    let log = whole_log(&mut s);
    // inline code shows in backticks without colours; the window shows it as code
    let text = collapse(&log.join("\n")).replace('`', "");
    let mut wanted: Vec<String> = events.iter().filter_map(|e| window_line(&e["event"])).map(|l| collapse(&l)).collect();
    assert!(wanted.len() > 200, "{}", wanted.len());
    wanted.extend(["Failed".into(), "The run hit its limit of 600 tool calls".into()]);
    in_order(&text, &wanted);
}

#[test]
fn a_runs_results_fold_and_enter_or_a_click_unfolds_one() {
    let mut s = Screen::new(100, 60);
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    s.assert_hides("▾");
    let row_of = |s: &Screen, text: &str| s.find(text).unwrap_or_else(|| panic!("{text}:\n{}", s.text())).1;
    // the cursor (on the last line) up to the Read of Order.php: Enter unfolds the result under it
    let target = row_of(&s, "Read app/Models/Order.php");
    assert_eq!(s.row(target + 1).trim(), "▸ <?php …");
    for _ in 0..60 {
        if cursor_row(&s) == Some(target) {
            break;
        }
        s.keys("k");
    }
    assert_eq!(cursor_row(&s), Some(target));
    s.keys("Enter");
    let lines = pane_lines(&s);
    let at = lines.iter().position(|l| l.contains("Read app/Models/Order.php")).unwrap();
    assert_eq!(lines[at + 1].trim(), "▾ Output");
    // its lines as they are, their indent kept
    let php = lines[at + 2].find("<?php").expect("<?php");
    let expected = ["<?php", "", "namespace App\\Models;", "", "class Order extends Model", "{", "    protected $casts = [", "        'paid_at' => 'datetime',", "    ];", "}"];
    for (i, want) in expected.iter().enumerate() {
        let line = &lines[at + 2 + i];
        let got = if line.len() > php { &line[php..] } else { "" };
        assert_eq!(got, *want, "line {i} of the output:\n{}", lines.join("\n"));
    }
    assert_eq!(cursor_row(&s), Some(target + 1), "the cursor on the result's first line");
    // only that one: the others stay folded
    assert_eq!(count(&lines, "▾"), 1);
    s.assert_shows("▸ No matches found");
    // Enter again folds it
    s.keys("Enter");
    s.assert_hides("▾ Output");
    s.assert_shows("▸ <?php …");
    // a click selects a line, a click on the selected line unfolds: the failed test's whole output
    let err = row_of(&s, "▸ Error: FAILED");
    s.click(10, err);
    s.assert_hides("Received: false");
    s.click(10, err);
    s.assert_shows("▾ Error");
    s.assert_shows("Expected: true");
    s.assert_shows("Received: false");
    // Enter on a line that isn't a call or a result does nothing
    s.keys("g Enter");
    assert_eq!(count(&pane_lines(&s), "▾"), 1);
}

#[test]
fn long_lines_wrap_and_code_and_json_keep_their_indent() {
    let long = "x".repeat(150);
    let events = vec![
        ev(0, json!({"kind": "text", "text": "A paragraph long enough to wrap at sixty columns, so that it takes more than one line, and every word of it stays."})),
        ev(1, tool("Bash", "php artisan test --filter=SomeVeryLongTestNameThatGoesOnAndOn --stop-on-failure --colors=never --testdox")),
        ev(2, result(&format!("{{\n  \"payload\": {{\n    \"long\": \"{long}\"\n  }}\n}}"), false)),
    ];
    let script = Script { logs: HashMap::from([(GFW_1_LIVE.to_string(), events)]), ..Script::default() };
    for w in [160u16, 120, 80, 60] {
        let (mut s, _) = scripted(w, 60, Script { logs: script.logs.clone(), ..Script::default() });
        open_run(&mut s, GFW_1, GFW_1_LIVE);
        // unfold the result (the cursor is on its line, the last)
        s.keys("Enter");
        let log = whole_log(&mut s);
        let pane = s.app.areas[s.app.focus].width as usize;
        for l in &log {
            assert!(l.chars().count() < pane, "a line past the margin at {w}: {l:?}");
        }
        let text = collapse(&log.join("\n"));
        assert!(text.contains("A paragraph long enough to wrap at sixty columns, so that it takes more than one line, and every word of it stays."), "at {w}:\n{}", log.join("\n"));
        assert!(text.contains("Bash php artisan test --filter=SomeVeryLongTestNameThatGoesOnAndOn --stop-on-failure --colors=never --testdox"), "at {w}");
        // the JSON keeps its indent; the long line breaks, and what follows keeps that line's indent
        let open = log.iter().position(|l| l.trim() == "{").expect("the JSON's {");
        let base = log[open].find('{').unwrap();
        assert_eq!(log[open + 1].find('"').unwrap(), base + 2, "at {w}: {:?}", log[open + 1]);
        assert_eq!(log[open + 2].find('"').unwrap(), base + 4, "at {w}: {:?}", log[open + 2]);
        let mut xs = 0;
        let mut i = open + 2;
        while log[i].contains('x') {
            xs += log[i].matches('x').count();
            if i > open + 2 {
                assert_eq!(log[i].find('x').unwrap(), base + 4, "a broken line keeps its indent at {w}: {:?}", log[i]);
            }
            i += 1;
        }
        assert_eq!(xs, 150, "nothing of the long line is lost at {w}");
        assert!(i > open + 3, "the long line breaks at {w}");
        assert_eq!(log[i].trim(), "}", "at {w}");
        assert_eq!(log[i].find('}').unwrap(), base + 2);
    }
}

#[test]
fn a_live_run_follows_its_end_up_stops_following_and_g_end_or_f_follow_again() {
    let mut s = Screen::new(80, 24);
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    let last_body = |s: &Screen| s.row(s.height() - 2).trim().to_string();
    assert_eq!(last_body(&s), "Read resources/views/admin/orders/index.blade.php", "it opens at its end:\n{}", s.text());
    assert_eq!(cursor_row(&s), Some(s.height() - 2));
    s.assert_hides("Not following");
    // new events show at the end, without a key
    push_events(&mut s, GFW_1_LIVE, vec![ev(24, result("<x-admin-layout>\n  <table>", false)), step(25)]);
    assert_eq!(last_body(&s), step_text(25), "\n{}", s.text());
    s.assert_shows("▸ <x-admin-layout> …");
    // up: it stays where it is as lines come
    s.keys("k");
    s.assert_shows("Not following");
    s.assert_shows("G follows the end");
    let before: Vec<String> = pane_lines(&s)[4..pane_lines(&s).len() - 1].to_vec();
    push_events(&mut s, GFW_1_LIVE, vec![step(26), step(27)]);
    let after: Vec<String> = pane_lines(&s)[4..pane_lines(&s).len() - 1].to_vec();
    assert_eq!(before, after, "scrolled up, what you read stays put");
    s.assert_hides(&step_text(27));
    s.assert_shows("more below");
    // G follows again
    s.keys("G");
    assert_eq!(last_body(&s), step_text(27));
    s.assert_hides("Not following");
    push_events(&mut s, GFW_1_LIVE, vec![step(28)]);
    assert_eq!(last_body(&s), step_text(28));
    // and so do End and f, after a page up or the top; going down to the last line follows again too
    let mut next = 29;
    for (stop, follow) in [("PgUp", "End"), ("g", "f"), ("Home", "G"), ("k", "j j")] {
        s.keys(stop);
        s.assert_shows("Not following");
        push_events(&mut s, GFW_1_LIVE, vec![step(next)]);
        s.assert_hides(&step_text(next));
        s.keys(follow);
        s.assert_hides("Not following");
        assert_eq!(last_body(&s), step_text(next), "{follow} after {stop}");
        next += 1;
        push_events(&mut s, GFW_1_LIVE, vec![step(next)]);
        assert_eq!(last_body(&s), step_text(next), "following after {follow}");
        next += 1;
    }
    // the wheel: up stops, down to the end follows again
    s.mouse(MouseEventKind::ScrollUp, 40, 10, KeyModifiers::NONE);
    s.assert_shows("Not following");
    push_events(&mut s, GFW_1_LIVE, vec![step(next)]);
    s.assert_hides(&step_text(next));
    for _ in 0..5 {
        s.mouse(MouseEventKind::ScrollDown, 40, 10, KeyModifiers::NONE);
    }
    s.assert_hides("Not following");
    next += 1;
    push_events(&mut s, GFW_1_LIVE, vec![step(next)]);
    assert_eq!(last_body(&s), step_text(next));
    // Space pages down; at the end it follows
    s.keys("g");
    for _ in 0..40 {
        s.keys("Space");
    }
    s.assert_hides("Not following");
}

#[test]
fn a_runs_events_show_in_seq_order_once_each_and_a_gap_or_a_reconnect_asks_for_what_came_after_the_last() {
    let mut log: Vec<Value> = demo_by("run_events", GFW_1_LIVE).as_array().unwrap().clone();
    assert_eq!(log.last().unwrap()["seq"], 23);
    let script = Script { logs: HashMap::from([(GFW_1_LIVE.to_string(), log.clone())]), ..Script::default() };
    let (mut s, script) = scripted(120, 30, script);
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    assert_eq!(asked_after(&script, GFW_1_LIVE).last(), Some(&None), "it opens with all of them");
    let calls = |script: &Arc<Mutex<Script>>| asked_after(script, GFW_1_LIVE).len();
    let asked = calls(&script);
    // out of order and doubled: in order, once each, and nothing asked
    push_events(&mut s, GFW_1_LIVE, vec![step(26), step(24), step(25)]);
    push_events(&mut s, GFW_1_LIVE, vec![step(25), step(26)]);
    push_events(&mut s, GFW_1_LIVE, vec![step(20)]);
    let lines = whole_log(&mut s);
    for seq in 24..=26 {
        assert_eq!(count(&lines, &step_text(seq)), 1, "{seq} once:\n{}", lines.join("\n"));
    }
    let at = |lines: &[String], seq: u64| lines.iter().position(|l| l.contains(&step_text(seq))).unwrap();
    assert!(at(&lines, 24) < at(&lines, 25) && at(&lines, 25) < at(&lines, 26));
    assert_eq!(count(&lines, "Read resources/views/admin/orders/index.blade.php"), 1, "seq 23 once");
    assert_eq!(calls(&script), asked, "no gap, nothing asked");
    // a gap: 27 to 29 went missing, 30 comes; it asks for what came after 26
    log.extend((24..=30).map(step));
    script.lock().unwrap().logs.insert(GFW_1_LIVE.into(), log.clone());
    push_events(&mut s, GFW_1_LIVE, vec![step(30)]);
    assert_eq!(asked_after(&script, GFW_1_LIVE).last(), Some(&Some(26)));
    let lines = whole_log(&mut s);
    for seq in 24..=30 {
        assert_eq!(count(&lines, &step_text(seq)), 1, "{seq} once:\n{}", lines.join("\n"));
    }
    assert!((24..30).all(|seq| at(&lines, seq) < at(&lines, seq + 1)), "in order:\n{}", lines.join("\n"));
    // Hersir restarts: what came meanwhile, from the last it had
    log.extend((31..=33).map(step));
    script.lock().unwrap().logs.insert(GFW_1_LIVE.into(), log.clone());
    push(&mut s, Live::Lost);
    push(&mut s, Live::Back);
    assert_eq!(asked_after(&script, GFW_1_LIVE).last(), Some(&Some(30)));
    // and the first batch after it, with one it has
    log.extend((34..=35).map(step));
    script.lock().unwrap().logs.insert(GFW_1_LIVE.into(), log.clone());
    push_events(&mut s, GFW_1_LIVE, vec![step(33), step(34), step(35)]);
    let lines = whole_log(&mut s);
    for seq in 24..=35 {
        assert_eq!(count(&lines, &step_text(seq)), 1, "{seq} once:\n{}", lines.join("\n"));
    }
    assert!((24..35).all(|seq| at(&lines, seq) < at(&lines, seq + 1)));
    // the batch that comes before the reconnect is told: it asks from the last it had before that batch
    log.extend((36..=40).map(step));
    script.lock().unwrap().logs.insert(GFW_1_LIVE.into(), log.clone());
    s.app.live(Live::Lost);
    s.app.live(Live::Event { name: "run-events".into(), payload: json!({ "runId": GFW_1_LIVE, "events": [step(40)] }) });
    s.app.live(Live::Back);
    s.app.refresh();
    s.draw();
    assert_eq!(asked_after(&script, GFW_1_LIVE).last(), Some(&Some(35)));
    let lines = whole_log(&mut s);
    for seq in 24..=40 {
        assert_eq!(count(&lines, &step_text(seq)), 1, "{seq} once:\n{}", lines.join("\n"));
    }
    // the run ends: its end comes from its log, once
    log.push(ev(41, json!({"kind": "result", "is_error": false, "subtype": "success", "text": "", "cost_usd": 0.9, "input_tokens": 1, "output_tokens": 1, "num_turns": 42})));
    let mut runs = demo_by("list_runs", GFW_1);
    runs[0]["status"] = json!("succeeded");
    runs[0]["outcome"] = json!("ready_for_testing");
    runs[0]["endedAt"] = json!(NOW);
    runs[0]["summaryMd"] = json!("The webhook retries and marks the order.");
    let live: Vec<Value> = demo_json("live_runs").as_array().unwrap().iter().filter(|r| r["runId"] != GFW_1_LIVE).cloned().collect();
    {
        let mut sc = script.lock().unwrap();
        sc.logs.insert(GFW_1_LIVE.into(), log.clone());
        sc.runs.insert(GFW_1.into(), runs);
        sc.live_runs = Some(Value::Array(live));
    }
    push(&mut s, Live::Event { name: "runs-changed".into(), payload: json!({}) });
    assert_eq!(asked_after(&script, GFW_1_LIVE).last(), Some(&Some(40)));
    let lines = whole_log(&mut s);
    assert_eq!(count(&lines, "Done · 42 turns"), 1, "{}", lines.join("\n"));
    let text = collapse(&lines.join("\n"));
    assert!(text.ends_with("Done · 42 turns Ready for testing The webhook retries and marks the order."), "{text}");
    assert!(pane_lines(&s)[0].contains("GFW-1 · Backend Agent · Ready for testing"), "{}", pane_lines(&s)[0]);
    s.assert_hides("Not following");
}

/// Thousands of events come; it keeps the last 500, and what you read while scrolled up stays put as old ones go.
#[test]
fn a_run_keeps_its_last_500_events() {
    let mut s = Screen::new(120, 30);
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    for batch in 0..8u64 {
        push_events(&mut s, GFW_1_LIVE, (24 + batch * 250..24 + (batch + 1) * 250).map(step).collect());
    }
    let last = 24 + 8 * 250 - 1;
    let lines = whole_log(&mut s);
    assert_eq!(lines.len(), 500, "500 events of one line each");
    assert!(lines[0].contains(&step_text(last - 499)), "{}", lines[0]);
    assert!(lines[499].contains(&step_text(last)), "{}", lines[499]);
    assert!(pane_lines(&s)[0].ends_with("of 500"), "{}", pane_lines(&s)[0]);
    // read in the middle; 100 more come and the oldest 100 go: the same lines stay in sight
    s.keys("PgUp PgUp PgUp PgUp PgUp");
    let body = |s: &Screen| pane_lines(s)[4..pane_lines(s).len() - 1].to_vec();
    let before = body(&s);
    push_events(&mut s, GFW_1_LIVE, (last + 1..=last + 100).map(step).collect());
    assert_eq!(body(&s), before, "\n{}", s.text());
    s.keys("G");
    assert!(s.row(s.height() - 2).contains(&step_text(last + 100)));
}

/// A run's log of thousands of lines: opening it, every key and the wheel stay fast.
#[test]
fn a_run_with_thousands_of_lines_scrolls_without_lag() {
    let para = "The webhook keeps each call in payment_events before it handles it, so a call that fails while the shop is down can be retried later.";
    let log: Vec<Value> = (0..500u64).map(|seq| match seq % 3 {
        0 => ev(seq, json!({"kind": "text", "text": format!("Step {seq}: {para}\n\n{para}\n\n{para}\n\n```php\n$event = PaymentEvent::create([\n    'payload' => $request->all(),\n]);\n```")})),
        1 => ev(seq, tool("Read", &format!("app/Models/PaymentEvent{seq}.php"))),
        _ => ev(seq, result(&"line of output\n".repeat(30), false)),
    }).collect();
    let script = Script { logs: HashMap::from([(GFW_1_LIVE.to_string(), log)]), ..Script::default() };
    let (mut s, _) = scripted(120, 40, script);
    let t = Instant::now();
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    let opened = t.elapsed();
    let head = pane_lines(&s)[0].clone();
    let total: usize = head.rsplit("of ").next().unwrap().trim().parse().unwrap_or_else(|_| panic!("{head}"));
    assert!(total >= 2000, "thousands of lines: {total}");
    assert!(opened < Duration::from_secs(3), "opening took {opened:?}");
    let mut slowest = Duration::ZERO;
    let mut all = Duration::ZERO;
    let mut n: u32 = 0;
    let mut time = |s: &mut Screen, f: &dyn Fn(&mut Screen)| {
        let t = Instant::now();
        f(s);
        let took = t.elapsed();
        slowest = slowest.max(took);
        all += took;
        n += 1;
    };
    for keys in ["g", "G", "Home", "End"] {
        time(&mut s, &|s: &mut Screen| {
            s.keys(keys);
        });
    }
    for _ in 0..60 {
        time(&mut s, &|s: &mut Screen| {
            s.keys("PgUp");
        });
    }
    for _ in 0..200 {
        time(&mut s, &|s: &mut Screen| {
            s.keys("k");
        });
    }
    // results unfolded on the way: tens of lines each
    for _ in 0..60 {
        time(&mut s, &|s: &mut Screen| {
            s.keys("Enter");
        });
        time(&mut s, &|s: &mut Screen| {
            s.keys("PgDn");
        });
    }
    for _ in 0..100 {
        time(&mut s, &|s: &mut Screen| s.mouse(MouseEventKind::ScrollUp, 60, 20, KeyModifiers::NONE));
    }
    for _ in 0..100 {
        time(&mut s, &|s: &mut Screen| s.mouse(MouseEventKind::ScrollDown, 60, 20, KeyModifiers::NONE));
    }
    // and live events on the long log
    for seq in 500..560 {
        time(&mut s, &|s: &mut Screen| push_events(s, GFW_1_LIVE, vec![step(seq)]));
    }
    let mean = all / n;
    assert!(slowest < Duration::from_millis(250), "the slowest key took {slowest:?}");
    assert!(mean < Duration::from_millis(40), "a key takes {mean:?} on average");
}

#[test]
fn a_run_that_cannot_load_or_has_no_output_says_so() {
    // no output yet while it works; no output once it ended
    let script = Script { logs: HashMap::from([(GFW_1_LIVE.to_string(), vec![]), (GFW_8_QA.to_string(), vec![])]), ..Script::default() };
    let (mut s, _) = scripted(80, 24, script);
    open_run(&mut s, GFW_1, GFW_1_LIVE);
    s.assert_shows("No output yet.");
    s.keys("Esc");
    open_run(&mut s, GFW_8, GFW_8_QA);
    s.assert_shows("No output.");
    s.assert_shows("QA passed: a refund shows in Mollie");
    // its events can't load
    let src = crate::support::edited(|cmd, _, answer| if cmd == "run_events" { Err(crate::support::fail("Hersir couldn't read the log")) } else { Ok(answer) });
    let mut s = Screen::with(src, no_color(), 80, 24);
    open_run(&mut s, GFW_8, GFW_8_QA);
    s.assert_shows("Couldn't load its output: Hersir couldn't read the log");
    // a run its card doesn't list
    let mut s = Screen::new(80, 24);
    open_run(&mut s, GFW_8, "no-such-run");
    s.assert_shows("This run isn't among its card's runs.");
}

// ---------------------------------------------------------------------------------------------------------------------
// A card's runs

fn run_json(id: &str, agent: &str, created: i64, tokens: i64, status: &str, outcome: Option<&str>) -> Value {
    let mut r = demo_by("list_runs", GFW_8)[0].clone();
    r["id"] = json!(id);
    r["agentName"] = json!(agent);
    r["createdAt"] = json!(created);
    r["startedAt"] = json!(created);
    r["endedAt"] = if status == "running" { Value::Null } else { json!(created + 600_000) };
    r["inputTokens"] = json!(tokens);
    r["status"] = json!(status);
    r["outcome"] = json!(outcome);
    r
}

#[test]
fn a_cards_runs_show_every_run_newest_first_whatever_order_they_come_in() {
    // 12 runs, in no order, each with its own tokens: 1k (oldest) to 12k (newest)
    let order = [5, 11, 0, 7, 3, 9, 1, 10, 6, 2, 8, 4];
    let runs: Vec<Value> = order.iter().map(|&k| run_json(&format!("run-{k}"), "QA Agent", NOW - 3_600_000 * (12 - k as i64), 1000 * (k as i64 + 1), "succeeded", Some("qa_pass"))).collect();
    for w in [120, 60] {
        let script = Script { runs: HashMap::from([(GFW_8.to_string(), Value::Array(runs.clone()))]), ..Script::default() };
        let (mut s, _) = scripted(w, 24, script);
        open(&mut s, Route::item("card", GFW_8));
        let lines = s.whole_card();
        let at = lines.iter().position(|l| l.trim() == "Runs 12").unwrap_or_else(|| panic!("Runs 12:\n{}", lines.join("\n")));
        let ys: Vec<usize> = (1..=12).rev().map(|k| {
            lines[at..].iter().position(|l| l.contains(&format!(" {k}k in ·"))).unwrap_or_else(|| panic!("the run of {k}k at {w}:\n{}", lines.join("\n")))
        }).collect();
        assert!(ys.windows(2).all(|p| p[0] < p[1]), "newest first at {w}: {ys:?}\n{}", lines.join("\n"));
    }
    // the demo's GFW-2, 6 runs: newest first
    let mut s = Screen::new(120, 24);
    open(&mut s, Route::item("card", GFW_2));
    let lines = s.whole_card();
    let mut runs: Vec<Value> = demo_by("list_runs", GFW_2).as_array().unwrap().clone();
    assert_eq!(runs.len(), 6);
    runs.sort_by_key(|r| std::cmp::Reverse(r["createdAt"].as_i64().unwrap()));
    let at = lines.iter().position(|l| l.trim() == "Runs 6").unwrap();
    for (i, r) in runs.iter().enumerate() {
        assert!(lines[at + 1 + i].contains(r["agentName"].as_str().unwrap()), "run {i}: {:?}\n{}", r["agentName"], lines.join("\n"));
    }
}

#[test]
fn enter_on_a_card_selects_a_run_and_enter_again_opens_its_log() {
    let mut s = Screen::new(80, 24);
    s.keys("l l j Enter");
    assert_eq!(s.view(), "card");
    s.assert_hides("Runs 2");
    // the runs aren't in sight: Enter selects the newest, and the card scrolls to it
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.assert_shows("Runs 2");
    let sel = selected_text(&s);
    assert_eq!(sel.len(), 1, "{sel:?}");
    assert!(sel[0].contains("Backend Agent") && sel[0].contains("Running"), "{sel:?}");
    s.keys("Enter");
    assert_eq!(s.view(), "run");
    assert!(pane_lines(&s)[0].contains("GFW-1 · Backend Agent · Running"), "{}", pane_lines(&s)[0]);
    // back on the card, on the same run; down: the older one
    s.keys("Esc");
    assert_eq!(s.view(), "card");
    assert!(selected_text(&s)[0].contains("Running"));
    s.keys("j");
    assert!(selected_text(&s)[0].contains("Failed"), "{:?}", selected_text(&s));
    s.keys("j");
    assert!(selected_text(&s)[0].contains("Failed"), "it stays on the last");
    s.keys("Enter");
    assert!(pane_lines(&s)[0].contains("GFW-1 · Backend Agent · Failed"), "{}", pane_lines(&s)[0]);
    s.keys("Esc k");
    assert!(selected_text(&s)[0].contains("Running"));
    // Esc leaves the runs (the keys scroll again), then goes back to the board
    s.keys("Esc");
    assert_eq!(s.view(), "card");
    assert!(selected_text(&s).is_empty(), "{:?}", selected_text(&s));
    s.keys("Esc");
    assert_eq!(s.view(), "board");
    // a click on a run selects it, a click on the selected run opens it
    let mut s = Screen::new(80, 200);
    s.keys("l l j Enter");
    s.click_on("Failed   ");
    assert_eq!(s.view(), "card");
    assert!(selected_text(&s)[0].contains("Failed"), "{:?}", selected_text(&s));
    s.click_on("Failed   ");
    assert_eq!(s.view(), "run");
    assert!(pane_lines(&s)[0].contains("Failed"));
    // a card without runs: Enter does nothing
    let mut s = Screen::new(80, 24);
    open(&mut s, Route::item("card", "demo-task-gfw-6"));
    let before = s.text();
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    assert_eq!(s.text(), before);
}

// ---------------------------------------------------------------------------------------------------------------------
// Keys and sizes

/// The text inside the keys' box, its spaces collapsed.
fn help_text(s: &Screen) -> String {
    let rows = s.rows();
    let top = rows.iter().position(|r| r.contains("┌") && r.contains(" Keys ")).unwrap_or_else(|| panic!("the keys show:\n{}", s.text()));
    let left = rows[top].chars().position(|c| c == '┌').unwrap();
    let right = rows[top].chars().position(|c| c == '┐').unwrap();
    let mut out = Vec::new();
    for row in &rows[top + 1..] {
        if row.chars().nth(left) == Some('└') {
            break;
        }
        out.push(row.chars().skip(left + 1).take(right - left - 1).collect::<String>());
    }
    collapse(&out.join(" "))
}

fn view_keys(name: &str) -> &'static [KeyHelp] {
    VIEWS.iter().find(|v| v.name == name).unwrap().keys
}

/// A keys table of design/terminal.md: every key in backticks in its first column.
fn documented(title: &str) -> Vec<String> {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let keys_part = &doc[doc.find("## Keys").unwrap()..doc.find("## Colours").unwrap()];
    let start = keys_part.find(&format!("### {title}\n")).unwrap_or_else(|| panic!("### {title} in design/terminal.md's keys"));
    let rest = &keys_part[start..];
    let end = rest[4..].find("\n### ").map(|e| e + 4).unwrap_or(rest.len());
    rest[..end].lines().filter(|l| l.starts_with("| `")).flat_map(|l| {
        let cell = l.split('|').nth(1).unwrap();
        cell.split('`').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>()
    }).collect()
}

#[test]
fn question_mark_lists_at_works_and_a_runs_keys_as_design_terminal_md_has_them() {
    assert!(GLOBAL.iter().any(|k| k.keys == "w"), "w is a key of every view");
    assert!(documented("Every view").contains(&"w".to_string()));
    for (title, name, keys) in [("At work", "work", "w"), ("Run", "run", "w Enter")] {
        let mut s = Screen::new(120, 60);
        s.keys(keys);
        assert_eq!(s.view(), name);
        s.keys("?");
        let text = help_text(&s);
        let at = text.find(title).unwrap_or_else(|| panic!("{title} in {text}"));
        assert!(text.find("Every view").unwrap() < at && at < text.find("Mouse").unwrap(), "every view's, then {title}'s, then the mouse: {text}");
        for (section, list) in [("Every view", GLOBAL), (title, view_keys(name)), ("Mouse", MOUSE)] {
            let from = text.find(section).unwrap();
            for k in list {
                let line = format!("{} {}", collapse(k.keys), collapse(k.what));
                assert!(text[from..].contains(&line), "{line:?} under {section} on {name}: {text}");
            }
        }
        let doc = documented(title);
        assert!(doc.len() >= 6, "{title}'s keys in design/terminal.md: {doc:?}");
        for k in doc.iter().chain(documented("Every view").iter()) {
            assert!(text.contains(k.as_str()), "{k:?} ({title} in design/terminal.md) isn't in ? on {name}: {text}");
        }
        // the other views' own keys aren't listed here
        assert!(!text.contains("Find in this card"));
        s.keys("Esc");
        assert!(!s.app.help);
    }
}

#[test]
fn q_closes_and_the_multiplexers_keys_do_nothing_in_at_work_and_a_run() {
    for keys in ["w", "w Enter", "w G Enter k"] {
        for close in ["q", "Ctrl+C"] {
            let mut s = Screen::new(120, 30);
            s.keys(keys);
            assert!(!s.app.quit);
            s.keys(close);
            assert!(s.app.quit, "{close} after {keys:?}");
        }
        let mut s = Screen::new(120, 30);
        s.keys(keys);
        let (before, view) = (s.text(), s.view());
        for c in ["Ctrl+B", "Ctrl+G", "Ctrl+P", "Ctrl+T", "Ctrl+N", "Ctrl+O", "Ctrl+Q", "Ctrl+A", "Alt+h", "Alt+j", "Alt+n", "Alt+f", "Alt+[", "Alt+q"] {
            s.keys(c);
            assert!(!s.app.quit && !s.app.help, "{c}");
            assert_eq!((s.text(), s.view()), (before.clone(), view), "{c} changed something after {keys:?}");
        }
    }
}

#[test]
fn snapshots_of_at_work_and_a_run_at_each_width() {
    for &(w, h) in SIZES {
        let mut s = Screen::new(w, h);
        s.keys("w");
        snapshot(&format!("work_{w}"), &s.text());
        check_margins(&s, "At work", false);

        let mut s = Screen::new(w, h);
        open_run(&mut s, GFW_1, GFW_1_LIVE);
        snapshot(&format!("run_gfw1_live_{w}"), &s.text());
        check_margins(&s, "the run", true);
        check_run_header(&s, "GFW-1 · Backend Agent · Running");
        // scrolled up: the bottom line says so
        s.keys("PgUp");
        snapshot(&format!("run_gfw1_live_up_{w}"), &s.text());
        check_margins(&s, "the run", true);
        check_run_header(&s, "GFW-1 · Backend Agent · Running");
        let lines = pane_lines(&s);
        assert!(lines.last().unwrap().starts_with(" Not following"), "at {w}: {:?}", lines.last());

        let mut s = Screen::new(w, h);
        open_run(&mut s, GFW_1, GFW_1_DONE);
        snapshot(&format!("run_gfw1_done_{w}"), &s.text());
        check_margins(&s, "the run", true);
        check_run_header(&s, "GFW-1 · Backend Agent · Failed");
    }
}

/// One column of margin on the left of the view's lines, and with `right` on the right too (the header's rule spans the
/// pane).
fn check_margins(s: &Screen, what: &str, right: bool) {
    let a = s.app.areas[s.app.focus];
    for y in a.y..a.y + a.height {
        if s.cell(a.x + 1, y).symbol() == "─" {
            continue;
        }
        assert_eq!(s.cell(a.x, y).symbol(), " ", "{what}'s left margin, row {y} at {}:\n{}", s.width(), s.text());
        if right {
            assert_eq!(s.cell(a.x + a.width - 1, y).symbol(), " ", "{what}'s right margin, row {y} at {}:\n{}", s.width(), s.text());
        }
    }
}

/// The header's first line: the card, agent and state (whole, or a start of it and …), then where it is scrolled to on
/// the right, apart from it.
fn check_run_header(s: &Screen, full: &str) {
    let first = pane_lines(s)[0].clone();
    let head = match first.rfind(" of ") {
        Some(i) => {
            let p = first[..i].rfind(' ').unwrap();
            let place = first[p..].trim();
            assert!(place.split(" of ").next().unwrap().contains('–'), "the place: {place:?} in {first:?}");
            first[..p].to_string()
        }
        None => first.clone(),
    };
    let head = head.trim();
    let head = head.strip_prefix("● ").unwrap_or(head);
    assert!(head.starts_with("GFW-1"), "the card's id whole at {}: {first:?}", s.width());
    assert!(head == full || (head.ends_with('…') && full.starts_with(head.trim_end_matches('…').trim_end())), "{head:?} is {full:?} or a start of it and … at {}", s.width());
}

#[test]
fn every_size_draws_at_work_and_a_run_without_a_panic() {
    let widths = [1, 2, 4, 5, 10, 19, 20, 21, 30, 40, 59, 60, 61, 79, 80, 89, 90, 91, 119, 120, 160, 240];
    let heights = [1, 2, 3, 4, 5, 6, 8, 12, 24, 40];
    for keys in ["w", "w G Enter", "w G Enter k k", "w G Enter g Enter", "l l j Enter Enter", "l l j Enter Enter j Enter"] {
        let mut s = Screen::new(80, 24);
        s.keys(keys);
        for &w in &widths {
            for &h in &heights {
                s.resize(w, h);
            }
        }
        for &h in heights.iter().rev() {
            for &w in widths.iter().rev() {
                s.resize(w, h);
                s.keys("k j");
            }
        }
    }
}

/// The colours of a run's log, as design/terminal.md and the window's run panel have them: Hersir's notes in warning,
/// what it pushed (also as an older Hersir wrote it, "Gizai pushed") in success, a refused call, a failed result and a
/// cap in danger, Done in success, Ended with in danger, the start in text-3; the runs at work in teal.
#[test]
fn a_runs_log_and_at_work_have_the_windows_colours() {
    let theme = Theme::new(Mode::Dark, Colors::TrueColor);
    let events = vec![
        ev(0, json!({"kind": "init", "session_id": "s", "model": "claude-opus-5-5"})),
        ev(1, json!({"kind": "note", "text": "The folder ~/shared isn't there."})),
        ev(2, tool("Bash", "php artisan test")),
        ev(3, result("FAILED  it refunds", true)),
        ev(4, json!({"kind": "refused", "tool": "WebFetch", "input": "https://docs.mollie.com", "reason": ""})),
        ev(5, json!({"kind": "other", "raw_type": "cap_exceeded:tools"})),
        ev(6, json!({"kind": "result", "is_error": true, "subtype": "error_max_turns", "text": "", "num_turns": 9})),
        ev(7, json!({"kind": "result", "is_error": false, "subtype": "success", "text": "", "num_turns": 10})),
        ev(8, json!({"kind": "note", "text": "Hersir pushed gizai/gfw-8 (3 commits)."})),
        ev(9, json!({"kind": "note", "text": "Gizai pushed gizai/gfw-8 (1 commit)."})),
    ];
    let script = Arc::new(Mutex::new(Script { logs: HashMap::from([(GFW_8_QA.to_string(), events)]), ..Script::default() }));
    let source = Scripted { demo: DemoSource::at(NOW), script };
    let mut s = Screen::with(Box::new(source), theme, 119, 40);
    open_run(&mut s, GFW_8, GFW_8_QA);
    let fg = |s: &Screen, text: &str| {
        let (x, y) = s.find(text).unwrap_or_else(|| panic!("{text}:\n{}", s.text()));
        s.cell(x, y).fg
    };
    for (text, style, what) in [
        ("Started · claude-opus-5-5", theme.faint(), "faint"),
        ("The folder ~/shared", theme.warning(), "warning"),
        ("Error: FAILED", theme.danger(), "danger"),
        ("Refused: ", theme.danger(), "danger"),
        ("Stopped at the tool-call limit", theme.danger(), "danger"),
        ("Ended with error_max_turns", theme.danger(), "danger"),
        ("Done · 10 turns", theme.success(), "success"),
        ("Hersir pushed gizai/gfw-8", theme.success(), "success"),
        ("Gizai pushed gizai/gfw-8", theme.success(), "success"),
    ] {
        assert_eq!(fg(&s, text), style.fg.unwrap(), "{text:?} in {what}");
    }
    // At work: the runs' ● in teal; a live run's header too
    let mut s = Screen::with(Box::new(DemoSource::at(NOW)), theme, 120, 30);
    s.keys("w");
    let (x, y) = s.find("● KADE-6").unwrap();
    assert_eq!(s.cell(x, y).fg, theme.live().fg.unwrap());
    s.keys("Enter");
    let (x, y) = s.find("● KADE-6").unwrap();
    assert_eq!(s.cell(x, y).fg, theme.live().fg.unwrap());
}
