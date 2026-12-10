//! The Chief's pane (GA-413): the Chief's session in a Hersir terminal (contract C2), drawn through the emulator. On the
//! demo's Chief terminal, with every call recorded and output added by the test as Hersir would send it: the session
//! opens at the pane's size and attaches; every key but Ctrl+] goes to the CLI as a terminal sends it; `>` at any
//! time (GA-429) opens Hersir's command line (`>>` types one `>`); a paste goes as one; the wheel scrolls the history;
//! the size follows the pane (zoom and `>board hide` too); output is acknowledged, and a long stream arrives whole; the
//! bar counts the calls that wait for your OK and Approve runs one once; the session's end offers continue and new;
//! `>chief`, `>chief start` and `>chief stop`; a refused open shows Hersir's sentence; `hersir-tui chief`. GA-423: one
//! place at a time: after `terminal-taken` the pane says where the Chief is (kept right by `terminals-changed`) with
//! Enter, sends the CLI nothing meanwhile and never takes it back by itself; Enter and the `>chief` commands take it
//! back, clean and at the pane's size.
use crate::support::{NOW, Screen, no_color};
use hersir_tui::demo::{DEMO_CLI, DEMO_TERMINAL, DEMO_THREAD, DemoSource};
use hersir_tui::live::Live;
use hersir_tui::source::{Answer, Connection, Source, SourceError};
use hersir_tui::theme::{Colors, Mode, Theme};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the test sees and sets: every call (and `send`) with its arguments, the attaches, output and events to add, and
/// answers that replace the demo's.
#[derive(Clone, Default)]
struct Rec {
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    attaches: Arc<Mutex<Vec<String>>>,
    live: Arc<Mutex<Vec<Live>>>,
    answers: Arc<Mutex<HashMap<String, Result<Value, String>>>>,
    /// The demo terminal's own output is dropped (another place has it), as Hersir does after `terminal-taken`.
    deaf: Arc<Mutex<bool>>,
}

impl Rec {
    fn of(&self, cmd: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(c, _)| c == cmd).map(|(_, a)| a.clone()).collect()
    }

    /// What went to the CLI (`terminal_input`), each as it was sent.
    fn inputs(&self) -> Vec<String> {
        self.of("terminal_input").iter().map(|a| a["data"].as_str().unwrap_or_default().to_string()).collect()
    }

    fn sizes(&self) -> Vec<(u64, u64)> {
        self.of("terminal_resize").iter().map(|a| (a["cols"].as_u64().unwrap(), a["rows"].as_u64().unwrap())).collect()
    }

    fn acked(&self) -> u64 {
        self.of("terminal_ack").iter().map(|a| a["bytes"].as_u64().unwrap()).sum()
    }

    fn set(&self, cmd: &str, answer: Result<Value, String>) {
        self.answers.lock().unwrap().insert(cmd.into(), answer);
    }

    fn push(&self, live: Live) {
        self.live.lock().unwrap().push(live);
    }
}

struct TermSource {
    demo: DemoSource,
    rec: Rec,
}

impl Source for TermSource {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        self.rec.calls.lock().unwrap().push((cmd.to_string(), args.clone()));
        if let Some(answer) = self.rec.answers.lock().unwrap().get(cmd) {
            return answer.clone().map_err(SourceError);
        }
        self.demo.call(cmd, args)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }

    fn attach(&self, terminal_id: &str) -> Answer<()> {
        self.rec.attaches.lock().unwrap().push(terminal_id.to_string());
        *self.rec.deaf.lock().unwrap() = false;
        self.demo.attach(terminal_id)
    }

    fn detach(&self, terminal_id: &str) -> Answer<()> {
        self.demo.detach(terminal_id)
    }

    fn take_live(&self) -> Vec<Live> {
        let mut live = self.demo.take_live();
        if *self.rec.deaf.lock().unwrap() {
            live.retain(|l| !matches!(l, Live::Output { .. }));
        }
        live.extend(std::mem::take(&mut *self.rec.live.lock().unwrap()));
        live
    }
}

fn chief(w: u16, h: u16) -> (Screen, Rec) {
    chief_with(w, h, no_color(), |_| {})
}

fn chief_with(w: u16, h: u16, theme: Theme, setup: impl FnOnce(&Rec)) -> (Screen, Rec) {
    let rec = Rec::default();
    setup(&rec);
    let s = Screen::with(Box::new(TermSource { demo: DemoSource::at(NOW), rec: rec.clone() }), theme, w, h);
    (s, rec)
}

/// The CLI's screen in the pane: below the pane's header.
fn body(s: &Screen) -> Rect {
    let a = s.app.areas[0];
    Rect { y: a.y + 1, height: a.height - 1, ..a }
}

/// The text of the pane's screen, row by row, without trailing spaces.
fn pane_text(s: &Screen) -> Vec<String> {
    let b = body(s);
    (b.y..b.y + b.height).map(|y| s.row(y).chars().skip(b.x as usize).take(b.width as usize).collect::<String>().trim_end().to_string()).collect()
}

/// Output from the CLI, as Hersir sends it (`terminal-output`), then a draw.
fn output(s: &mut Screen, rec: &Rec, bytes: &[u8]) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(100);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    rec.push(Live::Output { id: DEMO_TERMINAL.into(), seq, data: bytes.to_vec() });
    s.draw();
}

/// Focus in the Chief's pane (wide: Tab from the board).
fn focus_pane(s: &mut Screen) {
    s.keys("Tab");
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    assert!(s.app.view().terminal(), "the pane takes the keys:\n{}", s.text());
}

fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, mods)
}

// ---- opening ----

/// At its first draw the pane opens the Chief's session at its own size (`runsOn` null, continuing), attaches, sends its
/// size, shows what the CLI wrote, and acknowledges every byte drawn.
#[test]
fn the_pane_opens_the_session_at_its_size_attaches_and_acknowledges_what_it_drew() {
    for &(w, h) in &[(120, 30), (160, 40)] {
        let (s, rec) = chief(w, h);
        let b = body(&s);
        let opens = rec.of("chief_terminal_open");
        assert_eq!(opens, [json!({"cols": b.width, "rows": b.height, "runsOn": null, "fresh": false, "name": null})], "at {w}");
        assert_eq!(*rec.attaches.lock().unwrap(), [DEMO_TERMINAL]);
        assert_eq!(rec.sizes(), [(u64::from(b.width), u64::from(b.height))]);
        // GA-432: the session's tab, `+`, then its CLI
        assert!(s.row(0).starts_with(&format!(" 1 Chief  +   {DEMO_CLI}")), "{}", s.row(0));
        let text = pane_text(&s);
        assert_eq!(text[0], "> Split GA-403's plan into cards");
        assert!(text.iter().any(|l| l.contains("hersir - create_task (MCP)")), "{text:#?}");
        // every byte the demo's terminal wrote is acknowledged, once
        assert!(rec.acked() > 300, "{}", rec.acked());
        let acked = rec.acked();
        let (mut s, rec2) = (s, rec);
        output(&mut s, &rec2, b"more");
        assert_eq!(rec2.acked(), acked + 4);
        // the board's pane is untouched and keeps the focus
        assert_eq!(s.app.focus, 1);
    }
}

/// Under 120 columns the Chief's pane isn't drawn, so nothing opens until it shows.
#[test]
fn narrow_the_session_opens_when_the_pane_shows() {
    let (mut s, rec) = chief(80, 24);
    assert!(rec.of("chief_terminal_open").is_empty());
    s.keys("Tab");
    assert_eq!(s.view(), "chief");
    assert_eq!(rec.of("chief_terminal_open"), [json!({"cols": 80, "rows": body(&s).height, "runsOn": null, "fresh": false, "name": null})]);
    assert!(pane_text(&s)[0].contains("Split GA-403's plan into cards"), "{}", s.text());
}

// ---- keys and focus ----

/// With the focus in the pane every key goes to the CLI as xterm sends it, Tab, Shift+Tab, Esc, Ctrl+C, the arrows, `/`
/// and `:` too, and q, ?, i, w, z and a, which elsewhere are hersir-tui's: nothing closes, opens or moves.
#[test]
fn every_key_goes_to_the_cli_with_the_focus_in_the_pane() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    let cases: Vec<(KeyEvent, &str)> = vec![
        (key(KeyCode::Char('h'), KeyModifiers::NONE), "h"),
        (key(KeyCode::Tab, KeyModifiers::NONE), "\t"),
        (key(KeyCode::BackTab, KeyModifiers::SHIFT), "\x1b[Z"),
        (key(KeyCode::Tab, KeyModifiers::SHIFT), "\x1b[Z"),
        (key(KeyCode::Esc, KeyModifiers::NONE), "\x1b"),
        (key(KeyCode::Up, KeyModifiers::NONE), "\x1b[A"),
        (key(KeyCode::Down, KeyModifiers::NONE), "\x1b[B"),
        (key(KeyCode::Right, KeyModifiers::NONE), "\x1b[C"),
        (key(KeyCode::Left, KeyModifiers::NONE), "\x1b[D"),
        (key(KeyCode::Char('/'), KeyModifiers::NONE), "/"),
        (key(KeyCode::Char(':'), KeyModifiers::NONE), ":"),
        (key(KeyCode::Char('q'), KeyModifiers::NONE), "q"),
        (key(KeyCode::Char('?'), KeyModifiers::SHIFT), "?"),
        (key(KeyCode::Char('i'), KeyModifiers::NONE), "i"),
        (key(KeyCode::Char('w'), KeyModifiers::NONE), "w"),
        (key(KeyCode::Char('z'), KeyModifiers::NONE), "z"),
        (key(KeyCode::Char('a'), KeyModifiers::NONE), "a"),
        (key(KeyCode::Char('é'), KeyModifiers::NONE), "é"),
        (key(KeyCode::Backspace, KeyModifiers::NONE), "\x7f"),
        (key(KeyCode::Up, KeyModifiers::SHIFT), "\x1b[1;2A"),
        (key(KeyCode::Char('r'), KeyModifiers::CONTROL), "\x12"),
        (key(KeyCode::Char('o'), KeyModifiers::CONTROL), "\x0f"),
        (key(KeyCode::Char('b'), KeyModifiers::ALT), "\x1bb"),
        (key(KeyCode::Enter, KeyModifiers::NONE), "\r"),
        (key(KeyCode::Char('c'), KeyModifiers::CONTROL), "\x03"),
        (key(KeyCode::Char('d'), KeyModifiers::CONTROL), "\x04"),
    ];
    for (k, bytes) in cases {
        let before = rec.inputs().len();
        s.key(k);
        assert_eq!(rec.inputs()[before..], [bytes.to_string()], "{k:?}");
        assert!(!s.app.quit && !s.app.help && s.app.cmd.is_none(), "{k:?} stays in the CLI");
        assert_eq!((s.app.focus, s.view()), (0, "chief"), "{k:?}");
    }
    // but `>`, which is hersir-tui's at any time (GA-429): the command line, nothing sent
    let before = rec.inputs().len();
    s.key(key(KeyCode::Char('>'), KeyModifiers::NONE));
    assert!(s.app.cmd.is_some(), "> opens the command line");
    assert_eq!(rec.inputs().len(), before);
}

/// The CLI asks for application cursor keys (`ESC [?1h`): the arrows go as `ESC O A`.
#[test]
fn the_arrows_follow_the_clis_cursor_key_mode() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    output(&mut s, &rec, b"\x1b[?1h");
    s.keys("Up Down");
    assert_eq!(rec.inputs(), ["\x1bOA", "\x1bOB"]);
    output(&mut s, &rec, b"\x1b[?1l");
    s.keys("Up");
    assert_eq!(rec.inputs().last().unwrap(), "\x1b[A");
}

/// Ctrl+] leaves the pane (crossterm reads its byte 0x1d as Ctrl+5 on Linux and macOS, as Ctrl+] on Windows); a click
/// outside leaves it too and a click in it comes back. Focus shows: the pane's name in the focus colour and how to leave
/// it while you type there, and the CLI's cursor.
#[test]
fn ctrl_bracket_and_a_click_outside_leave_the_pane_and_focus_shows() {
    let theme = Theme::new(Mode::Dark, Colors::TrueColor);
    let (mut s, rec) = chief_with(120, 30, theme, |_| {});
    assert!(!s.row(0).contains("Ctrl+] leaves"), "not while the board has the focus: {}", s.row(0));
    let unfocused = s.cell(1, 0).fg;
    // full screen there is room for how to leave (in the pane's 40 columns the bar goes first)
    s.keys("z");
    assert!(s.row(0).contains("◆ 2 calls wait for your OK · >approve  Ctrl+] leaves"), "{}", s.row(0));
    s.keys("Ctrl+]");
    for leave in [key(KeyCode::Char(']'), KeyModifiers::CONTROL), key(KeyCode::Char('5'), KeyModifiers::CONTROL)] {
        focus_pane(&mut s);
        assert_ne!(s.cell(1, 0).fg, unfocused, "the pane's name in the focus colour");
        assert_eq!(s.cell(1, 0).fg, theme.focus().fg.unwrap());
        // the CLI's cursor shows where it is: after the prompt `> `
        let b = body(&s);
        let row = pane_text(&s).iter().rposition(|l| l.starts_with('>')).unwrap() as u16;
        s.term.backend_mut().assert_cursor_position(Position { x: b.x + 2, y: b.y + row });
        let sent = rec.inputs().len();
        s.key(leave);
        assert_eq!(s.app.focus, 1, "{leave:?} leaves");
        assert_eq!(s.view(), "board");
        assert_eq!(rec.inputs().len(), sent, "{leave:?} isn't sent to the CLI");
        assert!(!s.app.quit);
        assert!(!s.row(0).contains("Ctrl+] leaves"));
    }
    // a click in the pane gives it the focus, a click on the board takes it back
    let b = body(&s);
    s.click(b.x + 5, b.y + 5);
    assert_eq!(s.app.focus, 0);
    s.click(100, 10);
    assert_eq!(s.app.focus, 1);
    // q outside the pane closes hersir-tui, without ending the session
    s.keys("q");
    assert!(s.app.quit);
    assert!(rec.of("terminal_close").is_empty(), "q only detaches: the session keeps running");
}

/// `>` opens Hersir's command line over the pane, sending the CLI nothing.
#[track_caller]
fn gt_opens_the_command_line(s: &mut Screen, rec: &Rec, after: &str) {
    let sent = rec.inputs().len();
    s.keys(">");
    assert!(s.app.cmd.is_some(), "> after {after} opens the command line:\n{}", s.text());
    assert_eq!(rec.inputs().len(), sent, "> after {after} sends the CLI nothing: {:?}", rec.inputs());
    s.keys("Esc");
    assert!(s.app.cmd.is_none(), "Esc closes it (after {after})");
    assert_eq!(rec.inputs().len(), sent, "Esc in the command line sends nothing (after {after})");
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "back in the pane (after {after})");
    assert!(s.app.view().terminal(), "the pane takes the keys again (after {after})");
}

/// GA-429: `>` opens Hersir's command line over the pane at any time and sends the CLI nothing: at the session's start,
/// in the middle of a message, after Backspace, Esc, an arrow, Tab, Shift+Tab, a permission prompt's answer (`1`, `2`),
/// Shift+Enter, Enter and Ctrl+C. Hersir can't see whether the CLI's input is empty, so nothing it sent turns `>` into
/// the CLI's.
#[test]
fn gt_opens_hersirs_command_line_at_any_time() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    gt_opens_the_command_line(&mut s, &rec, "the session's start");
    assert!(rec.inputs().is_empty());
    let cases: Vec<(&str, Vec<KeyEvent>, &[&str])> = vec![
        ("h", vec![key(KeyCode::Char('h'), KeyModifiers::NONE)], &["h"]),
        ("a word", "hello".chars().map(|c| key(KeyCode::Char(c), KeyModifiers::NONE)).collect(), &["h", "e", "l", "l", "o"]),
        ("h and Backspace", vec![key(KeyCode::Char('h'), KeyModifiers::NONE), key(KeyCode::Backspace, KeyModifiers::NONE)], &["h", "\x7f"]),
        ("Esc", vec![key(KeyCode::Esc, KeyModifiers::NONE)], &["\x1b"]),
        ("↑", vec![key(KeyCode::Up, KeyModifiers::NONE)], &["\x1b[A"]),
        ("↓", vec![key(KeyCode::Down, KeyModifiers::NONE)], &["\x1b[B"]),
        ("←", vec![key(KeyCode::Left, KeyModifiers::NONE)], &["\x1b[D"]),
        ("→", vec![key(KeyCode::Right, KeyModifiers::NONE)], &["\x1b[C"]),
        ("Tab", vec![key(KeyCode::Tab, KeyModifiers::NONE)], &["\t"]),
        ("Shift+Tab", vec![key(KeyCode::BackTab, KeyModifiers::SHIFT)], &["\x1b[Z"]),
        ("1 (a permission prompt's answer)", vec![key(KeyCode::Char('1'), KeyModifiers::NONE)], &["1"]),
        ("2 (a permission prompt's answer)", vec![key(KeyCode::Char('2'), KeyModifiers::NONE)], &["2"]),
        ("Ctrl+R", vec![key(KeyCode::Char('r'), KeyModifiers::CONTROL)], &["\x12"]),
        ("Enter", vec![key(KeyCode::Enter, KeyModifiers::NONE)], &["\r"]),
        ("Ctrl+C", vec![key(KeyCode::Char('c'), KeyModifiers::CONTROL)], &["\x03"]),
    ];
    for (after, keys, bytes) in cases {
        let before = rec.inputs().len();
        for k in keys {
            s.key(k);
        }
        assert_eq!(rec.inputs()[before..], bytes[..], "{after} went to the CLI");
        assert!(s.app.cmd.is_none() && !s.app.quit, "{after} stays in the CLI");
        gt_opens_the_command_line(&mut s, &rec, after);
    }
    // Shift+Enter and Alt+Enter (a new line in the CLI's message) go to the CLI as they did; > opens it after them too
    for mods in [KeyModifiers::SHIFT, KeyModifiers::ALT] {
        let before = rec.inputs().len();
        s.key(key(KeyCode::Enter, mods));
        assert_eq!(rec.inputs().len(), before + 1, "{mods:?}+Enter went to the CLI");
        gt_opens_the_command_line(&mut s, &rec, &format!("{mods:?}+Enter"));
    }
    // in the middle of a message
    s.keys("a b");
    gt_opens_the_command_line(&mut s, &rec, "a b");
    assert!(!s.app.quit);
}

/// GA-429: after a paste `>` opens the command line; a paste with a `>` in it reaches the CLI as one paste, with its `>`,
/// and opens nothing; so does a bracketed one.
#[test]
fn after_a_paste_gt_opens_the_command_line_and_a_pasted_gt_reaches_the_cli() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    s.app.paste("pasted");
    s.draw();
    assert_eq!(rec.inputs(), ["pasted"]);
    gt_opens_the_command_line(&mut s, &rec, "a paste");
    // a > in a paste is the CLI's, as one paste
    s.app.paste("> quoted\nand a > b");
    s.draw();
    assert!(s.app.cmd.is_none(), "a pasted > opens nothing");
    assert_eq!(rec.inputs()[1..], ["> quoted\rand a > b"], "one paste, with its >");
    gt_opens_the_command_line(&mut s, &rec, "a paste with a >");
    // bracketed, once the CLI asked for it
    output(&mut s, &rec, b"\x1b[?2004h");
    s.app.paste(">");
    s.draw();
    assert!(s.app.cmd.is_none(), "a pasted > alone opens nothing");
    assert_eq!(rec.inputs()[2..], ["\x1b[200~>\x1b[201~"]);
    gt_opens_the_command_line(&mut s, &rec, "a bracketed paste");
}

/// `>>` types exactly one `>` for the CLI and closes the command line, at a message's start and in the middle of one;
/// the next `>` opens it again. Esc and Ctrl+C in it close it and send nothing; Ctrl+C there doesn't close hersir-tui.
#[test]
fn gt_gt_types_one_gt_and_the_next_gt_opens_the_command_line_again() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    // at the session's start
    s.keys("> >");
    assert!(s.app.cmd.is_none(), ">> closes the command line");
    assert_eq!(rec.inputs(), [">"], ">> types exactly one >");
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    // the next > opens it again (no longer a plain character)
    gt_opens_the_command_line(&mut s, &rec, ">>");
    // in the middle of a message
    s.keys("h i > >");
    assert!(s.app.cmd.is_none());
    assert_eq!(rec.inputs(), [">", "h", "i", ">"]);
    s.keys("> > > >");
    assert_eq!(rec.inputs(), [">", "h", "i", ">", ">", ">"], ">>>> types >>");
    gt_opens_the_command_line(&mut s, &rec, ">>>>");
    // Ctrl+C in that command line: closed, nothing sent, hersir-tui still open
    s.keys(">");
    assert!(s.app.cmd.is_some());
    let sent = rec.inputs().len();
    s.keys("Ctrl+C");
    assert!(s.app.cmd.is_none() && !s.app.quit, "Ctrl+C closes the command line, not hersir-tui");
    assert_eq!(rec.inputs().len(), sent, "Ctrl+C in the command line sends nothing");
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    // and the next > opens it again
    gt_opens_the_command_line(&mut s, &rec, "Ctrl+C in the command line");
}

/// GA-429: with the calls that wait for your OK shown in the pane (`>approve`, or `y` outside it), `>` opens the command
/// line; Esc there goes back to the list; nothing reached the CLI.
#[test]
fn with_the_calls_that_wait_shown_in_the_pane_gt_opens_the_command_line() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    s.keys("h");
    s.keys(">").typed("approve").keys("Enter");
    s.assert_shows("a approve · d discard");
    s.keys(">");
    assert!(s.app.cmd.is_some(), "> over the calls that wait opens the command line:\n{}", s.text());
    s.keys("Esc");
    assert!(s.app.cmd.is_none());
    s.assert_shows("a approve · d discard");
    // after moving in the list too
    s.keys("j >");
    assert!(s.app.cmd.is_some(), "> after ↓ in the list opens the command line");
    s.keys("Esc");
    assert_eq!(rec.inputs(), ["h"], "only h reached the CLI");
    // opened with y from the board
    let (mut wide, rec) = chief(160, 30);
    wide.keys("y");
    assert_eq!((wide.app.focus, wide.view()), (0, "chief"));
    wide.assert_shows("a approve · d discard");
    wide.keys(">");
    assert!(wide.app.cmd.is_some(), "> over the calls y opened opens the command line:\n{}", wide.text());
    assert!(rec.inputs().is_empty());
}

/// GA-429: the keys (`?`, which in the pane is the CLI's, so `>keys` from there) list `>` as Hersir's commands at any
/// time; no key text says a message's start.
#[test]
fn the_keys_list_gt_as_hersirs_commands_at_any_time() {
    let info = hersir_tui::views::VIEWS.iter().find(|v| v.name == "chief").unwrap();
    let gt = info.keys.iter().find(|k| k.keys == ">").expect("the Chief's keys list >");
    assert_eq!(gt.what, "Hersir's commands, at any time (>> types a >)");
    for k in info.keys {
        assert!(!k.what.contains("start of a message") && !k.what.contains("message's start"), "{k:?}");
    }
    let (mut s, rec) = chief(160, 40);
    focus_pane(&mut s);
    s.keys("h");
    s.keys(">").typed("keys").keys("Enter");
    assert!(s.app.help, ">keys shows the keys:\n{}", s.text());
    let shown = s.rows().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(shown.contains("> Hersir's commands, at any time (>> types a >)"), "{shown}");
    assert!(!shown.contains("start of a message"), "{shown}");
    assert_eq!(rec.inputs(), ["h"]);
}

/// In the command line opened from the pane every other key is the command line's; after a command the focus goes where
/// it says (`>inbox`: the board's pane), else back to the pane (`>chief`).
#[test]
fn after_a_command_from_the_pane_the_focus_goes_where_it_says_else_back() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    s.keys(">").typed("chief").keys("Enter");
    assert!(s.app.cmd.is_none());
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    assert!(rec.inputs().is_empty(), "the command's letters never reached the CLI: {:?}", rec.inputs());
    // and again: > opens it at any time
    s.keys(">").typed("inbox").keys("Enter");
    assert_eq!((s.app.focus, s.view()), (1, "inbox"));
    assert!(rec.inputs().is_empty());
}

// ---- paste and the wheel ----

/// A paste of several lines goes to the CLI as one `terminal_input`: its line breaks as Enter, between `ESC [200~` and
/// `ESC [201~` once the CLI asked for bracketed paste, never with an end marker inside. Outside the pane it goes nowhere.
#[test]
fn a_paste_of_several_lines_reaches_the_cli_as_one() {
    let (mut s, rec) = chief(120, 30);
    s.app.paste("not for the CLI");
    assert!(rec.inputs().is_empty(), "the board has the focus");
    focus_pane(&mut s);
    s.app.paste("one\ntwo\r\nthree");
    assert_eq!(rec.inputs(), ["one\rtwo\rthree"]);
    output(&mut s, &rec, b"\x1b[?2004h");
    s.app.paste("fn main() {\n    println!(\"hi\");\n}\n");
    assert_eq!(rec.inputs()[1], "\x1b[200~fn main() {\r    println!(\"hi\");\r}\r\x1b[201~");
    s.app.paste("a\x1b[201~b");
    assert_eq!(rec.inputs()[2], "\x1b[200~ab\x1b[201~", "the end marker never inside");
    assert_eq!(rec.inputs().len(), 3);
}

/// The wheel scrolls the pane's history (the header says how far up), and typing goes back to the bottom; when the CLI
/// asked for the mouse, the wheel goes to it instead.
#[test]
fn the_wheel_scrolls_the_history_and_typing_goes_back_to_the_bottom() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    let lines: String = (0..200).map(|i| format!("\r\nline {i:03}")).collect();
    output(&mut s, &rec, lines.as_bytes());
    let b = body(&s);
    assert_eq!(pane_text(&s).last().unwrap(), "line 199");
    s.mouse(MouseEventKind::ScrollUp, b.x + 3, b.y + 3, KeyModifiers::NONE);
    s.mouse(MouseEventKind::ScrollUp, b.x + 3, b.y + 3, KeyModifiers::NONE);
    assert!(s.row(0).contains("6 lines up"), "{}", s.row(0));
    assert_eq!(pane_text(&s).last().unwrap(), "line 193");
    s.mouse(MouseEventKind::ScrollDown, b.x + 3, b.y + 3, KeyModifiers::NONE);
    assert!(s.row(0).contains("3 lines up"), "{}", s.row(0));
    assert!(rec.inputs().is_empty(), "the wheel sends nothing to a CLI that didn't ask for the mouse");
    // typing goes back to the bottom
    s.keys("x");
    assert!(!s.row(0).contains("lines up"), "{}", s.row(0));
    assert_eq!(rec.inputs(), ["x"]);
    // far up: the history is kept (2,000 lines)
    for _ in 0..80 {
        s.mouse(MouseEventKind::ScrollUp, b.x + 3, b.y + 3, KeyModifiers::NONE);
    }
    assert!(pane_text(&s).iter().any(|l| l == "line 000"), "{:#?}", pane_text(&s));
    // GA-432: far up, how far still shows (it goes only once the other tabs went); the paste is checked on a new draw
    assert!(s.row(0).contains("lines up"), "{}", s.row(0));
    s.app.paste("p");
    s.draw();
    assert!(!s.row(0).contains("lines up"), "a paste goes back to the bottom too: {}", s.row(0));
    assert!(pane_text(&s).last().unwrap().starts_with("line 199"), "the bottom again (with what the CLI echoed): {:#?}", pane_text(&s));
    // the CLI asked for the mouse (SGR): the wheel is its, at the pane's cell, 1-based
    output(&mut s, &rec, b"\x1b[?1000h\x1b[?1006h");
    s.mouse(MouseEventKind::ScrollUp, b.x + 4, b.y + 2, KeyModifiers::NONE);
    assert_eq!(rec.inputs().last().unwrap(), "\x1b[<64;5;3M");
    s.mouse(MouseEventKind::ScrollDown, b.x + 4, b.y + 2, KeyModifiers::NONE);
    assert_eq!(rec.inputs().last().unwrap(), "\x1b[<65;5;3M");
    assert!(!s.row(0).contains("lines up"));
}

// ---- size ----

/// The terminal's size follows the pane: a resize of the terminal, `z` and `>board hide` / `>board show`; each new size
/// once, and the emulator at that size, so a CLI that redraws for it draws right.
#[test]
fn a_resize_and_zoom_resize_the_cli() {
    let (mut s, rec) = chief(120, 30);
    let sized = |s: &Screen| {
        let b = body(s);
        (u64::from(b.width), u64::from(b.height))
    };
    assert_eq!(rec.sizes(), [sized(&s)]);
    s.resize(160, 40);
    assert_eq!(rec.sizes().last(), Some(&sized(&s)));
    assert_eq!(rec.sizes().len(), 2);
    // z: the Chief's pane full screen, and back
    s.keys("z");
    assert_eq!(s.app.areas[0].width, 160);
    assert_eq!(rec.sizes().last(), Some(&(160, 38)));
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "z gives the pane the focus");
    s.keys("Ctrl+]");
    assert!(s.app.areas[0].width < 160, "Ctrl+] brings the board back");
    assert_eq!(rec.sizes().last(), Some(&sized(&s)));
    // >board hide and >board show
    s.keys(">").typed("board hide").keys("Enter");
    assert_eq!(rec.sizes().last(), Some(&(160, 38)));
    s.keys(">").typed("board show").keys("Enter");
    assert_eq!(rec.sizes().last(), Some(&sized(&s)));
    // the same size again sends nothing
    let n = rec.sizes().len();
    s.draw();
    s.draw();
    assert_eq!(rec.sizes().len(), n);
    // a CLI that redraws at its new size (as on SIGWINCH): the whole width, the last column too
    s.keys("z");
    let row = format!("\x1b[2J\x1b[H{}|", "=".repeat(159));
    output(&mut s, &rec, row.as_bytes());
    assert_eq!(pane_text(&s)[0], format!("{}|", "=".repeat(159)));
}

// ---- what the CLI draws ----

/// Colours (16, 256 and truecolor), bold, italic, underline, inverse, wide characters (CJK and emoji, two cells each)
/// show as the CLI drew them.
#[test]
fn colours_attributes_and_wide_characters_show_as_the_cli_drew_them() {
    let theme = Theme::new(Mode::Dark, Colors::TrueColor);
    let (mut s, rec) = chief_with(120, 30, theme, |_| {});
    let text = "\x1b[2J\x1b[H\x1b[31mR\x1b[0m \x1b[38;5;208mO\x1b[0m \x1b[38;2;10;200;30mG\x1b[0m \x1b[1mB\x1b[0m \x1b[3mI\x1b[0m \x1b[4mU\x1b[0m \x1b[7mV\x1b[0m 漢字🎉end";
    output(&mut s, &rec, text.as_bytes());
    let b = body(&s);
    let cell = |x: u16| s.cell(b.x + x, b.y);
    assert_eq!((cell(0).symbol(), cell(0).fg), ("R", Color::Indexed(1)));
    assert_eq!((cell(2).symbol(), cell(2).fg), ("O", Color::Indexed(208)));
    assert_eq!((cell(4).symbol(), cell(4).fg), ("G", Color::Rgb(10, 200, 30)));
    assert!(cell(6).modifier.contains(Modifier::BOLD));
    assert!(cell(8).modifier.contains(Modifier::ITALIC));
    assert!(cell(10).modifier.contains(Modifier::UNDERLINED));
    assert!(cell(12).modifier.contains(Modifier::REVERSED));
    assert!(!cell(14).modifier.intersects(Modifier::BOLD | Modifier::UNDERLINED), "reset after each");
    // 漢 at 14, 字 at 16, 🎉 at 18, "end" from 20
    assert_eq!(cell(14).symbol(), "漢");
    assert_eq!(cell(16).symbol(), "字");
    assert_eq!(cell(18).symbol(), "🎉");
    assert_eq!((cell(20).symbol(), cell(21).symbol(), cell(22).symbol()), ("e", "n", "d"));
    // default colours are Hersir's own
    assert_eq!(cell(30).bg, theme.base().bg.unwrap());
}

/// A long streaming answer: many messages, each drawn as it comes, arrive whole (the last line shows, the history has
/// the earlier ones) and every byte is acknowledged; it keeps up.
#[test]
fn a_long_streaming_answer_draws_whole_and_every_byte_is_acknowledged() {
    let (mut s, rec) = chief(160, 40);
    // the pane full screen: each line fits on a row
    s.keys("z");
    assert_eq!(body(&s).width, 160);
    let before = rec.acked();
    let all: String = (0..4000).map(|i| format!("\x1b[32m●\x1b[0m streamed line {i:05} \x1b[1mwith some bold\x1b[0m and plain text after it\r\n")).collect();
    let bytes = all.as_bytes();
    let t = Instant::now();
    // as Hersir sends it: at most one message every 8 ms, so a few KB each
    for chunk in bytes.chunks(4096) {
        output(&mut s, &rec, chunk);
    }
    let took = t.elapsed();
    assert_eq!(rec.acked() - before, bytes.len() as u64, "every byte acknowledged");
    let text = pane_text(&s);
    let last = text.iter().rposition(|l| !l.is_empty()).unwrap();
    assert_eq!(text[last], "● streamed line 03999 with some bold and plain text after it");
    assert_eq!(text[last - 1], "● streamed line 03998 with some bold and plain text after it");
    // nothing lost: the lines before are in the history, in order
    let b = body(&s);
    for _ in 0..10 {
        s.mouse(MouseEventKind::ScrollUp, b.x + 1, b.y + 1, KeyModifiers::NONE);
    }
    let text = pane_text(&s);
    let first: usize = text[0].split_whitespace().nth(3).unwrap().parse().unwrap();
    for (k, l) in text.iter().enumerate().take_while(|(_, l)| !l.is_empty()) {
        assert_eq!(l, &format!("● streamed line {:05} with some bold and plain text after it", first + k));
    }
    eprintln!("{} KB in {} messages drawn in {took:?}", bytes.len() / 1024, bytes.len().div_ceil(4096));
    assert!(took < Duration::from_secs(20), "{took:?}");
}

// ---- the calls that wait for your OK ----

/// The bar over the pane counts the chat's calls that wait for your OK; `y` (outside the pane) or `>approve` (inside)
/// opens the Approve list in the pane; Approve runs the call once; the bar follows Hersir's chats live.
#[test]
fn the_bar_counts_the_calls_that_wait_and_approve_runs_one_once() {
    let (mut s, rec) = chief(120, 30);
    assert!(s.row(0).contains("◆ 2"), "{}", s.row(0));
    // GA-432: the tabs and `+` take room: at 160 (a 53-column pane) the bar shortens, at 200 it has its whole sentence
    assert!(chief(160, 30).0.row(0).contains("◆ 2 wait for your OK"));
    let (mut wide, _) = chief(200, 30);
    assert!(wide.row(0).contains("◆ 2 calls wait for your OK"), "{}", wide.row(0));
    wide.keys("y");
    assert_eq!((wide.app.focus, wide.view()), (0, "chief"));
    wide.assert_shows("a approve · d discard");
    // in the pane: >approve
    focus_pane(&mut s);
    s.keys(">").typed("approve").keys("Enter");
    s.assert_shows("a approve · d discard");
    assert!(!s.app.view().terminal(), "the list has the keys, not the CLI");
    let first = rec.of("pending_actions");
    assert_eq!(first.last().unwrap()["threadId"], DEMO_THREAD);
    s.keys("a");
    let approved = rec.of("approve_pending_action");
    assert_eq!(approved.len(), 1, "Approve runs it once");
    assert_eq!(approved[0]["id"], "demo-call-move");
    s.keys("Esc");
    assert!(s.app.view().terminal(), "Esc: back to the CLI");
    assert!(s.row(0).contains("◆ 1"), "{}", s.row(0));
    assert!(rec.inputs().is_empty(), "none of it reached the CLI: {:?}", rec.inputs());
    // live: a call kept in that chat comes with rows-changed (chat_threads) and chat-changed
    let mut chats = crate::support::demo_json("list_chat_threads");
    for c in chats.as_array_mut().unwrap() {
        if c["id"] == DEMO_THREAD {
            c["pendingActions"] = json!(3);
        }
    }
    rec.set("list_chat_threads", Ok(chats));
    rec.push(Live::Event { name: "rows-changed".into(), payload: json!({"table": "chat_threads"}) });
    rec.push(Live::Event { name: "chat-changed".into(), payload: json!({}) });
    s.app.refresh();
    s.draw();
    assert!(s.row(0).contains("◆ 3"), "{}", s.row(0));
}

// ---- the session's end ----

/// The CLI exits: the pane says so, with Enter to continue (`chief_terminal_open`, `fresh` false) and n to start a new
/// one (`fresh` true); both open and attach again.
#[test]
fn when_the_cli_exits_the_pane_offers_continue_and_new_and_both_work() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    // Ctrl+D on an empty line: the demo's CLI exits
    s.keys("Ctrl+D");
    s.app.refresh();
    s.draw();
    s.assert_shows("The Chief's session ended.");
    s.assert_shows("Enter continues it · n starts a new one");
    assert!(!s.app.view().terminal());
    s.keys("Enter");
    assert_eq!(rec.of("chief_terminal_open").last().unwrap()["fresh"], false);
    assert!(s.app.view().terminal());
    s.assert_hides("The Chief's session ended.");
    assert!(pane_text(&s)[0].contains("Split GA-403's plan"), "{}", s.text());
    assert_eq!(rec.attaches.lock().unwrap().len(), 2);
    s.keys("Ctrl+D");
    s.app.refresh();
    s.draw();
    s.assert_shows("The Chief's session ended.");
    s.keys("n");
    assert_eq!(rec.of("chief_terminal_open").last().unwrap()["fresh"], true);
    assert!(s.app.view().terminal());
    assert_eq!(rec.attaches.lock().unwrap().len(), 3);
}

/// Hersir refuses `chief_terminal_open`: its sentence shows in the pane, with Enter to try again.
#[test]
fn a_refused_open_shows_hersirs_sentence() {
    let refusal = "The Chief already runs in a terminal on Codex: end that session first.";
    let (mut s, rec) = chief_with(160, 30, no_color(), |r| r.set("chief_terminal_open", Err(refusal.into())));
    s.assert_shows("The Chief already runs in a terminal on Codex:");
    s.assert_shows("Enter tries again");
    assert!(rec.attaches.lock().unwrap().is_empty());
    rec.answers.lock().unwrap().remove("chief_terminal_open");
    focus_pane_any(&mut s);
    s.keys("Enter");
    assert!(s.app.view().terminal(), "{}", s.text());
    s.assert_hides("already runs in a terminal");
}

fn focus_pane_any(s: &mut Screen) {
    s.keys("Tab");
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
}

// ---- the Chief's commands ----

/// `>chief`, `>chief open` and `>chief resume` show the pane with the focus (under 120 columns: that pane) and continue
/// the session; `>chief start` asks before ending an open one, then starts a new one; `>chief stop` asks, then ends it.
#[test]
fn the_chief_commands() {
    for words in ["chief", "chief open", "chief resume"] {
        let (mut s, rec) = chief(80, 24);
        assert_eq!(s.view(), "board");
        s.keys(">").typed(words).keys("Enter");
        assert_eq!((s.app.focus, s.view()), (0, "chief"), ">{words}");
        assert!(s.app.view().terminal());
        assert_eq!(rec.of("chief_terminal_open"), [json!({"cols": 80, "rows": body(&s).height, "runsOn": null, "fresh": false, "name": null})]);
        // after the session ended, it continues it
        s.keys("Ctrl+D");
        s.app.refresh();
        s.draw();
        s.assert_shows("The Chief's session ended.");
        s.keys("Ctrl+]");
        s.keys(">").typed(words).keys("Enter");
        assert_eq!((s.app.focus, s.view()), (0, "chief"));
        assert_eq!(rec.of("chief_terminal_open").last().unwrap()["fresh"], false, ">{words} continues");
        assert!(s.app.view().terminal());
    }
    // >chief start: asks first while one is open; Esc keeps it, y (Enter) ends it and starts a new one (n: see below)
    let (mut s, rec) = chief(120, 30);
    s.keys(">").typed("chief start").keys("Enter");
    s.assert_shows("End the Chief's session and start a new one?");
    s.keys("Esc");
    assert!(rec.of("terminal_close").is_empty());
    assert_eq!(rec.of("chief_terminal_open").len(), 1);
    s.keys(">").typed("chief start").keys("Enter");
    s.keys("y Enter");
    assert_eq!(rec.of("terminal_close"), [json!({"id": DEMO_TERMINAL})]);
    s.app.refresh();
    s.draw();
    assert_eq!(rec.of("chief_terminal_open").last().unwrap()["fresh"], true);
    assert!(s.app.panes[0].stack.last().unwrap().terminal(), "a new session runs:\n{}", s.text());
    s.assert_hides("The Chief's session ended.");
    // >chief stop: asks, then ends it
    s.keys(">").typed("chief stop").keys("Enter");
    s.assert_shows("End the Chief's session?");
    s.keys("Esc");
    assert_eq!(rec.of("terminal_close").len(), 1, "Esc keeps it");
    s.keys(">").typed("chief stop").keys("Enter");
    s.keys("y Enter");
    assert_eq!(rec.of("terminal_close").len(), 2);
    s.app.refresh();
    s.draw();
    s.assert_shows("The Chief's session ended.");
    // nothing to stop
    s.keys("Ctrl+]");
    s.keys(">").typed("chief stop").keys("Enter");
    s.assert_shows("The Chief's session isn't running.");
    // >chief start with none open starts one without asking
    s.keys(">").typed("chief start").keys("Enter");
    s.assert_hides("start a new one?");
    assert_eq!(rec.of("chief_terminal_open").last().unwrap()["fresh"], true);
    assert!(s.app.panes[0].stack.last().unwrap().terminal());
}

/// `>board hide` makes the Chief's pane full screen and `>board show` brings the board back, also typed from the pane.
#[test]
fn board_hide_and_show_zoom_the_pane_from_inside_it() {
    let (mut s, _rec) = chief(160, 30);
    focus_pane(&mut s);
    s.keys(">").typed("board hide").keys("Enter");
    assert!(s.app.panes[1].hidden);
    assert_eq!(s.app.areas[0].width, 160);
    assert_eq!((s.app.focus, s.view()), (0, "chief"));
    s.keys(">").typed("board show").keys("Enter");
    assert!(!s.app.panes[1].hidden);
    assert_eq!((s.app.focus, s.view()), (1, "board"));
}

// ---- hersir-tui chief ----

/// `hersir-tui chief`: only the Chief's pane, full screen, with the focus and the bar; `>approve` works there; a command
/// that shows a view (`>board show`, `>card`) turns it into the full layout; Ctrl+] closes hersir-tui, the session
/// running on.
#[test]
fn hersir_tui_chief_shows_only_the_chief_and_ctrl_bracket_closes_it() {
    for &(w, h) in &[(160, 40), (80, 24)] {
        let rec = Rec::default();
        let mut app = hersir_tui::app::App::new(Box::new(TermSource { demo: DemoSource::at(NOW), rec: rec.clone() }), no_color());
        app.data.now = NOW;
        app.chief_only();
        let term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        let mut s = Screen { app, term };
        s.draw();
        // GA-432: no status bar: the pane has every row, its header starts with what needs you and the agents at work
        assert_eq!(s.app.areas[0], Rect { x: 0, y: 0, width: w, height: h }, "full screen at {w}");
        assert!(s.app.view().terminal());
        assert!(s.row(0).starts_with(" ◆ 8"), "{}", s.row(0));
        assert!(s.row(0).contains("1 Chief"), "{}", s.row(0));
        assert!(s.row(0).contains("◆ 2"), "the bar: {}", s.row(0));
        s.assert_hides("Backlog 3");
        assert_eq!(rec.of("chief_terminal_open")[0]["cols"], w);
        // keys go to the CLI
        s.keys("h i Enter");
        assert_eq!(rec.inputs(), ["h", "i", "\r"]);
        // >approve
        s.keys(">").typed("approve").keys("Enter");
        s.assert_shows("Esc back to the Chief");
        s.keys("Esc");
        // Ctrl+] detaches and closes; the session isn't ended
        s.keys("Ctrl+]");
        assert!(s.app.quit, "Ctrl+] closes hersir-tui chief at {w}");
        assert!(rec.of("terminal_close").is_empty());
    }
    // a command that shows a view: the full layout
    let rec = Rec::default();
    let mut app = hersir_tui::app::App::new(Box::new(TermSource { demo: DemoSource::at(NOW), rec: rec.clone() }), no_color());
    app.data.now = NOW;
    app.chief_only();
    let term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 30)).unwrap();
    let mut s = Screen { app, term };
    s.draw();
    s.keys(">").typed("board show").keys("Enter");
    assert!(!s.app.only_chief);
    s.assert_shows("Backlog 3");
    s.keys("Tab Ctrl+]");
    assert!(!s.app.quit, "in the full layout Ctrl+] only leaves the pane");
    assert_eq!(s.view(), "board");
}

/// `>chief start` and `>chief stop` ask "End the Chief's session…?": design/terminal.md says `n` or Esc keeps it. `n`
/// then Enter (the way a pick is answered) must keep the session, never end it.
#[test]
fn n_keeps_the_session_when_chief_start_or_stop_asks() {
    for words in ["chief start", "chief stop"] {
        let (mut s, rec) = chief(160, 30);
        s.keys(">").typed(words).keys("Enter");
        s.assert_shows("End the Chief's session");
        s.keys("n");
        let asked = s.text();
        s.keys("Enter");
        assert!(rec.of("terminal_close").is_empty(), ">{words}, n, Enter ended the session; after n the pick showed:\n{asked}");
        assert_eq!(rec.of("chief_terminal_open").len(), 1, ">{words}: no new session");
        assert!(s.app.panes[0].stack.last().unwrap().terminal(), "the session runs on:\n{}", s.text());
    }
}

// ---- with a card's actions (GA-412) ----

/// A command run from the pane that asks questions (GA-412's `>card add`): the questions take the keys and a paste,
/// as everywhere else; none of it reaches the CLI. Esc closes them, and the pane takes the keys again.
#[test]
fn questions_asked_from_the_pane_take_the_keys_not_the_cli() {
    let (mut s, rec) = chief(160, 30);
    focus_pane(&mut s);
    s.keys(">").typed("card add").keys("Enter");
    assert!(s.app.form.is_some(), ">card add from the pane opens the questions:\n{}", s.text());
    s.assert_shows("New card 1 of 9 · Project");
    s.keys("Enter");
    s.assert_shows("New card 2 of 9");
    s.typed("From the Chief's pane");
    s.app.paste(" and a paste");
    s.draw();
    assert!(rec.inputs().is_empty(), "the title went to the CLI, not the questions: {:?}", rec.inputs());
    s.assert_shows("From the Chief's pane and a paste");
    s.keys("Esc");
    assert!(s.app.form.is_none(), "Esc closes the questions:\n{}", s.text());
    assert!(s.app.view().terminal(), "the pane takes the keys again");
    s.keys("x");
    assert_eq!(rec.inputs(), ["x"]);
}

/// The bar's key outside the pane (`a`) opens the Chief's calls from every view where the bar says `a`: the board with
/// a card selected, a card and its run's log have `a` for a card's actions too (GA-412), so the bar must not promise a
/// key that does something else there.
#[test]
fn the_bars_key_outside_the_pane_opens_the_chiefs_calls_from_the_board_and_a_card() {
    // GA-432: wide enough for the tabs and the bar's whole sentence with its key
    let (mut s, _) = chief(200, 30);
    assert_eq!(s.view(), "board");
    let bar = s.row(0);
    assert!(bar.contains("◆ 2 calls wait for your OK"), "{bar}");
    let key = bar.split("for your OK · ").nth(1).and_then(|r| r.split_whitespace().next()).unwrap_or_default().to_string();
    assert!(!key.is_empty(), "the bar names its key: {bar}");
    s.keys(&key);
    assert!(s.app.form.is_none() && s.app.cmd.is_none(), "{key} on the board opened something else:\n{}", s.text());
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "{key} on the board opens the Chief's calls:\n{}", s.text());
    s.assert_shows("a approve · d discard");
    // from a card
    let (mut s, _) = chief(160, 30);
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.keys(&key);
    assert!(s.app.form.is_none() && s.app.cmd.is_none(), "{key} on a card opened something else:\n{}", s.text());
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "{key} on a card opens the Chief's calls:\n{}", s.text());
}

// ---- the fix round: the question's y and n, Windows' paste ----

/// At `>chief start`'s and `>chief stop`'s question y and n (either case) choose Yes or No and Enter does the chosen
/// one; Yes is chosen first; other characters neither narrow the list nor answer.
#[test]
fn y_and_n_choose_at_the_question_and_enter_does_it() {
    for (words, question) in [("chief start", "End the Chief's session and start a new one?"), ("chief stop", "End the Chief's session?")] {
        // other characters: both answers stay, nothing ends; Enter then does Yes, chosen first
        let (mut s, rec) = chief(160, 30);
        s.keys(">").typed(words).keys("Enter");
        s.assert_shows(question);
        s.typed("xe");
        s.assert_shows("No: keep it");
        assert!(s.shows("Yes") || s.shows("End it"), ">{words}: Yes still listed:\n{}", s.text());
        assert!(rec.of("terminal_close").is_empty(), ">{words}: a character answered");
        assert!(s.app.cmd.is_some(), ">{words}: the question stays open");
        s.keys("Enter");
        assert_eq!(rec.of("terminal_close").len(), 1, ">{words}: Enter does Yes, chosen first");
        // N then Y then Enter: the last chosen
        let (mut s, rec) = chief(160, 30);
        s.keys(">").typed(words).keys("Enter");
        s.typed("N");
        s.keys("Enter");
        assert!(rec.of("terminal_close").is_empty(), ">{words}: N Enter keeps it");
        s.keys(">").typed(words).keys("Enter");
        s.typed("nY");
        s.keys("Enter");
        assert_eq!(rec.of("terminal_close").len(), 1, ">{words}: n, Y, Enter ends it");
        // Down chooses No as n does
        let (mut s, rec) = chief(160, 30);
        s.keys(">").typed(words).keys("Enter");
        s.keys("Down Enter");
        assert!(rec.of("terminal_close").is_empty(), ">{words}: Down Enter keeps it");
    }
}

// ---- the second fix round: y for the Chief's calls, questions over the pane ----

/// A card the demo has, as Hersir's answer to `create_task`, so the new card can open.
const GFW_3: &str = "01a1b19a-2bed-77e0-bd65-5d1f4ca1b657";

/// Lets a list's finder (a card's actions menu) finish, drawing as the program does.
fn settle(s: &mut Screen) {
    for _ in 0..1000 {
        if !s.app.busy() {
            break;
        }
        s.app.tick();
    }
    s.draw();
}

/// `y` opens the Chief's calls from the board (a card selected), a card and a run's log: the Approve list in the
/// Chief's pane, with the focus, nothing typed into the CLI. `a` there is still a card's actions (GA-412), in the
/// board's pane. The bar says `· y` outside the pane and `· >approve` in it; `?` lists y, and not a, under Every view.
#[test]
fn y_opens_the_chiefs_calls_from_the_board_a_card_and_a_runs_log_and_a_stays_a_cards_actions() {
    for (keys, view) in [("", "board"), ("Enter", "card"), ("w Enter", "run")] {
        let (mut s, rec) = chief(200, 30);
        s.keys(keys);
        assert_eq!(s.view(), view, "{keys:?}");
        assert!(s.row(0).contains("◆ 2 calls wait for your OK · y │"), "{view}: {}", s.row(0));
        s.keys("y");
        assert!(s.app.form.is_none() && s.app.cmd.is_none(), "y on {view} opened something else:\n{}", s.text());
        assert_eq!((s.app.focus, s.view()), (0, "chief"), "y on {view} opens the Chief's calls:\n{}", s.text());
        s.assert_shows("a approve · d discard");
        assert!(rec.inputs().is_empty(), "y on {view} isn't typed into the CLI: {:?}", rec.inputs());
        assert_eq!(rec.of("pending_actions").last().unwrap()["threadId"], DEMO_THREAD);
        // a: this card's actions, as GA-412 made it
        let (mut s, rec) = chief(160, 30);
        s.keys(keys);
        s.keys("a");
        settle(&mut s);
        assert!(s.app.cmd.is_some(), "a on {view} opens the card's actions:\n{}", s.text());
        s.assert_shows("m   Move to another column");
        assert_eq!(s.app.focus, 1, "a on {view} stays in the board's pane");
        assert!(rec.of("approve_pending_action").is_empty() && rec.inputs().is_empty());
    }
    // in the pane the bar doesn't promise y (full screen it says >approve: see the Ctrl+] test); y there is the CLI's
    let (mut s, rec) = chief(200, 30);
    focus_pane(&mut s);
    assert!(s.row(0).contains("◆ 2 calls wait for your OK"), "{}", s.row(0));
    assert!(!s.row(0).contains("OK · y"), "{}", s.row(0));
    s.keys("y");
    assert_eq!(rec.inputs(), ["y"], "y in the pane goes to the CLI");
    assert!(s.app.view().terminal(), "the CLI keeps the keys");
    // ? lists y under Every view, and no a
    let (mut s, _) = chief(160, 40);
    let every: Vec<(&str, &str)> = s.app.help_keys()[0].1.iter().map(|k| (k.keys, k.what)).collect();
    assert_eq!(s.app.help_keys()[0].0, "Every view");
    assert!(every.contains(&("y", "The calls in the Chief's session that wait for your OK")), "{every:?}");
    assert!(!every.iter().any(|(k, _)| *k == "a"), "a isn't a key of every view: {every:?}");
    s.keys("?");
    let row = s.rows().into_iter().find(|r| r.contains("The calls in the Chief's session"));
    let row = row.unwrap_or_else(|| panic!("? lists the Chief's calls:\n{}", s.text()));
    let before = row.split("The calls in the Chief's session").next().unwrap();
    assert_eq!(before.split_whitespace().last(), Some("y"), "with y: {row}");
}

/// In the Chief's pane: `>approve` opens the Approve list, `d` discards the selected call (and approves nothing), `a`
/// approves the next one once, Esc goes back to the CLI; a click on the bar opens the list too.
#[test]
fn in_the_pane_d_discards_a_approves_once_esc_goes_back_and_a_click_on_the_bar_opens_the_list() {
    let (mut s, rec) = chief(160, 30);
    focus_pane(&mut s);
    s.keys(">").typed("approve").keys("Enter");
    s.assert_shows("a approve · d discard");
    s.keys("d");
    assert_eq!(rec.of("discard_pending_action"), [json!({"id": "demo-call-move"})]);
    assert!(rec.of("approve_pending_action").is_empty(), "d approves nothing");
    s.keys("a");
    let approved = rec.of("approve_pending_action");
    assert_eq!(approved.len(), 1, "a approves once");
    assert_eq!(rec.of("discard_pending_action").len(), 1, "a discards nothing more");
    s.keys("Esc");
    assert!(s.app.view().terminal(), "Esc: back to the CLI");
    assert!(rec.inputs().is_empty(), "none of it reached the CLI: {:?}", rec.inputs());
    // a click on the bar, from the board
    let (mut s, rec) = chief(200, 30);
    assert_eq!(s.app.focus, 1);
    s.click_on("2 calls wait for your OK");
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "a click on the bar:\n{}", s.text());
    s.assert_shows("a approve · d discard");
    assert!(rec.inputs().is_empty());
}

/// Questions asked from the pane (`>card add`): Enter and a paste of several lines are theirs, Ctrl+] (either way the
/// terminal sends it) does nothing while they are open, Ctrl+C closes them without closing hersir-tui, and the next key
/// is the CLI's again. None of it reaches the CLI.
#[test]
fn questions_from_the_pane_keep_enter_a_paste_and_ctrl_bracket_and_ctrl_c_closes_only_them() {
    let (mut s, rec) = chief(160, 30);
    focus_pane(&mut s);
    s.keys(">").typed("card add").keys("Enter");
    s.assert_shows("New card 1 of 9 · Project");
    s.keys("Enter");
    s.assert_shows("New card 2 of 9");
    s.app.paste("Two lines\nfrom a paste\r\n");
    s.draw();
    s.assert_shows("Two lines from a paste");
    for leave in [key(KeyCode::Char(']'), KeyModifiers::CONTROL), key(KeyCode::Char('5'), KeyModifiers::CONTROL)] {
        s.key(leave);
        assert!(s.app.form.is_some(), "{leave:?} leaves the questions open:\n{}", s.text());
        assert_eq!((s.app.focus, s.view()), (0, "chief"), "{leave:?} doesn't leave the pane");
    }
    s.keys("Enter");
    s.assert_shows("New card 3 of 9 · Column");
    assert!(rec.inputs().is_empty(), "nothing reached the CLI: {:?}", rec.inputs());
    s.keys("Ctrl+C");
    assert!(!s.app.quit, "Ctrl+C over the pane closes the questions, not hersir-tui");
    assert!(s.app.form.is_none(), "Ctrl+C closes the questions:\n{}", s.text());
    assert!(rec.of("create_task").is_empty(), "nothing is made");
    assert!(s.app.view().terminal(), "the pane takes the keys again");
    s.keys("x");
    assert_eq!(rec.inputs(), ["x"], "the next key is the CLI's");
    // Ctrl+C in the pane with nothing over it is the CLI's, as before
    s.keys("Ctrl+C");
    assert!(!s.app.quit);
    assert_eq!(rec.inputs(), ["x", "\u{3}"]);
}

/// Questions asked from the pane, answered to the end: the card is made once and opens, and nothing reached the CLI.
/// From the board, a paste now fills an answer too (a line break as a space).
#[test]
fn questions_from_the_pane_make_the_card_and_a_paste_fills_an_answer_from_the_board_too() {
    let (mut s, rec) = chief_with(160, 30, no_color(), |rec| rec.set("create_task", Ok(json!(GFW_3))));
    focus_pane(&mut s);
    s.keys(">").typed("card add").keys("Enter");
    s.keys("Enter");
    // the title's Enter, questions 3 to 9, then Enter on the summary
    s.typed("Made from the Chief's pane").keys("Enter Enter Enter Enter Enter Enter Enter Enter Enter");
    let made = rec.of("create_task");
    assert_eq!(made.len(), 1, "one card is made:\n{}", s.text());
    assert_eq!(made[0]["input"]["title"], "Made from the Chief's pane");
    assert!(s.app.form.is_none(), "the questions close");
    assert_eq!(s.view(), "card", "the new card opens, with the focus:\n{}", s.text());
    assert!(rec.inputs().is_empty(), "nothing reached the CLI: {:?}", rec.inputs());
    // from the board: >card add, and a paste in the title
    let (mut s, rec) = chief_with(160, 30, no_color(), |rec| rec.set("create_task", Ok(json!(GFW_3))));
    assert_eq!(s.view(), "board");
    s.keys(">").typed("card add").keys("Enter");
    s.assert_shows("New card 1 of 9 · Project");
    s.keys("Enter");
    s.app.paste("Pasted\ntitle");
    s.draw();
    s.assert_shows("Pasted title");
    s.keys("Enter Enter Enter Enter Enter Enter Enter Enter Enter");
    assert_eq!(rec.of("create_task")[0]["input"]["title"], "Pasted title");
    assert!(rec.inputs().is_empty());
}

mod gather {
    use hersir_tui::term::{PASTE_GAP, gather};
    use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind};
    use std::collections::VecDeque;
    use std::time::Duration;

    fn press(code: KeyCode, mods: KeyModifiers) -> Event {
        Event::Key(KeyEvent::new(code, mods))
    }

    fn release(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Release))
    }

    fn ch(c: char) -> Event {
        let mods = if c.is_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
        press(KeyCode::Char(c), mods)
    }

    /// The keys a paste of `text` comes as on Windows' console: each character, a line break as Enter.
    fn keys_of(text: &str) -> Vec<Event> {
        text.chars()
            .map(|c| match c {
                '\n' => press(KeyCode::Enter, KeyModifiers::NONE),
                '\t' => press(KeyCode::Tab, KeyModifiers::NONE),
                c => ch(c),
            })
            .collect()
    }

    /// `gather` with these events waiting: what it returns, and the waits it asked `next` for.
    fn run(first: Event, waiting: Vec<Event>) -> (Vec<Event>, Vec<Duration>, usize) {
        let mut left: VecDeque<Event> = waiting.into();
        let mut waits = Vec::new();
        let out = gather(first, |wait| {
            waits.push(wait);
            left.pop_front()
        });
        (out, waits, left.len())
    }

    #[test]
    fn keys_waiting_together_are_one_paste_with_line_breaks_and_tabs() {
        let mut keys = keys_of("first line\nsecond\tline\nthird");
        let first = keys.remove(0);
        let (out, waits, left) = run(first, keys);
        assert_eq!(out, vec![Event::Paste("first line\nsecond\tline\nthird".into())]);
        assert_eq!(left, 0);
        assert_eq!(waits[0], Duration::ZERO, "the first look waits for nothing");
        assert!(waits[1..].iter().all(|w| *w == PASTE_GAP), "then each part may come {PASTE_GAP:?} apart: {waits:?}");
    }

    #[test]
    fn a_single_key_stays_a_key_and_waits_for_nothing() {
        let (out, waits, _) = run(ch('a'), vec![]);
        assert_eq!(out, vec![ch('a')]);
        assert_eq!(waits, vec![Duration::ZERO], "a key typed alone gets no delay");
        let enter = press(KeyCode::Enter, KeyModifiers::NONE);
        let (out, _, _) = run(enter.clone(), vec![]);
        assert_eq!(out, vec![enter], "Enter alone stays Enter");
    }

    #[test]
    fn keys_that_type_nothing_are_never_gathered() {
        for first in [
            press(KeyCode::Esc, KeyModifiers::NONE),
            press(KeyCode::Up, KeyModifiers::NONE),
            press(KeyCode::Char('c'), KeyModifiers::CONTROL),
            press(KeyCode::Char(']'), KeyModifiers::CONTROL),
            press(KeyCode::BackTab, KeyModifiers::SHIFT),
            release(KeyCode::Char('a')),
        ] {
            let (out, waits, left) = run(first.clone(), vec![ch('a'), ch('b')]);
            assert_eq!(out, vec![first.clone()], "{first:?} alone");
            assert!(waits.is_empty(), "{first:?}: nothing else read");
            assert_eq!(left, 2);
        }
    }

    #[test]
    fn releases_count_for_nothing_and_the_event_that_ends_it_follows_the_paste() {
        let esc = press(KeyCode::Esc, KeyModifiers::NONE);
        let waiting = vec![release(KeyCode::Char('h')), ch('i'), release(KeyCode::Char('i')), ch('!'), esc.clone(), ch('z')];
        let (out, _, left) = run(ch('h'), waiting);
        assert_eq!(out, vec![Event::Paste("hi!".into()), esc]);
        assert_eq!(left, 1, "nothing read after the event that ended it");
        // a key and its release alone are that key and its release: no paste
        let (out, _, _) = run(ch('h'), vec![release(KeyCode::Char('h'))]);
        assert_eq!(out, vec![ch('h'), release(KeyCode::Char('h'))]);
        // Ctrl+C after typed text ends it and stays Ctrl+C
        let ctrl_c = press(KeyCode::Char('c'), KeyModifiers::CONTROL);
        let (out, _, _) = run(ch('a'), vec![ch('b'), ctrl_c.clone()]);
        assert_eq!(out, vec![Event::Paste("ab".into()), ctrl_c]);
        // a mouse event ends it too
        let wheel = Event::Mouse(MouseEvent { kind: MouseEventKind::ScrollUp, column: 1, row: 1, modifiers: KeyModifiers::NONE });
        let (out, _, _) = run(ch('a'), vec![ch('b'), wheel.clone()]);
        assert_eq!(out, vec![Event::Paste("ab".into()), wheel]);
    }

    #[test]
    fn shift_and_altgr_characters_and_wide_ones_belong_to_the_paste() {
        let altgr = press(KeyCode::Char('€'), KeyModifiers::CONTROL | KeyModifiers::ALT);
        let (out, _, _) = run(ch('A'), vec![altgr, ch('日'), ch('本'), ch('🙂')]);
        assert_eq!(out, vec![Event::Paste("A€日本🙂".into())]);
    }
}

// ---- one place at a time (GA-423) ----

/// Hersir's `terminal-taken` for the Chief's terminal: another place (`by`) attached, and its output comes no more.
fn taken(s: &mut Screen, rec: &Rec, by: &str) {
    *rec.deaf.lock().unwrap() = true;
    rec.push(Live::Taken { id: DEMO_TERMINAL.into(), by: by.into() });
    s.draw();
}

/// Hersir's `terminals-changed` with the Chief's terminal shown at `at` ("window", "hersir-tui" or null), loaded.
fn listed_at(s: &mut Screen, rec: &Rec, at: Value) {
    let list = json!([{"id": DEMO_TERMINAL, "name": "Chief", "ended": null, "attachedTo": at}]);
    rec.push(Live::Event { name: "terminals-changed".into(), payload: list });
    s.app.refresh();
    s.draw();
}

/// The window takes the Chief (`terminal-taken`, by "window"): the pane stops drawing the CLI and says where it is,
/// with Enter; no key, paste, size, acknowledgement or `>>` reaches the CLI meanwhile, output after it isn't drawn, and
/// typing no longer takes it back by itself (GA-413's attaching again is gone: nothing is due).
#[test]
fn when_the_window_takes_the_chief_the_pane_says_where_it_is_and_sends_the_cli_nothing() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    s.keys("h");
    assert_eq!(rec.inputs(), ["h"]);
    taken(&mut s, &rec, "window");
    s.assert_shows("The Chief is shown in the window.");
    s.assert_shows("Enter: show it here");
    assert!(!pane_text(&s).iter().any(|l| l.contains("Split GA-403's plan")), "it stops drawing the CLI: {:#?}", pane_text(&s));
    assert!(s.app.view().terminal(), "the pane still takes the keys, and does nothing with them");
    let (sizes, acked) = (rec.sizes().len(), rec.acked());

    // keys, a paste and Ctrl+C don't reach the CLI, and leave hersir-tui as it is
    s.keys("x y q Tab BackTab Esc Ctrl+C Ctrl+D Up Down Backspace Space i ?");
    s.app.paste("pasted text");
    s.draw();
    assert_eq!(rec.inputs(), ["h"], "nothing typed reaches the CLI");
    assert!(!s.app.quit, "q and Ctrl+C don't close hersir-tui here");
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "Tab doesn't move the focus either");
    s.assert_shows("The Chief is shown in the window.");
    // output the window's attach let through before it took it isn't drawn, nor acknowledged
    rec.push(Live::Output { id: DEMO_TERMINAL.into(), seq: 900, data: b"\r\nLATE OUTPUT".to_vec() });
    s.draw();
    s.assert_hides("LATE OUTPUT");
    // a new pane size: only the place that has the terminal sends its size
    s.resize(140, 34);
    s.resize(130, 32);
    assert_eq!((rec.sizes().len(), rec.acked()), (sizes, acked), "no size and no acknowledgement while it shows elsewhere");
    // nothing comes back by itself: not after a second, not at a tick
    assert_eq!(s.app.due(), None, "nothing is due");
    std::thread::sleep(Duration::from_millis(1100));
    s.app.tick();
    s.keys("z");
    assert_eq!(rec.attaches.lock().unwrap().len(), 1, "typing no longer takes it back");
    assert!(rec.of("detach").is_empty());
}

/// Enter takes the Chief back: a clean screen (a new emulator), then the attach, then the pane's size, so the CLI draws
/// itself again at this size; it is live again.
#[test]
fn enter_shows_the_chief_here_again_clean_and_at_the_panes_size() {
    let (mut s, rec) = chief(120, 30);
    focus_pane(&mut s);
    taken(&mut s, &rec, "window");
    // the window had another size meanwhile; the pane changed size too while it showed elsewhere
    s.resize(150, 36);
    let b = body(&s);
    let sizes = rec.sizes().len();
    let calls = rec.calls.lock().unwrap().len();
    s.keys("Enter");
    assert_eq!(rec.attaches.lock().unwrap().len(), 2, "attached again");
    assert_eq!(rec.sizes()[sizes..], [(u64::from(b.width), u64::from(b.height))], "then the pane's size, once");
    let after: Vec<String> = rec.calls.lock().unwrap()[calls..].iter().map(|(c, _)| c.clone()).collect();
    assert_eq!(after.first().map(String::as_str), Some("terminal_resize"), "the size after the attach: {after:?}");
    assert!(!after.iter().any(|c| c == "terminal_input"), "Enter isn't typed into the CLI: {after:?}");
    s.draw();
    s.assert_hides("The Chief is shown in the window.");
    s.assert_hides("Enter: show it here");
    let text = pane_text(&s);
    assert_eq!(text[0], "> Split GA-403's plan into cards", "what the terminal kept, drawn once from the top: {text:#?}");
    assert_eq!(text.iter().filter(|l| l.contains("Split GA-403's plan")).count(), 1, "nothing doubled: {text:#?}");
    // live again: typing reaches the CLI, `>` opens the command line
    s.keys("o k");
    assert_eq!(rec.inputs(), ["o", "k"]);
    s.keys("Enter >");
    assert!(s.app.cmd.is_some(), "> after Enter: the command line");
}

/// While the Chief shows elsewhere: `>` opens the command line (as it does while the Chief shows here), Ctrl+] leaves
/// the pane, and back in the pane it still says where the Chief is.
#[test]
fn while_the_chief_shows_elsewhere_gt_opens_the_command_line_and_ctrl_bracket_leaves_the_pane() {
    let (mut s, rec) = chief(160, 30);
    focus_pane(&mut s);
    s.keys("a b");
    taken(&mut s, &rec, "window");
    s.keys(">");
    assert!(s.app.cmd.is_some(), "> opens the command line, also in the middle of a message");
    s.keys("Esc");
    assert!(s.app.cmd.is_none());
    assert_eq!(rec.inputs(), ["a", "b"], "no > reached the CLI");
    s.keys("Ctrl+]");
    assert_ne!(s.app.focus, 0, "Ctrl+] leaves the pane");
    assert!(!s.app.quit);
    s.assert_shows("The Chief is shown in the window.");
    assert_eq!(rec.attaches.lock().unwrap().len(), 1, "leaving doesn't take it back");
}

/// Another hersir-tui takes it (`by` "hersir-tui"): "The Chief is shown in another hersir-tui."; `terminals-changed`
/// keeps the sentence right while it shows elsewhere: "window", then null ("isn't shown anywhere"), then "hersir-tui".
/// A `terminal-taken` of another terminal changes nothing.
#[test]
fn the_sentence_follows_who_took_it_and_terminals_changed() {
    let (mut s, rec) = chief(160, 30);
    rec.push(Live::Taken { id: "another-terminal".into(), by: "window".into() });
    s.draw();
    s.assert_hides("The Chief is shown");
    assert!(pane_text(&s)[0].contains("Split GA-403's plan"));

    taken(&mut s, &rec, "hersir-tui");
    s.assert_shows("The Chief is shown in another hersir-tui.");
    s.assert_shows("Enter: show it here");
    listed_at(&mut s, &rec, json!("window"));
    s.assert_shows("The Chief is shown in the window.");
    s.assert_hides("another hersir-tui");
    listed_at(&mut s, &rec, Value::Null);
    s.assert_shows("The Chief isn't shown anywhere.");
    s.assert_shows("Enter: show it here");
    listed_at(&mut s, &rec, json!("hersir-tui"));
    s.assert_shows("The Chief is shown in another hersir-tui.");
    assert_eq!(rec.attaches.lock().unwrap().len(), 1, "none of it takes the Chief back");
    // Enter does, also from "isn't shown anywhere"
    listed_at(&mut s, &rec, Value::Null);
    focus_pane(&mut s);
    s.keys("Enter");
    assert_eq!(rec.attaches.lock().unwrap().len(), 2);
    s.assert_hides("The Chief isn't shown anywhere.");
    // a pane that has the Chief ignores attachedTo: Hersir's list says hersir-tui for every hersir-tui
    listed_at(&mut s, &rec, json!("hersir-tui"));
    s.assert_hides("The Chief is shown");
}

/// Opening the pane takes the Chief, as at start: `>chief`, `>chief open` and `>chief resume` while it shows elsewhere
/// attach again at the pane's size.
#[test]
fn chief_commands_take_the_chief_back_while_it_shows_elsewhere() {
    for words in ["chief", "chief open", "chief resume"] {
        let (mut s, rec) = chief(160, 30);
        taken(&mut s, &rec, "window");
        s.assert_shows("The Chief is shown in the window.");
        let sizes = rec.sizes().len();
        s.keys(">").typed(words).keys("Enter");
        s.draw();
        assert_eq!(rec.attaches.lock().unwrap().len(), 2, ">{words} takes it back");
        assert_eq!(rec.sizes().len(), sizes + 1, ">{words} sends the pane's size");
        s.assert_hides("The Chief is shown in the window.");
        assert!(pane_text(&s)[0].contains("Split GA-403's plan"), ">{words}: {:#?}", pane_text(&s));
    }
}

/// `hersir-tui chief` while another place takes the Chief: the same sentence and keys; Enter takes it back, Ctrl+]
/// closes hersir-tui and leaves the session running.
#[test]
fn hersir_tui_chief_says_where_the_chief_is_and_enter_takes_it_back() {
    let rec = Rec::default();
    let mut app = hersir_tui::app::App::new(Box::new(TermSource { demo: DemoSource::at(NOW), rec: rec.clone() }), no_color());
    app.data.now = NOW;
    app.chief_only();
    let term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let mut s = Screen { app, term };
    s.draw();
    taken(&mut s, &rec, "hersir-tui");
    s.assert_shows("The Chief is shown in another hersir-tui.");
    s.assert_shows("Enter: show it here");
    s.keys("h i");
    assert!(rec.inputs().is_empty());
    s.keys("Enter");
    assert_eq!(rec.attaches.lock().unwrap().len(), 2);
    // GA-432: no status bar in hersir-tui chief, so the CLI has every row but the header's
    assert_eq!(rec.sizes().last(), Some(&(100, 29)), "the pane's size: full screen but its header");
    s.keys("h i");
    assert_eq!(rec.inputs(), ["h", "i"]);
    taken(&mut s, &rec, "window");
    s.keys("Ctrl+]");
    assert!(s.app.quit, "Ctrl+] closes hersir-tui chief");
    assert!(rec.of("terminal_close").is_empty(), "the session runs on");
}

/// After a reconnect a pane that showed elsewhere asks Hersir where the Chief is (`terminal_list`) and doesn't take it;
/// a pane that had it attaches again.
#[test]
fn after_a_reconnect_a_pane_that_showed_elsewhere_says_where_and_one_that_had_it_attaches_again() {
    let (mut s, rec) = chief(160, 30);
    taken(&mut s, &rec, "hersir-tui");
    rec.set("terminal_list", Ok(json!([{"id": DEMO_TERMINAL, "name": "Chief", "ended": null, "attachedTo": "window"}])));
    rec.push(Live::Back);
    s.app.refresh();
    s.draw();
    assert_eq!(rec.attaches.lock().unwrap().len(), 1, "it doesn't take it back");
    s.assert_shows("The Chief is shown in the window.");

    let (mut s, rec) = chief(160, 30);
    rec.push(Live::Back);
    s.app.refresh();
    s.draw();
    assert_eq!(rec.attaches.lock().unwrap().len(), 2, "a pane that had it attaches again");
}

// ---- GA-430: on the theme auto with the terminal's background known, the pane draws on it ----

/// The theme hersir-tui picks when the terminal answers OSC 11 with the card's dark example (#1a1b26).
fn on_the_terminals_own() -> Theme {
    let (mode, ground) = hersir_tui::theme::pick(None, || hersir_tui::theme::parse_background(b"\x1b]11;rgb:1a1a/1b1b/2626\x1b\\"), &|_: &str| None);
    Theme::new(mode, Colors::TrueColor).on(ground)
}

/// Cells the CLI draws with its default background are the terminal's own (Reset), and so is the rest of its screen;
/// a background the CLI sets itself (one of the 16, of 256, or truecolor) shows as before; text keeps its colour.
#[test]
fn on_a_known_background_the_clis_default_background_is_the_terminals_own() {
    let theme = on_the_terminals_own();
    let (mut s, rec) = chief_with(120, 30, theme, |_| {});
    let text = "\x1b[2J\x1b[Hplain \x1b[41mR\x1b[0m \x1b[48;5;208mO\x1b[0m \x1b[48;2;10;20;30mG\x1b[0m \x1b[7mV\x1b[0m end";
    output(&mut s, &rec, text.as_bytes());
    let b = body(&s);
    let cell = |x: u16, y: u16| s.cell(b.x + x, b.y + y);
    assert_eq!((cell(0, 0).symbol(), cell(0, 0).bg), ("p", Color::Reset), "default background: the terminal's own");
    assert_eq!(cell(0, 0).fg, theme.text_color(), "text keeps its colour");
    assert!(matches!(cell(0, 0).fg, Color::Rgb(..)));
    assert_eq!((cell(6, 0).symbol(), cell(6, 0).bg), ("R", Color::Indexed(1)), "one of the 16");
    assert_eq!((cell(8, 0).symbol(), cell(8, 0).bg), ("O", Color::Indexed(208)), "256");
    assert_eq!((cell(10, 0).symbol(), cell(10, 0).bg), ("G", Color::Rgb(10, 20, 30)), "truecolor");
    assert_eq!(cell(5, 0).bg, Color::Reset, "between them");
    // the rest of the CLI's screen, below and to the right of what it wrote
    for (x, y) in [(30, 0), (b.width - 1, 0), (0, 5), (b.width - 1, b.height - 1)] {
        assert_eq!(cell(x, y).bg, Color::Reset, "{x},{y} in the pane");
    }
    assert!((b.y..b.y + b.height).all(|y| (b.x..b.x + b.width).all(|x| s.cell(x, y).bg != Color::Rgb(0x18, 0x1a, 0x1c))), "no island in the pane");
    // the pane's header row too
    let a = s.app.areas[0];
    assert_eq!(s.cell(a.x + a.width - 3, a.y).bg, Color::Reset, "the pane's header: {:?}", s.cell(a.x + a.width - 3, a.y));
}

/// The area past the CLI's screen (a screen smaller than where it's drawn) is the terminal's own on a known background,
/// and island on island.
#[test]
fn past_the_clis_screen_is_the_terminals_own_on_a_known_background() {
    use hersir_tui::emulator::Emulator;
    use ratatui::buffer::Buffer;
    for (theme, ground) in [(on_the_terminals_own(), Color::Reset), (Theme::new(Mode::Dark, Colors::TrueColor), Color::Rgb(0x18, 0x1a, 0x1c))] {
        let mut e = Emulator::new(2, 5, &theme);
        e.process(b"\x1b[41mX\x1b[0mY");
        let area = Rect::new(0, 0, 12, 5);
        let mut buf = Buffer::empty(area);
        e.draw(&mut buf, area, &theme);
        assert_eq!((buf[(0, 0)].symbol(), buf[(0, 0)].bg), ("X", Color::Indexed(1)), "{ground:?}: the CLI's own");
        assert_eq!((buf[(1, 0)].symbol(), buf[(1, 0)].bg), ("Y", ground), "{ground:?}: its default background");
        for (x, y) in [(4, 1), (5, 0), (11, 0), (0, 2), (11, 4)] {
            assert_eq!(buf[(x, y)].bg, ground, "{ground:?}: {x},{y} past the CLI's screen of 5×2");
        }
    }
}

/// A CLI that asks its terminal's background (OSC 11) gets the terminal's own as hersir-tui read it at start; with only
/// COLORFGBG (no colour known) and on island it gets island. Its foreground (OSC 10) stays `text`.
#[test]
fn a_cli_asking_osc_11_gets_the_terminals_own_background() {
    let (mode, colorfgbg) = hersir_tui::theme::pick(None, || None, &|k: &str| (k == "COLORFGBG").then(|| "15;0".to_string()));
    for (what, theme, answer) in [
        ("OSC 11 answered", on_the_terminals_own(), "\x1b]11;rgb:1a1a/1b1b/2626\x1b\\"),
        ("only COLORFGBG", Theme::new(mode, Colors::TrueColor).on(colorfgbg), "\x1b]11;rgb:1818/1a1a/1c1c\x1b\\"),
        ("island", Theme::new(Mode::Dark, Colors::TrueColor), "\x1b]11;rgb:1818/1a1a/1c1c\x1b\\"),
    ] {
        let (mut s, rec) = chief_with(120, 30, theme, |_| {});
        output(&mut s, &rec, b"\x1b]11;?\x07");
        let sent = rec.inputs().join("");
        assert!(sent.contains(answer), "{what}: {answer:?} in {sent:?}");
        output(&mut s, &rec, b"\x1b]10;?\x1b\\");
        let sent = rec.inputs().join("");
        assert!(sent.contains("\x1b]10;rgb:"), "{what}: OSC 10 answered: {sent:?}");
        let (r, g, b) = theme.text_rgb();
        assert!(sent.contains(&format!("\x1b]10;rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}")), "{what}: text for OSC 10: {sent:?}");
    }
    // with only COLORFGBG the screen still paints nothing
    assert_eq!(colorfgbg, hersir_tui::theme::Ground::Terminal(None));
    let (s, _) = chief_with(120, 30, Theme::new(mode, Colors::TrueColor).on(colorfgbg), |_| {});
    let b = body(&s);
    assert_eq!(s.cell(b.x + b.width - 1, b.y + b.height - 1).bg, Color::Reset);
}
