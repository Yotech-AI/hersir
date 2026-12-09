//! GA-432: the Chief's sessions as tabs on its pane's header, and `hersir-tui chief [<name>]`. On the demo's Chief
//! terminals (the default and named sessions, as GA-431's Hersir keeps them), every call recorded: `hersir-tui chief
//! DSO` opens that session; one tab per session that runs, then `+`; the shown tab bold in the focus colour, another
//! tab's waiting calls as `◆N`; Alt+1…9, Ctrl+PgDn/PgUp and a click switch without a new attach, and never reach a CLI;
//! every tab's output is acknowledged and on its screen, every terminal gets the pane's size; `+`, `>chief new` and
//! `>chief <name>` open a session; Hersir's refusals show in the pane; `>chief stop` ends only the shown tab's; the bar
//! and `>approve` are the shown tab's; in `hersir-tui chief` the header has what needs you and the agents at work, and
//! there is no status bar; `[keys]` moves the tab keys and `?` lists them; GA-423 per tab; an older Hersir without
//! `chief_terminal_list`.
use crate::support::{NOW, Screen, no_color};
use hersir_tui::app::App;
use hersir_tui::config;
use hersir_tui::demo::{DEMO_TERMINAL, DEMO_THREAD, DemoSource, demo_terminal, demo_thread};
use hersir_tui::live::Live;
use hersir_tui::source::{Answer, Connection, Source, SourceError};
use hersir_tui::theme::{Colors, Mode, Theme};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// What the test sees and sets: every call (and `send`) with its arguments, the attaches, output and events to add,
/// answers that replace the demo's, the status line's next message and whether the connection has a problem.
#[derive(Clone, Default)]
struct Rec {
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    attaches: Arc<Mutex<Vec<String>>>,
    live: Arc<Mutex<Vec<Live>>>,
    answers: Arc<Mutex<HashMap<String, Result<Value, String>>>>,
    notice: Arc<Mutex<Option<String>>>,
    problem: Arc<Mutex<bool>>,
}

impl Rec {
    fn of(&self, cmd: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(c, _)| c == cmd).map(|(_, a)| a.clone()).collect()
    }

    /// What went to a CLI: (its terminal, the text).
    fn inputs(&self) -> Vec<(String, String)> {
        self.of("terminal_input").iter().map(|a| (a["id"].as_str().unwrap().to_string(), a["data"].as_str().unwrap().to_string())).collect()
    }

    fn acked(&self, id: &str) -> u64 {
        self.of("terminal_ack").iter().filter(|a| a["id"] == id).map(|a| a["bytes"].as_u64().unwrap()).sum()
    }

    fn set(&self, cmd: &str, answer: Result<Value, String>) {
        self.answers.lock().unwrap().insert(cmd.into(), answer);
    }

    fn attaches(&self) -> Vec<String> {
        self.attaches.lock().unwrap().clone()
    }
}

struct Tabs {
    demo: DemoSource,
    rec: Rec,
}

impl Source for Tabs {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        self.rec.calls.lock().unwrap().push((cmd.to_string(), args.clone()));
        if let Some(answer) = self.rec.answers.lock().unwrap().get(cmd) {
            return answer.clone().map_err(SourceError);
        }
        self.demo.call(cmd, args)
    }

    fn connection(&self) -> Connection {
        if *self.rec.problem.lock().unwrap() {
            Connection { text: "Reconnecting…".into(), problem: true }
        } else {
            Connection { text: "Test data".into(), problem: false }
        }
    }

    fn attach(&self, terminal_id: &str) -> Answer<()> {
        self.rec.attaches.lock().unwrap().push(terminal_id.to_string());
        self.demo.attach(terminal_id)
    }

    fn detach(&self, terminal_id: &str) -> Answer<()> {
        self.demo.detach(terminal_id)
    }

    fn take_live(&self) -> Vec<Live> {
        let mut live = self.demo.take_live();
        live.extend(std::mem::take(&mut *self.rec.live.lock().unwrap()));
        live
    }

    fn take_notice(&self) -> Option<String> {
        self.rec.notice.lock().unwrap().take()
    }
}

const DSO: &str = "DSO";

fn dso_terminal() -> String {
    demo_terminal(Some(DSO))
}

/// The full layout, with the demo's sessions `named` running beside the default (which the pane opens).
fn wide(w: u16, h: u16, named: &[&str], setup: impl FnOnce(&Rec)) -> (Screen, Rec) {
    wide_in(w, h, named, no_color(), setup)
}

fn wide_in(w: u16, h: u16, named: &[&str], theme: Theme, setup: impl FnOnce(&Rec)) -> (Screen, Rec) {
    let rec = Rec::default();
    setup(&rec);
    let demo = named.iter().fold(DemoSource::at(NOW), |d, n| d.with_session(n));
    let s = Screen::with(Box::new(Tabs { demo, rec: rec.clone() }), theme, w, h);
    (s, rec)
}

/// `hersir-tui chief [<name>]`: only the Chief's pane, on the session `name`, with the demo's sessions `named` running.
fn alone(w: u16, h: u16, name: Option<&str>, named: &[&str], setup: impl FnOnce(&Rec, &mut App)) -> (Screen, Rec) {
    let rec = Rec::default();
    let demo = named.iter().fold(DemoSource::at(NOW), |d, n| d.with_session(n));
    let mut app = App::new(Box::new(Tabs { demo, rec: rec.clone() }), no_color());
    app.data.now = NOW;
    setup(&rec, &mut app);
    app.chief_only_on(name);
    let term = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut s = Screen { app, term };
    s.draw();
    (s, rec)
}

/// The CLI's screen in the Chief's pane (below its header), row by row, without trailing spaces.
fn pane_text(s: &Screen) -> Vec<String> {
    let a = s.app.areas[s.app.pane_of("chief").unwrap()];
    (a.y + 1..a.y + a.height).map(|y| s.row(y).chars().skip(a.x as usize).take(a.width as usize).collect::<String>().trim_end().to_string()).collect()
}

fn pane_shows(s: &Screen, text: &str) -> bool {
    pane_text(s).iter().any(|l| l.contains(text))
}

/// The Chief's header line, as far as the pane goes.
fn header(s: &Screen) -> String {
    let a = s.app.areas[s.app.pane_of("chief").unwrap()];
    s.row(a.y).chars().skip(a.x as usize).take(a.width as usize).collect()
}

/// The default session's screen, DSO's, or another named one's (the demo's first lines).
const CHIEF_SCREEN: &str = "Split GA-403's plan into cards";
fn named_screen(name: &str) -> String {
    format!("What waits in {name}?")
}

fn ctrl(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

fn alt(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::ALT)
}

/// Output from a CLI, as Hersir sends it (`terminal-output`), then a draw.
fn output(s: &mut Screen, rec: &Rec, id: &str, bytes: &[u8]) {
    static SEQ: AtomicU64 = AtomicU64::new(1000);
    let seq = SEQ.fetch_add(1, Ordering::SeqCst);
    rec.live.lock().unwrap().push(Live::Output { id: id.into(), seq, data: bytes.to_vec() });
    s.draw();
}

/// Focus in the Chief's pane (wide: Tab from the board).
fn focus_pane(s: &mut Screen) {
    s.keys("Tab");
    assert_eq!(s.view(), "chief");
    assert!(s.app.view().terminal(), "the pane takes the keys:\n{}", s.text());
}

// ---- hersir-tui chief [<name>] ----

/// `hersir-tui chief DSO` opens the pane full screen on DSO (`name: "DSO"`); `hersir-tui chief` on the default
/// (`name: null`, as before).
#[test]
fn hersir_tui_chief_dso_opens_that_session_and_chief_alone_the_default() {
    let (s, rec) = alone(120, 30, Some(DSO), &[], |_, _| {});
    let opens = rec.of("chief_terminal_open");
    assert_eq!(opens.len(), 1, "{opens:?}");
    assert_eq!(opens[0]["name"], json!(DSO));
    assert_eq!((opens[0]["cols"].clone(), opens[0]["rows"].clone()), (json!(120), json!(29)), "full screen but the header");
    assert_eq!(s.app.areas[0], Rect { x: 0, y: 0, width: 120, height: 30 });
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    assert!(s.app.view().terminal());
    assert_eq!(rec.attaches(), [dso_terminal()]);
    // the default
    let (s, rec) = alone(120, 30, None, &[], |_, _| {});
    let opens = rec.of("chief_terminal_open");
    assert_eq!(opens.len(), 1);
    assert_eq!(opens[0]["name"], Value::Null);
    assert!(opens[0].as_object().unwrap().contains_key("name"), "sent as null: {opens:?}");
    assert!(pane_shows(&s, CHIEF_SCREEN), "{}", s.text());
    // a session that runs already, named in another case: that one, as Hersir spells it, with the default's tab too
    let (s, rec) = alone(160, 30, Some("dso"), &[DSO], |_, _| {});
    assert_eq!(rec.of("chief_terminal_open")[0]["name"], json!("dso"));
    assert!(header(&s).contains("1 DSO  +"), "{}", header(&s));
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
}

// ---- the tabs ----

/// With Chief and DSO running, the header line shows `1 Chief  2 DSO  +`, then the shown tab's CLI; `--demo` runs DSO
/// beside the default, so it shows the same tabs.
#[test]
fn the_header_shows_a_tab_for_each_session_then_plus() {
    let (s, rec) = wide(160, 30, &[DSO], |_| {});
    assert!(header(&s).starts_with(" 1 Chief  2 DSO  +   Claude Code"), "{}", header(&s));
    // DSO, running already, is attached at the pane's first draw; the default opens with the pane
    assert_eq!(rec.of("chief_terminal_open").len(), 1, "only the pane's own session is opened");
    assert_eq!(rec.attaches(), [DEMO_TERMINAL.to_string(), dso_terminal()]);
    // --demo
    let mut demo = Screen::with(Box::new(DemoSource::new()), no_color(), 160, 30);
    demo.draw();
    assert!(header(&demo).starts_with(" 1 Chief  2 DSO  +"), "{}", header(&demo));
    let mut alone_demo = {
        let mut app = App::new(Box::new(DemoSource::new()), no_color());
        app.chief_only();
        Screen { app, term: Terminal::new(TestBackend::new(160, 30)).unwrap() }
    };
    alone_demo.draw();
    assert!(alone_demo.row(0).contains("1 Chief  2 DSO  +"), "{}", alone_demo.row(0));
}

/// The shown tab is bold in the focus colour while the pane has the focus, bold in the text colour without it; the
/// others aren't bold. A tab whose chat has 3 calls waiting shows `◆3` in the needs colour.
#[test]
fn the_shown_tab_is_bold_in_the_focus_colour_and_another_tabs_calls_show_in_needs() {
    let theme = || Theme::new(Mode::Dark, Colors::TrueColor);
    let t = theme();
    let (mut s, _) = wide_in(160, 30, &[DSO], theme(), |rec| {
        let mut chats = crate::support::demo_json("list_chat_threads");
        let mut dso = chats.as_array().unwrap().iter().find(|c| c["id"] == DEMO_THREAD).unwrap().clone();
        dso["id"] = json!(demo_thread(Some(DSO)));
        dso["title"] = json!("Chief in the terminal · DSO");
        dso["pendingActions"] = json!(3);
        chats.as_array_mut().unwrap().push(dso);
        rec.set("list_chat_threads", Ok(chats));
    });
    s.draw();
    let at = |s: &Screen, text: &str| s.find(text).unwrap_or_else(|| panic!("{text:?}:\n{}", s.text()));
    assert!(header(&s).contains("1 Chief  2 DSO ◆3  +"), "{}", header(&s));
    // the board has the focus: the shown tab is strong
    let (x, y) = at(&s, "1 Chief");
    let cell = s.cell(x + 2, y);
    assert!(cell.modifier.contains(Modifier::BOLD), "{cell:?}");
    assert_eq!(cell.fg, t.strong().fg.unwrap());
    let (x, y) = at(&s, "2 DSO");
    assert!(!s.cell(x + 2, y).modifier.contains(Modifier::BOLD), "another tab isn't bold");
    let (x, y) = at(&s, "◆3");
    assert_eq!(s.cell(x, y).fg, t.needs().fg.unwrap(), "◆3 in the needs colour");
    assert_eq!(s.cell(x + 1, y).fg, t.needs().fg.unwrap());
    // the pane has the focus: the focus colour, bold
    focus_pane(&mut s);
    let (x, y) = at(&s, "1 Chief");
    let cell = s.cell(x + 2, y);
    assert!(cell.modifier.contains(Modifier::BOLD), "{cell:?}");
    assert_eq!(cell.fg, t.focus().fg.unwrap());
    assert_ne!(t.focus().fg, t.strong().fg, "the two colours differ, so the test tells them apart");
    // on DSO: its calls are in the bar, and the Chief's tab says its 2
    s.key(alt('2'));
    assert!(header(&s).contains("1 Chief ◆2  2 DSO  +"), "{}", header(&s));
    assert!(header(&s).contains("◆ 3"), "DSO's bar: {}", header(&s));
}

/// Alt+2 shows DSO and the next keys go to DSO's terminal; Alt+1 goes back to Chief. No switch attaches again, and no
/// Alt+digit reaches a CLI (also one without a tab, and Alt+0).
#[test]
fn alt_digits_switch_tabs_and_never_reach_a_cli() {
    let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
    focus_pane(&mut s);
    let attached = rec.attaches();
    s.key(alt('2'));
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    assert!(!pane_shows(&s, CHIEF_SCREEN));
    s.keys("h i");
    assert_eq!(rec.inputs(), [(dso_terminal(), "h".into()), (dso_terminal(), "i".into())]);
    s.key(alt('1'));
    assert!(pane_shows(&s, CHIEF_SCREEN), "{}", s.text());
    s.keys("x");
    assert_eq!(rec.inputs().last().unwrap(), &(DEMO_TERMINAL.to_string(), "x".to_string()));
    for c in ['0', '3', '5', '9', '2', '1'] {
        s.key(alt(c));
    }
    assert_eq!(rec.inputs().len(), 3, "no Alt+digit reached a CLI: {:?}", rec.inputs());
    assert_eq!(rec.attaches(), attached, "switching tabs makes no new attach");
    assert!(rec.of("chief_terminal_open").len() == 1, "nor a new open");
    // from the board: the Chief's pane, with the focus, on that tab
    let (mut s, _) = wide(160, 30, &[DSO], |_| {});
    assert_eq!(s.view(), "board");
    s.key(alt('2'));
    assert_eq!(s.view(), "chief", "{}", s.text());
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    // narrow, before the pane ever drew: shown once it lists the sessions
    let (mut s, rec) = wide(80, 24, &[DSO], |_| {});
    assert!(rec.of("chief_terminal_open").is_empty());
    s.key(alt('2'));
    assert_eq!(s.view(), "chief");
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    s.keys("y");
    assert_eq!(rec.inputs(), [(dso_terminal(), "y".into())]);
}

/// Ctrl+PageDown shows the next tab and Ctrl+PageUp the previous one, around at the ends.
#[test]
fn ctrl_page_down_and_up_go_round_the_tabs() {
    let (mut s, rec) = wide(160, 30, &[DSO, "YO"], |_| {});
    focus_pane(&mut s);
    assert!(header(&s).starts_with(" 1 Chief  2 DSO  3 YO  +"), "{}", header(&s));
    let shows = |s: &Screen| -> &'static str {
        if pane_shows(s, CHIEF_SCREEN) {
            "Chief"
        } else if pane_shows(s, &named_screen(DSO)) {
            "DSO"
        } else if pane_shows(s, &named_screen("YO")) {
            "YO"
        } else {
            panic!("which tab?\n{}", s.text())
        }
    };
    let mut seen = Vec::new();
    for _ in 0..4 {
        s.key(ctrl(KeyCode::PageDown));
        seen.push(shows(&s));
    }
    assert_eq!(seen, ["DSO", "YO", "Chief", "DSO"]);
    seen.clear();
    for _ in 0..4 {
        s.key(ctrl(KeyCode::PageUp));
        seen.push(shows(&s));
    }
    assert_eq!(seen, ["Chief", "YO", "DSO", "Chief"]);
    assert!(rec.inputs().is_empty(), "nothing reached a CLI: {:?}", rec.inputs());
    assert_eq!(rec.attaches().len(), 3, "each attached once");
}

/// A click on a tab shows it.
#[test]
fn a_click_on_a_tab_shows_it() {
    let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
    s.click_on("2 DSO");
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    s.click_on("1 Chief");
    assert!(pane_shows(&s, CHIEF_SCREEN), "{}", s.text());
    assert_eq!(rec.attaches().len(), 2);
}

/// Output that came for a tab while it wasn't shown is on its screen when you switch to it; every message is
/// acknowledged, the hidden tab's too.
#[test]
fn a_hidden_tabs_output_is_acknowledged_and_on_its_screen() {
    let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
    focus_pane(&mut s);
    let before = rec.acked(&dso_terminal());
    assert!(before > 0, "DSO's kept screen is acknowledged at its attach");
    output(&mut s, &rec, &dso_terminal(), b"\r\nwhile hidden");
    assert_eq!(rec.acked(&dso_terminal()), before + 14);
    assert!(!pane_shows(&s, "while hidden"), "not drawn while Chief shows");
    let chief_before = rec.acked(DEMO_TERMINAL);
    output(&mut s, &rec, DEMO_TERMINAL, b"\r\nshown");
    assert_eq!(rec.acked(DEMO_TERMINAL), chief_before + 7);
    s.key(alt('2'));
    assert!(pane_shows(&s, "while hidden"), "{}", s.text());
    assert!(!pane_shows(&s, "shown"));
    s.key(alt('1'));
    assert!(pane_shows(&s, "shown"), "{}", s.text());
}

/// A resize sends `terminal_resize` to the terminal of every session that runs, the hidden ones too.
#[test]
fn a_resize_resizes_every_sessions_terminal() {
    let (mut s, rec) = wide(160, 30, &[DSO, "YO"], |_| {});
    s.resize(200, 40);
    let a = s.app.areas[0];
    let want = json!({"cols": a.width, "rows": a.height - 1});
    for id in [DEMO_TERMINAL.to_string(), dso_terminal(), demo_terminal(Some("YO"))] {
        let last = rec.of("terminal_resize").into_iter().rfind(|r| r["id"] == id.as_str());
        let last = last.unwrap_or_else(|| panic!("no size sent to {id}"));
        assert_eq!(json!({"cols": last["cols"], "rows": last["rows"]}), want, "{id}");
    }
}

// ---- a new session ----

/// A click on `+`, or `>chief new`, asks `Name of the new session:`; Esc opens nothing; YO and Enter opens it
/// (`name: "YO"`) and shows its tab.
#[test]
fn plus_and_chief_new_ask_the_name_and_open_the_session() {
    for how in ["click", "command"] {
        let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
        let ask = |s: &mut Screen| {
            if how == "click" {
                s.click_on("+");
            } else {
                s.keys(">").typed("chief new").keys("Enter");
            }
            s.assert_shows("Name of the new session:");
        };
        ask(&mut s);
        s.keys("Esc");
        s.assert_hides("Name of the new session:");
        assert_eq!(rec.of("chief_terminal_open").len(), 1, "{how}: Esc opens nothing");
        assert!(header(&s).starts_with(" 1 Chief  2 DSO  +"), "{how}: {}", header(&s));
        ask(&mut s);
        s.typed("YO").keys("Enter");
        let opens = rec.of("chief_terminal_open");
        assert_eq!(opens.len(), 2, "{how}: {opens:?}");
        assert_eq!(opens[1]["name"], json!("YO"));
        assert_eq!(opens[1]["fresh"], json!(false));
        assert!(header(&s).starts_with(" 1 Chief ◆2  2 DSO  3 YO  +"), "{how}: the shown tab is YO: {}", header(&s));
        assert!(pane_shows(&s, &named_screen("YO")), "{how}: {}", s.text());
        assert_eq!(s.view(), "chief", "{how}");
        assert!(s.app.view().terminal());
        s.keys("k");
        assert_eq!(rec.inputs(), [(demo_terminal(Some("YO")), "k".into())], "{how}");
    }
}

/// `>chief YO` shows YO, opening it when it doesn't run; `>chief DSO` shows DSO, which runs, without opening it again;
/// `>chief` shows the default.
#[test]
fn chief_name_shows_that_session_and_chief_the_default() {
    let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
    s.keys(">").typed("chief YO").keys("Enter");
    assert_eq!(s.view(), "chief");
    assert_eq!(rec.of("chief_terminal_open").last().unwrap()["name"], json!("YO"));
    assert!(pane_shows(&s, &named_screen("YO")), "{}", s.text());
    assert!(header(&s).contains("3 YO"), "{}", header(&s));
    let opens = rec.of("chief_terminal_open").len();
    s.keys("Ctrl+]");
    s.keys(">").typed("chief DSO").keys("Enter");
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    assert_eq!(rec.of("chief_terminal_open").len(), opens, "DSO runs and has its tab: shown, not opened again");
    s.keys("Ctrl+]");
    s.keys(">").typed("chief").keys("Enter");
    assert_eq!(s.view(), "chief");
    assert!(pane_shows(&s, CHIEF_SCREEN), "{}", s.text());
    assert_eq!(rec.attaches().len(), 3, "each session attached once");
}

/// A refused open (a name that isn't valid, a tenth session, a second session on Codex) shows Hersir's sentence in the
/// pane with Enter to try again; going to another tab drops the refused one.
#[test]
fn a_refused_new_session_shows_hersirs_sentence_with_enter() {
    let bad = "A session's name is 1 to 24 letters, digits, -, _ or ., and not open, resume, start, stop or new.";
    for name in ["stop", "New", "a/b", "abcdefghijklmnopqrstuvwxy"] {
        let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
        s.click_on("+");
        s.typed(name).keys("Enter");
        assert_eq!(rec.of("chief_terminal_open").last().unwrap()["name"], json!(name));
        let said = pane_text(&s).iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        assert!(said.contains(bad), "{name}: Hersir's sentence word for word:\n{}", s.text());
        s.assert_shows("Enter tries again");
        assert!(header(&s).contains(&format!("3 {}", &name[..name.len().min(4)])), "the refused tab is shown: {}", header(&s));
        // another tab: the refused one goes
        s.key(alt('1'));
        assert!(header(&s).starts_with(" 1 Chief  2 DSO  +"), "{name}: {}", header(&s));
    }
    // a tenth session while nine run
    let nine = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let (mut s, _) = wide(200, 30, &nine, |_| {});
    assert!(header(&s).contains("9 H"), "nine tabs: {}", header(&s));
    s.keys(">").typed("chief new").keys("Enter");
    s.typed("TEN").keys("Enter");
    assert!(pane_text(&s).iter().any(|l| l.contains("Nine sessions of the Chief run already: end one first.")), "{}", s.text());
    s.assert_shows("Enter tries again");
    // a second session on Codex: Hersir's sentence, and Enter tries again (now allowed)
    let codex = "The Chief already runs on Codex in the session Chief: on Codex one session runs at a time, so end that one first.";
    let (mut s, rec) = wide(160, 30, &[], |_| {});
    rec.set("chief_terminal_open", Err(codex.into()));
    s.keys(">").typed("chief YO").keys("Enter");
    let said = pane_text(&s).iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    assert!(said.contains(codex), "{}", s.text());
    s.assert_shows("Enter tries again");
    rec.answers.lock().unwrap().remove("chief_terminal_open");
    s.keys("Enter");
    assert!(pane_shows(&s, &named_screen("YO")), "Enter tried again:\n{}", s.text());
}

// ---- per tab: stop, the bar, Approve ----

/// `>chief stop` on DSO asks first and ends only DSO; its tab says the session ended until you go to another, and then
/// it is gone.
#[test]
fn chief_stop_on_dso_ends_only_dso_and_its_tab_goes_once_left() {
    let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
    s.key(alt('2'));
    s.keys(">").typed("chief stop").keys("Enter");
    s.assert_shows("End the Chief's session DSO?");
    assert!(rec.of("terminal_close").is_empty(), "it asks first");
    s.keys("y Enter");
    assert_eq!(rec.of("terminal_close"), [json!({"id": dso_terminal()})], "only DSO");
    s.app.refresh();
    s.draw();
    s.assert_shows("The Chief's session DSO ended.");
    s.assert_shows("Enter continues it · n starts a new one");
    // DSO's tab stays while it is shown (the Chief's tab says its own 2 calls)
    assert!(header(&s).starts_with(" 1 Chief ◆2  2 DSO  +"), "{}", header(&s));
    s.key(alt('1'));
    assert!(pane_shows(&s, CHIEF_SCREEN), "the default runs on:\n{}", s.text());
    assert!(header(&s).starts_with(" 1 Chief  +"), "DSO's tab is gone: {}", header(&s));
    assert!(!header(&s).contains("DSO"), "{}", header(&s));
    // `>chief start` on the default asks about the default only
    s.keys(">").typed("chief start").keys("Enter");
    s.assert_shows("End the Chief's session and start a new one?");
}

/// The bar and `>approve` are the shown tab's chat's: on DSO (nothing waits) no bar, and `>approve` lists DSO's chat.
#[test]
fn the_bar_and_approve_belong_to_the_shown_tab() {
    let (mut s, rec) = wide(200, 30, &[DSO], |_| {});
    assert!(header(&s).contains("◆ 2 calls wait for your OK"), "{}", header(&s));
    focus_pane(&mut s);
    s.key(alt('2'));
    assert!(!header(&s).contains("calls wait") && !header(&s).contains("wait for your OK"), "DSO has none: {}", header(&s));
    assert!(header(&s).contains("1 Chief ◆2"), "{}", header(&s));
    s.keys(">").typed("approve").keys("Enter");
    assert_eq!(rec.of("pending_actions").last().unwrap()["threadId"], json!(demo_thread(Some(DSO))));
    s.assert_shows("Nothing waits for your OK now.");
    s.keys("Esc");
    s.key(alt('1'));
    s.keys(">").typed("approve").keys("Enter");
    assert_eq!(rec.of("pending_actions").last().unwrap()["threadId"], json!(DEMO_THREAD));
    s.assert_shows("a approve · d discard");
}

// ---- hersir-tui chief: the counts in the header, no status bar ----

/// Leaves `n` cards and chats that need you.
fn needing(app: &mut App, n: usize) {
    while app.data.needs_count() > n {
        let i = app.data.tasks.iter().position(|t| app.data.needs_you(t)).expect("a task that needs you");
        app.data.tasks.remove(i);
    }
    assert_eq!(app.data.needs_count(), n);
}

/// In `hersir-tui chief`, with 5 needing you and no agent at work, the header starts with `◆ 5 need you   No agent at
/// work`, before the tabs; there is no status line at the bottom, and the CLI has every row but the header (one more
/// than with the status bar).
#[test]
fn hersir_tui_chief_has_the_counts_first_in_its_header_and_no_status_bar() {
    let (s, rec) = alone(160, 30, None, &[DSO], |_, app| {
        needing(app, 5);
        app.data.live.clear();
    });
    assert!(s.row(0).starts_with(" ◆ 5 need you   No agent at work   1 Chief  2 DSO  +"), "{}", s.row(0));
    let last = s.row(29);
    for gone in ["need you", "at work", "Test data", "? keys"] {
        assert!(!last.contains(gone), "no status line: {last:?}");
    }
    assert_eq!(s.app.areas[0].height, 30);
    assert_eq!(rec.of("chief_terminal_open")[0]["rows"], json!(29), "one row more than before (28)");
    assert_eq!(pane_text(&s).len(), 29);
    // the connection only while it has a problem
    assert!(!s.row(0).contains("Test data"), "{}", s.row(0));
    // in the full layout the status bar is at the bottom, as before
    let (s, _) = wide(160, 30, &[DSO], |_| {});
    let last = s.row(29);
    assert!(last.contains("need you") && last.contains("at work") && last.contains("Test data") && last.contains("? keys"), "{last:?}");
    assert_eq!(s.app.areas[0].height, 29);
}

/// In `hersir-tui chief`, with 2 agents at work, `● 2 at work` shows, and a click on it opens At work.
#[test]
fn hersir_tui_chief_at_work_shows_and_a_click_opens_at_work() {
    let (mut s, _) = alone(160, 30, None, &[], |_, app| app.data.live.truncate(2));
    assert!(s.row(0).contains("● 2 at work"), "{}", s.row(0));
    s.click_on("● 2 at work");
    assert_eq!(s.view(), "work", "a click on the at-work count opens At work:\n{}", s.text());
}

/// In `hersir-tui chief` a lost connection shows `Reconnecting…` on the right of the header.
#[test]
fn hersir_tui_chief_shows_reconnecting_on_the_right_of_the_header() {
    let (mut s, rec) = alone(160, 30, None, &[], |_, _| {});
    assert!(!s.row(0).contains("Reconnecting"), "{}", s.row(0));
    *rec.problem.lock().unwrap() = true;
    s.draw();
    let row = s.row(0);
    let at = row.find("Reconnecting…").unwrap_or_else(|| panic!("{row}"));
    assert!(at > row.find("1 Chief").unwrap(), "on the right: {row}");
    assert!(row.trim_end().ends_with("Reconnecting…  Ctrl+] leaves") || row.trim_end().ends_with("Reconnecting…"), "{row}");
}

/// In `hersir-tui chief`, Hersir's sentence for a refused call shows in place of the counts until the next key.
#[test]
fn hersir_tui_chief_shows_a_refused_calls_sentence_in_place_of_the_counts_until_the_next_key() {
    let said = "Hersir refused: the card has moved meanwhile.";
    let (mut s, rec) = alone(160, 30, None, &[], |_, _| {});
    *rec.notice.lock().unwrap() = Some(said.into());
    rec.live.lock().unwrap().push(Live::Event { name: "rows-changed".into(), payload: json!({"table": "tasks"}) });
    s.app.refresh();
    s.draw();
    assert!(s.row(0).starts_with(&format!(" {said}")), "{}", s.row(0));
    assert!(!s.row(0).contains("need you"), "{}", s.row(0));
    assert!(s.row(0).contains("1 Chief"), "the tabs stay: {}", s.row(0));
    s.keys("x");
    assert!(!s.row(0).contains(said), "{}", s.row(0));
    assert!(s.row(0).contains("need you"), "{}", s.row(0));
}

/// In `hersir-tui chief` the command line opens on the bottom line, over the pane, with its list above it.
#[test]
fn hersir_tui_chief_opens_the_command_line_on_the_bottom_line() {
    let (mut s, _) = alone(120, 30, None, &[], |_, _| {});
    s.keys(">");
    assert!(s.app.cmd.is_some());
    assert!(s.row(29).trim_start().starts_with('>'), "the command line on the last row: {:?}\n{}", s.row(29), s.text());
    s.typed("chief");
    let above: Vec<String> = (20..29).map(|y| s.row(y)).collect();
    assert!(above.iter().any(|r| r.contains("chief new")), "its list above it:\n{}", s.text());
}

// ---- keys ----

/// `[keys]` moves Alt+1…9, Ctrl+PgDn and Ctrl+PgUp: the new keys switch, the old ones go to the CLI (Alt+1 is moved,
/// Alt+2 is not); `?` lists the tab keys, as they are now.
#[test]
fn keys_moves_the_tab_keys_and_question_mark_lists_them() {
    // ? lists them by default
    let (mut s, _) = wide(160, 40, &[DSO], |_| {});
    s.keys("?");
    s.assert_shows("Alt+1…9");
    s.assert_shows("Ctrl+PgDn Ctrl+PgUp");
    // moved
    let loaded = config::parse("[keys]\n\"Alt+1\" = \"F5\"\n\"Alt+2\" = \"F6\"\n\"Ctrl+PgDn\" = \"Ctrl+Right\"\n\"Ctrl+PgUp\" = \"Ctrl+Left\"\n");
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    let rec = Rec::default();
    let mut app = App::new(Box::new(Tabs { demo: DemoSource::at(NOW).with_session(DSO).with_session("YO"), rec: rec.clone() }), no_color());
    app.data.now = NOW;
    app.configure(loaded.settings);
    let mut s = Screen { app, term: Terminal::new(TestBackend::new(160, 40)).unwrap() };
    s.draw();
    focus_pane(&mut s);
    s.key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    assert!(pane_shows(&s, &named_screen(DSO)), "F6 is Alt+2 now:\n{}", s.text());
    s.key(KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE));
    assert!(pane_shows(&s, CHIEF_SCREEN), "F5 is Alt+1 now:\n{}", s.text());
    s.key(ctrl(KeyCode::Right));
    assert!(pane_shows(&s, &named_screen(DSO)), "Ctrl+Right is the next tab now:\n{}", s.text());
    s.key(ctrl(KeyCode::Left));
    assert!(pane_shows(&s, CHIEF_SCREEN), "Ctrl+Left the previous");
    s.key(ctrl(KeyCode::Left));
    assert!(pane_shows(&s, &named_screen("YO")), "around at the start");
    assert!(rec.inputs().is_empty(), "the moved keys reach no CLI: {:?}", rec.inputs());
    // the old Ctrl+PgDn no longer switches (it goes to the CLI); Alt+3 wasn't moved and still works
    s.key(ctrl(KeyCode::PageDown));
    assert!(pane_shows(&s, &named_screen("YO")), "Ctrl+PgDn moved away:\n{}", s.text());
    s.key(alt('3'));
    assert!(pane_shows(&s, &named_screen("YO")));
    s.key(alt('2'));
    assert!(pane_shows(&s, &named_screen("YO")), "Alt+2 moved away");
    assert!(rec.inputs().iter().all(|(_, d)| !d.starts_with("\x1b2") && !d.starts_with("\x1b1")), "no Alt+digit reached a CLI: {:?}", rec.inputs());
    // ? writes the tab keys as they are now
    s.keys("Ctrl+]");
    s.keys("?");
    // the key column cuts the nine keys (`F5 F6 Alt+3 Alt+4 …`), and writes Ctrl+Right and Ctrl+Left with arrows
    s.assert_shows("F5 F6 Alt+3");
    s.assert_hides("Alt+1…9");
    s.assert_shows("Ctrl+→ Ctrl+←");
}

// ---- GA-423 per tab ----

/// With DSO shown in the window, its tab says where it shows and Enter takes it back (attached again, at the pane's
/// size); the default's tab isn't touched.
#[test]
fn a_tab_shown_in_the_window_says_so_and_enter_takes_it_back() {
    // taken while hersir-tui shows it
    let (mut s, rec) = wide(160, 30, &[DSO], |_| {});
    focus_pane(&mut s);
    rec.live.lock().unwrap().push(Live::Taken { id: dso_terminal(), by: "window".into() });
    s.draw();
    assert!(pane_shows(&s, CHIEF_SCREEN), "the shown tab is untouched:\n{}", s.text());
    s.key(alt('2'));
    s.assert_shows("The Chief's session DSO is shown in the window.");
    s.assert_shows("Enter: show it here");
    s.keys("h");
    assert!(rec.inputs().is_empty(), "nothing reaches DSO's CLI meanwhile");
    let attaches = rec.attaches().len();
    s.keys("Enter");
    assert_eq!(rec.attaches().len(), attaches + 1);
    assert_eq!(rec.attaches().last().unwrap(), &dso_terminal());
    assert!(pane_shows(&s, &named_screen(DSO)), "{}", s.text());
    s.keys("h");
    assert_eq!(rec.inputs(), [(dso_terminal(), "h".into())]);
    // shown in the window before hersir-tui started: its tab isn't attached, and says so
    let (mut s, rec) = wide(160, 30, &[DSO], |rec| {
        let dso = dso_terminal();
        rec.set("terminal_list", Ok(json!([
            {"id": DEMO_TERMINAL, "name": "Chief", "ended": null, "attachedTo": null},
            {"id": dso, "name": "Chief · DSO", "ended": null, "attachedTo": "window"},
        ])));
    });
    assert_eq!(rec.attaches(), [DEMO_TERMINAL.to_string()], "DSO is the window's");
    focus_pane(&mut s);
    s.key(alt('2'));
    s.assert_shows("The Chief's session DSO is shown in the window.");
    s.keys("Enter");
    assert_eq!(rec.attaches().last().unwrap(), &dso_terminal());
}

// ---- an older Hersir ----

/// When `chief_terminal_list` fails (an older Hersir), only the pane's own session shows, and the rest works: keys, the
/// bar, `>chief stop`.
#[test]
fn without_chief_terminal_list_only_the_panes_own_session_shows() {
    let (mut s, rec) = wide(160, 30, &[DSO], |rec| rec.set("chief_terminal_list", Err("Hersir doesn't know chief_terminal_list.".into())));
    assert!(header(&s).starts_with(" 1 Chief"), "{}", header(&s));
    assert!(!header(&s).contains("DSO"), "{}", header(&s));
    assert!(header(&s).contains("◆ 2"), "the bar: {}", header(&s));
    assert_eq!(rec.attaches(), [DEMO_TERMINAL.to_string()]);
    focus_pane(&mut s);
    s.key(alt('2'));
    s.key(ctrl(KeyCode::PageDown));
    assert!(pane_shows(&s, CHIEF_SCREEN), "{}", s.text());
    s.keys("h");
    assert_eq!(rec.inputs(), [(DEMO_TERMINAL.to_string(), "h".into())]);
    rec.live.lock().unwrap().push(Live::Event { name: "terminals-changed".into(), payload: json!([{"id": DEMO_TERMINAL, "name": "Chief", "ended": null, "attachedTo": "hersir-tui"}]) });
    s.app.refresh();
    s.draw();
    assert!(pane_shows(&s, CHIEF_SCREEN), "{}", s.text());
    s.keys(">").typed("chief stop").keys("Enter");
    s.keys("y Enter");
    assert_eq!(rec.of("terminal_close"), [json!({"id": DEMO_TERMINAL})]);
    // and in hersir-tui chief
    let (s, _) = alone(160, 30, None, &[DSO], |rec, _| rec.set("chief_terminal_list", Err("unknown command".into())));
    assert!(s.row(0).contains("1 Chief"), "{}", s.row(0));
    assert!(!s.row(0).contains("DSO"), "{}", s.row(0));
}

// ---- what doesn't fit on the header ----

/// The header with the history of the tab `tab` (1, 2 or 3) scrolled up two notches (6 lines), in `hersir-tui chief`
/// at `w` columns, with Chief, DSO and YO running, 5 needing you and no agent at work.
fn scrolled_up_alone(w: u16, tab: char) -> String {
    let (mut s, rec) = alone(w, 30, None, &[DSO, "YO"], |_, app| {
        needing(app, 5);
        app.data.live.clear();
    });
    if tab != '1' {
        s.key(alt(tab));
    }
    let id = match tab {
        '1' => DEMO_TERMINAL.to_string(),
        '2' => dso_terminal(),
        _ => demo_terminal(Some("YO")),
    };
    let lines: String = (0..200).map(|i| format!("\r\nline {i:03}")).collect();
    output(&mut s, &rec, &id, lines.as_bytes());
    s.mouse(MouseEventKind::ScrollUp, 3, 5, KeyModifiers::NONE);
    s.mouse(MouseEventKind::ScrollUp, 3, 5, KeyModifiers::NONE);
    s.row(0)
}

/// For each text, the widest width at which the header has left it out; every text shows at the widest width, and once
/// left out it stays out at every narrower width.
fn left_out_below(headers: &[(u16, String)], texts: &[&str]) -> Vec<u16> {
    let widest = &headers[0];
    texts.iter().map(|text| {
        assert!(widest.1.contains(text), "{text:?} at {}: {}", widest.0, widest.1);
        let gone = headers.iter().find(|(_, h)| !h.contains(text)).map_or(0, |(w, _)| *w);
        for (w, h) in headers.iter().filter(|(w, _)| *w < gone) {
            assert!(!h.contains(text), "{text:?} came back at {w} after it went at {gone}: {h}");
        }
        gone
    }).collect()
}

/// With room, the shown tab's CLI and how far up its history is follow the tabs (`Claude Code · 6 lines up`). What doesn't
/// fit goes in this order: `Ctrl+] leaves`, then the bar shortens, the counts shorten, the CLI's name, `+`, the other
/// tabs from the end, and how far up the history is last (then the bar, then the counts); the shown tab never goes. In
/// the full layout at 120 columns (a 40-column pane) the CLI's name goes and `6 lines up` stays.
#[test]
fn the_header_leaves_out_what_doesnt_fit_in_order_and_how_far_up_last() {
    // hersir-tui draws from 20 columns (below: Make the terminal larger)
    let widths: Vec<u16> = (20..=200).rev().collect();
    // on Chief, the first tab
    let headers: Vec<(u16, String)> = widths.iter().map(|w| (*w, scrolled_up_alone(*w, '1'))).collect();
    let all = &headers[0].1;
    assert!(all.contains("1 Chief  2 DSO  3 YO  +   Claude Code · 6 lines up"), "{all}");
    assert!(all.trim_end().ends_with("◆ 2 calls wait for your OK · >approve  Ctrl+] leaves"), "{all}");
    let order = [
        "Ctrl+] leaves",
        "· >approve",
        "calls wait for your OK",
        "for your OK",
        "need you",
        "Claude Code",
        "  +",
        "3 YO",
        "2 DSO",
        "6 lines up",
        "◆ 2",
        "◆ 5",
    ];
    let gone = left_out_below(&headers, &order);
    for i in 1..order.len() {
        assert!(gone[i - 1] > gone[i], "{:?} (at {}) goes before {:?} (at {}): {gone:?}", order[i - 1], gone[i - 1], order[i], gone[i]);
    }
    for (w, h) in &headers {
        assert!(h.contains("1 Chief"), "the shown tab never goes, at {w}: {h}");
    }
    // where only the CLI's name went, how far up still shows after the tabs
    let (_, h) = headers.iter().find(|(w, _)| *w == gone[5]).unwrap();
    assert!(h.contains("1 Chief  2 DSO  3 YO  +   6 lines up"), "{h}");

    // on YO, the last tab: the tabs before it go from the end (DSO, then Chief), YO never
    let headers: Vec<(u16, String)> = widths.iter().map(|w| (*w, scrolled_up_alone(*w, '3'))).collect();
    assert!(headers[0].1.contains("1 Chief ◆2  2 DSO  3 YO  +   Claude Code · 6 lines up"), "{}", headers[0].1);
    let order = ["Claude Code", "  +", "2 DSO", "1 Chief", "6 lines up"];
    let gone = left_out_below(&headers, &order);
    for i in 1..order.len() {
        assert!(gone[i - 1] > gone[i], "{:?} (at {}) goes before {:?} (at {}): {gone:?}", order[i - 1], gone[i - 1], order[i], gone[i]);
    }
    for (w, h) in &headers {
        assert!(h.contains("3 YO"), "the shown tab never goes, at {w}: {h}");
    }

    // the full layout at 120 columns, the pane focused: the 40-column pane keeps `6 lines up` and the bar's `◆ 2`
    let (mut s, rec) = wide(120, 30, &[], |_| {});
    focus_pane(&mut s);
    let lines: String = (0..200).map(|i| format!("\r\nline {i:03}")).collect();
    output(&mut s, &rec, DEMO_TERMINAL, lines.as_bytes());
    let a = s.app.areas[s.app.pane_of("chief").unwrap()];
    assert_eq!(a.width, 40, "{a:?}");
    s.mouse(MouseEventKind::ScrollUp, a.x + 3, a.y + 3, KeyModifiers::NONE);
    s.mouse(MouseEventKind::ScrollUp, a.x + 3, a.y + 3, KeyModifiers::NONE);
    let h = header(&s);
    assert!(h.starts_with(" 1 Chief  +   6 lines up"), "{h}");
    assert!(h.trim_end().ends_with("◆ 2"), "{h}");
    assert!(!h.contains("Claude Code"), "{h}");
}
