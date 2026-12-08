//! The Chief's pane (GA-413): the Chief's Claude Code or Codex session, running in a Hersir terminal (contract C2) and
//! drawn through a terminal emulator (`emulator`) as it looks on its own. On the left from 120 columns; `hersir-tui
//! chief` shows only it (`App::chief_only`).
//!
//! - **Opening:** at its first draw, `chief_terminal_open` at the pane's size (`runsOn`: `[chief] runs_on` in config.toml,
//!   null by default: the Chief's own Runs on),
//!   continuing the Chief's last terminal session or starting one, then `attach`: what the terminal kept, then its output
//!   as it comes (`View::output`). Each message is acknowledged once it is on the emulator's screen (`terminal_ack`), so
//!   output never piles up in Hersir. Its size follows the pane (`terminal_resize`); keys, sizes and acknowledgements
//!   go without waiting for Hersir's answer (`Source::send`).
//! - **Keys:** with the focus in the pane every key goes to the CLI (`emulator::key_bytes`): Tab, Shift+Tab, Esc,
//!   Ctrl+C, the arrows, q, ?, `/` and `:` too. The app keeps two: Ctrl+] leaves the pane (`keys::is_leave`), and `>` at
//!   the start of a message opens Hersir's command line (`Reply::Cmd`); `[keys]` in config.toml can move either. A message starts when the session opens, after
//!   Enter and after Ctrl+C; anything else sent (a character, a paste, an arrow, Tab) makes `>` a plain character until
//!   the next. In that command line `>` typed first sends one `>` (`>>`); Esc sends nothing.
//! - **Paste** goes as one (between `ESC [200~` and `ESC [201~` when the CLI asked for bracketed paste). The wheel
//!   scrolls the history (or goes to the CLI when it asked for the mouse); typing goes back to the bottom.
//! - **The bar:** the header line says how many of the chat's calls wait for your OK (`ChatThread::pending_actions`,
//!   loaded again at `rows-changed` and `chat-changed`); `a` outside the pane, `>approve` or a click on it opens the
//!   Approve list (`approvals`, the Inbox's) in the pane: a approve, d discard, A approve all, Esc back to the CLI.
//! - **The end:** when the CLI exits (`terminals-changed` without its terminal, or with it ended) the pane says "The
//!   Chief's session ended." with Enter to continue it (`chief_terminal_open`) and n to start a new one (`fresh`). A
//!   refused open shows Hersir's sentence, with Enter to try again.
//! - **One place at a time** (GA-423): the Chief shows live in the place that attached last, the window or a hersir-tui.
//!   When another place takes it (C1's `terminal-taken`, `View::taken`), the pane stops drawing it and says where it is
//!   (`Elsewhere`: "The Chief is shown in the window." or "… in another hersir-tui.", kept right from `terminals-changed`'s
//!   `attachedTo`, where null says "The Chief isn't shown anywhere."), with "Enter: show it here". Meanwhile no key
//!   reaches the CLI and nothing is sent to it (no size, no acknowledgement): Enter takes it back (a clean screen, then
//!   the pane's size, so the CLI draws itself again at it), Ctrl+] leaves the pane, `>` opens the command line, and the
//!   other keys do nothing. Opening the pane takes it (at start, `>chief`, `>chief open`, `>chief resume`, `hersir-tui
//!   chief`); after a reconnect a pane that had it attaches again.
use super::{Act, Ctx, Reply, Route, View, ViewInfo};
use crate::approvals::{self, Said};
use crate::cmdline::{Pick, Preview};
use crate::commands::Command;
use crate::emulator::{self, Emulator};
use crate::finder::{Finder, Item};
use crate::keys::{KeyHelp, Move, help, is, is_ctrl_c, movement};
use crate::live::Changed;
use crate::model::PendingCall;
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
    help(">", "At the start of a message: Hersir's commands (>> types a >)"),
    help("Any other key", "Goes to the Chief's CLI, Tab, Esc and Ctrl+C too"),
    help("Enter", "While the Chief shows in the window or another hersir-tui: show it here"),
    help("Enter  n", "After the session ended: continue it, start a new one"),
    help("a  d  A", "In the calls that wait: approve, discard, approve all"),
    help("Esc", "In the calls that wait: back to the CLI"),
];

const COMMANDS: &[Command] = &[
    Command { words: "chief", arg: None, what: "The Chief's pane, with focus, continuing its session", run: |_, _| act("open") },
    Command { words: "chief open", arg: None, what: "The same as >chief", run: |_, _| act("open") },
    Command { words: "chief resume", arg: None, what: "The same as >chief", run: |_, _| act("open") },
    Command { words: "chief start", arg: None, what: "A new session of the Chief (asks first while one is open)", run: |_, _| act("start") },
    Command { words: "chief stop", arg: None, what: "End the Chief's session (asks first)", run: |_, _| act("stop") },
    Command { words: "approve", arg: None, what: "The Chief's calls that wait for your OK (as y)", run: |_, _| act("approve") },
];

/// A command for the Chief's pane: it shows, with the focus, and does it (`View::command`).
pub fn act(command: &'static str) -> Reply {
    Reply::Act(Act { view: "chief", card: None, command, arg: None })
}

/// What the wheel scrolls, in lines.
const WHEEL: isize = 3;

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    Box::new(Chief::new(ctx))
}

/// The session as the pane knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Session {
    /// Not opened yet: it opens at its first draw, at the pane's size.
    Waiting,
    /// Open: its terminal and the CLI it runs on.
    Open { id: String, runs_on: String },
    /// The CLI exited, or the session was ended.
    Ended,
    /// Hersir refused to open it: its sentence.
    Refused(String),
}

/// GA-423: where the Chief shows while its session is open and this pane doesn't have it.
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

    fn sentence(self) -> &'static str {
        match self {
            Elsewhere::Window => "The Chief is shown in the window.",
            Elsewhere::Tui => "The Chief is shown in another hersir-tui.",
            Elsewhere::Nowhere => "The Chief isn't shown anywhere.",
        }
    }
}

/// The Approve list for the chat, while open.
struct Calls {
    list: Result<Vec<PendingCall>, String>,
    selected: usize,
    top: usize,
    /// What Hersir answered to the last Approve, Discard or Approve all.
    said: Option<Said>,
    /// The selection moved: the next draw shows all of the selected call when it fits.
    moved: bool,
}

pub struct Chief {
    session: Session,
    /// The chat of the Chief in the terminal: the bar counts its calls that wait for your OK.
    thread: Option<String>,
    screen: Emulator,
    /// The terminal's size as last sent: (cols, rows).
    size: (u16, u16),
    /// At the start of a message: `>` opens Hersir's command line.
    at_start: bool,
    /// Just attached: output until the attach's first message (seq 1) is from before it, and is skipped.
    attaching: bool,
    /// GA-423: another place took the terminal (`View::taken`): where it shows now. None while this pane has it.
    elsewhere: Option<Elsewhere>,
    calls: Option<Calls>,
    /// Open at the next draw: continuing (false) or a new session (true).
    open_next: Option<bool>,
    /// Where the bar and the screen were drawn last, for the mouse.
    bar_at: Rect,
    screen_at: Rect,
}

impl Chief {
    fn new(ctx: &Ctx) -> Chief {
        Chief {
            session: Session::Waiting,
            thread: None,
            screen: Emulator::new(24, 80, ctx.theme),
            size: (0, 0),
            at_start: true,
            attaching: false,
            elsewhere: None,
            calls: None,
            open_next: None,
            bar_at: Rect::default(),
            screen_at: Rect::default(),
        }
    }

    fn id(&self) -> Option<String> {
        match &self.session {
            Session::Open { id, .. } => Some(id.clone()),
            _ => None,
        }
    }

    /// Opens the session at the size of `screen` (`fresh`: a new one), and attaches to it.
    fn start(&mut self, fresh: bool, screen: Rect, ctx: &Ctx) {
        let (cols, rows) = (screen.width.max(1), screen.height.max(1));
        match ctx.source.chief_terminal_open(cols, rows, ctx.data.settings.runs_on.as_deref(), fresh) {
            Ok(opened) => {
                self.thread = Some(opened.thread_id);
                self.size = (cols, rows);
                self.session = Session::Open { id: opened.id, runs_on: opened.runs_on };
                self.at_start = true;
                self.attach(ctx);
            }
            Err(e) => {
                self.session = Session::Refused(e.0);
                self.elsewhere = None;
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
            self.session = if ctx.source.chief_terminal_thread().is_ok_and(|t| t.terminal_id.as_deref() == Some(id.as_str())) {
                Session::Refused(e.0)
            } else {
                Session::Ended
            };
            return;
        }
        ctx.source.send("terminal_resize", json!({ "id": id, "cols": cols, "rows": rows }));
    }

    /// The terminal takes the size of `screen` when it changed; while the Chief shows elsewhere only the pane does (GA-423:
    /// the place that has a terminal sends its size), and Enter sends it as it takes the Chief back.
    fn fit(&mut self, screen: Rect, ctx: &Ctx) {
        let size = (screen.width.max(1), screen.height.max(1));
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

    /// GA-423: Enter, or opening the pane, while the Chief shows elsewhere: it shows here again, at a message's start.
    fn take_back(&mut self, ctx: &Ctx) {
        self.at_start = true;
        self.attach(ctx);
    }

    /// GA-423: while the Chief shows elsewhere, where it shows now, from Hersir's list (after a reconnect, which no
    /// `terminals-changed` may follow).
    fn where_now(&mut self, ctx: &Ctx) {
        let Some(id) = self.id() else { return };
        if let Ok(list) = ctx.source.call("terminal_list", json!({}))
            && let Some(t) = list.as_array().and_then(|l| l.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str())))
        {
            self.elsewhere = Some(Elsewhere::of(t.get("attachedTo").and_then(Value::as_str)));
        }
    }

    /// Bytes typed into the CLI; none while the Chief shows elsewhere (GA-423).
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

    /// How many of the chat's calls wait for your OK.
    fn waiting(&self, ctx: &Ctx) -> usize {
        let Some(thread) = &self.thread else { return 0 };
        ctx.data.chats.iter().find(|c| &c.id == thread).map(|c| c.pending_actions.max(0) as usize).unwrap_or(0)
    }

    /// The Approve list, loaded.
    fn open_calls(&mut self, ctx: &Ctx) -> Reply {
        if self.thread.is_none()
            && let Ok(t) = ctx.source.chief_terminal_thread()
        {
            self.thread = Some(t.thread_id);
        }
        let Some(thread) = self.thread.clone() else { return Reply::Say("The Chief's session hasn't started.".into()) };
        let list = ctx.source.pending_actions(&thread).map_err(|e| e.0);
        self.calls = Some(Calls { list, selected: 0, top: 0, said: None, moved: false });
        Reply::Done
    }

    fn reload_calls(&mut self, ctx: &Ctx) {
        let Some(thread) = self.thread.clone() else { return };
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

    /// The header: the pane's name (in the focus colour with the focus), the CLI, how far back the history is scrolled;
    /// on the right the bar (how many calls wait for your OK) and, while you type in the pane, how to leave it.
    fn header(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let row = Rect { height: 1, ..area };
        f.render_widget(Clear, row);
        f.buffer_mut().set_style(row, t.base());
        let mut left = vec![Span::styled(" Chief", if ctx.focused { t.focus() } else { t.strong() })];
        if let Session::Open { runs_on, .. } = &self.session
            && !runs_on.is_empty()
        {
            left.push(Span::styled(format!(" · {runs_on}"), t.faint()));
        }
        let back = self.screen.scrolled();
        if back > 0 && self.calls.is_none() && self.elsewhere.is_none() {
            left.push(Span::styled(format!(" · {back} lines up"), t.faint()));
        }
        let typing = ctx.focused && self.terminal();
        let n = self.waiting(ctx);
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
        let leave = if typing { vec![Span::styled("  Ctrl+] leaves ", t.faint())] } else { vec![Span::raw(" ")] };
        let w = area.width as usize;
        // the bar first, then how to leave, then the CLI's name: what doesn't fit goes, in that order back
        let short = vec![left[0].clone()];
        let mut chosen = None;
        'fit: for l in [&left, &short] {
            for b in &bars {
                for tail in [&leave, &vec![Span::raw(" ")]] {
                    if text::spans_width(l) + 2 + text::spans_width(b) + text::spans_width(tail) <= w {
                        chosen = Some((l.clone(), b.clone(), tail.clone()));
                        break 'fit;
                    }
                }
            }
        }
        let (left, bar, tail) = chosen.unwrap_or((short, Vec::new(), Vec::new()));
        f.buffer_mut().set_line(row.x, row.y, &cut_line(left, w), row.width);
        let bw = text::spans_width(&bar) as u16;
        let rw = bw + text::spans_width(&tail) as u16;
        self.bar_at = Rect::default();
        if rw > 0 && rw <= row.width {
            let x = row.x + row.width - rw;
            let mut right = bar;
            right.extend(tail);
            f.buffer_mut().set_line(x, row.y, &Line::from(right), rw);
            if bw > 0 {
                self.bar_at = Rect { x, y: row.y, width: bw, height: 1 };
            }
        }
    }

    /// The Approve list in `area`: what Hersir answered last, why they wait, each call (the selected one filled), and
    /// its keys on the last line.
    fn draw_calls(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let outside = self.thread.as_ref().and_then(|id| ctx.data.chats.iter().find(|c| &c.id == id)).and_then(|c| c.outside_tool.clone());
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

    /// The pane when it doesn't draw the CLI: after the session ended or wasn't opened, and while the Chief shows
    /// elsewhere (GA-423): the last screen (when it ended; nothing while it shows elsewhere) and, at the bottom, what
    /// happened and its keys.
    fn draw_said(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let (said, style, keys) = match (&self.session, self.elsewhere) {
            (Session::Open { .. }, Some(e)) => (e.sentence().to_string(), t.strong(), "Enter: show it here"),
            (Session::Ended, _) => ("The Chief's session ended.".to_string(), t.strong(), "Enter continues it · n starts a new one"),
            (Session::Refused(why), _) => (why.clone(), t.danger(), "Enter tries again · n starts a new session"),
            _ => ("Opening the Chief's session…".to_string(), t.faint(), ""),
        };
        let w = area.width as usize;
        let mut lines = text::wrap(&[Span::styled(said, style)], w, &[Span::raw(" ")], &[Span::raw(" ")]);
        if !keys.is_empty() {
            lines.push(cut_line(vec![Span::raw(" "), Span::styled(keys, t.faint())], w));
        }
        let h = (lines.len() as u16 + 1).min(area.height);
        if matches!(self.session, Session::Ended) {
            self.screen.draw(f.buffer_mut(), area, t);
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
        if area.height == 0 || area.width == 0 {
            return;
        }
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        // it opens at its first draw (and after Enter or n), at the pane's size
        if body.height > 0 {
            if let Some(fresh) = self.open_next.take() {
                self.start(fresh, body, ctx);
            } else if self.session == Session::Waiting {
                self.start(false, body, ctx);
            }
        }
        self.header(f, area, ctx);
        if body.height == 0 {
            return;
        }
        self.screen_at = body;
        if matches!(self.session, Session::Open { .. }) {
            self.fit(body, ctx);
        }
        if self.calls.is_some() {
            self.draw_calls(f, body, ctx);
            return;
        }
        // GA-423: while the Chief shows elsewhere the pane doesn't draw it, and says where it is
        if !matches!(self.session, Session::Open { .. }) || self.elsewhere.is_some() {
            self.draw_said(f, body, ctx);
            return;
        }
        let cursor = self.screen.draw(f.buffer_mut(), body, ctx.theme);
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
        match &self.session {
            // GA-423: the Chief shows elsewhere: no key reaches the CLI. Enter shows it here, `>` opens the command line
            // as at a message's start, the rest do nothing (Ctrl+] leaves the pane: the app's)
            Session::Open { .. } if self.elsewhere.is_some() => {
                if ctx.data.settings.keys.is_command(&k) {
                    return Reply::Cmd;
                }
                if k.code == KeyCode::Enter {
                    self.take_back(ctx);
                }
                Reply::Done
            }
            Session::Open { .. } => {
                // `>` (or where `[keys]` moved it) at a message's start: Hersir's command line
                if self.at_start && ctx.data.settings.keys.is_command(&k) {
                    return Reply::Cmd;
                }
                let Some(bytes) = emulator::key_bytes(&k, self.screen.application_cursor()) else { return Reply::Done };
                self.type_bytes(&bytes, ctx);
                let enter = k.code == KeyCode::Enter && !k.modifiers.intersects(KeyModifiers::ALT | KeyModifiers::SHIFT);
                self.at_start = enter || is_ctrl_c(&k);
                Reply::Done
            }
            _ if k.code == KeyCode::Enter => {
                self.open_next = Some(false);
                Reply::Done
            }
            _ if is(&k, 'n') => {
                self.open_next = Some(true);
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        let at = Position { x: m.column, y: m.row };
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) if self.bar_at.contains(at) => self.open_calls(ctx),
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = m.kind == MouseEventKind::ScrollUp;
                if let Some(c) = &mut self.calls {
                    c.top = if up { c.top.saturating_sub(WHEEL as usize) } else { c.top + WHEEL as usize };
                    return Reply::Done;
                }
                // GA-423: while the Chief shows elsewhere there is nothing to scroll, and nothing goes to the CLI
                if !self.screen_at.contains(at) || self.elsewhere.is_some() {
                    return Reply::Done;
                }
                let (col, row) = (at.x - self.screen_at.x, at.y - self.screen_at.y);
                match (self.id(), emulator::wheel_bytes(&self.screen, up, col, row)) {
                    (Some(id), Some(bytes)) if self.screen.scrolled() == 0 => {
                        let (data, binary) = emulator::input_text(&bytes);
                        ctx.source.send("terminal_input", json!({ "id": id, "data": data, "binary": binary }));
                    }
                    _ => self.screen.scroll(if up { WHEEL } else { -WHEEL }),
                }
                Reply::Done
            }
            _ => Reply::Done,
        }
    }

    fn terminal(&self) -> bool {
        matches!(self.session, Session::Open { .. }) && self.calls.is_none()
    }

    fn output(&mut self, terminal_id: &str, seq: u64, data: &[u8], ctx: &Ctx) {
        let Some(id) = self.id() else { return };
        // GA-423: what comes after another place took it isn't this pane's (it says where the Chief is)
        if id != terminal_id || self.elsewhere.is_some() {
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

    /// The CLI's own OSC 7501 reports, while its session is open.
    fn reported(&self) -> Option<crate::outside::Reported> {
        if matches!(self.session, Session::Open { .. }) { self.screen.reported() } else { None }
    }

    /// GA-423: the window or another hersir-tui took the Chief: the pane stops drawing it and says where it is.
    fn taken(&mut self, terminal_id: &str, by: &str, _ctx: &Ctx) {
        if self.id().as_deref() != Some(terminal_id) {
            return;
        }
        self.elsewhere = Some(Elsewhere::of(Some(by)));
        self.attaching = false;
    }

    fn paste(&mut self, text: &str, ctx: &Ctx) -> Reply {
        if !self.terminal() {
            return Reply::Ignored;
        }
        // GA-423: nothing reaches the CLI while it shows elsewhere
        if self.elsewhere.is_some() {
            return Reply::Done;
        }
        let bytes = emulator::paste_bytes(text, self.screen.bracketed_paste());
        self.type_bytes(&bytes, ctx);
        self.at_start = false;
        Reply::Done
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        // the CLI exited: its terminal left Hersir's list, or is listed as ended
        if let (Some(list), Some(id)) = (&changed.terminals, self.id()) {
            let mine = list.as_array().and_then(|l| l.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str())));
            if mine.is_none_or(|t| t.get("ended").is_some_and(|e| !e.is_null())) {
                self.session = Session::Ended;
                self.elsewhere = None;
            } else if self.elsewhere.is_some()
                && let Some(t) = mine
            {
                // GA-423: while the Chief shows elsewhere, the pane says where it shows now
                self.elsewhere = Some(Elsewhere::of(t.get("attachedTo").and_then(Value::as_str)));
            }
        }
        // connected again (or back from your editor): attach again, unless another place had the Chief (then where it
        // shows now); a session that ended meanwhile shows as ended
        if changed.all {
            match &self.session {
                Session::Open { id, .. } => match ctx.source.chief_terminal_thread() {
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
        if self.calls.is_some() && (changed.chat_live || changed.read("pending_actions")) {
            self.reload_calls(ctx);
        }
    }

    fn command(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        let open = matches!(self.session, Session::Open { .. });
        match name {
            "open" => {
                self.calls = None;
                if !open {
                    self.open_next = Some(false);
                } else if self.elsewhere.is_some() {
                    // GA-423: opening the pane takes the Chief, as at start
                    self.take_back(ctx);
                }
                Reply::Done
            }
            "start" if open => confirm("End the Chief's session and start a new one?", "Yes: end it and start a new one", "start-now"),
            "start" | "start-now" => {
                if open && let Reply::Say(why) = self.close(ctx) {
                    return Reply::Say(why);
                }
                self.open_next = Some(true);
                Reply::Done
            }
            "stop" if open => confirm("End the Chief's session?", "Yes: end it", "stop-now"),
            "stop" => Reply::Say("The Chief's session isn't running.".into()),
            "stop-now" => self.close(ctx),
            "approve" => self.open_calls(ctx),
            // `>>`: one plain `>` for the CLI (none while the Chief shows elsewhere: GA-423)
            "type" if open => {
                self.type_bytes(arg.unwrap_or_default().as_bytes(), ctx);
                self.at_start = false;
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
