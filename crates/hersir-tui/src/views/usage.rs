//! Usage (GA-415): what the agents use, as the window's Usage page (`src/pages/UsagePage.tsx`, `src/lib/usage.ts`,
//! `src/lib/limits.ts`): tokens and the API cost in a period (`usage_summary`: Today, 7 days, 30 days, This month, UTC
//! days), per day, per agent and per project, with bars in block characters; and the Subscription tab
//! (`subscription_limits`): each coding CLI's limits as its runs last reported them, and the agents on it.
//!
//! - `p` the next period, `P` the one before (This month first, as the window); `s` the Subscription tab, `s` again (or
//!   `u`) the usage.
//! - ↑ ↓ (k j) scroll a line, PgUp PgDn and Space a page, g G the top and the end; Esc goes back.
//! - It loads again when Hersir says the runs changed (`rows-changed` for the tables `live::reads` names), on the same
//!   place.
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::commands::Command;
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::parts;
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use gizai_core::usage::{Usage as Summary, UsageTotals};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use serde::Deserialize;
use serde_json::json;

pub const INFO: ViewInfo = ViewInfo { name: "usage", title: "Usage", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("p  P", "The next period, the one before (Today, 7 days, 30 days, This month)"),
    help("s", "The Subscription tab: each coding CLI's limits; s again the usage"),
    help("u", "The usage: totals, per day, per agent, per project"),
    help("↑ ↓  j k", "Scroll a line"),
    help("PgUp PgDn  Space", "Scroll a page"),
    help("g G  Home End", "Top, bottom"),
    help("Esc", "Back"),
];

pub const COMMANDS: &[Command] =
    &[Command { words: "usage", arg: None, what: "Usage: tokens and cost, and the subscriptions' limits", run: |_, _| Reply::Go("usage") }];

/// The window's periods (`PERIODS`), its default (`DEFAULT_PERIOD`) first after Today's turn: `p` goes round them.
const PERIODS: &[(&str, &str)] = &[("today", "Today"), ("7d", "7 days"), ("30d", "30 days"), ("month", "This month")];
const DEFAULT_PERIOD: usize = 3;

const COST_NOTE: &str = "API cost: what these tokens would cost at API prices. It is an estimate, not a bill: on a subscription plan it is \
not what you pay. Input tokens include cache reads and writes. A run without a cost (Codex, Gemini and other CLIs report none) counts its \
tokens, and its cost shows as unknown. Days start at midnight UTC.";
const LIMITS_NOTE: &str = "Hersir reads only what the coding CLIs report in your agents' runs and chat turns; it never asks Anthropic or \
OpenAI. Each number shows with the time it was read, and not after its window has reset.";

/// From this share used, a limit shows as near its end (the window's `NEAR_PERCENT`).
const NEAR_PERCENT: f64 = 80.0;

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Usage { period: DEFAULT_PERIOD, limits_tab: false, usage: None, limits: None, top: 0, page: 1, lines: Vec::new(), built: None };
    v.load(ctx);
    Box::new(v)
}

/// One reading of a limit (gizai-core's `limits::Reading`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Reading {
    used_percent: Option<f64>,
    status: Option<String>,
    resets_at: Option<i64>,
    resets_text: Option<String>,
    observed_at: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Limit {
    key: String,
    name: String,
    window_minutes: Option<i64>,
    reading: Option<Reading>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LimitAgent {
    name: String,
    status: String,
}

/// One coding CLI's limits (gizai-core's `limits::CliLimits`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CliLimits {
    name: String,
    kind: String,
    readable: bool,
    account_dir: Option<String>,
    limits: Vec<Limit>,
    agents: Vec<LimitAgent>,
    lead_chat: bool,
    chats: i64,
}

pub struct Usage {
    /// The period (`PERIODS`).
    period: usize,
    /// The Subscription tab shows.
    limits_tab: bool,
    usage: Option<Result<Summary, String>>,
    limits: Option<Result<Vec<CliLimits>, String>>,
    top: usize,
    page: usize,
    lines: Vec<Line<'static>>,
    /// The width and time the lines were made for.
    built: Option<(usize, i64)>,
}

impl Usage {
    fn load(&mut self, ctx: &Ctx) {
        if self.limits_tab {
            self.limits = Some(
                ctx.source
                    .call("subscription_limits", json!({}))
                    .map_err(|e| e.0)
                    .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer to subscription_limits didn't fit: {e}"))),
            );
        } else {
            let period = PERIODS[self.period].0;
            self.usage = Some(
                ctx.source
                    .call("usage_summary", json!({ "period": period }))
                    .map_err(|e| e.0)
                    .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer to usage_summary didn't fit: {e}"))),
            );
        }
        self.built = None;
    }

    fn build(&mut self, w: usize, ctx: &Ctx) {
        let t = ctx.theme;
        self.lines = if self.limits_tab { self.limit_lines(w, ctx.data.now, t) } else { self.usage_lines(w, t) };
        self.built = Some((w, ctx.data.now));
    }

    /// The usage tab: the totals, per day, per agent, per project, then the note on the cost.
    fn usage_lines(&self, w: usize, t: &Theme) -> Vec<Line<'static>> {
        let mut out = Vec::new();
        let u = match &self.usage {
            None => return out,
            Some(Err(e)) => return wrap(&[Span::styled(format!("Couldn't load the usage: {e}"), t.danger())], w, &[], &[]),
            Some(Ok(u)) => u,
        };
        if u.total.runs == 0 {
            out.push(cut_line(vec![Span::styled(format!("No runs {}.", period_phrase(PERIODS[self.period].0)), t.strong())], w));
            out.extend(wrap(
                &[Span::styled("The agents' runs and the Chief's chat turns show here with their tokens and API cost.", t.dim())],
                w,
                &[],
                &[],
            ));
            return out;
        }
        // the totals, as the window's four numbers
        let field = |name: &str, value: Vec<Span<'static>>| {
            let mut spans = vec![Span::styled(text::pad(name, 16.min(w / 2)), t.faint())];
            spans.extend(value);
            cut_line(spans, w)
        };
        // a value's explanation shows only where it fits whole
        let hinted = |value: String, hint: &str| {
            let mut spans = vec![Span::styled(value.clone(), t.strong())];
            if 16.min(w / 2) + text::width(&value) + 2 + text::width(hint) <= w {
                spans.push(Span::styled(format!("  {hint}"), t.faint()));
            }
            spans
        };
        out.push(field("API cost", hinted(known_cost(&u.total), "an estimate at API prices, not a bill")));
        let unknown = unknown_cost_line(&u.total);
        if !unknown.is_empty() {
            out.push(field("", vec![Span::styled(unknown, t.dim())]));
        }
        out.push(field("Input tokens", hinted(compact(u.total.input_tokens), "cache reads and writes count as input")));
        out.push(field("Output tokens", vec![Span::styled(compact(u.total.output_tokens), t.strong())]));
        out.push(field("Runs", vec![Span::styled(runs_label(&u.total), t.strong())]));
        // per day: a bar each, of the cost (of the tokens when no run reported a cost)
        let by_cost = u.total.cost_usd_micros > 0;
        out.push(Line::default());
        let days = if u.days.len() == 1 { "1 day".to_string() } else { format!("{} days", u.days.len()) };
        let head = if by_cost { format!("API cost per day · {} in {days}", format_usage_cost(&u.total)) } else { format!("Tokens per day · {days}") };
        out.push(cut_line(vec![Span::styled(head, t.strong())], w));
        let max = u.days.iter().map(|d| measure(&d.totals, by_cost)).max().unwrap_or(0);
        let values: Vec<String> = u.days.iter().map(|d| format!("{} · {} tokens", format_usage_cost(&d.totals), compact(d.totals.input_tokens + d.totals.output_tokens))).collect();
        let vw = values.iter().map(|v| text::width(v)).max().unwrap_or(0);
        for (d, value) in u.days.iter().zip(values) {
            let label = text::pad(&day_label(d.day_start), 7);
            let room = w.saturating_sub(7 + 2 + vw);
            let mut spans = vec![Span::styled(label, t.faint())];
            if room >= 4 {
                let bar = bar(measure(&d.totals, by_cost), max, room);
                let bw = text::width(&bar);
                spans.push(Span::styled(bar, t.dim()));
                spans.push(Span::raw(" ".repeat(room - bw + 2)));
                spans.push(Span::styled(text::pad(&value, vw), t.text()));
            } else {
                spans.push(Span::styled(value, t.text()));
            }
            out.push(cut_line(spans, w));
        }
        // per agent, then per project (with the Chief's chat and the cards without a project): each adds up to the total
        out.push(Line::default());
        out.push(cut_line(vec![Span::styled("Per agent", t.strong())], w));
        for a in &u.agents {
            out.extend(share_row(&a.name, &a.totals, &u.total, w, t));
        }
        out.push(Line::default());
        out.push(cut_line(vec![Span::styled("Per project", t.strong())], w));
        for p in &u.projects {
            out.extend(share_row(&format!("{} {}", p.key, p.name), &p.totals, &u.total, w, t));
        }
        out.extend(share_row("Chat (no project)", &u.chat, &u.total, w, t));
        if u.no_project.runs > 0 {
            out.extend(share_row("Cards without a project", &u.no_project, &u.total, w, t));
        }
        out.push(Line::default());
        out.extend(wrap(&[Span::styled(COST_NOTE, t.faint())], w, &[], &[]));
        out
    }

    /// The Subscription tab: each coding CLI, its limits (how much is used, when it resets, when that was read), the
    /// agents on it and the chats that run on it.
    fn limit_lines(&self, w: usize, now: i64, t: &Theme) -> Vec<Line<'static>> {
        let mut out = Vec::new();
        let clis = match &self.limits {
            None => return out,
            Some(Err(e)) => return wrap(&[Span::styled(format!("Couldn't load the limits: {e}"), t.danger())], w, &[], &[]),
            Some(Ok(c)) => c,
        };
        if clis.is_empty() {
            out.push(cut_line(vec![Span::styled("No coding CLI yet: add one in Settings → Coding CLIs.", t.dim())], w));
        }
        let pad2 = vec![Span::raw("  ")];
        for c in clis {
            if !out.is_empty() {
                out.push(Line::default());
            }
            let kind = kind_label(&c.kind);
            let mut head = vec![Span::styled(c.name.clone(), t.strong())];
            if kind != c.name {
                head.push(Span::styled(format!("  {kind}"), t.faint()));
            }
            if let Some(dir) = &c.account_dir {
                head.push(Span::styled(format!("  {dir}"), t.faint()));
            }
            out.push(cut_line(head, w));
            if c.readable {
                let nw = c.limits.iter().map(|l| text::width(&l.name)).max().unwrap_or(0).min(w / 3);
                for l in &c.limits {
                    out.push(limit_line(c, l, nw, w, now, t));
                    if let Some(r) = &l.reading
                        && limit_state(l, now) != "reset"
                    {
                        let reset = reset_label(r, now);
                        let mut when = vec![if reset.is_empty() { "Resets: not said".to_string() } else { format!("Resets {reset}") }];
                        when.push(format!("as of {}", text::ago(r.observed_at, now)));
                        if let Some(span) = window_label(l.window_minutes) {
                            when.push(format!("a window of {span}"));
                        }
                        for line in joined(&when, w.saturating_sub(4 + nw)) {
                            out.push(cut_line(vec![Span::raw(" ".repeat(4 + nw)), Span::styled(line, t.faint())], w));
                        }
                    }
                }
                let note = if c.limits.iter().any(|l| l.reading.is_some()) {
                    source_note(c)
                } else {
                    format!("No run on {} has reported its limits yet. {}", c.name, source_note(c))
                };
                out.extend(wrap(&[Span::styled(note, t.faint())], w, &pad2, &pad2));
            } else {
                out.extend(wrap(&[Span::styled(cant_read(c), t.dim())], w, &pad2, &pad2));
            }
            if c.agents.is_empty() {
                out.extend(wrap(&[Span::styled(format!("No agent runs on {}.", c.name), t.faint())], w, &pad2, &pad2));
            } else {
                let mut spans = vec![Span::styled("Agents on it: ", t.faint())];
                for (i, a) in c.agents.iter().enumerate() {
                    if i > 0 {
                        spans.push(Span::styled(", ", t.faint()));
                    }
                    spans.push(Span::styled(a.name.clone(), t.text()));
                    if a.status == "paused" {
                        spans.push(Span::styled(" (paused)", t.faint()));
                    }
                }
                out.extend(wrap(&spans, w, &pad2, &pad2));
            }
            let chats = chats_line(c);
            if !chats.is_empty() {
                out.extend(wrap(&[Span::styled(chats, t.faint())], w, &pad2, &pad2));
            }
        }
        out.push(Line::default());
        out.extend(wrap(&[Span::styled(LIMITS_NOTE, t.faint())], w, &[], &[]));
        out
    }

    fn scroll(&mut self, m: Move) {
        let last = self.lines.len().saturating_sub(self.page);
        self.top = match m {
            Move::Up => self.top.saturating_sub(1),
            Move::Down => (self.top + 1).min(last),
            Move::PageUp => self.top.saturating_sub(self.page),
            Move::PageDown => (self.top + self.page).min(last),
            Move::Top => 0,
            Move::Bottom => last,
            Move::Left | Move::Right => self.top,
        };
    }

    fn switch(&mut self, limits: bool, ctx: &Ctx) {
        if self.limits_tab != limits {
            self.limits_tab = limits;
            self.top = 0;
            self.load(ctx);
        }
    }
}

impl View for Usage {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        let read = if self.limits_tab { "subscription_limits" } else { "usage_summary" };
        if changed.read(read) {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'p') || is(&k, 'P') {
            if self.limits_tab {
                return Reply::Say("The Subscription tab shows the limits as they are now: u shows the usage in a period.".into());
            }
            let n = PERIODS.len();
            self.period = if is(&k, 'p') { (self.period + 1) % n } else { (self.period + n - 1) % n };
            self.top = 0;
            self.load(ctx);
            return Reply::Done;
        }
        if is(&k, 's') {
            let to = !self.limits_tab;
            self.switch(to, ctx);
            return Reply::Done;
        }
        if is(&k, 'u') {
            self.switch(false, ctx);
            return Reply::Done;
        }
        if k.code == KeyCode::Char(' ') {
            self.scroll(Move::PageDown);
            return Reply::Done;
        }
        match movement(&k) {
            Some(m @ (Move::Up | Move::Down | Move::PageUp | Move::PageDown | Move::Top | Move::Bottom)) => {
                self.scroll(m);
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match m.kind {
            MouseEventKind::ScrollUp => self.scroll(Move::Up),
            MouseEventKind::ScrollDown => self.scroll(Move::Down),
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height < 3 {
            return;
        }
        let t = ctx.theme;
        let w = area.width.saturating_sub(2) as usize;
        if self.built != Some((w, ctx.data.now)) {
            self.build(w, ctx);
        }
        // the header: Usage, the tab and the period with its days; the tabs' keys under it
        let body = Rect { x: area.x, y: area.y + 2, width: area.width, height: area.height - 2 };
        self.page = body.height.max(1) as usize;
        self.top = self.top.min(self.lines.len().saturating_sub(self.page));
        let place = parts::place(self.top, body.height as usize, self.lines.len());
        let mut left = vec![Span::raw(" "), Span::styled("Usage", if ctx.focused { t.focus() } else { t.strong() })];
        if self.limits_tab {
            left.push(Span::styled(" · Subscription", t.text()));
        } else {
            left.push(Span::styled(format!(" · {}", PERIODS[self.period].1), t.text()));
            if let Some(Ok(u)) = &self.usage {
                left.push(Span::styled(format!(" · {}", period_days(u.since, u.until)), t.faint()));
            }
        }
        f.buffer_mut().set_line(area.x, area.y, &parts::row(left, vec![Span::styled(place, t.faint())], area.width as usize), area.width);
        let tabs = if self.limits_tab {
            "u the usage in a period".to_string()
        } else {
            let n = PERIODS.len();
            let (next, before) = (PERIODS[(self.period + 1) % n].1, PERIODS[(self.period + n - 1) % n].1);
            format!("p {next} · P {before} · s the subscriptions' limits")
        };
        f.buffer_mut().set_line(area.x, area.y + 1, &cut_line(vec![Span::raw(" "), Span::styled(tabs, t.faint())], area.width as usize), area.width);
        for (i, line) in self.lines.iter().skip(self.top).take(body.height as usize).enumerate() {
            f.buffer_mut().set_line(body.x + 1, body.y + i as u16, line, w as u16);
        }
    }
}

/// Parts joined with ` · ` in lines of at most `room` columns, a part never broken, each line from a capital.
fn joined(parts: &[String], room: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for p in parts {
        match lines.last_mut() {
            Some(l) if text::width(l) + 3 + text::width(p) <= room => {
                l.push_str(" · ");
                l.push_str(p);
            }
            // a line starts with a capital
            _ => {
                let mut c = p.chars();
                lines.push(c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default());
            }
        }
    }
    lines
}

/// What a row's bar and share measure: the cost, or the tokens when no run reported a cost (`shareBasis`).
fn measure(t: &UsageTotals, by_cost: bool) -> i64 {
    if by_cost { t.cost_usd_micros } else { t.input_tokens + t.output_tokens }
}

/// An agent's or a project's two lines: its name and cost, then its share's bar, the share and its numbers.
fn share_row(name: &str, row: &UsageTotals, total: &UsageTotals, w: usize, t: &Theme) -> Vec<Line<'static>> {
    let by_cost = total.cost_usd_micros > 0;
    let whole = measure(total, by_cost);
    let share = if whole > 0 { (measure(row, by_cost) as f64 / whole as f64 * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    let first = parts::row(vec![Span::raw("  "), Span::styled(name.to_string(), t.text())], vec![Span::styled(format_usage_cost(row), t.text())], w);
    let numbers = format!(
        "{}% · {} · {} in · {} out",
        share.round() as i64,
        runs_label(row),
        compact(row.input_tokens),
        compact(row.output_tokens)
    );
    let room = w.saturating_sub(4);
    let bw = (room / 4).clamp(4, 24);
    let mut spans = vec![Span::raw("    ")];
    if room > bw + 10 {
        let b = bar((share * 100.0) as i64, 10_000, bw);
        let used = text::width(&b);
        spans.push(Span::styled(b, t.dim()));
        spans.push(Span::raw(" ".repeat(bw - used + 1)));
    }
    spans.push(Span::styled(numbers, t.faint()));
    vec![first, cut_line(spans, w)]
}

/// A limit's line: its name, a bar of how much is used and the share, or why there is no number.
fn limit_line(c: &CliLimits, l: &Limit, nw: usize, w: usize, now: i64, t: &Theme) -> Line<'static> {
    let mut spans = vec![Span::raw("  "), Span::styled(text::pad(&text::cut(&l.name, nw), nw), t.text()), Span::raw("  ")];
    let state = limit_state(l, now);
    match &l.reading {
        None => spans.push(Span::styled(unread_label(c, l), t.dim())),
        Some(r) if state == "reset" => {
            let when = r.resets_at.map(|at| format!("Reset {} · no newer number", text::ago(at, now))).unwrap_or_default();
            spans.push(Span::styled(when, t.dim()));
        }
        Some(r) => {
            let style: Style = match state {
                "reached" => t.danger(),
                "near" => t.warning(),
                _ => t.text(),
            };
            if let Some(p) = r.used_percent {
                let room = w.saturating_sub(2 + nw + 2 + 16);
                let bw = room.min(24);
                if bw >= 4 {
                    let filled = bar((p.clamp(0.0, 100.0) * 100.0) as i64, 10_000, bw);
                    let used = text::width(&filled);
                    spans.push(Span::styled(filled, style));
                    spans.push(Span::styled("░".repeat(bw - used), t.rule()));
                    spans.push(Span::raw(" "));
                }
            }
            spans.push(Span::styled(used_label(l, now), style));
        }
    }
    cut_line(spans, w)
}

/// Where a limit stands now (the window's `limitState`): unread, reset (its window reset since the reading), ok, near,
/// reached.
fn limit_state(l: &Limit, now: i64) -> &'static str {
    let Some(r) = &l.reading else { return "unread" };
    if r.resets_at.is_some_and(|at| at <= now) {
        return "reset";
    }
    if r.status.as_deref() == Some("rejected") || r.used_percent.is_some_and(|p| p >= 100.0) {
        return "reached";
    }
    if r.status.as_deref() == Some("allowed_warning") || r.used_percent.is_some_and(|p| p >= NEAR_PERCENT) {
        return "near";
    }
    "ok"
}

/// "42%", "<1%", "Limit reached" (the window's `usedLabel`).
fn used_label(l: &Limit, now: i64) -> String {
    let state = limit_state(l, now);
    let Some(r) = &l.reading else { return String::new() };
    if state == "reset" {
        return String::new();
    }
    match r.used_percent {
        None if state == "reached" => "Limit reached".into(),
        None => String::new(),
        Some(p) if p > 0.0 && p < 1.0 => "<1%".into(),
        Some(p) => format!("{}%", p.round() as i64),
    }
}

/// When it resets, from now: "in 2h 10m", "in 3d"; as the CLI wrote it when it gave no time; "" when it didn't say.
fn reset_label(r: &Reading, now: i64) -> String {
    match r.resets_at {
        Some(at) => format!("in {}", until(at - now)),
        None => r.resets_text.as_deref().map(str::trim).unwrap_or("").to_string(),
    }
}

/// "12m", "2h 10m", "3d 4h": how long until then.
fn until(ms: i64) -> String {
    let m = (ms.max(0) as f64 / 60_000.0).round() as i64;
    if m < 60 {
        format!("{m}m")
    } else if m < 24 * 60 {
        if m % 60 == 0 { format!("{}h", m / 60) } else { format!("{}h {}m", m / 60, m % 60) }
    } else {
        let h = m / 60;
        if h % 24 == 0 { format!("{}d", h / 24) } else { format!("{}d {}h", h / 24, h % 24) }
    }
}

/// "5 hours", "7 days" (the window's `windowLabel`).
fn window_label(minutes: Option<i64>) -> Option<String> {
    let m = minutes.filter(|m| *m > 0)?;
    Some(if m % 1440 == 0 {
        if m == 1440 { "1 day".into() } else { format!("{} days", m / 1440) }
    } else if m % 60 == 0 {
        if m == 60 { "1 hour".into() } else { format!("{} hours", m / 60) }
    } else {
        format!("{m} minutes")
    })
}

/// A limit no run has reported yet (the window's `unreadLabel`).
fn unread_label(c: &CliLimits, _l: &Limit) -> &'static str {
    if c.kind == "codex" { "Not read yet" } else { "Not reported yet" }
}

/// Where a block's numbers come from (the window's `sourceNote`).
fn source_note(c: &CliLimits) -> String {
    match c.kind.as_str() {
        "claude_code" => format!(
            "Claude Code reports these limits in the runs and chat turns on {} when they change, on a Claude subscription only. Hersir keeps the newest numbers.",
            c.name
        ),
        "codex" => {
            let at = c.account_dir.as_ref().map(|d| format!(" ({d}/sessions)")).unwrap_or_default();
            format!("Codex writes these limits in its session log{at}. Hersir reads the log of each run on {} when the run ends.", c.name)
        }
        _ => cant_read(c),
    }
}

/// A CLI whose limits Hersir can't read (the window's `cantRead`).
fn cant_read(c: &CliLimits) -> String {
    if c.kind == "gemini" {
        "Hersir can't read Gemini's limits yet.".into()
    } else {
        format!("Hersir can't read the limits of {} yet: it reads Claude Code's and Codex's.", c.name)
    }
}

/// Which chats run on a CLI (the window's `chatsLine`).
fn chats_line(c: &CliLimits) -> String {
    let picked = if c.chats > 0 { format!("{} picked it under Runs on.", if c.chats == 1 { "1 chat".into() } else { format!("{} chats", c.chats) }) } else { String::new() };
    if c.lead_chat {
        if picked.is_empty() { "The Chief's chat runs here.".into() } else { format!("The Chief's chat runs here, and {picked}") }
    } else {
        picked
    }
}

/// The window's `KIND_LABEL`.
fn kind_label(kind: &str) -> String {
    match kind {
        "claude_code" => "Claude Code".into(),
        "codex" => "Codex".into(),
        "gemini" => "Gemini".into(),
        "other" => "Other".into(),
        k => k.to_string(),
    }
}

/// A bar of `value` out of `max` in at most `room` columns, in eighths (█ ▉ ▊ ▋ ▌ ▍ ▎ ▏); anything above 0 shows at
/// least an eighth.
fn bar(value: i64, max: i64, room: usize) -> String {
    if value <= 0 || max <= 0 || room == 0 {
        return String::new();
    }
    let eighths = ((value as f64 / max as f64) * (room * 8) as f64).round().max(1.0) as usize;
    let eighths = eighths.min(room * 8);
    let mut s = "█".repeat(eighths / 8);
    const PART: [&str; 8] = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    s.push_str(PART[eighths % 8]);
    s
}

/// "today", "in the last 7 days", "this month": after "No runs" (the window's `periodPhrase`).
fn period_phrase(period: &str) -> String {
    match period {
        "today" => "today".into(),
        "month" => "this month".into(),
        "7d" => "in the last 7 days".into(),
        _ => "in the last 30 days".into(),
    }
}

/// "950", "12.3K", "4.56M", "1.2B": the window's `formatTokenCount` (compact, at most three digits).
pub fn compact(n: i64) -> String {
    if n.abs() < 1000 {
        return n.to_string();
    }
    let units = [(1e3, "K"), (1e6, "M"), (1e9, "B"), (1e12, "T")];
    let mut i = 0;
    while i + 1 < units.len() && (n.abs() as f64) >= units[i + 1].0 {
        i += 1;
    }
    loop {
        let v = n as f64 / units[i].0;
        let digits = (v.abs() as i64).to_string().len();
        let decimals = 3usize.saturating_sub(digits);
        let factor = 10f64.powi(decimals as i32);
        let rounded = (v * factor).round() / factor;
        if rounded.abs() >= 1000.0 && i + 1 < units.len() {
            i += 1;
            continue;
        }
        let mut s = format!("{rounded:.decimals$}");
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        return format!("{s}{}", units[i].1);
    }
}

/// "$1.23", "Unknown", "$1.23 + unknown": the window's `formatUsageCost`.
fn format_usage_cost(t: &UsageTotals) -> String {
    if t.unknown_cost_runs <= 0 {
        text::cost(t.cost_usd_micros)
    } else if t.cost_usd_micros <= 0 {
        "Unknown".into()
    } else {
        format!("{} + unknown", text::cost(t.cost_usd_micros))
    }
}

/// The known part of the cost: "$1.23", or "Unknown" (the window's `knownCost`).
fn known_cost(t: &UsageTotals) -> String {
    if t.cost_usd_micros <= 0 && t.unknown_cost_runs > 0 { "Unknown".into() } else { text::cost(t.cost_usd_micros) }
}

/// "+ an unknown cost for 3 runs" (the window's `unknownCostLine`).
fn unknown_cost_line(t: &UsageTotals) -> String {
    if t.unknown_cost_runs <= 0 || t.cost_usd_micros <= 0 {
        return String::new();
    }
    let runs = if t.unknown_cost_runs == 1 { "1 run".to_string() } else { format!("{} runs", t.unknown_cost_runs) };
    format!("+ an unknown cost for {runs}")
}

/// "12 runs", "3 runs · 8 chat turns", "1 chat turn" (the window's `runsLabel`).
fn runs_label(t: &UsageTotals) -> String {
    let plural = |n: i64, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let runs = t.runs - t.chat_turns;
    if t.chat_turns <= 0 {
        plural(runs, "run")
    } else if runs <= 0 {
        plural(t.chat_turns, "chat turn")
    } else {
        format!("{} · {}", plural(runs, "run"), plural(t.chat_turns, "chat turn"))
    }
}

/// A UTC day: "9 Oct" (the window's `dayLabel`).
fn day_label(ms: i64) -> String {
    let (_, m, d) = civil(ms.div_euclid(86_400_000));
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{d} {}", MONTHS[(m - 1) as usize])
}

/// "9 Oct", or "1 Oct – 9 Oct": the days from `since` up to `until` (the window's `periodDays`).
fn period_days(since: i64, until: i64) -> String {
    let first = day_label(since);
    let last = day_label(until - 1);
    if first == last { first } else { format!("{first} – {last}") }
}

/// The year, month and day of a day counted from 1 Jan 1970 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}
