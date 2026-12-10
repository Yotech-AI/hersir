//! The command line: `>` opens a prompt on the bottom line, over the status bar, and a list floats above it that narrows
//! as you type. The same prompt and list serve the search (`/`: every open card, Memory's notes, the projects' docs, then
//! the projects and the clients) and every list a command or a key asks you to pick from (`Reply::Ask`: a command's
//! argument; `Reply::Pick`: a project's files). The matching is the fuzzy finder's (`finder`).
//!
//! What you type after `>`: the commands that start with your words, each with its description; once a command's words
//! and a space are typed, the items of its argument (`>card ` lists cards). The longest command whose words match wins,
//! and what follows is its argument (`>board show GFW`). Words that are no command search as `/` does. ↑ ↓ choose, Tab
//! completes the chosen row, Enter runs it (with nothing typed too), Esc closes and changes nothing, Backspace on an
//! empty prompt closes it, a click runs a row. ↑ on an empty prompt's first row brings back the commands you ran (this
//! session only). While it is open every character is text.
//!
//! From 120 columns a list can show a preview beside it: a card's column, assignee and first lines; a file's first lines.
use crate::app::Data;
use crate::commands::{self, Command};
use crate::finder::{Finder, Item};
use crate::keys::Move;
use crate::markdown;
use crate::text::{self, cut_line};
use crate::source::{Commands, Source};
use crate::theme::Theme;
use crate::views::{About, Ctx, Reply};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear};
use std::path::PathBuf;
use std::time::Duration;

/// From this many columns, a list shows its preview beside it.
pub const PREVIEW_FROM: u16 = 120;
/// How long matching may take between two draws.
pub const WORK: Duration = Duration::from_millis(8);
/// The list's most rows.
const MOST_ROWS: u16 = 20;
/// The list's least rows beside a preview.
const PREVIEW_ROWS: usize = 10;

/// What shows beside a list from 120 columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    None,
    /// The selected card: its column, assignee and the first lines of its description.
    Cards,
    /// The selected file's first lines, in this folder.
    Files(PathBuf),
}

/// A list to pick from (a project's files): its title, the prompt before what you type, the finder, what picking an
/// item does, and the item to select first.
pub struct Pick {
    pub title: String,
    pub prompt: String,
    pub finder: Finder,
    pub then: Box<dyn Fn(&Item) -> Reply>,
    pub preview: Preview,
    pub at: Option<String>,
}

/// What the command line is for.
enum Mode {
    /// `>`: the commands; words that are no command search the cards.
    Command,
    /// `/`: the open cards.
    Search,
    /// A list to pick from.
    Pick { title: String, prompt: String, then: Box<dyn Fn(&Item) -> Reply>, preview: Preview },
    /// A list to choose from for a part that asks (`form`): Enter gives the item (`Out::Chosen`).
    Choose { title: String, prompt: String, preview: Preview },
}

/// What the finder lists now: it is made again only when this changes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Lists {
    Cards,
    Arg(&'static str),
    Pick,
}

/// What a key or a click did.
pub enum Out {
    Stay,
    Close,
    /// Run this command with this argument (an item's id); the line goes in the history.
    Run(&'static Command, Option<String>, String),
    /// What a picked item does (open a card, hand a file to the editor), and the line for the history (None: none).
    Reply(Reply, Option<String>),
    /// A sentence for the status line (an unknown command); the command line closes so it shows.
    Say(String),
    /// The item chosen in a list to choose from (`CmdLine::choose`).
    Chosen(Item),
}

pub struct CmdLine {
    mode: Mode,
    /// What is typed: after `>` or `/`, or after a pick's prompt.
    pub text: String,
    finder: Option<(Lists, Finder)>,
    /// The commands that start with what is typed, above the finder's rows.
    commands: Vec<&'static Command>,
    /// The command whose words and a space are typed, and what follows them.
    chosen: Option<(&'static Command, String)>,
    selected: usize,
    /// A key moved the selection: Enter takes it rather than an item whose key was typed exactly.
    moved: bool,
    top: usize,
    /// Select this item once the finder has it (the team or project shown, for `t` and `p`).
    at: Option<String>,
    /// The history entry shown (↑ on an empty prompt's first row), counted from the newest.
    recall: Option<usize>,
    /// Where the rows were drawn, and the whole box with its prompt line, for the mouse.
    rows_at: Rect,
    box_at: Rect,
    /// The selected file's first lines (it is read once).
    peeked: Option<(String, Vec<String>)>,
    /// The selected card's description, when the list's copy has none (read once per card).
    described: Option<(String, String)>,
    /// What the keys do, under the list; such a list also shows the chosen row in full under its rows when a row is
    /// wider than the list (`CmdLine::keys`).
    keys: Option<&'static str>,
}

/// The lines under a list's rows for the chosen row in full.
const FULL_ROWS: u16 = 3;

impl CmdLine {
    /// `>`, with this text typed after it (`card ` to ask for a card), selecting `at` once listed.
    pub fn command(text: &str, at: Option<String>, ctx: &Ctx, about: &About) -> CmdLine {
        let mut c = CmdLine::make(Mode::Command, None, at);
        c.text = text.to_string();
        c.update(ctx, about);
        c
    }

    /// `/`: the fuzzy finder over every open card.
    pub fn search(ctx: &Ctx, about: &About) -> CmdLine {
        let mut c = CmdLine::make(Mode::Search, None, None);
        c.update(ctx, about);
        c
    }

    /// A list to pick from.
    pub fn pick(pick: Pick, ctx: &Ctx, about: &About) -> CmdLine {
        let Pick { title, prompt, finder, then, preview, at } = pick;
        let mut c = CmdLine::make(Mode::Pick { title, prompt, then, preview }, Some((Lists::Pick, finder)), at);
        c.update(ctx, about);
        c
    }

    /// A list to choose from, for a part that asks (`form`): Enter or a click gives the chosen item (`Out::Chosen`).
    pub fn choose(title: String, prompt: String, finder: Finder, preview: Preview, at: Option<String>, ctx: &Ctx, about: &About) -> CmdLine {
        let mut c = CmdLine::make(Mode::Choose { title, prompt, preview }, Some((Lists::Pick, finder)), at);
        c.update(ctx, about);
        c
    }

    fn make(mode: Mode, finder: Option<(Lists, Finder)>, at: Option<String>) -> CmdLine {
        CmdLine {
            mode,
            text: String::new(),
            finder,
            commands: Vec::new(),
            chosen: None,
            selected: 0,
            moved: false,
            top: 0,
            at,
            recall: None,
            rows_at: Rect::default(),
            box_at: Rect::default(),
            peeked: None,
            described: None,
            keys: None,
        }
    }

    /// Says what its keys do under the list, and shows the chosen row in full there when a row is wider than the list.
    pub fn keys(mut self, keys: &'static str) -> CmdLine {
        self.keys = Some(keys);
        self
    }

    /// The first row shown, to come back to the same place in a list made anew (`scrolled`).
    pub fn top(&self) -> usize {
        self.top
    }

    /// Starts with this row as the first shown (the draw keeps the chosen one in sight).
    pub fn scrolled(mut self, top: usize) -> CmdLine {
        self.top = top;
        self
    }

    /// A list to choose from gets new items, matched against what is typed (`New client: <what you typed>` after the
    /// clients, GA-414); the first row is chosen.
    pub fn refill(&mut self, finder: Finder) {
        self.finder = Some((Lists::Pick, finder));
        if let Some((_, f)) = &mut self.finder {
            f.set_query(&self.text);
        }
        self.selected = 0;
        self.top = 0;
        self.moved = false;
        self.work(Some(WORK));
    }

    /// A new title for a list to choose from (what Hersir said when making an item failed).
    pub fn retitle(&mut self, new: String) {
        if let Mode::Pick { title, .. } | Mode::Choose { title, .. } = &mut self.mode {
            *title = new;
        }
    }

    /// It still matches, or items still come in.
    pub fn busy(&self) -> bool {
        self.finder.as_ref().is_some_and(|(_, f)| f.busy())
    }

    /// Matches for at most `budget`; whether that changed what shows.
    pub fn work(&mut self, budget: Option<Duration>) -> bool {
        let Some((_, f)) = &mut self.finder else { return false };
        let before = f.count();
        let was_busy = f.busy();
        f.work(budget);
        let changed = before != f.count() || was_busy != f.busy();
        self.select_at();
        changed
    }

    /// Selects the item asked for (`at`) once the finder has matched it.
    fn select_at(&mut self) {
        let Some(id) = &self.at else { return };
        let Some((_, f)) = &self.finder else { return };
        if let Some(row) = f.row_of(id) {
            self.selected = self.commands.len() + row;
            self.at = None;
        } else if !f.busy() {
            self.at = None;
        }
    }

    /// The rows: the commands, then the finder's matches.
    fn rows(&self) -> usize {
        self.commands.len() + self.finder.as_ref().map(|(_, f)| f.count().0).unwrap_or(0)
    }

    /// What the text says now: the commands that start with it, the command chosen and the finder's list and query.
    fn update(&mut self, ctx: &Ctx, about: &About) {
        self.selected = 0;
        self.top = 0;
        self.moved = false;
        self.peeked = None;
        let lists = match &self.mode {
            Mode::Search => Some((Lists::Cards, self.text.trim().to_string())),
            Mode::Pick { .. } | Mode::Choose { .. } => Some((Lists::Pick, self.text.clone())),
            Mode::Command => {
                let (commands, chosen) = read(&self.text);
                self.commands = commands;
                self.chosen = chosen;
                match &self.chosen {
                    // a free argument is typed text: no list
                    Some((c, _)) if c.arg.is_some_and(|a| a.free) => None,
                    Some((c, arg)) if c.arg.is_some() => Some((Lists::Arg(c.words), arg.clone())),
                    Some(_) => None,
                    None if self.commands.is_empty() && !self.text.trim().is_empty() => Some((Lists::Cards, self.text.trim().to_string())),
                    None => None,
                }
            }
        };
        match lists {
            None => self.finder = None,
            Some((lists, query)) => {
                if self.finder.as_ref().is_none_or(|(l, _)| *l != lists) {
                    let finder = match &lists {
                        Lists::Cards => commands::search(ctx),
                        Lists::Arg(words) => Finder::new(commands::named(words).and_then(|c| c.arg).map(|a| (a.items)(ctx, about)).unwrap_or_default()),
                        Lists::Pick => Finder::new(Vec::new()),
                    };
                    self.finder = Some((lists, finder));
                }
                if let Some((_, f)) = &mut self.finder {
                    f.set_query(&query);
                }
                self.work(Some(WORK));
            }
        }
    }

    pub fn key(&mut self, k: KeyEvent, ctx: &Ctx, about: &About, history: &[String]) -> Out {
        if k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return Out::Stay;
        }
        let rows = self.rows();
        match k.code {
            KeyCode::Esc => return Out::Close,
            KeyCode::Enter => return self.enter(ctx),
            KeyCode::Tab => {
                self.complete(ctx, about);
                return Out::Stay;
            }
            KeyCode::Backspace => {
                if self.text.is_empty() {
                    return Out::Close;
                }
                self.text.pop();
                self.recall = None;
                self.update(ctx, about);
            }
            // ↑ brings back a past command from the first row of an empty prompt (or while one is shown); elsewhere it
            // chooses the row above
            KeyCode::Up
                if matches!(self.mode, Mode::Command)
                    && (self.recall.is_some() || (self.text.is_empty() && self.selected == 0 && !history.is_empty())) =>
            {
                let back = self.recall.map(|r| r + 1).unwrap_or(0);
                if back < history.len() {
                    self.recall = Some(back);
                    self.text = history[history.len() - 1 - back].clone();
                    self.update(ctx, about);
                }
            }
            KeyCode::Down if self.recall.is_some() => {
                let back = self.recall.unwrap_or(0);
                if back == 0 {
                    self.recall = None;
                    self.text.clear();
                } else {
                    self.recall = Some(back - 1);
                    self.text = history[history.len() - back].clone();
                }
                self.update(ctx, about);
            }
            KeyCode::Up => self.step(Move::Up, rows),
            KeyCode::Down => self.step(Move::Down, rows),
            KeyCode::PageUp => self.step(Move::PageUp, rows),
            KeyCode::PageDown => self.step(Move::PageDown, rows),
            KeyCode::Home => self.step(Move::Top, rows),
            KeyCode::End => self.step(Move::Bottom, rows),
            // a question (y or n): an answer's key chooses it (Enter does it), other characters do nothing
            KeyCode::Char(c) if self.finder.as_ref().is_some_and(|(_, f)| f.is_answers()) => {
                if let Some((_, f)) = &self.finder
                    && let Some(row) = f.answer(c).and_then(|answer| f.row_of(&answer.id))
                {
                    self.selected = self.commands.len() + row;
                    self.moved = true;
                }
            }
            KeyCode::Char(c) => {
                self.text.push(c);
                self.recall = None;
                self.update(ctx, about);
            }
            _ => {}
        }
        Out::Stay
    }

    fn step(&mut self, m: Move, rows: usize) {
        let page = (self.rows_at.height as usize).max(1);
        let last = rows.saturating_sub(1);
        self.selected = match m {
            Move::Up => self.selected.saturating_sub(1),
            Move::Down => (self.selected + 1).min(last),
            Move::PageUp => self.selected.saturating_sub(page),
            Move::PageDown => (self.selected + page).min(last),
            Move::Top => 0,
            Move::Bottom => last,
            Move::Left | Move::Right => self.selected,
        };
        self.moved = true;
        self.peeked = None;
    }

    /// The finder's item at a row (after the commands).
    fn item_at(&self, row: usize) -> Option<&Item> {
        let (_, f) = self.finder.as_ref()?;
        f.hit(row.checked_sub(self.commands.len())?)
    }

    /// Tab: the chosen row's words in the prompt (a command, with a space when it takes something; an item's key after
    /// its command).
    fn complete(&mut self, ctx: &Ctx, about: &About) {
        let text = if let Some(c) = self.commands.get(self.selected) {
            let more = c.arg.is_some() || commands::all().any(|o| o.words.starts_with(&format!("{} ", c.words)));
            Some(if more { format!("{} ", c.words) } else { c.words.to_string() })
        } else if let Some(item) = self.item_at(self.selected) {
            Some(match (&self.mode, &self.chosen) {
                (Mode::Command, Some((c, _))) => format!("{} {}", c.words, item.key),
                (Mode::Command, None) => format!("card {}", item.key),
                _ => item.key.clone(),
            })
        } else {
            None
        };
        if let Some(text) = text {
            self.text = text;
            self.recall = None;
            self.update(ctx, about);
        }
    }

    /// Enter: runs the chosen row (a command, its argument, a card found), or says the command is unknown.
    fn enter(&mut self, _ctx: &Ctx) -> Out {
        let item = self.item_at(self.selected).cloned();
        match &self.mode {
            Mode::Search => match item {
                Some(it) => Out::Reply(Reply::Open(commands::found_route(&it.id)), None),
                None => Out::Stay,
            },
            Mode::Pick { then, .. } => match item {
                Some(it) => Out::Reply(then(&it), None),
                None => Out::Stay,
            },
            Mode::Choose { .. } => match item {
                Some(it) => Out::Chosen(it),
                None => Out::Stay,
            },
            Mode::Command => {
                let line = self.text.trim().to_string();
                // with nothing typed every command is listed: the chosen one runs too
                if let Some(c) = self.commands.get(self.selected) {
                    return Out::Run(c, None, c.words.to_string());
                }
                if let Some((c, arg)) = &self.chosen {
                    let typed = arg.trim();
                    if c.arg.is_some_and(|a| a.free) {
                        let line = if typed.is_empty() { c.words.to_string() } else { format!("{} {typed}", c.words) };
                        return Out::Run(c, (!typed.is_empty()).then(|| typed.to_string()), line);
                    }
                    let exact = if self.moved { None } else { self.finder.as_ref().and_then(|(_, f)| f.exactly(typed)).cloned() };
                    return match exact.or(item) {
                        Some(it) => Out::Run(c, Some(it.id.clone()), format!("{} {}", c.words, it.key)),
                        None if typed.is_empty() => Out::Run(c, None, c.words.to_string()),
                        None => Out::Say(format!("No {} {typed}.", c.arg.map(|a| a.title.to_lowercase()).unwrap_or_else(|| "such".into()))),
                    };
                }
                match item {
                    Some(it) => Out::Reply(Reply::Open(commands::found_route(&it.id)), Some(line)),
                    None if line.is_empty() => Out::Close,
                    None => {
                        let word = line.split_whitespace().next().unwrap_or("");
                        Out::Say(format!("No command >{word}. Type > to see them."))
                    }
                }
            }
        }
    }

    /// A click on a row runs it; a click outside the list closes it; the wheel moves the selection.
    pub fn mouse(&mut self, m: &MouseEvent, ctx: &Ctx) -> Out {
        let at = Position { x: m.column, y: m.row };
        let rows = self.rows();
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if !self.rows_at.contains(at) {
                    // the box (its border, the preview) and the prompt's line keep it open
                    return if self.box_at.contains(at) { Out::Stay } else { Out::Close };
                }
                let row = self.top + (m.row - self.rows_at.y) as usize;
                if row >= rows {
                    return Out::Stay;
                }
                self.selected = row;
                self.moved = true;
                self.enter(ctx)
            }
            MouseEventKind::ScrollUp => {
                self.step(Move::Up, rows);
                Out::Stay
            }
            MouseEventKind::ScrollDown => {
                self.step(Move::Down, rows);
                Out::Stay
            }
            _ => Out::Stay,
        }
    }

    /// Draws the prompt on `area`'s bottom line and the list above it.
    pub fn draw(&mut self, f: &mut Frame, area: Rect, data: &Data, source: &dyn Source, t: &Theme) {
        if area.height < 2 || area.width < 8 {
            self.rows_at = Rect::default();
            return;
        }
        let y = area.y + area.height - 1;
        self.draw_prompt(f, Rect { y, height: 1, ..area }, t);
        self.box_at = Rect { y, height: 1, ..area };

        // a preview beside the list from 120 columns, when the list has one and an item is selected
        let preview = self.preview().filter(|p| *p != Preview::None && area.width >= PREVIEW_FROM)
            .and_then(|p| self.item_at(self.selected).map(|it| (p, it.id.clone())));
        // the list: as many rows as there are (at least one, for "Nothing matches"; ten beside a preview), at most two
        // thirds of the screen
        let rows = self.rows();
        // a free argument being typed: only the prompt
        if rows == 0 && self.finder.is_none() {
            self.rows_at = Rect::default();
            return;
        }
        let room = (area.height - 1).min(((area.height - 1) * 2 / 3).max(3)).min(MOST_ROWS + 2);
        let least = if preview.is_some() { PREVIEW_ROWS } else { 1 };
        // the chosen row in full under the rows, when one is wider than the list
        let full = match &self.finder {
            Some((_, finder)) if self.keys.is_some() && room >= FULL_ROWS + 5 && finder.widest() + 2 > area.width.saturating_sub(2) as usize => FULL_ROWS,
            _ => 0,
        };
        let h = (rows.max(least) as u16 + 2 + full).min(room);
        if h < 3 {
            self.rows_at = Rect::default();
            return;
        }
        let rect = Rect { x: area.x, y: y - h, width: area.width, height: h };
        self.box_at = Rect { height: h + 1, ..rect };
        f.render_widget(Clear, rect);
        let mut title = vec![Span::styled(format!(" {} ", self.title()), t.strong())];
        // how many of them match; with its keys under it (a setup's question), only once something is typed
        if let Some((_, finder)) = &self.finder && (self.keys.is_none() || !self.text.is_empty()) {
            let (n, of) = finder.count();
            let more = if finder.filling() { "…" } else { "" };
            title.push(Span::styled(format!("{n} of {of}{more} "), t.faint()));
        }
        let mut block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float()).title(Line::from(title));
        if let Some(keys) = self.keys {
            block = block.title_bottom(Line::from(Span::styled(format!(" {keys} "), t.faint())));
        }
        let mut inner = block.inner(rect);
        f.render_widget(block, rect);
        if full > 0 {
            inner.height -= full;
            let wide = inner.width as usize;
            let said = match self.item_at(self.selected).map(|it| (text::width(&it.text) + 1, it)) {
                // its name shows in its row: what follows it is cut
                Some((name, it)) if name <= wide && name + text::width(&it.extra) > wide => it.extra.clone(),
                Some((name, it)) if name > wide => format!("{} {}", it.text, it.extra),
                _ => String::new(),
            };
            let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
            let said = text::wrap(&[Span::styled(said, t.dim())], inner.width.saturating_sub(2) as usize, &[], &[]);
            for (i, line) in said.into_iter().take(full as usize - 1).enumerate() {
                f.buffer_mut().set_line(inner.x + 1, inner.y + inner.height + 1 + i as u16, &line, inner.width.saturating_sub(2));
            }
        }

        let list_w = if preview.is_some() { inner.width * 11 / 20 } else { inner.width };
        let list = Rect { width: list_w, ..inner };
        self.rows_at = list;

        let shown = list.height as usize;
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + shown {
            self.top = self.selected + 1 - shown;
        }
        self.top = self.top.min(rows.saturating_sub(shown));
        if rows == 0 {
            let empty = if self.finder.as_ref().is_some_and(|(_, f)| f.busy()) { " Finding…" } else { " Nothing matches." };
            f.buffer_mut().set_string(list.x, list.y, text::cut(empty, list.width as usize), t.faint());
        }
        let usage_w = self.commands.iter().map(|c| text::width(&c.usage())).max().unwrap_or(0) + 3;
        let w = list.width as usize;
        for (i, row) in (self.top..rows).take(shown).enumerate() {
            let sel = row == self.selected;
            let line = if let Some(c) = self.commands.get(row) {
                let base = if sel { t.text().patch(t.selected(true)) } else { t.text() };
                let what = if sel { t.faint().patch(t.selected(true)) } else { t.faint() };
                let mut line = cut_line(vec![Span::styled(format!(" {}", text::pad(&c.usage(), usage_w)), base), Span::styled(c.what.to_string(), what)], w);
                let used = text::spans_width(&line.spans);
                if sel && used < w {
                    line.spans.push(Span::styled(" ".repeat(w - used), t.selected(true)));
                }
                line
            } else if let Some((_, finder)) = &mut self.finder {
                finder.line(row - self.commands.len(), w, sel, t)
            } else {
                Line::default()
            };
            f.buffer_mut().set_line(list.x, list.y + i as u16, &line, list.width);
        }

        if let Some((p, id)) = preview {
            let x = list.x + list.width;
            for yy in inner.y..inner.y + inner.height {
                f.buffer_mut().set_string(x, yy, "│", t.rule());
            }
            let pane = Rect { x: x + 2, y: inner.y, width: (inner.x + inner.width).saturating_sub(x + 3), height: inner.height };
            let lines = self.preview_lines(&p, &id, pane.width as usize, data, source, t);
            for (i, l) in lines.into_iter().take(pane.height as usize).enumerate() {
                f.buffer_mut().set_line(pane.x, pane.y + i as u16, &l, pane.width);
            }
        }
    }

    /// The prompt: `>` (or `/`, or a pick's prompt), what is typed (its end when it is longer than the line) and the
    /// cursor.
    fn draw_prompt(&self, f: &mut Frame, line: Rect, t: &Theme) {
        f.buffer_mut().set_style(line, t.base());
        f.buffer_mut().set_string(line.x, line.y, " ".repeat(line.width as usize), t.base());
        let mark = match &self.mode {
            Mode::Command => ">".to_string(),
            Mode::Search => "/".to_string(),
            Mode::Pick { prompt, .. } | Mode::Choose { prompt, .. } => prompt.clone(),
        };
        let room = (line.width as usize).saturating_sub(text::width(&mark) + 2);
        let mut typed = self.text.clone();
        while text::width(&typed) > room && !typed.is_empty() {
            typed.remove(0);
        }
        let spans = vec![Span::raw(" "), Span::styled(mark, t.dim()), Span::styled(typed, t.text())];
        let x = line.x + text::spans_width(&spans) as u16;
        f.buffer_mut().set_line(line.x, line.y, &cut_line(spans, line.width as usize), line.width);
        if x < line.x + line.width {
            f.set_cursor_position((x, line.y));
        }
    }

    /// The list's title: what it lists.
    fn title(&self) -> String {
        match (&self.mode, &self.chosen, &self.finder) {
            (Mode::Search, _, _) => "Search".into(),
            (Mode::Pick { title, .. } | Mode::Choose { title, .. }, _, _) => title.clone(),
            (Mode::Command, Some((c, _)), Some(_)) => c.arg.map(|a| a.title).unwrap_or("Commands").into(),
            (Mode::Command, None, Some(_)) => "Search".into(),
            _ => "Commands".into(),
        }
    }

    fn preview(&self) -> Option<Preview> {
        match (&self.mode, &self.chosen, &self.finder) {
            (Mode::Search, _, _) | (Mode::Command, None, Some(_)) => Some(Preview::Cards),
            (Mode::Pick { preview, .. } | Mode::Choose { preview, .. }, _, _) => Some(preview.clone()),
            (Mode::Command, Some((c, _)), Some(_)) => c.arg.map(|a| a.preview.clone()),
            _ => None,
        }
    }

    /// A card's column, assignee and first lines; a file's first lines.
    fn preview_lines(&mut self, p: &Preview, id: &str, w: usize, data: &Data, source: &dyn Source, t: &Theme) -> Vec<Line<'static>> {
        match p {
            Preview::None => Vec::new(),
            Preview::Cards => {
                let Some(task) = data.tasks.iter().find(|x| x.id == id) else { return Vec::new() };
                let mut out = text::wrap(&[Span::styled(task.title.clone(), t.strong())], w, &[], &[]);
                out.push(Line::default());
                let prop = |name: &str, value: String| cut_line(vec![Span::styled(text::pad(name, 10), t.faint()), Span::styled(value, t.text())], w);
                out.push(prop("Column", task.state_name.clone()));
                out.push(prop("Assignee", task.assignee_name.clone().unwrap_or_else(|| "Nobody".into())));
                out.push(Line::default());
                let mut description = task.description_md.clone();
                if description.trim().is_empty() {
                    if self.described.as_ref().is_none_or(|(at, _)| at != id) {
                        let read = source.get_task(id).map(|t| t.description_md).unwrap_or_default();
                        self.described = Some((id.to_string(), read));
                    }
                    description = self.described.as_ref().map(|(_, d)| d.clone()).unwrap_or_default();
                }
                if description.trim().is_empty() {
                    out.push(Line::from(Span::styled("No description.", t.faint())));
                } else {
                    out.extend(markdown::render(&description, w, 0, t));
                }
                out
            }
            Preview::Files(dir) => {
                if self.peeked.as_ref().is_none_or(|(at, _)| at != id) {
                    self.peeked = Some((id.to_string(), peek(&dir.join(id))));
                }
                let lines = self.peeked.as_ref().map(|(_, l)| l.clone()).unwrap_or_default();
                lines.into_iter().map(|l| Line::from(Span::styled(text::cut(&l, w), t.dim()))).collect()
            }
        }
    }
}

/// A file's first lines (tabs as four spaces), or why it shows none.
fn peek(path: &std::path::Path) -> Vec<String> {
    use std::io::Read;
    if !crate::handoff::is_text(path, None) {
        return vec!["Not text.".into()];
    }
    let Ok(file) = std::fs::File::open(path) else { return vec!["Couldn't read it.".into()] };
    let mut head = Vec::new();
    let _ = file.take(16 * 1024).read_to_end(&mut head);
    String::from_utf8_lossy(&head).lines().take(200).map(|l| l.replace('\t', "    ")).collect()
}

/// What `>` text says: the commands that start with it (the exact one first), and the command chosen (the longest
/// whose words are typed with a space or more after them) with what follows its words.
fn read(text: &str) -> (Vec<&'static Command>, Option<(&'static Command, String)>) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let spaced = text.ends_with(char::is_whitespace);
    let mut typed = words.join(" ").to_lowercase();
    if spaced && !words.is_empty() {
        typed.push(' ');
    }
    let mut chosen: Option<(&'static Command, String)> = None;
    for c in commands::all() {
        let cw: Vec<&str> = c.words.split(' ').collect();
        let n = cw.len();
        let whole = words.len() >= n && words[..n].iter().zip(&cw).all(|(a, b)| a.eq_ignore_ascii_case(b));
        if !whole || !(words.len() > n || spaced) || (c.arg.is_none() && words.len() > n) {
            continue;
        }
        if chosen.as_ref().is_none_or(|(o, _)| o.words.split(' ').count() < n) {
            chosen = Some((c, after_words(text, n)));
        }
    }
    let mut listed: Vec<&'static Command> = commands::all()
        .filter(|c| c.words.starts_with(&typed) && chosen.as_ref().is_none_or(|(o, _)| o.words != c.words))
        .collect();
    // the exact one first, else in their order
    listed.sort_by_key(|c| c.words != typed.trim_end());
    (listed, chosen)
}

/// `text` after its first `n` words, without the spaces before it.
fn after_words(text: &str, n: usize) -> String {
    let mut rest = text.trim_start();
    for _ in 0..n {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        rest = rest[end..].trim_start();
    }
    rest.to_string()
}
