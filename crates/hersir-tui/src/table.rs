//! What the lists (Projects, Clients, Agents, People, Labels) and the pages of one (a project, a client, an agent, a
//! team's columns) share (GA-414): lines to scroll, some of them rows to select (`Rows`), and a list's columns that fit
//! the width (`Col`, `fit`).
//!
//! - **Rows:** ↑ ↓ (k j) the row above or below, PgUp PgDn a page, g G (Home End) the first or last; the selected row
//!   stays in sight and has the `selected` fill. A click selects a row, a click on the selected one opens it; the wheel
//!   moves the selection (or scrolls).
//! - **A page** (`Rows::page`: a project's, a client's, an agent's) opens at its top with nothing selected: ↓ selects
//!   the first row in sight (else scrolls a line), ↑ above the first row lets go of it and scrolls up, PgUp PgDn scroll
//!   a page and select the first row in sight, g G go to the top or the end. Its text reads between its rows.
//! - **Columns:** each has its natural width (its title's or its widest cell's); the one that `grows` takes what is
//!   left; when they don't fit, the columns with the lowest `keep` go first.
use crate::keys::{Move, movement};
use crate::text::{self, cut_line};
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// A line, and the id of the row it is (None: a heading, a value, text).
pub type Shown = (Line<'static>, Option<String>);

/// What a key or a click did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Not a key of the rows'.
    Ignored,
    /// The selection or the scroll moved.
    Moved,
    /// Enter, or a click on the selected row: open this row.
    Open(String),
}

/// The selection and the scroll of a list or a page.
#[derive(Debug, Clone, Default)]
pub struct Rows {
    /// The selected row's id.
    pub selected: Option<String>,
    /// The first line in sight.
    pub top: usize,
    /// The rows' ids in order (from the last draw, or `set_order`): what the keys move through.
    order: Vec<String>,
    /// A key moved the selection: the next draw brings it in sight.
    follow: bool,
    /// The lines and the height at the last draw.
    lines: usize,
    height: usize,
    /// Where each row in sight was drawn, for the mouse.
    drawn: Vec<(Rect, String)>,
    /// A page: nothing selected at first, and text to scroll through between its rows.
    page: bool,
    /// Each row's line, at the last draw (a page's keys need them).
    at_line: Vec<(usize, String)>,
    /// The lines above and below what is in sight, at the last draw.
    above: usize,
    below: usize,
}

impl Rows {
    /// A page's rows: it opens at its top, nothing selected.
    pub fn page() -> Rows {
        Rows { page: true, ..Rows::default() }
    }

    /// The rows' ids in order, as loaded (so the keys work before the first draw); the selection stays on its row, else
    /// the first (on a page: none).
    pub fn set_order(&mut self, ids: Vec<String>) {
        self.order = ids;
        if self.selected.as_ref().is_none_or(|s| !self.order.contains(s)) {
            self.selected = if self.page { None } else { self.order.first().cloned() };
        }
    }

    /// A page's key: see the module's notes.
    fn page_step(&mut self, m: Move) {
        let page = self.height.max(2) - 1;
        let last = self.lines.saturating_sub(self.height);
        let in_sight = |top: usize, rows: &[(usize, String)], h: usize| rows.iter().find(|(l, _)| *l >= top && *l < top + h).map(|(_, id)| id.clone());
        let at = self.selected.as_ref().and_then(|s| self.order.iter().position(|x| x == s));
        match (m, at) {
            (Move::Down, None) => match in_sight(self.top, &self.at_line, self.height) {
                Some(id) => {
                    self.selected = Some(id);
                    self.follow = true;
                }
                None => self.top = (self.top + 1).min(last),
            },
            (Move::Up, None) => self.top = self.top.saturating_sub(1),
            (Move::Down, Some(i)) if i + 1 < self.order.len() => {
                self.selected = Some(self.order[i + 1].clone());
                self.follow = true;
            }
            (Move::Down, Some(_)) => self.top = (self.top + 1).min(last),
            (Move::Up, Some(i)) if i > 0 => {
                self.selected = Some(self.order[i - 1].clone());
                self.follow = true;
            }
            (Move::Up, Some(_)) => {
                self.selected = None;
                self.top = self.top.saturating_sub(1);
            }
            (Move::PageDown | Move::PageUp, _) => {
                self.top = if m == Move::PageDown { (self.top + page).min(last) } else { self.top.saturating_sub(page) };
                self.selected = in_sight(self.top, &self.at_line, self.height);
            }
            (Move::Top, _) => {
                self.top = 0;
                self.selected = None;
            }
            (Move::Bottom, _) => {
                self.top = last;
                self.selected = None;
            }
            _ => {}
        }
    }

    /// Selects the row with this id (when it is one).
    pub fn select(&mut self, id: &str) {
        if self.order.iter().any(|x| x == id) {
            self.selected = Some(id.to_string());
            self.follow = true;
        }
    }

    pub fn key(&mut self, k: &KeyEvent) -> Out {
        if k.code == KeyCode::Enter {
            return match &self.selected {
                Some(id) if self.order.contains(id) => Out::Open(id.clone()),
                _ => Out::Ignored,
            };
        }
        match movement(k) {
            Some(m @ (Move::Up | Move::Down | Move::PageUp | Move::PageDown | Move::Top | Move::Bottom)) => {
                self.step(m);
                Out::Moved
            }
            _ => Out::Ignored,
        }
    }

    fn step(&mut self, m: Move) {
        if self.page {
            return self.page_step(m);
        }
        let page = self.height.max(2) - 1;
        if self.order.is_empty() {
            let last = self.lines.saturating_sub(self.height);
            self.top = match m {
                Move::Up => self.top.saturating_sub(1),
                Move::Down => (self.top + 1).min(last),
                Move::PageUp => self.top.saturating_sub(page),
                Move::PageDown => (self.top + page).min(last),
                Move::Top => 0,
                Move::Bottom => last,
                _ => self.top,
            };
            return;
        }
        let at = self.selected.as_ref().and_then(|s| self.order.iter().position(|x| x == s)).unwrap_or(0);
        let last = self.order.len() - 1;
        let to = match m {
            Move::Up => at.saturating_sub(1),
            Move::Down => (at + 1).min(last),
            Move::PageUp => at.saturating_sub(page),
            Move::PageDown => (at + page).min(last),
            Move::Top => 0,
            Move::Bottom => last,
            _ => at,
        };
        // at the first row, ↑ shows the lines above it (a page's heading)
        if to == 0 && matches!(m, Move::Up | Move::Top | Move::PageUp) {
            self.top = 0;
        }
        self.selected = Some(self.order[to].clone());
        self.follow = true;
    }

    /// A click selects a row (on the selected one: opens it); the wheel moves the selection, or scrolls.
    pub fn mouse(&mut self, m: &MouseEvent) -> Out {
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let Some((_, id)) = self.drawn.iter().find(|(r, _)| m.row >= r.y && m.row < r.y + r.height && m.column >= r.x && m.column < r.x + r.width) else {
                    return Out::Ignored;
                };
                if self.selected.as_ref() == Some(id) {
                    return Out::Open(id.clone());
                }
                self.selected = Some(id.clone());
                Out::Moved
            }
            MouseEventKind::ScrollUp => {
                self.step(Move::Up);
                Out::Moved
            }
            MouseEventKind::ScrollDown => {
                self.step(Move::Down);
                Out::Moved
            }
            _ => Out::Ignored,
        }
    }

    /// Draws the lines in `area` from the line in sight at the top, the selected row in sight (after a key moved it) and
    /// on the `selected` fill. What is out of sight is `more`, for the header.
    pub fn draw(&mut self, f: &mut Frame, area: Rect, lines: Vec<Shown>, focused: bool, t: &Theme) {
        self.drawn.clear();
        self.set_order(lines.iter().filter_map(|(_, id)| id.clone()).collect());
        self.at_line = lines.iter().enumerate().filter_map(|(i, (_, id))| id.clone().map(|id| (i, id))).collect();
        self.lines = lines.len();
        self.height = area.height as usize;
        if area.height == 0 || area.width == 0 {
            return;
        }
        let h = self.height;
        let at = self.selected.as_ref().and_then(|s| lines.iter().position(|(_, id)| id.as_ref() == Some(s)));
        // on a page, a selected row that scrolled out of sight lets go
        if self.page && !self.follow && at.is_some_and(|at| at < self.top || at >= self.top + h) {
            self.selected = None;
        }
        let at = if self.page && self.selected.is_none() { None } else { at };
        if let Some(at) = at
            && (self.follow || at < self.top || at >= self.top + h)
            && (self.follow || self.top > 0 || at >= h)
        {
            if at < self.top {
                self.top = at;
            } else if at >= self.top + h {
                self.top = at + 1 - h;
            }
        }
        self.follow = false;
        self.top = self.top.min(lines.len().saturating_sub(h));
        self.above = self.top;
        self.below = lines.len().saturating_sub(self.top + h);
        for (i, (line, id)) in lines.into_iter().skip(self.top).take(h).enumerate() {
            let y = area.y + i as u16;
            f.buffer_mut().set_line(area.x, y, &line, area.width);
            if let Some(id) = id {
                let rect = Rect { x: area.x, y, width: area.width, height: 1 };
                if self.selected.as_ref() == Some(&id) {
                    f.buffer_mut().set_style(rect, t.selected(focused));
                }
                self.drawn.push((rect, id));
            }
        }
    }

    /// What is out of sight: `↓ 3 more`, `↑ 2 ↓ 3 more`; empty when everything is.
    pub fn more(&self) -> String {
        match (self.above, self.below) {
            (0, 0) => String::new(),
            (0, b) => format!("↓ {b} more"),
            (a, 0) => format!("↑ {a} more"),
            (a, b) => format!("↑ {a} ↓ {b} more"),
        }
    }
}

/// A view's header line (`line`: its row), with what is out of sight (`Rows::more`) on its right in `text-3` when there
/// is room, the header cut to leave it.
pub fn head_line(f: &mut Frame, line: Rect, head: Vec<Span<'static>>, more: &str, t: &Theme) {
    let w = line.width as usize;
    let mw = text::width(more);
    if mw == 0 || mw + 16 > w {
        f.buffer_mut().set_line(line.x, line.y, &cut_line(head, w), line.width);
        return;
    }
    f.buffer_mut().set_line(line.x, line.y, &cut_line(head, w - mw - 2), line.width);
    f.buffer_mut().set_string(line.x + (w - mw - 1) as u16, line.y, more, t.faint());
}

/// A list's column: its title, whether it takes the room left (the name), how much it matters (the lowest goes first
/// when they don't fit), and whether it is a number (to the right).
#[derive(Debug, Clone, Copy)]
pub struct Col {
    pub title: &'static str,
    pub grows: bool,
    pub keep: u8,
    pub right: bool,
}

pub const fn col(title: &'static str, keep: u8) -> Col {
    Col { title, grows: false, keep, right: false }
}

pub const fn grows(title: &'static str) -> Col {
    Col { title, grows: true, keep: u8::MAX, right: false }
}

pub const fn number(title: &'static str, keep: u8) -> Col {
    Col { title, grows: false, keep, right: true }
}

/// The space between two columns.
const GAP: usize = 2;
/// The least a column that grows gets.
const LEAST: usize = 10;
/// The most a column that doesn't grow gets.
const MOST: usize = 28;

/// Each column's width at `w` columns (one of margin on the left), None for those left out.
pub fn fit(cols: &[Col], cells: &[Vec<(String, Style)>], w: usize) -> Vec<Option<usize>> {
    let natural: Vec<usize> = cols.iter().enumerate().map(|(i, c)| {
        let widest = cells.iter().filter_map(|r| r.get(i)).map(|(s, _)| text::width(s)).max().unwrap_or(0);
        widest.max(text::width(c.title)).min(if c.grows { usize::MAX } else { MOST })
    }).collect();
    let mut shown: Vec<bool> = vec![true; cols.len()];
    let need = |shown: &[bool]| -> usize {
        let n = shown.iter().filter(|s| **s).count();
        1 + cols.iter().enumerate().filter(|(i, _)| shown[*i]).map(|(i, c)| if c.grows { LEAST } else { natural[i] }).sum::<usize>() + GAP * n.saturating_sub(1)
    };
    while need(&shown) > w {
        let drop = cols.iter().enumerate().filter(|(i, c)| shown[*i] && !c.grows).min_by_key(|(i, c)| (c.keep, usize::MAX - *i)).map(|(i, _)| i);
        match drop {
            Some(i) => shown[i] = false,
            None => break,
        }
    }
    let used = need(&shown);
    cols.iter().enumerate().map(|(i, c)| {
        if !shown[i] {
            None
        } else if c.grows {
            // what the others leave, at most its widest cell
            let room = w.saturating_sub(used - LEAST);
            Some(room.min(natural[i].max(LEAST)))
        } else {
            Some(natural[i])
        }
    }).collect()
}

/// A row (or the titles) in the columns' widths.
pub fn row(cols: &[Col], widths: &[Option<usize>], cells: Vec<(String, Style)>, w: usize) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    let mut first = true;
    for ((c, width), (s, style)) in cols.iter().zip(widths).zip(cells) {
        let Some(cw) = *width else { continue };
        if !first {
            spans.push(Span::raw(" ".repeat(GAP)));
        }
        first = false;
        let s = text::cut(&s, cw);
        let pad = cw.saturating_sub(text::width(&s));
        if c.right {
            spans.push(Span::raw(" ".repeat(pad)));
            spans.push(Span::styled(s, style));
        } else {
            spans.push(Span::styled(s, style));
            spans.push(Span::raw(" ".repeat(pad)));
        }
    }
    cut_line(spans, w)
}

/// The columns' titles, in `text-3`.
pub fn titles(cols: &[Col], widths: &[Option<usize>], w: usize, t: &Theme) -> Line<'static> {
    row(cols, widths, cols.iter().map(|c| (c.title.to_string(), t.faint())).collect(), w)
}

/// A view's header: its name (bold; in the focus colour while its pane has the focus), then what follows in `text-3`.
pub fn header(name: &str, after: &str, focused: bool, t: &Theme) -> Vec<Span<'static>> {
    let mut spans = vec![Span::raw(" "), Span::styled(name.to_string(), if focused { t.focus() } else { t.strong() })];
    if !after.is_empty() {
        spans.push(Span::styled(format!(" {after}"), t.faint()));
    }
    spans
}

/// A heading on a page: bold, after an empty line (none before the first).
pub fn heading(lines: &mut Vec<Shown>, name: &str, t: &Theme) {
    if !lines.is_empty() {
        lines.push((Line::default(), None));
    }
    lines.push((Line::from(vec![Span::raw(" "), Span::styled(name.to_string(), t.strong())]), None));
}

/// A field on a page: its name in `text-3`, padded, then its value (`None` values in `text-3`: `—`).
pub fn field(name: &str, value: Option<String>, w: usize, t: &Theme) -> Line<'static> {
    let (v, style) = match value.filter(|v| !v.trim().is_empty()) {
        Some(v) => (v, t.text()),
        None => ("—".to_string(), t.faint()),
    };
    cut_line(vec![Span::raw("   "), Span::styled(text::pad(name, 16), t.faint()), Span::styled(v, style)], w)
}

/// A list's whole pane: its header, the columns' titles under it, then a row per item (its id and its cells), the
/// selected one filled; `empty` in `text-3` when there are none.
#[allow(clippy::too_many_arguments)]
pub fn draw_list(f: &mut Frame, area: Rect, rows: &mut Rows, head: Vec<Span<'static>>, cols: &[Col], items: Vec<(String, Vec<(String, Style)>)>, empty: &str, focused: bool, t: &Theme) {
    if area.width < 4 || area.height == 0 {
        return;
    }
    let w = area.width as usize;
    if items.is_empty() {
        f.buffer_mut().set_line(area.x, area.y, &cut_line(head, w), area.width);
        rows.set_order(Vec::new());
        if area.height > 1 {
            f.buffer_mut().set_line(area.x, area.y + 1, &cut_line(vec![Span::styled(format!(" {empty}"), t.faint())], w), area.width);
        }
        return;
    }
    let cells: Vec<Vec<(String, Style)>> = items.iter().map(|(_, c)| c.clone()).collect();
    let widths = fit(cols, &cells, w);
    if area.height > 1 {
        f.buffer_mut().set_line(area.x, area.y + 1, &titles(cols, &widths, w, t), area.width);
    }
    let body = Rect { y: area.y + 2.min(area.height), height: area.height.saturating_sub(2), ..area };
    let lines: Vec<Shown> = items.into_iter().map(|(id, c)| (row(cols, &widths, c, w), Some(id))).collect();
    rows.draw(f, body, lines, focused, t);
    head_line(f, Rect { height: 1, ..area }, head, &rows.more(), t);
}
