//! The board: the team's columns side by side in board order, as many as fit (24 terminal columns each at least), the
//! rest a step sideways. Each card on one or two lines: a mark (● an agent works on it, ◆ it needs you), its id and
//! title, then whether it is on hold, its priority, who has it and what it waits for. `t` switches the team (`>team`),
//! `p` shows one project's cards (`>board show`); `/` is the search over every card (the command line's).
use super::{About, Act, Ask, Ctx, Reply, Route, View, ViewInfo};
use crate::app::Data;
use crate::commands::{Arg, Call, Command};
use crate::finder::Item;
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::model::Team;
use crate::source::Commands;
use crate::text::{self, cut_line};
use crate::theme::Theme;
use gizai_core::model::Task;
use gizai_core::team::WorkflowState;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};

pub const INFO: ViewInfo = ViewInfo { name: "board", title: "Board", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("Enter", "Open the selected card"),
    help("PgUp PgDn", "A page up or down the column"),
    help("g G  Home End", "The column's first or last card"),
    help("t", "Switch team (when there are more)"),
    help("p", "Show one project's cards"),
    help("Esc", "Show every project's cards again"),
    help("a", "The selected card's actions, each with its key"),
    help("m", "Move the selected card to another column"),
    help("K J", "Move the selected card up, down in its column"),
    help("n", "A new card (>card add)"),
    help("X", "Archive every card in Done (asks first)"),
];

/// The board's commands.
const COMMANDS: &[Command] = &[
    Command { words: "board show", arg: Some(&BOARD_PROJECT), what: "Show the board, with focus; with a project only its cards (as p)", run: show },
    Command { words: "board", arg: Some(&BOARD_PROJECT), what: "The same as >board show", run: show },
    Command { words: "board hide", arg: None, what: "Hide the board: the Chief's pane takes its width", run: |_, _| Reply::Pane("board", false) },
    Command { words: "team", arg: Some(&TEAM), what: "Switch the board's team (as t)", run: team },
];

/// A project to show the board's cards of: `All projects`, then the projects on the board's team.
const BOARD_PROJECT: Arg = Arg { name: "project", title: "Project", items: board_projects, preview: crate::cmdline::Preview::None, free: false };

/// A team.
const TEAM: Arg = Arg { name: "name", title: "Team", items: |ctx, _| ctx.data.teams.iter().map(|t| Item::new(t.id.clone(), t.name.clone(), t.name.clone(), "")).collect(), preview: crate::cmdline::Preview::None, free: false };

/// `All projects` (its id empty), then the projects whose cards are on the board's team (every project when the team
/// isn't known).
fn board_projects(ctx: &Ctx, about: &About) -> Vec<Item> {
    let mut items = vec![Item::new("", "all", "All projects", "")];
    for p in &ctx.data.projects {
        if about.team.is_none() || p.team_id.is_none() || p.team_id == about.team {
            items.push(Item::new(p.id.clone(), p.key.clone(), format!("{} {}", p.key, p.name), ""));
        }
    }
    items
}

/// `>board show [project]`: the board, focused, with the project's cards only when one is given.
fn show(call: &Call, _ctx: &Ctx) -> Reply {
    Reply::Act(Act { view: "board", card: None, command: "show", arg: call.arg.clone() })
}

/// `>team [name]`: the board shows that team; without one, asks which (the team shown selected).
fn team(call: &Call, _ctx: &Ctx) -> Reply {
    match &call.arg {
        Some(id) => Reply::Act(Act { view: "board", card: None, command: "team", arg: Some(id.clone()) }),
        None => Reply::Ask(Ask { command: "team", at: call.about.team.clone() }),
    }
}

/// The least width of a column, in terminal columns.
pub const COLUMN_MIN: u16 = 24;

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    Box::new(Board::new(ctx, None))
}

pub struct Board {
    /// The team asked for (None: the first one), and its board.
    team_id: Option<String>,
    team: Result<Team, String>,
    /// The selected card at the last draw: after a refresh the selection stays on it while it is in its column.
    chosen: Option<String>,
    /// Only this project's cards (its id).
    project: Option<String>,
    /// The selected column (in board order), and the selected card in each column.
    col: usize,
    rows: Vec<usize>,
    /// The first card shown in each column, and the first column shown.
    tops: Vec<usize>,
    first: usize,
    /// The next draw scrolls to the selected card (after a key; not after the wheel).
    follow: bool,
    /// From the last draw, for the mouse: each card's place, each column's, the arrows that scroll sideways.
    cards_at: Vec<(Rect, usize, usize)>,
    cols_at: Vec<(Rect, usize)>,
    left_at: Rect,
    right_at: Rect,
    /// Cards a page holds, from the last draw.
    page: usize,
}

/// A column and its cards (after the project), in board order.
type Column<'a> = (&'a WorkflowState, Vec<&'a Task>);

fn columns<'a>(team: &'a Team, data: &'a Data, project: Option<&str>) -> Vec<Column<'a>> {
    let mut cols: Vec<Column> = team.columns().into_iter().map(|s| (s, Vec::new())).collect();
    for t in data.tasks.iter().filter(|t| t.archived_at.is_none()) {
        if project.is_some_and(|p| t.project_id.as_deref() != Some(p)) {
            continue;
        }
        if let Some(c) = cols.iter_mut().find(|(s, _)| s.id == t.state_id) {
            c.1.push(t);
        }
    }
    for (_, cards) in &mut cols {
        cards.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
    }
    cols
}

impl Board {
    fn new(ctx: &Ctx, team_id: Option<&str>) -> Board {
        Board {
            team_id: team_id.map(str::to_string),
            team: ctx.source.get_team(team_id).map_err(|e| e.0),
            chosen: None,
            project: None,
            col: 0,
            rows: Vec::new(),
            tops: Vec::new(),
            first: 0,
            follow: true,
            cards_at: Vec::new(),
            cols_at: Vec::new(),
            left_at: Rect::default(),
            right_at: Rect::default(),
            page: 1,
        }
    }

    /// Each column's number of cards, now.
    fn counts(&self, data: &Data) -> Vec<usize> {
        match &self.team {
            Ok(team) => columns(team, data, self.project.as_deref()).iter().map(|(_, c)| c.len()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// The selected card's id.
    fn selected(&self, data: &Data) -> Option<String> {
        let team = self.team.as_ref().ok()?;
        let cols = columns(team, data, self.project.as_deref());
        let (_, cards) = cols.get(self.col)?;
        cards.get(*self.rows.get(self.col)?).map(|t| t.id.clone())
    }

    /// Keeps the selection on cards that are there.
    fn clamp(&mut self, data: &Data) {
        let counts = self.counts(data);
        self.rows.resize(counts.len(), 0);
        self.tops.resize(counts.len(), 0);
        self.col = self.col.min(counts.len().saturating_sub(1));
        for (row, n) in self.rows.iter_mut().zip(&counts) {
            *row = (*row).min(n.saturating_sub(1));
        }
        self.follow = true;
    }

    fn step(&mut self, m: Move, data: &Data) {
        let counts = self.counts(data);
        if counts.is_empty() {
            return;
        }
        self.clamp(data);
        let last = counts[self.col].saturating_sub(1);
        let row = &mut self.rows[self.col];
        match m {
            Move::Up => *row = row.saturating_sub(1),
            Move::Down => *row = (*row + 1).min(last),
            Move::PageUp => *row = row.saturating_sub(self.page),
            Move::PageDown => *row = (*row + self.page).min(last),
            Move::Top => *row = 0,
            Move::Bottom => *row = last,
            Move::Left => self.col = self.col.saturating_sub(1),
            Move::Right => self.col = (self.col + 1).min(counts.len() - 1),
        }
        self.follow = true;
    }

    /// The board's own commands (`Act`): `show` a project's cards (all of them for an empty id), `team` switch team.
    fn act(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        match name {
            "show" => {
                if let Some(id) = arg {
                    self.project = (!id.is_empty()).then(|| id.to_string());
                    self.clamp(ctx.data);
                }
                Reply::Done
            }
            "team" => {
                if let Some(id) = arg
                    && self.team.as_ref().map(|t| t.id != id).unwrap_or(true)
                {
                    *self = Board::new(ctx, Some(id));
                }
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }

    fn header(&mut self, f: &mut Frame, area: Rect, n: usize, shown: usize, ctx: &Ctx) {
        let t = ctx.theme;
        let Ok(team) = &self.team else { return };
        let mut left = vec![Span::raw(" "), Span::styled(team.name.clone(), if ctx.focused { t.focus() } else { t.strong() })];
        let project = self.project.as_deref().and_then(|id| ctx.data.project(id)).map(|p| p.name.clone());
        left.push(Span::styled(" · ", t.faint()));
        left.push(Span::styled(project.unwrap_or_else(|| "All projects".into()), t.dim()));
        // the columns shown, when not all fit: ← 2–4 of 7 →
        let mut right = Vec::new();
        self.left_at = Rect::default();
        self.right_at = Rect::default();
        if shown < n {
            let can_left = self.first > 0;
            let can_right = self.first + shown < n;
            right.push(Span::styled("←", if can_left { t.text() } else { t.faint() }));
            right.push(Span::styled(format!(" {}–{} of {} ", self.first + 1, self.first + shown, n), t.faint()));
            right.push(Span::styled("→", if can_right { t.text() } else { t.faint() }));
            right.push(Span::raw(" "));
        }
        let rw = text::spans_width(&right) as u16;
        let lw = area.width.saturating_sub(rw + 1) as usize;
        let line = cut_line(left, lw);
        f.buffer_mut().set_line(area.x, area.y, &line, lw as u16);
        if rw > 0 && rw < area.width {
            let x = area.x + area.width - rw;
            f.buffer_mut().set_line(x, area.y, &Line::from(right), rw);
            self.left_at = Rect { x, y: area.y, width: 1, height: 1 };
            self.right_at = Rect { x: x + rw - 2, y: area.y, width: 1, height: 1 };
        }
    }
}

/// A card's first line: its mark, id and title.
fn first_line(task: &Task, data: &Data, t: &Theme) -> Vec<Span<'static>> {
    let mark = if data.working(&task.id) {
        Span::styled("● ", t.live())
    } else if data.needs_you(task) {
        Span::styled("◆ ", t.needs())
    } else {
        Span::raw("  ")
    };
    vec![mark, Span::styled(task.identifier.clone(), t.dim()), Span::raw(" "), Span::styled(task.title.clone(), t.text())]
}

/// A card's second line: on hold, its priority, who has it and what it waits for; empty when it has none.
fn second_line(task: &Task, t: &Theme) -> Vec<Span<'static>> {
    let mut parts: Vec<Span<'static>> = Vec::new();
    if task.hold.is_some() {
        parts.push(if task.with_lead { Span::styled("With the Chief", t.dim()) } else { Span::styled("On hold", t.needs()) });
    }
    if let Some(p) = priority_name(task.priority) {
        parts.push(Span::styled(p, if task.priority == 1 { t.danger() } else { t.faint() }));
    }
    if let Some(name) = &task.assignee_name {
        parts.push(Span::styled(name.clone(), t.dim()));
    }
    if !task.waits_for.is_empty() {
        parts.push(Span::styled(format!("Waits for {}", task.waits_for.join(", ")), t.faint()));
    }
    if parts.is_empty() {
        return parts;
    }
    let mut out = vec![Span::raw("    ")];
    for (i, p) in parts.into_iter().enumerate() {
        if i > 0 {
            out.push(Span::styled(" · ", t.faint()));
        }
        out.push(p);
    }
    out
}

/// The window's priority names (src/lib/taskView.ts); None for no priority.
pub fn priority_name(p: i64) -> Option<&'static str> {
    match p {
        1 => Some("Urgent"),
        2 => Some("High"),
        3 => Some("Medium"),
        4 => Some("Low"),
        _ => None,
    }
}

/// The cards from `top` that fit in `room` lines: the end (exclusive). "↑ n more" takes a line when `top` > 0, "↓ n more"
/// one when not all the rest fit.
fn visible(heights: &[usize], top: usize, room: usize) -> usize {
    let mut room = room.saturating_sub((top > 0) as usize);
    let (mut used, mut end) = (0, top);
    while end < heights.len() && used + heights[end] <= room {
        used += heights[end];
        end += 1;
    }
    if end < heights.len() {
        room = room.saturating_sub(1);
        while end > top && used > room {
            end -= 1;
            used -= heights[end];
        }
    }
    end
}

impl View for Board {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn command(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        self.act(name, arg, ctx)
    }

    fn about(&self) -> About {
        About { card: None, project: self.project.clone(), team: self.team.as_ref().ok().map(|t| t.id.clone()).or_else(|| self.team_id.clone()) }
    }

    /// The team's board again when its columns or members may have changed (the cards are the shared data's); the
    /// selection stays on its card while that is in the selected column, else at its place.
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_team") {
            let id = self.team.as_ref().ok().map(|t| t.id.clone()).or_else(|| self.team_id.clone());
            self.team = ctx.source.get_team(id.as_deref()).map_err(|e| e.0);
        }
        // scrolled with the wheel: it stays scrolled, unless the selected card moved
        let mut follow = self.follow;
        if let (Some(id), Ok(team)) = (&self.chosen, &self.team) {
            let cols = columns(team, ctx.data, self.project.as_deref());
            if let Some(row) = cols.get(self.col).and_then(|(_, cards)| cards.iter().position(|t| &t.id == id)) {
                self.rows.resize(cols.len(), 0);
                follow |= self.rows[self.col] != row;
                self.rows[self.col] = row;
            }
        }
        self.clamp(ctx.data);
        self.follow = follow;
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        match k.code {
            KeyCode::Enter => return self.selected(ctx.data).map(|id| Reply::Open(Route::item("card", id))).unwrap_or(Reply::Done),
            KeyCode::Esc => {
                if self.project.is_none() {
                    return Reply::Ignored;
                }
                self.project = None;
                self.clamp(ctx.data);
                return Reply::Done;
            }
            _ => {}
        }
        // t: >team (with more than one team), p: >board show, each with the one shown selected
        if is(&k, 't') {
            if ctx.data.teams.len() < 2 || self.team.is_err() {
                return Reply::Done;
            }
            return Reply::Ask(Ask { command: "team", at: self.about().team });
        }
        if is(&k, 'p') {
            if self.team.is_err() {
                return Reply::Done;
            }
            return Reply::Ask(Ask { command: "board show", at: Some(self.project.clone().unwrap_or_default()) });
        }
        // a card's actions on the selected card, a new card, and archiving Done (GA-412)
        if is(&k, 'n') {
            return Reply::Form(Box::new(crate::actions::new_card(&self.about())));
        }
        if is(&k, 'X') {
            return crate::actions::archive_done(ctx, &self.about());
        }
        for (c, action) in [('a', "menu"), ('m', "move"), ('K', "up"), ('J', "down")] {
            if is(&k, c) {
                return self.selected(ctx.data).map(|id| Reply::Do(crate::actions::Do::new(id, action))).unwrap_or(Reply::Done);
            }
        }
        match movement(&k) {
            Some(m) => {
                self.step(m, ctx.data);
                Reply::Done
            }
            None => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        let at = Position { x: m.column, y: m.row };
        let sideways = m.modifiers.contains(KeyModifiers::SHIFT);
        let col_at = self.cols_at.iter().find(|(r, _)| r.contains(at)).map(|(_, c)| *c);
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.left_at.contains(at) {
                    self.first = self.first.saturating_sub(1);
                    self.follow = false;
                } else if self.right_at.contains(at) {
                    self.first += 1;
                    self.follow = false;
                } else if let Some(&(_, c, r)) = self.cards_at.iter().find(|(rect, _, _)| rect.contains(at)) {
                    if self.col == c && self.rows.get(c) == Some(&r) {
                        return self.selected(ctx.data).map(|id| Reply::Open(Route::item("card", id))).unwrap_or(Reply::Done);
                    }
                    self.col = c;
                    self.rows[c] = r;
                } else if let Some(c) = col_at {
                    self.col = c;
                }
                Reply::Done
            }
            MouseEventKind::ScrollLeft => {
                self.first = self.first.saturating_sub(1);
                self.follow = false;
                Reply::Done
            }
            MouseEventKind::ScrollRight => {
                self.first += 1;
                self.follow = false;
                Reply::Done
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let down = m.kind == MouseEventKind::ScrollDown;
                if sideways {
                    self.first = if down { self.first + 1 } else { self.first.saturating_sub(1) };
                } else if let Some(c) = col_at {
                    let top = &mut self.tops[c];
                    *top = if down { *top + 1 } else { top.saturating_sub(1) };
                }
                self.follow = false;
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        self.cards_at.clear();
        self.cols_at.clear();
        if area.width == 0 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let team = match &self.team {
            Ok(team) => team,
            Err(e) => {
                let lines = [
                    Line::from(Span::styled(" Board", if ctx.focused { t.focus() } else { t.strong() })),
                    cut_line(vec![Span::styled(format!(" Couldn't load the board: {e}"), t.danger())], area.width as usize),
                ];
                for (i, l) in lines.iter().enumerate().take(area.height as usize) {
                    f.buffer_mut().set_line(area.x, area.y + i as u16, l, area.width);
                }
                return;
            }
        };
        let cols = columns(team, ctx.data, self.project.as_deref());
        let n = cols.len();
        self.rows.resize(n, 0);
        self.tops.resize(n, 0);
        self.col = self.col.min(n.saturating_sub(1));
        for (row, (_, cards)) in self.rows.iter_mut().zip(&cols) {
            *row = (*row).min(cards.len().saturating_sub(1));
        }
        let shown = ((area.width.saturating_sub(1) / COLUMN_MIN) as usize).clamp(1, n.max(1));
        if self.follow {
            if self.col < self.first {
                self.first = self.col;
            } else if self.col >= self.first + shown {
                self.first = self.col + 1 - shown;
            }
        }
        self.first = self.first.min(n.saturating_sub(shown));

        // the header, then what couldn't be loaded, then the columns
        // one column of margin on the left
        let mut body = Rect { x: area.x + 1, y: area.y + 1, width: area.width.saturating_sub(1), height: area.height - 1 };
        let mut lines_left = area.height.saturating_sub(1);
        if let Some(problem) = ctx.data.problems.first()
            && lines_left > 0
        {
            let l = cut_line(vec![Span::styled(format!(" {problem}"), t.danger())], area.width as usize);
            f.buffer_mut().set_line(area.x, body.y, &l, area.width);
            body.y += 1;
            body.height -= 1;
            lines_left -= 1;
        }
        if n == 0 {
            if lines_left > 0 {
                f.buffer_mut().set_line(area.x, body.y, &Line::from(Span::styled(" This team has no columns yet.", t.faint())), area.width);
            }
            self.header(f, Rect { height: 1, ..area }, n, shown, ctx);
            return;
        }
        let cw = body.width / shown as u16;
        let mut page = usize::MAX;
        for k in 0..shown {
            let ci = self.first + k;
            let x = body.x + k as u16 * cw;
            let w = if k + 1 == shown { body.width - k as u16 * cw } else { cw };
            let rect = Rect { x, y: body.y, width: w, height: body.height };
            self.cols_at.push((rect, ci));
            let (state, cards) = &cols[ci];
            let selected = (ci == self.col).then_some(self.rows[ci]);
            let follow = self.follow && ci == self.col;
            let shown_cards = draw_column(f, rect, ci, state, cards, selected, &mut self.tops[ci], follow, ctx, &mut self.cards_at);
            page = page.min(shown_cards.max(1));
        }
        self.page = if page == usize::MAX { 1 } else { page };
        self.follow = false;
        self.chosen = cols.get(self.col).and_then(|(_, cards)| cards.get(self.rows[self.col])).map(|t| t.id.clone());
        self.header(f, Rect { height: 1, ..area }, n, shown, ctx);
    }
}

/// Draws a column: its name and count over a rule, then its cards from `top` (moved to show the selected one when
/// `follow`). Answers how many cards it showed.
#[allow(clippy::too_many_arguments)]
fn draw_column(f: &mut Frame, area: Rect, ci: usize, state: &WorkflowState, cards: &[&Task], selected: Option<usize>, top: &mut usize,
    follow: bool, ctx: &Ctx, hits: &mut Vec<(Rect, usize, usize)>) -> usize {
    let t = ctx.theme;
    // a gap of one column on the right of each
    let w = area.width.saturating_sub(1).max(1) as usize;
    if area.height == 0 {
        return 0;
    }
    let name_style = if selected.is_some() && ctx.focused { t.focus() } else { t.strong() };
    let count = match state.wip_limit {
        Some(limit) => format!(" {}/{}", cards.len(), limit),
        None => format!(" {}", cards.len()),
    };
    let head = cut_line(vec![Span::styled(state.name.clone(), name_style), Span::styled(count, t.faint())], w);
    f.buffer_mut().set_line(area.x, area.y, &head, w as u16);
    if area.height < 2 {
        return 0;
    }
    f.buffer_mut().set_string(area.x, area.y + 1, "─".repeat(w), t.rule());
    let room = area.height.saturating_sub(2) as usize;
    let y0 = area.y + 2;
    if room == 0 {
        return 0;
    }
    if cards.is_empty() {
        f.buffer_mut().set_string(area.x, y0, text::cut("  No cards", w), t.faint());
        *top = 0;
        return 0;
    }
    let lines: Vec<(Line<'static>, Option<Line<'static>>)> = cards.iter().map(|task| {
        let second = second_line(task, t);
        (cut_line(first_line(task, ctx.data, t), w), (!second.is_empty()).then(|| cut_line(second, w)))
    }).collect();
    let heights: Vec<usize> = lines.iter().map(|(_, s)| 1 + s.is_some() as usize).collect();
    // scroll: to the selected card after a key, and never past the last card
    *top = (*top).min(cards.len() - 1);
    if follow && let Some(sel) = selected {
        if sel < *top {
            *top = sel;
        }
        while *top < sel && visible(&heights, *top, room) <= sel {
            *top += 1;
        }
    }
    while *top > 0 && visible(&heights, *top - 1, room) == cards.len() {
        *top -= 1;
    }
    let end = visible(&heights, *top, room).max((*top + 1).min(cards.len()));
    let mut y = y0;
    let bottom = area.y + area.height;
    if *top > 0 {
        f.buffer_mut().set_string(area.x, y, text::cut(&format!("↑ {} more", top), w), t.faint());
        y += 1;
    }
    for (row, (first, second)) in lines.iter().enumerate().take(end).skip(*top) {
        if y >= bottom {
            break;
        }
        let h = (heights[row] as u16).min(bottom - y);
        let rect = Rect { x: area.x, y, width: w as u16, height: h };
        f.buffer_mut().set_line(area.x, y, first, w as u16);
        if let Some(second) = second
            && h > 1
        {
            f.buffer_mut().set_line(area.x, y + 1, second, w as u16);
        }
        if selected == Some(row) {
            f.buffer_mut().set_style(rect, t.selected(ctx.focused));
        }
        hits.push((rect, ci, row));
        y += h;
    }
    if end < cards.len() && y < bottom {
        f.buffer_mut().set_string(area.x, y, text::cut(&format!("↓ {} more", cards.len() - end), w), t.faint());
    }
    end - *top
}
