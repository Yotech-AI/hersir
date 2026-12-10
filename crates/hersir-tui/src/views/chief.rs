//! The Chief's pane (GA-413): the Chief's Claude Code or Codex sessions, each running in a Hersir terminal (contract C2)
//! and drawn through a terminal emulator (`emulator`) as it looks on its own. On the left from 120 columns; `hersir-tui
//! chief [<name>]` shows only it (`App::chief_only_on`).
//!
//! - **Sessions as tabs** (GA-432): the header line has a tab for each of the Chief's sessions that runs
//!   (`chief_terminal_list`, read again at `terminals-changed`), the default first (`Chief`), then by name in the order
//!   they opened, plus the shown tab when its session ended, then `+`: `1 Chief  2 DSO ◆3  +`. A click on a tab,
//!   Alt+1…9 or Ctrl+PgDn and Ctrl+PgUp (`Bindings::tab`, the app's) show another; `+` or `>chief new` asks for a new
//!   session's name; `>chief <name>` shows that session, opening it when it doesn't run. Each tab keeps its own screen and
//!   history: the pane stays attached to every session's terminal that runs, acknowledges each one's output and sends
//!   each its size, so a switch shows at once (no new `attach`) and nothing piles up in Hersir. Only the shown tab
//!   (`current`) is drawn and gets keys, pastes and the wheel; the bar, `>approve`, `>chief start` and `>chief stop` are
//!   its. A tab whose session ended (or was refused) stays while it is shown, and goes once you show another. When
//!   `chief_terminal_list` is refused (an older Hersir) only the pane's own session shows, without `+`.
//! - **Opening:** at its first draw, `chief_terminal_open` at the pane's size (`runsOn`: `[chief] runs_on` in config.toml,
//!   null by default: the Chief's own Runs on; `name`: `hersir-tui chief <name>`'s, null for the default), continuing
//!   the session's last terminal session or starting one, then `attach`: what the terminal kept, then its output as it
//!   comes (`View::output`). Each message is acknowledged once it is on its tab's screen (`terminal_ack`), so output never
//!   piles up in Hersir. Its size follows the pane (`terminal_resize`); keys, sizes and acknowledgements go without
//!   waiting for Hersir's answer (`Source::send`). The other sessions that run get a tab and are attached then, unless
//!   another place shows them (GA-423: their tab says where).
//! - **Keys:** with the focus in the pane every key goes to the shown session's CLI (`emulator::key_bytes`): Tab,
//!   Shift+Tab, Esc, Ctrl+C, the arrows, q, ?, `/` and `:` too. The app keeps some: Ctrl+] leaves the pane
//!   (`keys::is_leave`), the tabs' keys show another session, and `>` opens Hersir's command line at any time
//!   (`Reply::Cmd`), also in the middle of a message: Hersir can't see whether the CLI's input is empty (GA-429).
//!   `[keys]` in config.toml can move any of them. In that command line `>` typed first sends one `>` (`>>`); Esc and
//!   Ctrl+C send nothing. No Alt+digit reaches the CLI.
//! - **Paste** goes as one (between `ESC [200~` and `ESC [201~` when the CLI asked for bracketed paste). The wheel
//!   scrolls the history (or goes to the CLI when it asked for the mouse); typing goes back to the bottom.
//! - **The bar:** the header line says how many of the shown session's chat's calls wait for your OK
//!   (`ChatThread::pending_actions`, loaded again at `rows-changed` and `chat-changed`); each other tab shows its own
//!   count (`◆3`). `y` outside the pane, `>approve` or a click on it opens the Approve list (`approvals`, the Inbox's) in
//!   the pane: a approve, d discard, A approve all, Esc back to the CLI.
//! - **In `hersir-tui chief`** (`Data::chief_alone`) the header line starts with what needs you and the agents at work, as
//!   the status bar shows them (a click on the at-work count opens At work; the status line's message takes their place
//!   until the next key), and shows the connection on the right while it has a problem; there is no status bar.
//! - **The end:** when the CLI exits (`terminals-changed` without its terminal, or with it ended) the tab says "The
//!   Chief's session ended." with Enter to continue it (`chief_terminal_open`) and n to start a new one (`fresh`). A
//!   refused open shows Hersir's sentence, with Enter to try again.
//! - **One place at a time** (GA-423), per tab: a session shows live in the place that attached last, the window or a
//!   hersir-tui. When another place takes it (C1's `terminal-taken`, `View::taken`), its tab stops drawing it and says
//!   where it is (`Elsewhere`: "The Chief is shown in the window." or "… in another hersir-tui.", kept right from
//!   `terminals-changed`'s `attachedTo`, where null says "The Chief isn't shown anywhere."), with "Enter: show it here".
//!   Meanwhile no key reaches that CLI and nothing is sent to it (no size, no acknowledgement): Enter takes it back (a
//!   clean screen, then the pane's size, so the CLI draws itself again at it), Ctrl+] leaves the pane, `>` opens the
//!   command line, and the other keys do nothing. Opening the pane takes its session (at start, `>chief`, `>chief open`,
//!   `>chief resume`, `>chief <name>`, `hersir-tui chief`); after a reconnect a tab that had it attaches again.
use super::{Act, Ctx, Reply, Route, View, ViewInfo};
use crate::approvals::{self, Said};
use crate::cmdline::{Pick, Preview};
use crate::commands::{Arg, Call, Command};
use crate::emulator::{self, Emulator};
use crate::finder::{Finder, Item};
use crate::form::{Answers, Ask, Form, Question};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::model::{ChiefThread, PendingCall};
use crate::source::Commands;
use crate::text::{self, cut_line};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use serde_json::{Value, json};

pub const INFO: ViewInfo = ViewInfo { name: "chief", title: "Chief", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("Ctrl+]", "Leave the pane (hersir-tui chief: close, the session keeps running)"),
    help(">", "Hersir's commands, at any time (>> types a >)"),
    help("Any other key", "Goes to the Chief's CLI, Tab, Esc and Ctrl+C too"),
    help("Enter", "While the Chief shows in the window or another hersir-tui: show it here"),
    help("Enter  n", "After the session ended: continue it, start a new one"),
    help("a  d  A", "In the calls that wait: approve, discard, approve all"),
    help("Esc", "In the calls that wait: back to the CLI"),
];

/// `>chief [name]`: a session's name, typed (GA-432).
const NAME: Arg = Arg { name: "name", title: "Session", items: |_, _| Vec::new(), preview: Preview::None, free: true };

const COMMANDS: &[Command] = &[
    Command { words: "chief", arg: Some(&NAME), what: "The Chief's pane, with focus: the default session, or the session name (opened when it doesn't run)", run: show },
    Command { words: "chief open", arg: None, what: "The same as >chief", run: |_, _| act("open") },
    Command { words: "chief resume", arg: None, what: "The same as >chief", run: |_, _| act("open") },
    Command { words: "chief new", arg: None, what: "A new session of the Chief beside the others: asks its name", run: |_, _| ask_name() },
    Command { words: "chief start", arg: None, what: "A new session in the tab shown (asks first while one is open)", run: |_, _| act("start") },
    Command { words: "chief stop", arg: None, what: "End the session in the tab shown (asks first)", run: |_, _| act("stop") },
    Command { words: "approve", arg: None, what: "The calls that wait for your OK in the tab shown (as y)", run: |_, _| act("approve") },
];

/// A command for the Chief's pane: it shows, with the focus, and does it (`View::command`).
pub fn act(command: &'static str) -> Reply {
    Reply::Act(Act { view: "chief", card: None, command, arg: None })
}

/// `>chief [name]`: the default session, or the one named.
fn show(call: &Call, _ctx: &Ctx) -> Reply {
    Reply::Act(Act { view: "chief", card: None, command: "show", arg: call.arg.clone() })
}

/// `+` and `>chief new`: the new session's name, asked in the command line; Enter shows it (opening it), Esc nothing.
fn ask_name() -> Reply {
    let q = Question::new("name", "Name of the new session:", |_, _| Ask::Text { default: String::new(), need: Some("Give the session a name."), editor: false });
    let then = Box::new(|a: &Answers, _: &Ctx| {
        Ok(Reply::Act(Act { view: "chief", card: None, command: "show", arg: Some(a.text("name").trim().to_string()) }))
    });
    Reply::Form(Box::new(Form::new("New session of the Chief", vec![q], "Open", "Enter opens it · Esc opens nothing", then).own_keys()))
}

/// What the wheel scrolls, in lines.
const WHEEL: isize = 3;

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    Box::new(Chief::new(ctx))
}

/// A session as its tab knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Session {
    /// Not opened yet: it opens at its next draw, at the pane's size.
    Waiting,
    /// Open: its terminal and the CLI it runs on.
    Open { id: String, runs_on: String },
    /// The CLI exited, or the session was ended.
    Ended,
    /// Hersir refused to open it: its sentence.
    Refused(String),
}

/// GA-423: where a session shows while it is open and this pane doesn't have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Elsewhere {
    /// In the window.
    Window,
    /// In another hersir-tui.
    Tui,
    /// Nowhere: the place that had it let go.
    Nowhere,
}

impl Elsewhere {
    /// From the place `terminal-taken`'s `by` or `terminals-changed`'s `attachedTo` names ("window", "hersir-tui"); None
    /// (null): nowhere.
    fn of(place: Option<&str>) -> Elsewhere {
        match place {
            Some("window") => Elsewhere::Window,
            Some(_) => Elsewhere::Tui,
            None => Elsewhere::Nowhere,
        }
    }

    /// Where the session `name` (None: the default, "the Chief") shows.
    fn sentence(self, name: Option<&str>) -> String {
        let who = match name {
            Some(n) => format!("The Chief's session {n}"),
            None => "The Chief".to_string(),
        };
        match self {
            Elsewhere::Window => format!("{who} is shown in the window."),
            Elsewhere::Tui => format!("{who} is shown in another hersir-tui."),
            Elsewhere::Nowhere => format!("{who} isn't shown anywhere."),
        }
    }
}

/// The Approve list for the shown tab's chat, while open.
struct Calls {
    list: Result<Vec<PendingCall>, String>,
    selected: usize,
    top: usize,
    /// What Hersir answered to the last Approve, Discard or Approve all.
    said: Option<Said>,
    /// The selection moved: the next draw shows all of the selected call when it fits.
    moved: bool,
}

/// Two session names are the same session when they match regardless of case; None (or "") is the default.
fn same(a: Option<&str>, b: Option<&str>) -> bool {
    let a = a.filter(|n| !n.is_empty());
    let b = b.filter(|n| !n.is_empty());
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// A session of the Chief's, in its tab: its own screen, history and size.
struct Tab {
    /// Its name as Hersir spells it (`DSO`); None: the default session (`Chief`).
    name: Option<String>,
    session: Session,
    /// Its chat: the bar counts its calls that wait for your OK.
    thread: Option<String>,
    screen: Emulator,
    /// The terminal's size as last sent: (cols, rows).
    size: (u16, u16),
    /// Just attached: output until the attach's first message (seq 1) is from before it, and is skipped.
    attaching: bool,
    /// GA-423: another place took the terminal (`View::taken`): where it shows now. None while this pane has it.
    elsewhere: Option<Elsewhere>,
    /// Open at the next draw: continuing (false) or a new session (true).
    open_next: Option<bool>,
}

impl Tab {
    /// A tab for the session `name`, opened at its first draw.
    fn new(name: Option<String>, ctx: &Ctx) -> Tab {
        Tab {
            name,
            session: Session::Waiting,
            thread: None,
            screen: Emulator::new(24, 80, ctx.theme),
            size: (0, 0),
            attaching: false,
            elsewhere: None,
            open_next: None,
        }
    }

    /// Its name on the tab: the default's is `Chief`.
    fn label(&self) -> &str {
        self.name.as_deref().unwrap_or("Chief")
    }

    /// "The Chief's session" (the default's), or "The Chief's session DSO".
    fn what(&self) -> String {
        match &self.name {
            Some(n) => format!("The Chief's session {n}"),
            None => "The Chief's session".into(),
        }
    }

    fn id(&self) -> Option<String> {
        match &self.session {
            Session::Open { id, .. } => Some(id.clone()),
            _ => None,
        }
    }

    fn is_open(&self) -> bool {
        matches!(self.session, Session::Open { .. })
    }

    /// Opens the session at the size of `screen` (`fresh`: a new one); whether it opened (then `attach` it). Hersir's
    /// spelling of its name is kept.
    fn open(&mut self, fresh: bool, screen: Rect, ctx: &Ctx) -> bool {
        let (cols, rows) = (screen.width.max(1), screen.height.max(1));
        match ctx.source.chief_terminal_open(cols, rows, ctx.data.settings.runs_on.as_deref(), fresh, self.name.as_deref()) {
            Ok(opened) => {
                if opened.name.is_some() {
                    self.name = opened.name;
                }
                self.thread = Some(opened.thread_id);
                self.size = (cols, rows);
                self.session = Session::Open { id: opened.id, runs_on: opened.runs_on };
                true
            }
            Err(e) => {
                self.session = Session::Refused(e.0);
                self.elsewhere = None;
                false
            }
        }
    }

    /// Attaches (again), which takes the terminal from the place that had it (GA-423): a clean screen (a new emulator),
    /// then what the terminal kept and its output from now on; the terminal gets this pane's size, which the other place
    /// may have changed, so the CLI draws itself again at it.
    fn attach(&mut self, ctx: &Ctx) {
        let Some(id) = self.id() else { return };
        let (cols, rows) = self.size;
        self.screen = Emulator::new(rows, cols, ctx.theme);
        self.attaching = true;
        self.elsewhere = None;
        if let Err(e) = ctx.source.attach(&id) {
            // gone meanwhile: it ended
            self.session = if ctx.source.chief_terminal_thread(self.name.as_deref()).is_ok_and(|t| t.terminal_id.as_deref() == Some(id.as_str())) {
                Session::Refused(e.0)
            } else {
                Session::Ended
            };
            return;
        }
        ctx.source.send("terminal_resize", json!({ "id": id, "cols": cols, "rows": rows }));
    }

    /// The terminal takes the size `size` when it changed; while it shows elsewhere only the tab does (GA-423: the place
    /// that has a terminal sends its size), and Enter sends it as it takes the session back.
    fn fit(&mut self, size: (u16, u16), ctx: &Ctx) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.screen.resize(size.1, size.0);
        if self.elsewhere.is_none()
            && let Some(id) = self.id()
        {
            ctx.source.send("terminal_resize", json!({ "id": id, "cols": size.0, "rows": size.1 }));
        }
    }

    /// GA-423: while it shows elsewhere, where it shows now, from Hersir's list (after a reconnect, which no
    /// `terminals-changed` may follow).
    fn where_now(&mut self, ctx: &Ctx) {
        let Some(id) = self.id() else { return };
        if let Ok(list) = ctx.source.call("terminal_list", json!({}))
            && let Some(t) = list.as_array().and_then(|l| l.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str())))
        {
            self.elsewhere = Some(Elsewhere::of(t.get("attachedTo").and_then(Value::as_str)));
        }
    }

    /// Bytes typed into its CLI; none while it shows elsewhere (GA-423).
    fn type_bytes(&mut self, bytes: &[u8], ctx: &Ctx) {
        let Some(id) = self.id() else { return };
        if self.elsewhere.is_some() {
            return;
        }
        self.screen.bottom();
        let (data, binary) = emulator::input_text(bytes);
        ctx.source.send("terminal_input", json!({ "id": id, "data": data, "binary": binary }));
    }

    /// Ends the session (`terminal_close`).
    fn close(&mut self, ctx: &Ctx) -> Reply {
        let Some(id) = self.id() else { return Reply::Done };
        let _ = ctx.source.detach(&id);
        match ctx.source.terminal_close(&id) {
            Ok(()) => {
                self.session = Session::Ended;
                self.elsewhere = None;
                Reply::Done
            }
            Err(e) => Reply::Say(e.0),
        }
    }

    /// How many of its chat's calls wait for your OK.
    fn waiting(&self, ctx: &Ctx) -> usize {
        let Some(thread) = &self.thread else { return 0 };
        ctx.data.chats.iter().find(|c| &c.id == thread).map(|c| c.pending_actions.max(0) as usize).unwrap_or(0)
    }

    /// An output message of its terminal: on its screen (shown or not), answered when the CLI asked something, and
    /// acknowledged.
    fn output(&mut self, seq: u64, data: &[u8], ctx: &Ctx) {
        let Some(id) = self.id() else { return };
        // GA-423: what comes after another place took it isn't this pane's (the tab says where it is)
        if self.elsewhere.is_some() {
            return;
        }
        if self.attaching {
            if seq != 1 {
                return;
            }
            self.attaching = false;
        }
        self.screen.process(data);
        let answers = self.screen.take_answers();
        if !answers.is_empty() {
            let (text, binary) = emulator::input_text(&answers);
            ctx.source.send("terminal_input", json!({ "id": id, "data": text, "binary": binary }));
        }
        ctx.source.send("terminal_ack", json!({ "id": id, "bytes": data.len() }));
    }

    /// `terminals-changed`'s list: its CLI exited (its terminal left the list, or is listed as ended), or, while it shows
    /// elsewhere, where it shows now (GA-423).
    fn listed_in(&mut self, list: &Value) {
        let Some(id) = self.id() else { return };
        let mine = list.as_array().and_then(|l| l.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str())));
        if mine.is_none_or(|t| t.get("ended").is_some_and(|e| !e.is_null())) {
            self.session = Session::Ended;
            self.elsewhere = None;
        } else if self.elsewhere.is_some()
            && let Some(t) = mine
        {
            self.elsewhere = Some(Elsewhere::of(t.get("attachedTo").and_then(Value::as_str)));
        }
    }

    /// Connected again (or back from your editor): attach again, unless another place had it (then where it shows now);
    /// a session that ended meanwhile shows as ended, a refused one tries again.
    fn back(&mut self, ctx: &Ctx) {
        match &self.session {
            Session::Open { id, .. } => match ctx.source.chief_terminal_thread(self.name.as_deref()) {
                Ok(t) if t.terminal_id.as_deref() == Some(id.as_str()) => {
                    if self.elsewhere.is_none() {
                        self.attach(ctx);
                    } else {
                        self.where_now(ctx);
                    }
                }
                Ok(_) => {
                    self.session = Session::Ended;
                    self.elsewhere = None;
                }
                Err(_) => {}
            },
            Session::Refused(_) => self.open_next = Some(false),
            _ => {}
        }
    }
}

/// What a click on the header line hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    /// The at-work count (`hersir-tui chief`).
    Work,
    Tab(usize),
    Plus,
}

pub struct Chief {
    /// The sessions, in `chief_terminal_list`'s order (the shown one kept where it was when it isn't listed).
    tabs: Vec<Tab>,
    /// The tab shown.
    current: usize,
    /// Hersir lists the sessions that run (`chief_terminal_list`); an older Hersir doesn't: only the pane's own tab, no `+`.
    listing: bool,
    /// The CLIs' screen's size at the last draw; None until the pane first drew (nothing is opened or attached before).
    drawn: Option<(u16, u16)>,
    calls: Option<Calls>,
    /// Where the bar, the screen and the header's tabs, `+` and at-work count were drawn last, for the mouse.
    bar_at: Rect,
    screen_at: Rect,
    hits: Vec<(Rect, Hit)>,
    /// A tab key's tab, asked for before the pane first drew: shown once the sessions are listed.
    want: Option<String>,
}

impl Chief {
    fn new(ctx: &Ctx) -> Chief {
        Chief {
            tabs: vec![Tab::new(None, ctx)],
            current: 0,
            listing: true,
            drawn: None,
            calls: None,
            bar_at: Rect::default(),
            screen_at: Rect::default(),
            hits: Vec::new(),
            want: None,
        }
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }

    /// The tab shown opens when it is due (its first draw, after Enter or n), at the size of `screen`; then the sessions
    /// that run are listed again. An open that answers a session another tab has (an older Hersir, which has one)
    /// shows that tab.
    fn open_due(&mut self, screen: Rect, ctx: &Ctx) {
        let tab = &mut self.tabs[self.current];
        let fresh = match tab.open_next.take() {
            Some(fresh) => fresh,
            None if tab.session == Session::Waiting => false,
            None => return,
        };
        if tab.open(fresh, screen, ctx) {
            let id = tab.id();
            if let Some(other) = (0..self.tabs.len()).find(|&i| i != self.current && self.tabs[i].id() == id) {
                self.tabs.remove(self.current);
                self.current = if other > self.current { other - 1 } else { other };
                return;
            }
            self.tabs[self.current].attach(ctx);
        }
        self.sync(None, ctx);
    }

    /// The tabs again from the sessions that run (`chief_terminal_list`), in its order: a session without a tab gets one,
    /// attached unless another place shows it (`terminals`: `terminals-changed`'s list, else asked); a tab whose session
    /// no longer runs goes, but the shown one, which stays where it was. Refused (an older Hersir): the tabs stay.
    fn sync(&mut self, terminals: Option<&Value>, ctx: &Ctx) {
        let Some(size) = self.drawn else { return };
        let listed = match ctx.source.chief_terminal_list() {
            Ok(listed) => {
                self.listing = true;
                listed
            }
            Err(_) => {
                self.listing = false;
                return;
            }
        };
        let mut asked: Option<Option<Value>> = terminals.map(|t| Some(t.clone()));
        let mut old: Vec<Option<Tab>> = std::mem::take(&mut self.tabs).into_iter().map(Some).collect();
        let was = self.current;
        let mut tabs = Vec::new();
        let mut current = None;
        for s in listed {
            let Some(terminal) = s.terminal_id.clone() else { continue };
            let found = old.iter().position(|t| t.as_ref().is_some_and(|t| t.id().as_deref() == Some(terminal.as_str())))
                .or_else(|| old.iter().position(|t| t.as_ref().is_some_and(|t| same(t.name.as_deref(), s.name.as_deref()))));
            let tab = match found.and_then(|i| old[i].take().map(|t| (i, t))) {
                Some((i, mut tab)) => {
                    if i == was {
                        current = Some(tabs.len());
                    }
                    if tab.id().as_deref() != Some(terminal.as_str()) {
                        // its session runs again, in another terminal (opened elsewhere): this one
                        Self::take_up(&mut tab, &s, size, &mut asked, ctx);
                    } else if tab.thread.is_none() {
                        tab.thread = Some(s.thread_id.clone());
                    }
                    tab
                }
                None => {
                    let mut tab = Tab::new(s.name.clone(), ctx);
                    Self::take_up(&mut tab, &s, size, &mut asked, ctx);
                    tab
                }
            };
            tabs.push(tab);
        }
        // the shown tab stays, also when its session doesn't run (it ended, was refused, opens)
        if current.is_none()
            && let Some(tab) = old.get_mut(was).and_then(Option::take)
        {
            let at = was.min(tabs.len());
            tabs.insert(at, tab);
            current = Some(at);
        }
        // the others go; one still attached lets go
        for tab in old.into_iter().flatten() {
            if let Some(id) = tab.id()
                && tab.elsewhere.is_none()
            {
                let _ = ctx.source.detach(&id);
            }
        }
        if tabs.is_empty() {
            tabs.push(Tab::new(None, ctx));
        }
        self.tabs = tabs;
        self.current = current.unwrap_or(0).min(self.tabs.len() - 1);
    }

    /// A tab takes up the session `s` that runs (its terminal, chat and CLI) on a clean screen of `size`: attached, unless
    /// Hersir's list of terminals says another place shows it (then its tab says where, GA-423).
    fn take_up(tab: &mut Tab, s: &ChiefThread, size: (u16, u16), terminals: &mut Option<Option<Value>>, ctx: &Ctx) {
        let Some(id) = s.terminal_id.clone() else { return };
        if s.name.is_some() {
            tab.name = s.name.clone();
        }
        tab.session = Session::Open { id: id.clone(), runs_on: s.runs_on.clone().unwrap_or_default() };
        tab.thread = Some(s.thread_id.clone());
        tab.open_next = None;
        tab.size = size;
        tab.screen = Emulator::new(size.1, size.0, ctx.theme);
        tab.attaching = false;
        tab.elsewhere = None;
        let list = terminals.get_or_insert_with(|| ctx.source.call("terminal_list", json!({})).ok());
        let place = list.as_ref().and_then(|l| l.as_array()).and_then(|l| l.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str())))
            .and_then(|t| t.get("attachedTo").and_then(Value::as_str).map(str::to_string));
        match place {
            Some(place) => tab.elsewhere = Some(Elsewhere::of(Some(&place))),
            None => tab.attach(ctx),
        }
    }

    /// Shows the tab `i`. The one left goes when its session doesn't run (it ended, was refused, or never opened).
    fn switch(&mut self, i: usize) {
        if i == self.current || i >= self.tabs.len() {
            return;
        }
        self.calls = None;
        let was = self.current;
        self.current = i;
        if !self.tabs[was].is_open() {
            self.tabs.remove(was);
            if was < self.current {
                self.current -= 1;
            }
        }
    }

    /// Tabs not shown whose session no longer runs go.
    fn drop_gone(&mut self) {
        let mut i = 0;
        while i < self.tabs.len() {
            if i != self.current && !self.tabs[i].is_open() {
                self.tabs.remove(i);
                if i < self.current {
                    self.current -= 1;
                }
            } else {
                i += 1;
            }
        }
    }

    /// `>chief [name]`: the session `name` (None: the default) in its tab, with a new tab opening it when none has it; an
    /// ended one opens again, one shown elsewhere comes here (GA-423: opening the pane takes it).
    fn show(&mut self, name: Option<&str>, ctx: &Ctx) {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        self.calls = None;
        match self.tabs.iter().position(|t| same(t.name.as_deref(), name)) {
            Some(i) => {
                self.switch(i);
                let tab = self.tab_mut();
                if !tab.is_open() {
                    tab.open_next = Some(false);
                } else if tab.elsewhere.is_some() {
                    tab.attach(ctx);
                }
            }
            None => {
                self.tabs.push(Tab::new(name.map(str::to_string), ctx));
                self.switch(self.tabs.len() - 1);
            }
        }
    }

    /// The Approve list of the shown tab's chat, loaded.
    fn open_calls(&mut self, ctx: &Ctx) -> Reply {
        let tab = &mut self.tabs[self.current];
        if tab.thread.is_none()
            && let Ok(t) = ctx.source.chief_terminal_thread(tab.name.as_deref())
        {
            tab.thread = Some(t.thread_id);
        }
        let Some(thread) = tab.thread.clone() else { return Reply::Say(format!("{} hasn't started.", tab.what())) };
        let list = ctx.source.pending_actions(&thread).map_err(|e| e.0);
        self.calls = Some(Calls { list, selected: 0, top: 0, said: None, moved: false });
        Reply::Done
    }

    fn reload_calls(&mut self, ctx: &Ctx) {
        let Some(thread) = self.tab().thread.clone() else { return };
        if let Some(c) = &mut self.calls {
            c.list = ctx.source.pending_actions(&thread).map_err(|e| e.0);
            let n = c.list.as_ref().map(Vec::len).unwrap_or(0);
            c.selected = c.selected.min(n.saturating_sub(1));
        }
    }

    /// A key in the Approve list.
    fn calls_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let Some(c) = &mut self.calls else { return Reply::Ignored };
        let ids: Vec<String> = c.list.as_ref().map(|l| l.iter().map(|a| a.id.clone()).collect()).unwrap_or_default();
        let last = ids.len().saturating_sub(1);
        if k.code == KeyCode::Esc {
            self.calls = None;
            return Reply::Done;
        }
        c.moved = true;
        match movement(&k) {
            Some(Move::Up) => c.selected = c.selected.saturating_sub(1),
            Some(Move::Down) => c.selected = (c.selected + 1).min(last),
            Some(Move::Top | Move::PageUp) => c.selected = 0,
            Some(Move::Bottom | Move::PageDown) => c.selected = last,
            _ => {
                let said = if is(&k, 'a') || is(&k, 'd') {
                    let Some(id) = ids.get(c.selected) else { return Reply::Done };
                    if is(&k, 'a') { approvals::approve(ctx.source, id) } else { approvals::discard(ctx.source, id) }
                } else if is(&k, 'A') {
                    approvals::approve_all(ctx.source, &ids)
                } else {
                    return Reply::Ignored;
                };
                // what Hersir answered, at the top, in sight
                c.said = Some(said);
                c.top = 0;
                c.moved = false;
                self.reload_calls(ctx);
                return Reply::Wrote(&["pending_actions", "chat_threads"]);
            }
        }
        Reply::Done
    }

    /// The header line: in `hersir-tui chief` what needs you and the agents at work first (or the status line's message);
    /// the tabs (the shown one bold, in the focus colour with the focus), `+`, the shown session's CLI and how far back
    /// its history is scrolled; on the right its bar (how many calls wait for your OK), the connection while it has a
    /// problem (`hersir-tui chief`) and, while you type in the pane, how to leave it. What doesn't fit goes: how to leave
    /// first, then the bar shortens, the counts shorten, the CLI goes, then `+` and the tabs from the end (never the
    /// shown one).
    fn header(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let row = Rect { height: 1, ..area };
        f.render_widget(Clear, row);
        f.buffer_mut().set_style(row, t.base());
        self.hits.clear();
        self.bar_at = Rect::default();
        let w = area.width as usize;
        let tab = self.tab();
        let alone = ctx.data.chief_alone;
        let notice = ctx.data.notice.clone().filter(|_| alone);
        // the tabs
        let tabs: Vec<(Vec<Span<'static>>, Hit)> = self.tabs.iter().enumerate().map(|(i, tb)| {
            let style = if i != self.current { t.dim() } else if ctx.focused { t.focus() } else { t.strong() };
            let mut s = vec![Span::styled(format!("{} {}", i + 1, tb.label()), style)];
            // how many calls wait in each other tab's chat (the shown one's: the bar)
            let n = if i == self.current { 0 } else { tb.waiting(ctx) };
            if n > 0 {
                s.push(Span::styled(format!(" ◆{n}"), t.needs()));
            }
            (s, Hit::Tab(i))
        }).collect();
        // the shown session's CLI, and how far back its history is scrolled (each left out on its own)
        let cli: Option<Span<'static>> = match &tab.session {
            Session::Open { runs_on, .. } if !runs_on.is_empty() => Some(Span::styled(runs_on.clone(), t.faint())),
            _ => None,
        };
        let scrolled = tab.screen.scrolled();
        let back: Option<Span<'static>> =
            (scrolled > 0 && self.calls.is_none() && tab.elsewhere.is_none()).then(|| Span::styled(format!("{scrolled} lines up"), t.faint()));
        // the bar, longest first
        let typing = ctx.focused && self.terminal();
        let n = tab.waiting(ctx);
        let how = if typing { ">approve" } else { "y" };
        let bars: Vec<Vec<Span<'static>>> = if n == 0 || self.calls.is_some() {
            vec![Vec::new()]
        } else {
            let long = if n == 1 { "◆ 1 call waits for your OK".to_string() } else { format!("◆ {n} calls wait for your OK") };
            vec![
                vec![Span::styled(long.clone(), t.needs()), Span::styled(format!(" · {how}"), t.faint())],
                vec![Span::styled(long, t.needs())],
                vec![Span::styled(format!("◆ {n} wait for your OK"), t.needs())],
                vec![Span::styled(format!("◆ {n}"), t.needs())],
            ]
        };
        // `hersir-tui chief`: the connection, only while it has a problem
        let conn = ctx.source.connection();
        let conn: Vec<Span<'static>> = if alone && conn.problem { vec![Span::styled(format!("  {}", conn.text), t.danger())] } else { Vec::new() };
        let leave = vec![Span::styled("  Ctrl+] leaves ", t.faint())];

        // what is left out, step by step
        #[derive(Clone, Copy)]
        struct Fit {
            leave: bool,
            bar: usize,
            short: bool,
            cli: bool,
            back: bool,
            plus: bool,
            keep: usize,
            lead: bool,
        }
        let all = Fit { leave: typing, bar: 0, short: false, cli: cli.is_some(), back: back.is_some(), plus: self.listing, keep: tabs.len(), lead: alone };
        let mut steps = vec![all];
        let mut step = |change: &dyn Fn(&mut Fit)| {
            let mut next = *steps.last().expect("a first step");
            change(&mut next);
            steps.push(next);
        };
        step(&|f| f.leave = false);
        for b in 1..bars.len() {
            step(&move |f| f.bar = b);
        }
        // the counts shorten before the CLI goes; the status line's message is cut only once the other tabs went
        if notice.is_none() {
            step(&|f| f.short = true);
        }
        step(&|f| f.cli = false);
        step(&|f| f.plus = false);
        for keep in (0..tabs.len()).rev() {
            step(&move |f| f.keep = keep);
        }
        // how far up the history is goes only once the other tabs went
        step(&|f| f.back = false);
        if notice.is_some() {
            step(&|f| f.short = true);
        }
        step(&|f| f.bar = bars.len());
        step(&|f| f.lead = false);

        let lead = |short: bool, room: Option<usize>| -> Vec<(Vec<Span<'static>>, Hit)> {
            match &notice {
                // the status line's message in place of the counts, as much as fits (`room`)
                Some(said) => {
                    let spans = vec![Span::raw(" "), Span::styled(said.clone(), t.danger())];
                    vec![(if short { cut_line(spans, room.unwrap_or(w)).spans } else { spans }, Hit::None)]
                }
                None => {
                    let c = crate::ui::counts(ctx.data, t, short);
                    vec![(c[..3].to_vec(), Hit::None), (c[3..].to_vec(), Hit::Work)]
                }
            }
        };
        let left_of = |fit: &Fit, room: Option<usize>| -> Vec<(Vec<Span<'static>>, Hit)> {
            let mut parts = Vec::new();
            if fit.lead {
                parts.extend(lead(fit.short, room));
                parts.push((vec![Span::raw("  ")], Hit::None));
            }
            let mut first = true;
            for (i, (spans, hit)) in tabs.iter().enumerate() {
                if i >= fit.keep && i != self.current {
                    continue;
                }
                parts.push((vec![Span::raw(if first { " " } else { "  " })], Hit::None));
                parts.push((spans.clone(), *hit));
                first = false;
            }
            if fit.plus {
                parts.push((vec![Span::raw("  ")], Hit::None));
                parts.push((vec![Span::styled("+", t.dim())], Hit::Plus));
            }
            let mut after: Vec<Span<'static>> = Vec::new();
            if fit.cli
                && let Some(name) = &cli
            {
                after.push(name.clone());
            }
            if fit.back
                && let Some(up) = &back
            {
                if !after.is_empty() {
                    after.push(Span::styled(" · ", t.faint()));
                }
                after.push(up.clone());
            }
            if !after.is_empty() {
                parts.push((vec![Span::raw("   ")], Hit::None));
                parts.push((after, Hit::None));
            }
            parts
        };
        let right_of = |fit: &Fit| -> (Vec<Span<'static>>, usize) {
            let mut right = bars.get(fit.bar).cloned().unwrap_or_default();
            let bw = text::spans_width(&right);
            right.extend(conn.clone());
            right.extend(if fit.leave { leave.clone() } else { vec![Span::raw(" ")] });
            (right, bw)
        };
        let width = |parts: &[(Vec<Span<'static>>, Hit)]| parts.iter().map(|(s, _)| text::spans_width(s)).sum::<usize>();
        let mut chosen = None;
        for fit in &steps {
            let (right, bw) = right_of(fit);
            let rw = text::spans_width(&right);
            let mut parts = left_of(fit, None);
            if notice.is_some() && fit.lead && fit.short {
                // the message takes what the rest leaves (at least a few columns)
                let rest = width(&parts) - width(&lead(true, None));
                let Some(room) = w.checked_sub(rest + rw + 2).filter(|r| *r >= 8) else { continue };
                parts = left_of(fit, Some(room));
            }
            if width(&parts) + 2 + rw <= w {
                chosen = Some((parts, right, bw));
                break;
            }
        }
        // nothing fits: the shown tab alone, cut
        let (parts, right, bw) = chosen.unwrap_or_else(|| {
            let fit = steps.last().copied().expect("a last step");
            (left_of(&fit, None), Vec::new(), 0)
        });
        let mut x = row.x;
        let mut left: Vec<Span<'static>> = Vec::new();
        for (spans, hit) in parts {
            let pw = text::spans_width(&spans) as u16;
            if hit != Hit::None && x < row.x + row.width {
                self.hits.push((Rect { x, y: row.y, width: pw.min(row.x + row.width - x), height: 1 }, hit));
            }
            x = x.saturating_add(pw);
            left.extend(spans);
        }
        f.buffer_mut().set_line(row.x, row.y, &cut_line(left, w), row.width);
        let rw = text::spans_width(&right) as u16;
        if rw > 0 && rw <= row.width {
            let x = row.x + row.width - rw;
            f.buffer_mut().set_line(x, row.y, &Line::from(right), rw);
            if bw > 0 {
                self.bar_at = Rect { x, y: row.y, width: bw as u16, height: 1 };
            }
        }
    }

    /// The Approve list in `area`: what Hersir answered last, why they wait, each call (the selected one filled), and
    /// its keys on the last line.
    fn draw_calls(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let thread = self.tab().thread.clone();
        let outside = thread.as_ref().and_then(|id| ctx.data.chats.iter().find(|c| &c.id == id)).and_then(|c| c.outside_tool.clone());
        let Some(c) = &mut self.calls else { return };
        f.render_widget(Clear, area);
        f.buffer_mut().set_style(area, t.base());
        if area.height < 2 {
            return;
        }
        let w = area.width as usize;
        let mut lines: Vec<(Line<'static>, Option<usize>)> = Vec::new();
        if let Some(said) = &c.said {
            lines.extend(said.line(w, t).into_iter().map(|l| (l, None)));
            lines.push((Line::default(), None));
        }
        let mut keys = " Esc back to the Chief".to_string();
        match &c.list {
            Err(why) => lines.extend(text::wrap(&[Span::styled(why.clone(), t.danger())], w, &[Span::raw(" ")], &[Span::raw(" ")]).into_iter().map(|l| (l, None))),
            Ok(list) if list.is_empty() => lines.push((Line::from(Span::styled(" Nothing waits for your OK now.", t.faint())), None)),
            Ok(list) => {
                let why = approvals::why(list, outside.as_deref());
                lines.extend(text::wrap(&[Span::styled(why, t.dim())], w, &[Span::raw(" ")], &[Span::raw(" ")]).into_iter().map(|l| (l, None)));
                for (i, call) in list.iter().enumerate() {
                    lines.push((Line::default(), None));
                    lines.extend(approvals::call_lines(call, w, 1, t).into_iter().map(|l| (l, Some(i))));
                }
                keys = format!(" a approve · d discard · A approve all {} · Esc back to the Chief", list.len());
            }
        }
        let rows = (area.height - 1) as usize;
        // the selected call in sight: all of it when it fits, else its start
        if let Some(first) = lines.iter().position(|(_, i)| *i == Some(c.selected)) {
            let end = lines.iter().rposition(|(_, i)| *i == Some(c.selected)).unwrap_or(first);
            if first < c.top || first >= c.top + rows {
                c.top = first;
            } else if c.moved && end >= c.top + rows && end - first < rows {
                c.top = end + 1 - rows;
            }
            c.moved = false;
        }
        c.top = c.top.min(lines.len().saturating_sub(rows));
        for (k, (line, call)) in lines.iter().skip(c.top).take(rows).enumerate() {
            let y = area.y + k as u16;
            let r = Rect { y, height: 1, ..area };
            if *call == Some(c.selected) {
                f.buffer_mut().set_style(r, t.selected(ctx.focused));
            }
            f.buffer_mut().set_line(area.x, y, line, area.width);
        }
        let last = Rect { y: area.y + area.height - 1, height: 1, ..area };
        f.buffer_mut().set_line(area.x, last.y, &cut_line(vec![Span::styled(keys, t.faint())], w), area.width);
    }

    /// The shown tab when it doesn't draw its CLI: after its session ended or wasn't opened, and while it shows elsewhere
    /// (GA-423): the last screen (when it ended; nothing while it shows elsewhere) and, at the bottom, what happened and
    /// its keys.
    fn draw_said(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let tab = &mut self.tabs[self.current];
        let (said, style, keys) = match (&tab.session, tab.elsewhere) {
            (Session::Open { .. }, Some(e)) => (e.sentence(tab.name.as_deref()), t.strong(), "Enter: show it here"),
            (Session::Ended, _) => (format!("{} ended.", tab.what()), t.strong(), "Enter continues it · n starts a new one"),
            (Session::Refused(why), _) => (why.clone(), t.danger(), "Enter tries again · n starts a new session"),
            _ => (format!("Opening {}…", tab.what().replacen("The", "the", 1)), t.faint(), ""),
        };
        let w = area.width as usize;
        let mut lines = text::wrap(&[Span::styled(said, style)], w, &[Span::raw(" ")], &[Span::raw(" ")]);
        if !keys.is_empty() {
            lines.push(cut_line(vec![Span::raw(" "), Span::styled(keys, t.faint())], w));
        }
        let h = (lines.len() as u16 + 1).min(area.height);
        if matches!(tab.session, Session::Ended) {
            tab.screen.draw(f.buffer_mut(), area, t);
        } else {
            f.render_widget(Clear, area);
            f.buffer_mut().set_style(area, t.base());
        }
        let at = Rect { y: area.y + area.height - h, height: h, ..area };
        f.render_widget(Clear, at);
        f.buffer_mut().set_style(at, t.base());
        f.render_widget(Paragraph::new(lines), Rect { y: at.y + 1, height: h.saturating_sub(1), ..at });
    }
}

impl View for Chief {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        self.bar_at = Rect::default();
        self.screen_at = Rect::default();
        self.hits.clear();
        if area.height == 0 || area.width == 0 {
            return;
        }
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        // the shown tab opens at its first draw (and after Enter or n), at the pane's size; at the pane's first draw the
        // other sessions that run get their tabs
        if body.height > 0 {
            let first = self.drawn.is_none();
            self.drawn = Some((body.width.max(1), body.height.max(1)));
            self.open_due(body, ctx);
            if first {
                self.sync(None, ctx);
                // a tab key pressed before the pane first drew (under 120 columns, or with the pane off)
                if let Some(want) = self.want.take() {
                    self.command("tab", Some(&want), ctx);
                }
            }
        }
        // every session that runs takes the pane's size, shown or not
        if body.height > 0 {
            let size = (body.width.max(1), body.height.max(1));
            for tab in self.tabs.iter_mut().filter(|t| t.is_open()) {
                tab.fit(size, ctx);
            }
        }
        self.header(f, area, ctx);
        if body.height == 0 {
            return;
        }
        self.screen_at = body;
        if self.calls.is_some() {
            self.draw_calls(f, body, ctx);
            return;
        }
        // GA-423: while the session shows elsewhere the pane doesn't draw it, and says where it is
        if !self.tab().is_open() || self.tab().elsewhere.is_some() {
            self.draw_said(f, body, ctx);
            return;
        }
        let cursor = self.tabs[self.current].screen.draw(f.buffer_mut(), body, ctx.theme);
        if ctx.focused
            && let Some((x, y)) = cursor
        {
            f.set_cursor_position(Position { x, y });
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if self.calls.is_some() {
            return self.calls_key(k, ctx);
        }
        // GA-432: no Alt+digit reaches the CLI (Alt+1…9 show the tabs: the app's keys)
        if k.modifiers.contains(KeyModifiers::ALT) && matches!(k.code, KeyCode::Char('0'..='9')) {
            return Reply::Done;
        }
        let tab = &mut self.tabs[self.current];
        match &tab.session {
            // GA-423: the session shows elsewhere: no key reaches its CLI. Enter shows it here, `>` opens the command line
            // as it does while it shows here, the rest do nothing (Ctrl+] leaves the pane: the app's)
            Session::Open { .. } if tab.elsewhere.is_some() => {
                if ctx.data.settings.keys.is_command(&k) {
                    return Reply::Cmd;
                }
                if k.code == KeyCode::Enter {
                    tab.attach(ctx);
                }
                Reply::Done
            }
            Session::Open { .. } => {
                // `>` (or where `[keys]` moved it), at any time (GA-429): Hersir's command line
                if ctx.data.settings.keys.is_command(&k) {
                    return Reply::Cmd;
                }
                let Some(bytes) = emulator::key_bytes(&k, tab.screen.application_cursor()) else { return Reply::Done };
                tab.type_bytes(&bytes, ctx);
                Reply::Done
            }
            _ if k.code == KeyCode::Enter => {
                tab.open_next = Some(false);
                Reply::Done
            }
            _ if is(&k, 'n') => {
                tab.open_next = Some(true);
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        let at = Position { x: m.column, y: m.row };
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) if self.bar_at.contains(at) => self.open_calls(ctx),
            MouseEventKind::Down(MouseButton::Left) => match self.hits.iter().find(|(r, _)| r.contains(at)).map(|(_, h)| *h) {
                Some(Hit::Tab(i)) => {
                    self.switch(i);
                    Reply::Done
                }
                Some(Hit::Plus) => ask_name(),
                // `hersir-tui chief`: the at-work count opens At work, as the status bar's does
                Some(Hit::Work) => Reply::Go("work"),
                _ => Reply::Done,
            },
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = m.kind == MouseEventKind::ScrollUp;
                if let Some(c) = &mut self.calls {
                    c.top = if up { c.top.saturating_sub(WHEEL as usize) } else { c.top + WHEEL as usize };
                    return Reply::Done;
                }
                let tab = &mut self.tabs[self.current];
                // GA-423: while it shows elsewhere there is nothing to scroll, and nothing goes to the CLI
                if !self.screen_at.contains(at) || tab.elsewhere.is_some() {
                    return Reply::Done;
                }
                let (col, row) = (at.x - self.screen_at.x, at.y - self.screen_at.y);
                match (tab.id(), emulator::wheel_bytes(&tab.screen, up, col, row)) {
                    (Some(id), Some(bytes)) if tab.screen.scrolled() == 0 => {
                        let (data, binary) = emulator::input_text(&bytes);
                        ctx.source.send("terminal_input", json!({ "id": id, "data": data, "binary": binary }));
                    }
                    _ => tab.screen.scroll(if up { WHEEL } else { -WHEEL }),
                }
                Reply::Done
            }
            _ => Reply::Done,
        }
    }

    fn terminal(&self) -> bool {
        self.tab().is_open() && self.calls.is_none()
    }

    fn output(&mut self, terminal_id: &str, seq: u64, data: &[u8], ctx: &Ctx) {
        // each tab's own terminal, shown or not
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id().as_deref() == Some(terminal_id)) {
            tab.output(seq, data, ctx);
        }
    }

    /// The shown session's CLI's own OSC 7501 reports, while it is open.
    fn reported(&self) -> Option<crate::outside::Reported> {
        if self.tab().is_open() { self.tab().screen.reported() } else { None }
    }

    /// GA-423: the window or another hersir-tui took a session's terminal: its tab stops drawing it and says where it is.
    fn taken(&mut self, terminal_id: &str, by: &str, _ctx: &Ctx) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id().as_deref() == Some(terminal_id)) {
            tab.elsewhere = Some(Elsewhere::of(Some(by)));
            tab.attaching = false;
        }
    }

    fn paste(&mut self, text: &str, ctx: &Ctx) -> Reply {
        if !self.terminal() {
            return Reply::Ignored;
        }
        let tab = &mut self.tabs[self.current];
        // GA-423: nothing reaches the CLI while it shows elsewhere
        if tab.elsewhere.is_some() {
            return Reply::Done;
        }
        let bytes = emulator::paste_bytes(text, tab.screen.bracketed_paste());
        tab.type_bytes(&bytes, ctx);
        Reply::Done
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        // a CLI exited, or another place shows a session now
        if let Some(list) = &changed.terminals {
            for tab in &mut self.tabs {
                tab.listed_in(list);
            }
        }
        // connected again (or back from your editor): each tab attaches again, or says where its session is
        if changed.all {
            for tab in &mut self.tabs {
                tab.back(ctx);
            }
        }
        // the sessions that run, again: new ones get a tab, ended ones go (but the shown one)
        if changed.terminals.is_some() || changed.all {
            self.sync(changed.terminals.as_ref(), ctx);
            self.drop_gone();
        }
        if self.calls.is_some() && (changed.chat_live || changed.read("pending_actions")) {
            self.reload_calls(ctx);
        }
    }

    fn command(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        let open = self.tab().is_open();
        let what = self.tab().what();
        match name {
            // `hersir-tui chief <name>`, before the first draw: the pane opens on that session
            "own" => {
                if self.drawn.is_none() && self.tabs.len() == 1 && self.tab().session == Session::Waiting {
                    self.tabs[0].name = arg.map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
                }
                Reply::Done
            }
            "open" => {
                self.show(None, ctx);
                Reply::Done
            }
            "show" => {
                self.show(arg, ctx);
                Reply::Done
            }
            // Alt+1…9, Ctrl+PgDn, Ctrl+PgUp: a tab by its number, the next or the previous (around at the ends)
            "tab" => {
                // before the pane's first draw its sessions aren't listed yet: shown once they are
                if self.drawn.is_none() {
                    self.want = arg.map(str::to_string);
                    return Reply::Done;
                }
                let n = self.tabs.len();
                let to = match arg.unwrap_or_default() {
                    "next" => Some((self.current + 1) % n),
                    "previous" => Some((self.current + n - 1) % n),
                    number => number.parse::<usize>().ok().and_then(|k| k.checked_sub(1)),
                };
                if let Some(i) = to {
                    self.switch(i);
                }
                Reply::Done
            }
            "start" if open => confirm(&format!("End {} and start a new one?", what.replacen("The", "the", 1)), "Yes: end it and start a new one", "start-now"),
            "start" | "start-now" => {
                self.calls = None;
                if open && let Reply::Say(why) = self.tab_mut().close(ctx) {
                    return Reply::Say(why);
                }
                self.tab_mut().open_next = Some(true);
                Reply::Done
            }
            "stop" if open => confirm(&format!("End {}?", what.replacen("The", "the", 1)), "Yes: end it", "stop-now"),
            "stop" => Reply::Say(format!("{what} isn't running.")),
            "stop-now" => {
                self.calls = None;
                self.tab_mut().close(ctx)
            }
            "approve" => self.open_calls(ctx),
            // `>>`: one plain `>` for the CLI (none while it shows elsewhere: GA-423)
            "type" if open => {
                self.tab_mut().type_bytes(arg.unwrap_or_default().as_bytes(), ctx);
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }
}

/// Asks in the command line before ending the session: Enter on Yes (chosen first, or with y) does `then`; Enter on No
/// (n chooses it) or Esc nothing.
fn confirm(question: &str, yes: &'static str, then: &'static str) -> Reply {
    Reply::Pick(Box::new(Pick {
        title: question.to_string(),
        prompt: format!("{question} "),
        finder: Finder::answers(vec![Item::new("yes", "y", yes, ""), Item::new("no", "n", "No: keep it", "")]),
        then: Box::new(move |item: &Item| if item.id == "yes" { act(then) } else { Reply::Done }),
        preview: Preview::None,
        at: None,
    }))
}
