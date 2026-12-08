//! Settings (GA-415): the window's Settings that work without the window, a section at a time, each with the window's
//! own commands (`src/api.ts`) and the window's words. A section is a `Part`, a module of its own in `settings/`; the
//! sections that need the window (Appearance, GitHub and Bitbucket) say "Open it in the window: hersir --window."
//!
//! - **The sections** on the left (from 70 columns; narrower one at a time): ↑ ↓ choose one, Enter (or → l) goes into
//!   it, Esc (or ← h) comes back to the list, Esc again goes back.
//! - **In a section:** its lines, and among them the rows you act on (`Row::act`): ↑ ↓ choose one (the `selected`
//!   fill), Enter does it (change a value in a question on the bottom line, switch, make a backup, pair a device…), `x`
//!   removes what the row is (a device, a worktree, an MCP server) where the section has that; the bottom line says
//!   what the chosen row's keys do.
//! - **What it changes goes through Hersir** (`save_settings` and the section's own commands); a refusal shows Hersir's
//!   sentence in the status line and changes nothing. What a section shows loads again when Hersir says it changed
//!   (`Part::changed`: the `settings` rows, `backups-changed`, `restore-changed`, `update-changed`).
//! - **Restore and Make a new key can't be undone:** they ask first, in the window's words (`Form::confirm`).
//!
//! `>settings [section]` opens it at a section (`runs`, `backups`, `remote`… or its name).
use super::{Act, Ctx, Reply, Route, View, ViewInfo};
use crate::cmdline::Preview;
use crate::commands::{Arg, Command};
use crate::finder::Item;
use crate::form::{Ask, Form, Question};
use crate::keys::{KeyHelp, Move, help, movement};
use crate::live::Changed;
use crate::parts::{self, Listed};
use crate::source::Source;
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

mod cloud;
mod clis;
mod data;
mod desktop;
mod mcp;
mod notifications;
mod remote;
mod runs;
mod terminal;
mod updates;
mod worktrees;

pub const INFO: ViewInfo = ViewInfo { name: "settings", title: "Settings", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "A section; in a section: a row"),
    help("Enter  → l", "Go into the section; on a row: do it (change, switch, make…)"),
    help("x", "On a device, a computer, a worktree, a CLI or an MCP server: remove it (asks first)"),
    help("L", "On an MCP server: list its tools again"),
    help("PgUp PgDn", "A page up or down"),
    help("g G  Home End", "The first, the last"),
    help("Esc  ← h", "Back to the sections, then back"),
];

pub const COMMANDS: &[Command] = &[Command {
    words: "settings",
    arg: Some(&SECTION),
    what: "Settings; with a section, that one",
    run: |call, _| Reply::Act(Act { view: "settings", card: None, command: "section", arg: call.arg.clone() }),
}];

/// A section of Settings, by its key and name.
const SECTION: Arg = Arg { name: "section", title: "Section", items: |_, _| sections(), preview: Preview::None, free: false };

fn sections() -> Vec<Item> {
    all_parts().iter().map(|p| Item::new(p.key(), p.key(), p.title(), "")).collect()
}

/// What the window says where a section needs it.
pub const WINDOW: &str = "Open it in the window: hersir --window.";

/// Every section, in the order the list shows them.
fn all_parts() -> Vec<Box<dyn Part>> {
    vec![
        Box::new(runs::Runs::default()),
        Box::new(clis::Clis::default()),
        Box::new(mcp::Mcp::default()),
        Box::new(notifications::Notifications::default()),
        Box::new(data::Data::default()),
        Box::new(worktrees::Worktrees::default()),
        Box::new(updates::Updates::default()),
        Box::new(remote::Remote::default()),
        Box::new(desktop::Desktop::default()),
        Box::new(cloud::Cloud::default()),
        Box::new(terminal::Terminal::default()),
        Box::new(Window { key: "appearance", title: "Appearance", what: "The window's theme, glass and text size are the window's own." }),
        Box::new(Window { key: "github", title: "GitHub and Bitbucket", what: "Signing in to GitHub and Bitbucket, and how Hersir pushes." }),
    ]
}

/// A section of Settings (`settings/<key>.rs`).
pub trait Part {
    /// One word for `>settings <key>`: `runs`.
    fn key(&self) -> &'static str;
    /// Its name in the list: "Runs and limits".
    fn title(&self) -> &'static str;
    /// Loads what it shows from Hersir: when it first shows, and again when it says so in `changed`.
    fn load(&mut self, ctx: &Ctx);
    /// Hersir says `changed` changed: load again what it shows of that. By default only after everything changed
    /// (connected again).
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.all {
            self.load(ctx);
        }
    }
    /// Its lines at a width (`w`, without the margins): text, and the rows you act on (`Row::act`).
    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row>;
    /// Enter on the row `id`.
    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply;
    /// Another key on the row `id` (None: it has no row): `x` removes. Ignored: not its key.
    fn key_on(&mut self, _id: Option<&str>, _k: KeyEvent, _ctx: &Ctx) -> Reply {
        Reply::Ignored
    }
    /// What the keys do on the row `id`, for the bottom line: "Enter change".
    fn hint(&self, _id: Option<&str>) -> String {
        "Enter change".into()
    }
    /// It changes by itself while shown (a pairing's code that runs out): `tick` each second, and it draws again.
    fn ticking(&self) -> bool {
        false
    }
    /// A second went by while `ticking` (it may ask Hersir).
    fn tick(&mut self, _ctx: &Ctx) {}
}

/// A line of a section: a row you act on has an id.
pub struct Row {
    pub line: Line<'static>,
    pub id: Option<String>,
}

impl Row {
    pub fn text(line: Line<'static>) -> Row {
        Row { line, id: None }
    }

    pub fn act(id: impl Into<String>, line: Line<'static>) -> Row {
        Row { line, id: Some(id.into()) }
    }

    pub fn gap() -> Row {
        Row { line: Line::default(), id: None }
    }
}

/// The width of a value's name.
pub const LABEL: usize = 28;

/// `name  value`, the name in `text-3` in a column of `LABEL` (narrower when `w` is), cut to `w`.
pub fn field(name: &str, value: Vec<Span<'static>>, w: usize, t: &Theme) -> Line<'static> {
    let label = LABEL.min(w / 2).max(1);
    let mut spans = vec![Span::styled(text::pad(&text::cut(name, label.saturating_sub(1)), label), t.faint())];
    spans.extend(value);
    cut_line(spans, w)
}

/// A value as text.
pub fn value(s: impl Into<String>, t: &Theme) -> Vec<Span<'static>> {
    vec![Span::styled(s.into(), t.text())]
}

/// A part's heading: bold.
pub fn heading(s: &str, w: usize, t: &Theme) -> Row {
    Row::text(cut_line(vec![Span::styled(s.to_string(), t.strong())], w))
}

/// A sentence wrapped at `w` in `style` (each line a row).
pub fn note(s: &str, w: usize, style: Style) -> Vec<Row> {
    wrap(&[Span::styled(s.to_string(), style)], w, &[], &[]).into_iter().map(Row::text).collect()
}

/// What Hersir answered to the last thing done here: its sentence in `success`, or in `danger` when it refused.
pub fn said(said: &Option<(bool, String)>, w: usize, t: &Theme) -> Vec<Row> {
    match said {
        Some((ok, s)) => note(s, w, if *ok { t.success() } else { t.danger() }),
        None => Vec::new(),
    }
}

/// `Settings` as Hersir has it (`get_settings`): the window's whole object, changed and saved whole (`save_settings`).
pub fn get_settings(source: &dyn Source) -> Result<Value, String> {
    source.call("get_settings", json!({})).map_err(|e| e.0)
}

/// Saves `settings` whole, as the window's Save settings does.
pub fn save_settings(source: &dyn Source, settings: &Value) -> Result<(), String> {
    source.call("save_settings", json!({ "settings": settings })).map(|_| ()).map_err(|e| e.0)
}

/// A question for one value on the bottom line (one question: Enter does it), starting with `now`; `then` gets what
/// was typed and saves it, or says why not.
pub fn ask_text(title: &str, label: &'static str, now: String, then: impl Fn(&str, &Ctx) -> Result<Reply, String> + 'static) -> Reply {
    let q = Question::new("value", label, move |_, _| Ask::Text { default: now.clone(), need: None, editor: false });
    Reply::Form(Box::new(Form::new(
        title.to_string(),
        vec![q],
        "Save",
        "Enter saves · Esc changes nothing",
        Box::new(move |a, ctx| then(a.text("value").trim(), ctx)),
    )))
}

/// A whole number from `min` to `max`, or the sentence why not: "Runs at once is a whole number from 1 to 20."
pub fn whole(typed: &str, name: &str, min: i64, max: i64) -> Result<i64, String> {
    match typed.trim().parse::<i64>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(format!("{name} is a whole number from {min} to {max}.")),
    }
}

/// A question before something that can't be undone (`Form::confirm`): Enter does it, Esc doesn't.
pub fn confirm(question: impl Into<String>, keys: impl Into<String>, then: impl Fn(&Ctx) -> Result<Reply, String> + 'static) -> Reply {
    Reply::Form(Box::new(Form::confirm(question, keys, Box::new(move |_, ctx| then(ctx)))))
}

/// A time as the window's `relTime`: "2h ago"; "never" for none.
pub fn ago(ms: Option<i64>, ctx: &Ctx) -> String {
    match ms {
        Some(ms) => text::ago(ms, ctx.data.now),
        None => "never".into(),
    }
}

/// A section that needs the window: what it is, and that the window has it.
struct Window {
    key: &'static str,
    title: &'static str,
    what: &'static str,
}

impl Part for Window {
    fn key(&self) -> &'static str {
        self.key
    }
    fn title(&self) -> &'static str {
        self.title
    }
    fn load(&mut self, _ctx: &Ctx) {}
    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        let mut rows = note(self.what, w, t.text());
        rows.push(Row::gap());
        rows.extend(note(WINDOW, w, t.text()));
        rows
    }
    fn enter(&mut self, _id: &str, _ctx: &Ctx) -> Reply {
        Reply::Done
    }
    fn hint(&self, _id: Option<&str>) -> String {
        String::new()
    }
}

/// The list's width, with its line.
const LIST: u16 = 24;
/// From this width the list shows beside the section.
const SIDE_BY_SIDE: u16 = 70;

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let parts = all_parts();
    let mut v = Settings { loaded: vec![false; parts.len()], parts, at: 0, inside: false, sel: 0, top: 0, page: 1, listed: Listed::default(), ids: Vec::new(), body: Rect::default(), list: Rect::default(), ticked: Instant::now() };
    if let Some(key) = route.id.as_deref() {
        v.go(key, ctx);
    } else {
        v.ensure(ctx);
    }
    Box::new(v)
}

pub struct Settings {
    parts: Vec<Box<dyn Part>>,
    loaded: Vec<bool>,
    /// The section shown.
    at: usize,
    /// The keys go to the section's rows (else to the list of sections).
    inside: bool,
    /// The chosen row among the section's rows you act on.
    sel: usize,
    top: usize,
    page: usize,
    /// The section's lines as last drawn, and the id of each row you act on.
    listed: Listed,
    ids: Vec<String>,
    body: Rect,
    list: Rect,
    /// When the section shown last ticked (`Part::ticking`).
    ticked: Instant,
}

/// How often a section that changes by itself ticks.
const TICK: Duration = Duration::from_secs(1);

impl Settings {
    /// Loads the section shown, the first time it shows.
    fn ensure(&mut self, ctx: &Ctx) {
        if !self.loaded[self.at] {
            self.parts[self.at].load(ctx);
            self.loaded[self.at] = true;
        }
    }

    /// Shows the section with this key or name, and goes into it.
    fn go(&mut self, key: &str, ctx: &Ctx) -> bool {
        let key = key.trim().to_lowercase();
        let Some(i) = self.parts.iter().position(|p| p.key() == key || p.title().to_lowercase() == key) else { return false };
        self.show(i, ctx);
        self.inside = true;
        true
    }

    fn show(&mut self, i: usize, ctx: &Ctx) {
        if i != self.at {
            self.sel = 0;
            self.top = 0;
        }
        self.at = i;
        self.ensure(ctx);
    }

    fn id(&self) -> Option<String> {
        self.ids.get(self.sel).cloned()
    }

    fn build(&mut self, w: usize, ctx: &Ctx) {
        let rows = self.parts[self.at].rows(w, ctx.theme, ctx);
        let mut l = Listed::default();
        let mut ids = Vec::new();
        for r in rows {
            match r.id {
                Some(id) => {
                    ids.push(id);
                    l.item(r.line);
                }
                None => l.line(r.line),
            }
        }
        self.listed = l;
        self.ids = ids;
        self.sel = self.sel.min(self.ids.len().saturating_sub(1));
    }

    fn section_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let n = self.ids.len();
        let last = n.saturating_sub(1);
        match k.code {
            KeyCode::Esc | KeyCode::Left => {
                self.inside = false;
                return Reply::Done;
            }
            KeyCode::Enter => {
                return match self.id() {
                    Some(id) => self.parts[self.at].enter(&id, ctx),
                    None => Reply::Done,
                };
            }
            _ => {}
        }
        let id = self.id();
        let reply = self.parts[self.at].key_on(id.as_deref(), k, ctx);
        if !matches!(reply, Reply::Ignored) {
            return reply;
        }
        self.sel = match movement(&k) {
            Some(Move::Up) => self.sel.saturating_sub(1),
            Some(Move::Down) => (self.sel + 1).min(last),
            Some(Move::PageUp) => self.sel.saturating_sub(self.page),
            Some(Move::PageDown) => (self.sel + self.page).min(last),
            Some(Move::Top) => 0,
            Some(Move::Bottom) => last,
            Some(Move::Left) => {
                self.inside = false;
                self.sel
            }
            _ => return Reply::Ignored,
        };
        Reply::Done
    }

    fn list_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let last = self.parts.len() - 1;
        if k.code == KeyCode::Enter {
            self.inside = true;
            return Reply::Done;
        }
        let at = match movement(&k) {
            Some(Move::Up) => self.at.saturating_sub(1),
            Some(Move::Down) => (self.at + 1).min(last),
            Some(Move::Top | Move::PageUp) => 0,
            Some(Move::Bottom | Move::PageDown) => last,
            Some(Move::Right) => {
                self.inside = true;
                return Reply::Done;
            }
            _ => return Reply::Ignored,
        };
        self.show(at, ctx);
        Reply::Done
    }

    fn draw_list(&self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let w = area.width.saturating_sub(1) as usize;
        for (i, p) in self.parts.iter().enumerate().take(area.height as usize) {
            let y = area.y + i as u16;
            let style = if i == self.at { if ctx.focused { t.focus() } else { t.strong() } } else { t.text() };
            f.buffer_mut().set_line(area.x, y, &cut_line(vec![Span::raw(" "), Span::styled(p.title(), style)], w), w as u16);
            if i == self.at && !self.inside {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: w as u16, height: 1 }, t.selected(ctx.focused));
            }
        }
        if self.body.x > area.x {
            for y in area.y..area.y + area.height {
                f.buffer_mut().set_string(area.x + area.width - 1, y, "│", t.rule());
            }
        }
    }
}

impl View for Settings {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        for (i, p) in self.parts.iter_mut().enumerate() {
            if self.loaded[i] {
                p.changed(changed, ctx);
            }
        }
    }

    fn command(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        match (name, arg) {
            ("section", Some(key)) => {
                if self.go(key, ctx) {
                    Reply::Done
                } else {
                    Reply::Say(format!("No section {key} in Settings."))
                }
            }
            ("section", None) => Reply::Done,
            _ => Reply::Ignored,
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if self.inside {
            return self.section_key(k, ctx);
        }
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        self.list_key(k, ctx)
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        match m.kind {
            MouseEventKind::ScrollUp if self.inside => self.sel = self.sel.saturating_sub(1),
            MouseEventKind::ScrollDown if self.inside => self.sel = (self.sel + 1).min(self.ids.len().saturating_sub(1)),
            MouseEventKind::Down(MouseButton::Left) => {
                let at = ratatui::layout::Position { x: m.column, y: m.row };
                if self.list.contains(at) {
                    let i = (m.row - self.list.y) as usize;
                    if i < self.parts.len() {
                        self.show(i, ctx);
                        self.inside = false;
                    }
                    return Reply::Done;
                }
                if self.body.contains(at) {
                    match self.listed.item_at(self.body, self.top, m.row) {
                        Some(i) if i == self.sel && self.inside => {
                            let id = self.ids[i].clone();
                            return self.parts[self.at].enter(&id, ctx);
                        }
                        Some(i) => {
                            self.sel = i;
                            self.inside = true;
                        }
                        None => return Reply::Ignored,
                    }
                }
            }
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    /// A second after the last tick while the section shown changes by itself (a pairing's code, a sign-in).
    fn due(&self) -> Option<Instant> {
        self.parts[self.at].ticking().then(|| self.ticked + TICK)
    }

    fn tick(&mut self, ctx: &Ctx) {
        // `tick` also comes after every key: the section ticks at most each second
        if self.parts[self.at].ticking() && self.ticked.elapsed() >= TICK {
            self.ticked = Instant::now();
            self.parts[self.at].tick(ctx);
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 10 || area.height < 3 {
            return;
        }
        let t = ctx.theme;
        let wide = area.width >= SIDE_BY_SIDE;
        let below = Rect { x: area.x, y: area.y + 1, width: area.width, height: area.height - 1 };
        // the section's lines at its width first: the bottom line says what the chosen row's keys do
        let body_w = if wide { below.width - LIST } else if self.inside { below.width } else { 0 };
        if body_w > 3 {
            self.build(body_w.saturating_sub(2) as usize, ctx);
        }
        let hint = if self.inside { self.parts[self.at].hint(self.id().as_deref()) } else { "Enter go into it · Esc back".into() };
        let foot = !hint.is_empty();
        let rows_h = below.height.saturating_sub(foot as u16);
        let (list, body) = if wide {
            (Rect { height: rows_h, width: LIST, ..below }, Rect { x: below.x + LIST, width: below.width - LIST, height: rows_h, ..below })
        } else if self.inside {
            (Rect::default(), Rect { height: rows_h, ..below })
        } else {
            (Rect { height: rows_h, ..below }, Rect::default())
        };
        self.list = list;
        self.body = body;
        if list.width > 0 {
            self.draw_list(f, list, ctx);
        }
        let mut place = String::new();
        if body.width > 3 {
            self.page = body.height.max(1) as usize;
            let selected = if self.inside { self.sel } else { usize::MAX };
            let inner = Ctx { source: ctx.source, data: ctx.data, theme: ctx.theme, focused: ctx.focused && self.inside };
            self.listed.draw(f, body, selected, &mut self.top, &inner);
            place = parts::place(self.top, body.height as usize, self.listed.lines.len());
        }
        // the header: Settings, the section; where it is scrolled to on the right
        let title_style = if ctx.focused { t.focus() } else { t.strong() };
        let mut left = vec![Span::raw(" "), Span::styled("Settings", title_style)];
        if self.inside || wide {
            left.push(Span::styled(format!(" · {}", self.parts[self.at].title()), t.text()));
        }
        let line = parts::row(left, vec![Span::styled(place, t.faint())], area.width as usize);
        f.buffer_mut().set_line(area.x, area.y, &line, area.width);
        if foot {
            let y = below.y + rows_h;
            f.buffer_mut().set_line(area.x, y, &cut_line(vec![Span::raw(" "), Span::styled(hint, t.faint())], area.width as usize), area.width);
        }
    }
}
