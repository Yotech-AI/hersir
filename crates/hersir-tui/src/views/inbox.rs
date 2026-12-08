//! The Inbox: what needs you, as the window's Inbox lists it (`inbox::sections`, in its order and with its count, the
//! status bar's "need you"). From the Chief: the chats that wait for you, each with its calls that wait for your Approve
//! under it (`approvals`); Run this for me, with the commands; then the other cards that need you, by column, each with
//! its hold and why. It updates live. `a` approves the selected call, `d` discards it, `A` approves every call shown; `c`
//! clears a card's hold and `o` OKs a card that waits for your OK; `x` dismisses a chat of the Chief's; Enter opens a
//! card, or a chat's answer box (`views::chat`). What Hersir answered shows under the header.
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::approvals::{self, Said};
use crate::inbox::{self, Column};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::model::{ChatThread, PendingCall};
use crate::source::Commands;
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use crate::views::board::priority_name;
use crate::views::card::hold_name;
use gizai_core::model::Task;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use std::collections::BTreeMap;

pub const INFO: ViewInfo = ViewInfo { name: "inbox", title: "Inbox", keys: KEYS, commands: COMMANDS, open };

/// Its command.
const COMMANDS: &[crate::commands::Command] = &[crate::commands::Command { words: "inbox", arg: None, what: "The Inbox: what needs you (as i)", run: |_, _| Reply::Go("inbox") }];

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The item above, below"),
    help("PgUp PgDn", "A page up or down"),
    help("g G  Home End", "The first or last item"),
    help("Enter", "Open the card, or the chat's answer box"),
    help("a", "Approve the selected call: it runs, once"),
    help("d", "Discard the selected call: nothing runs"),
    help("A", "Approve all: every call shown, in this order"),
    help("c", "Clear hold on the selected card"),
    help("o", "OK on a card that waits for your OK"),
    help("x", "Dismiss the selected chat (the Chief's questions)"),
    help("Esc", "Back"),
];

/// What these writes change, loaded again at once (`Reply::Wrote`).
const CALLS_WROTE: &[&str] = &["pending_actions", "chat_threads", "chat_messages", "tasks"];
const HOLD_WROTE: &[&str] = &["tasks"];
const DISMISS_WROTE: &[&str] = &["chat_threads"];

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Inbox {
        columns: Vec::new(),
        calls: BTreeMap::new(),
        said: None,
        lines: Vec::new(),
        items: Vec::new(),
        shown_calls: Vec::new(),
        built_for: 0,
        dirty: true,
        sel: 0,
        chosen: None,
        top: 0,
        follow: true,
        page: 1,
        body: Rect::default(),
    };
    v.load_columns(ctx);
    v.load_calls(ctx);
    Box::new(v)
}

/// The list's lines, each with the item it belongs to (None: a heading or a gap).
type Lines = Vec<(Line<'static>, Option<usize>)>;

/// What can be selected: a chat, one of its calls, a card.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Chat(String),
    Call { id: String, thread: String },
    Card(String),
}

pub struct Inbox {
    /// The boards' columns in board order (every team's, in team order), for the cards' groups.
    columns: Vec<Column>,
    /// The calls that wait in each chat that has them, by chat.
    calls: BTreeMap<String, Result<Vec<PendingCall>, String>>,
    /// What Hersir answered to the last Approve, Discard, Clear hold, OK or ×.
    said: Option<Said>,
    /// The list's lines at the width they were made for, each with the item it belongs to.
    lines: Lines,
    items: Vec<Item>,
    /// The calls on screen, in their order: what Approve all approves.
    shown_calls: Vec<String>,
    built_for: u16,
    dirty: bool,
    /// The selected item, and the item itself (the selection stays on it when the list changes).
    sel: usize,
    chosen: Option<Item>,
    top: usize,
    /// The next draw scrolls to the selected item.
    follow: bool,
    page: usize,
    /// Where the list was drawn, for the mouse.
    body: Rect,
}

impl Inbox {
    fn load_columns(&mut self, ctx: &Ctx) {
        let teams = &ctx.data.teams;
        let mut columns = Vec::new();
        if teams.len() > 1 {
            for team in teams {
                if let Ok(board) = ctx.source.get_team(Some(&team.id)) {
                    columns.extend(board.columns().into_iter().map(|s| Column { id: s.id.clone(), name: format!("{} · {}", s.name, team.name) }));
                }
            }
        } else if let Ok(board) = ctx.source.get_team(None) {
            columns.extend(board.columns().into_iter().map(|s| Column { id: s.id.clone(), name: s.name.clone() }));
        }
        self.columns = columns;
    }

    /// The calls of each chat that has some, as Hersir says now.
    fn load_calls(&mut self, ctx: &Ctx) {
        let ids: Vec<&str> = ctx.data.chats.iter().filter(|c| inbox::has_pending(c)).map(|c| c.id.as_str()).collect();
        self.calls = approvals::load(ctx.source, &ids);
    }

    fn selected(&self) -> Option<&Item> {
        self.items.get(self.sel)
    }

    fn task<'a>(&self, ctx: &'a Ctx, id: &str) -> Option<&'a Task> {
        ctx.data.tasks.iter().find(|t| t.id == id)
    }

    fn chat<'a>(&self, ctx: &'a Ctx, id: &str) -> Option<&'a ChatThread> {
        ctx.data.chats.iter().find(|c| c.id == id)
    }

    /// The lines of the whole list at width `w`, each with its item; the items; the calls in their order.
    fn build(&self, w: usize, ctx: &Ctx) -> (Lines, Vec<Item>, Vec<String>) {
        let t = ctx.theme;
        let data = ctx.data;
        let s = inbox::sections(&data.tasks, &data.chats, &data.you_id, &self.columns);
        let mut out: Lines = Vec::new();
        let mut items: Vec<Item> = Vec::new();
        let mut calls: Vec<String> = Vec::new();
        let push = |out: &mut Lines, lines: Vec<Line<'static>>, item: Option<usize>| {
            out.extend(lines.into_iter().map(|l| (l, item)));
        };
        if s.count() == 0 {
            push(&mut out, vec![Line::from(Span::styled("Nothing needs you.", t.strong()))], None);
            push(&mut out, wrap(&[Span::styled(
                "Cards on hold, cards waiting for your review or deploy, the Chief's questions and the calls it waits for your OK on show up here.",
                t.faint())], w, &[], &[]), None);
            return (out, items, calls);
        }

        if !s.chats.is_empty() {
            heading(&mut out, "From the Chief", s.chats.len(), t);
            for chat in &s.chats {
                let i = items.len();
                items.push(Item::Chat(chat.id.clone()));
                push(&mut out, vec![chat_row(chat, data.now, w, t)], Some(i));
                if !inbox::has_pending(chat) {
                    continue;
                }
                match self.calls.get(&chat.id) {
                    Some(Err(e)) => {
                        push(&mut out, wrap(&[Span::styled(format!("Couldn't load its calls: {e}"), t.danger())], w, &pad(4), &pad(4)), Some(i));
                    }
                    Some(Ok(list)) if !list.is_empty() => {
                        let why = approvals::why(list, chat.outside_tool.as_deref());
                        push(&mut out, wrap(&[Span::styled(why, t.dim())], w, &pad(4), &pad(4)), Some(i));
                        for call in list {
                            let j = items.len();
                            items.push(Item::Call { id: call.id.clone(), thread: chat.id.clone() });
                            if call.status == "pending" {
                                calls.push(call.id.clone());
                            }
                            push(&mut out, approvals::call_lines(call, w, 4, t), Some(j));
                        }
                    }
                    _ => {}
                }
            }
        }

        if !s.asks.is_empty() {
            heading(&mut out, "Run this for me", s.asks.len(), t);
            for task in &s.asks {
                let i = items.len();
                items.push(Item::Card(task.id.clone()));
                push(&mut out, card_lines(task, ctx, w), Some(i));
                let agent = task.assignee_name.clone().filter(|_| task.assignee_kind.as_deref() == Some("agent")).unwrap_or_else(|| "Its agent".into());
                push(&mut out, wrap(&[Span::styled(format!("{agent} asks you to run:"), t.dim())], w, &pad(4), &pad(4)), Some(i));
                for cmd in &task.run_for_me {
                    push(&mut out, wrap(&[Span::styled(cmd.clone(), t.code())], w, &pad(6), &pad(6)), Some(i));
                }
            }
        }

        for (column, cards) in &s.groups {
            heading(&mut out, column, cards.len(), t);
            for task in cards {
                let i = items.len();
                items.push(Item::Card(task.id.clone()));
                push(&mut out, card_lines(task, ctx, w), Some(i));
            }
        }
        (out, items, calls)
    }

    /// The first and last line of item `i`.
    fn item_lines(&self, i: usize) -> Option<(usize, usize)> {
        let first = self.lines.iter().position(|(_, it)| *it == Some(i))?;
        let last = self.lines.iter().rposition(|(_, it)| *it == Some(i))?;
        Some((first, last))
    }

    fn step(&mut self, m: Move) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        self.sel = match m {
            Move::Up => self.sel.saturating_sub(1),
            Move::Down => (self.sel + 1).min(n - 1),
            Move::PageUp => self.item_at_line(self.item_lines(self.sel).map(|(a, _)| a).unwrap_or(0).saturating_sub(self.page), false),
            Move::PageDown => self.item_at_line(self.item_lines(self.sel).map(|(a, _)| a).unwrap_or(0) + self.page, true),
            Move::Top => 0,
            Move::Bottom => n - 1,
            Move::Left | Move::Right => self.sel,
        };
        self.chosen = self.items.get(self.sel).cloned();
        self.follow = true;
    }

    /// The item on line `line` or, going `down` (else up) from it, the nearest one.
    fn item_at_line(&self, line: usize, down: bool) -> usize {
        let line = line.min(self.lines.len().saturating_sub(1));
        let found = if down {
            self.lines[line..].iter().find_map(|(_, it)| *it).or_else(|| self.lines[..line].iter().rev().find_map(|(_, it)| *it))
        } else {
            self.lines[..=line].iter().rev().find_map(|(_, it)| *it).or_else(|| self.lines[line..].iter().find_map(|(_, it)| *it))
        };
        found.unwrap_or(self.sel)
    }

    fn open_selected(&self) -> Reply {
        match self.selected() {
            Some(Item::Chat(id)) | Some(Item::Call { thread: id, .. }) => Reply::Open(Route::item("chat", id.clone())),
            Some(Item::Card(id)) => Reply::Open(Route::item("card", id.clone())),
            None => Reply::Done,
        }
    }

    /// Clear hold (`ok` false) or OK (`ok` true) on the selected card.
    fn clear_hold(&mut self, ctx: &Ctx, ok: bool) -> Reply {
        let Some(Item::Card(id)) = self.selected().cloned() else { return Reply::Done };
        let Some(task) = self.task(ctx, &id) else { return Reply::Done };
        let name = task.identifier.clone();
        if task.hold.is_none() {
            let column = task.state_name.clone();
            self.said = Some(Said::failed(format!("{name} isn't on hold: it waits for you in {column}.")));
            return Reply::Done;
        }
        if ok && !task.waits_for_your_ok() {
            self.said = Some(Said::failed(format!("{name} doesn't wait for your OK: c clears its hold.")));
            return Reply::Done;
        }
        let waited = task.waits_for_your_ok();
        self.said = Some(match ctx.source.clear_hold(&id) {
            Ok(()) if waited => Said::ok(format!("OK: {name} is off hold, so its column's agents can start it.")),
            Ok(()) => Said::ok(format!("{name} is off hold.")),
            Err(e) => Said::failed(e.0),
        });
        Reply::Wrote(HOLD_WROTE)
    }

    fn dismiss(&mut self, ctx: &Ctx) -> Reply {
        let Some(Item::Chat(id)) = self.selected().cloned() else { return Reply::Done };
        let Some(chat) = self.chat(ctx, &id) else { return Reply::Done };
        if !(chat.from_chief() && chat.waiting) {
            if inbox::has_pending(chat) {
                self.said = Some(Said::failed("This chat stays in the Inbox until you approve or discard each of its calls."));
            }
            return Reply::Done;
        }
        let title = chat.title.clone();
        self.said = Some(match ctx.source.dismiss_chat(&id) {
            Ok(()) => Said::ok(format!("Dismissed: “{title}” no longer waits for you.")),
            Err(e) => Said::failed(format!("Couldn't dismiss the chat: {e}")),
        });
        Reply::Wrote(DISMISS_WROTE)
    }

    /// The keys that do something on the selected item, for the bottom line.
    fn hint(&self, ctx: &Ctx) -> String {
        let all = self.shown_calls.len();
        let approve_all = if all > 1 { format!(" · A approve all {all}") } else { String::new() };
        match self.selected() {
            None => "Esc back".into(),
            Some(Item::Call { .. }) => format!("a approve · d discard{approve_all} · Enter the chat"),
            Some(Item::Chat(id)) => {
                let chat = self.chat(ctx, id);
                let dismiss = if chat.is_some_and(|c| c.from_chief() && c.waiting) { " · x dismiss" } else { "" };
                let calls = if chat.is_some_and(inbox::has_pending) { approve_all.as_str() } else { "" };
                format!("Enter answer{dismiss}{calls}")
            }
            Some(Item::Card(id)) => match self.task(ctx, id) {
                Some(t) if t.waits_for_your_ok() => "Enter open · o OK: only you take this hold off".into(),
                Some(t) if t.hold.is_some() => "Enter open · c clear hold".into(),
                _ => "Enter open".into(),
            },
        }
    }
}

fn pad(n: usize) -> Vec<Span<'static>> {
    vec![Span::raw(" ".repeat(n))]
}

/// A section's heading, after an empty line: "From the Chief 2".
fn heading(out: &mut Lines, name: &str, count: usize, t: &Theme) {
    if !out.is_empty() {
        out.push((Line::default(), None));
    }
    out.push((Line::from(vec![Span::styled(name.to_string(), t.strong()), Span::styled(format!(" {count}"), t.faint())]), None));
}

/// A chat's line: ◆, its label, its title, how many calls wait, its cards, when.
fn chat_row(chat: &ChatThread, now: i64, w: usize, t: &Theme) -> Line<'static> {
    let mut spans = vec![Span::styled("◆ ", t.needs())];
    if let Some(label) = inbox::chat_label(chat) {
        spans.push(Span::styled(format!("{label}  "), t.needs()));
    }
    let title = if chat.title.trim().is_empty() { "A chat".to_string() } else { chat.title.clone() };
    let mut tail = Vec::new();
    if inbox::has_pending(chat) {
        let n = chat.pending_actions;
        tail.push(Span::styled(if n == 1 { " · 1 to approve".to_string() } else { format!(" · {n} to approve") }, t.faint()));
    }
    for id in &chat.tasks {
        tail.push(Span::styled(format!(" {id}"), t.dim()));
    }
    tail.push(Span::styled(format!(" · {}", text::ago(chat.updated_at, now)), t.faint()));
    // the title gives way first, so how many wait and when stay in sight
    let room = w.saturating_sub(text::spans_width(&spans) + text::spans_width(&tail));
    spans.push(Span::styled(text::cut(&title, room.max(8)), t.text()));
    spans.extend(tail);
    cut_line(spans, w)
}

/// A card's lines: its mark, id and title; its hold (or what it waits for), priority and who has it; why it is on hold.
fn card_lines(task: &Task, ctx: &Ctx, w: usize) -> Vec<Line<'static>> {
    let t = ctx.theme;
    let mark = if ctx.data.working(&task.id) { Span::styled("● ", t.live()) } else { Span::styled("◆ ", t.needs()) };
    let mut out = vec![cut_line(vec![mark, Span::styled(task.identifier.clone(), t.dim()), Span::raw(" "), Span::styled(task.title.clone(), t.text())], w)];
    let mut parts: Vec<Span<'static>> = Vec::new();
    if task.waits_for_your_ok() {
        parts.push(Span::styled("Waits for your OK", t.needs()));
    } else if let Some(hold) = &task.hold {
        parts.push(Span::styled(hold_name(hold), t.needs()));
    } else if task.state_category == "review" {
        parts.push(Span::styled("Waits for your review", t.needs()));
    } else if task.state_category == "deploy" {
        parts.push(Span::styled("Waits for your deploy", t.needs()));
    }
    if let Some(p) = priority_name(task.priority) {
        parts.push(Span::styled(p, if task.priority == 1 { t.danger() } else { t.faint() }));
    }
    if let Some(name) = &task.assignee_name {
        parts.push(Span::styled(name.clone(), t.dim()));
    }
    if let Some(project) = &task.project_name {
        parts.push(Span::styled(project.clone(), t.faint()));
    }
    if !parts.is_empty() {
        let mut line = vec![Span::raw("    ")];
        for (i, p) in parts.into_iter().enumerate() {
            if i > 0 {
                line.push(Span::styled(" · ", t.faint()));
            }
            line.push(p);
        }
        out.push(cut_line(line, w));
    }
    // why it is on hold, on at most two lines
    if task.hold.is_some()
        && let Some(reason) = task.hold_reason.as_deref().filter(|r| !r.trim().is_empty())
    {
        let mut why = wrap(&[Span::styled(reason.to_string(), t.text())], w, &pad(4), &pad(4));
        if why.len() > 2 {
            why.truncate(2);
            let last = why.pop().expect("two lines");
            let mut spans = last.spans;
            spans.push(Span::styled(" …", t.text()));
            why.push(cut_line(spans, w));
        }
        out.extend(why);
    }
    out
}

impl View for Inbox {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    /// Loads again what may have changed: the columns, and the calls of each chat that has some (also when a chat gets
    /// calls or loses its last one); the cards and the chats are the shared data's. The selection stays on its item.
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_team") || changed.read("list_teams") {
            self.load_columns(ctx);
        }
        let now: Vec<&str> = ctx.data.chats.iter().filter(|c| inbox::has_pending(c)).map(|c| c.id.as_str()).collect();
        let had: Vec<&str> = self.calls.keys().map(String::as_str).collect();
        if changed.read("pending_actions") || now != had {
            self.load_calls(ctx);
        }
        self.dirty = true;
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        match k.code {
            KeyCode::Enter => return self.open_selected(),
            KeyCode::Esc => {
                if self.said.take().is_some() {
                    return Reply::Done;
                }
                return Reply::Ignored;
            }
            _ => {}
        }
        if is(&k, 'a') || is(&k, 'd') {
            let Some(Item::Call { id, .. }) = self.selected().cloned() else { return Reply::Done };
            self.said = Some(if is(&k, 'a') { approvals::approve(ctx.source, &id) } else { approvals::discard(ctx.source, &id) });
            return Reply::Wrote(CALLS_WROTE);
        }
        if is(&k, 'A') {
            // exactly the calls on screen, in their order: one that came since isn't in it
            self.said = Some(approvals::approve_all(ctx.source, &self.shown_calls));
            return Reply::Wrote(CALLS_WROTE);
        }
        if is(&k, 'c') {
            return self.clear_hold(ctx, false);
        }
        if is(&k, 'o') {
            return self.clear_hold(ctx, true);
        }
        if is(&k, 'x') {
            return self.dismiss(ctx);
        }
        match movement(&k) {
            Some(Move::Left | Move::Right) => Reply::Ignored,
            Some(m) => {
                self.step(m);
                Reply::Done
            }
            None => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match m.kind {
            MouseEventKind::ScrollUp => {
                self.top = self.top.saturating_sub(3);
                self.follow = false;
            }
            MouseEventKind::ScrollDown => {
                self.top = self.top.saturating_add(3);
                self.follow = false;
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let at = Position { x: m.column, y: m.row };
                if !self.body.contains(at) {
                    return Reply::Done;
                }
                let line = self.top + (m.row - self.body.y) as usize;
                let Some(Some(i)) = self.lines.get(line).map(|(_, it)| *it) else { return Reply::Done };
                if i == self.sel {
                    return self.open_selected();
                }
                self.sel = i;
                self.chosen = self.items.get(i).cloned();
            }
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let w = area.width - 2;
        if self.dirty || self.built_for != w {
            let (lines, items, calls) = self.build(w as usize, ctx);
            self.lines = lines;
            self.items = items;
            self.shown_calls = calls;
            self.built_for = w;
            self.dirty = false;
            // the selection stays on its item; else at its place
            match self.chosen.as_ref().and_then(|c| self.items.iter().position(|i| i == c)) {
                Some(i) => self.sel = i,
                None => {
                    // it left the list (approved, off hold, dismissed): the item now in its place, in sight
                    self.sel = self.sel.min(self.items.len().saturating_sub(1));
                    self.follow = true;
                }
            }
            self.chosen = self.items.get(self.sel).cloned();
        }

        // the header, what Hersir answered, the list, and the keys of the selected item at the bottom
        let said: Vec<Line<'static>> = self.said.as_ref().map(|s| s.line(area.width as usize - 1, t)).unwrap_or_default();
        let said_h = (said.len() as u16).min(area.height.saturating_sub(2) / 2);
        let hint_h = (area.height >= 6) as u16;
        let body_h = area.height.saturating_sub(1 + said_h + hint_h) as usize;
        self.page = body_h.max(1);
        let n = self.lines.len();
        if self.follow
            && let Some((first, last)) = self.item_lines(self.sel)
        {
            if first < self.top {
                self.top = first;
            } else if last >= self.top + body_h {
                self.top = (last + 1).saturating_sub(body_h).min(first);
            }
            self.follow = false;
        }
        self.top = self.top.min(n.saturating_sub(body_h));

        let count = inbox::sections(&ctx.data.tasks, &ctx.data.chats, &ctx.data.you_id, &self.columns).count();
        let head = vec![Span::styled(" Inbox", if ctx.focused { t.focus() } else { t.strong() }), Span::styled(format!(" {count}"), t.faint())];
        let place = if n > body_h && body_h > 0 { format!(" {}–{} of {} ", self.top + 1, (self.top + body_h).min(n), n) } else { String::new() };
        let pw = text::width(&place) as u16;
        let hw = area.width.saturating_sub(pw);
        f.buffer_mut().set_line(area.x, area.y, &cut_line(head, hw as usize), hw);
        if pw > 0 && pw < area.width {
            f.buffer_mut().set_string(area.x + hw, area.y, &place, t.faint());
        }
        for (i, l) in said.iter().take(said_h as usize).enumerate() {
            f.buffer_mut().set_line(area.x, area.y + 1 + i as u16, l, area.width);
        }

        let y0 = area.y + 1 + said_h;
        self.body = Rect { x: area.x, y: y0, width: area.width, height: body_h as u16 };
        let selected = (!self.items.is_empty()).then_some(self.sel);
        for (i, (line, item)) in self.lines.iter().skip(self.top).take(body_h).enumerate() {
            let y = y0 + i as u16;
            f.buffer_mut().set_line(area.x + 1, y, line, w);
            if item.is_some() && *item == selected {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: area.width, height: 1 }, t.selected(ctx.focused));
            }
        }
        if hint_h > 0 {
            let y = area.y + area.height - 1;
            let hint = self.hint(ctx);
            f.buffer_mut().set_line(area.x, y, &cut_line(vec![Span::styled(format!(" {hint}"), t.faint())], area.width as usize), area.width);
        }
    }
}
