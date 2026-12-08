//! At work: every run that works now (`live_runs`, the status bar's "● 3 at work"), newest first: its card (id and title),
//! its agent, the card's column, how long it has run, and its log's last line. It changes as runs start and end
//! (`runs-changed`) and as their logs grow (`run-events`); Enter opens the selected run's log.
//!
//! The runs come from the shared data (`Data::live`); each run's agent and start from its card's `list_runs`, its last
//! line from `run_events` once, then from `run-events`.
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::keys::{KeyHelp, Move, help, movement};
use crate::live::Changed;
use crate::model::{LiveRun, RunEvent, SeqEvent};
use crate::source::Commands;
use crate::text::{self, cut_line};
use crate::theme::Theme;
use gizai_core::model::Run;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::collections::HashMap;

pub const INFO: ViewInfo = ViewInfo { name: "work", title: "At work", keys: KEYS, commands: COMMANDS, open };

/// Its command.
const COMMANDS: &[crate::commands::Command] = &[crate::commands::Command { words: "runs", arg: None, what: "At work: the runs that work now (as w)", run: |_, _| Reply::Go("work") }];

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The run above, below"),
    help("g G  Home End", "The first, the last run"),
    help("Enter", "Open the selected run's log"),
    help("Esc", "Back"),
];

/// From this width a run takes two lines: card, agent, column and time on the first. Under it, three.
const WIDE: usize = 90;

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut view = Work { runs: HashMap::new(), last: HashMap::new(), selected: None, top: 0, rows: Vec::new() };
    view.load(ctx, true, true);
    Box::new(view)
}

pub struct Work {
    /// Each run at work as its card's `list_runs` has it, by run id (an error: why it couldn't be loaded).
    runs: HashMap<String, Result<Run, String>>,
    /// Each run's last line and the number of the event it comes from, by run id.
    last: HashMap<String, (u64, Line<'static>)>,
    /// The selected run's id.
    selected: Option<String>,
    /// The first run in sight.
    top: usize,
    /// Where each run in sight was drawn, for the mouse.
    rows: Vec<(Rect, String)>,
}

impl Work {
    /// Loads the runs at work it doesn't have yet, and forgets the ones that ended: with `runs_again` every run's row
    /// (its agent, its start), with `logs_again` every run's last line (after a reconnect: `run-events` keep them
    /// otherwise).
    fn load(&mut self, ctx: &Ctx, runs_again: bool, logs_again: bool) {
        let live = &ctx.data.live;
        self.runs.retain(|id, _| live.iter().any(|r| &r.run_id == id));
        self.last.retain(|id, _| live.iter().any(|r| &r.run_id == id));
        let mut by_task: HashMap<&str, Result<Vec<Run>, String>> = HashMap::new();
        for r in live {
            if !runs_again && self.runs.get(&r.run_id).is_some_and(|x| x.is_ok()) {
                continue;
            }
            let runs = by_task.entry(r.task_id.as_str()).or_insert_with(|| ctx.source.list_runs(&r.task_id).map_err(|e| e.0));
            let run = match runs {
                Ok(runs) => runs.iter().find(|x| x.id == r.run_id).cloned().ok_or_else(|| "it isn't among its card's runs yet".to_string()),
                Err(e) => Err(e.clone()),
            };
            self.runs.insert(r.run_id.clone(), run);
        }
        for r in live {
            if logs_again || !self.last.contains_key(&r.run_id) {
                // its last line: the end of its log
                match ctx.source.run_events(&r.run_id, None) {
                    Ok(events) => self.take(&r.run_id, &events, ctx.theme),
                    Err(e) => {
                        self.last.insert(r.run_id.clone(), (0, Line::from(Span::styled(format!("Couldn't load its log: {}", e.0), ctx.theme.danger()))));
                    }
                }
            }
        }
    }

    /// The newest of `events` that makes a line is the run's last line, unless it has a newer one already.
    fn take(&mut self, run_id: &str, events: &[SeqEvent], t: &Theme) {
        let newest = events.iter().rev().find_map(|e| last_line(&e.event, t).map(|l| (e.seq, l)));
        if let Some((seq, line)) = newest
            && self.last.get(run_id).is_none_or(|(had, _)| seq >= *had)
        {
            self.last.insert(run_id.to_string(), (seq, line));
        }
    }

    /// The runs at work in the order shown: newest first.
    fn ordered<'d>(&self, ctx: &Ctx<'d>) -> Vec<&'d LiveRun> {
        let mut live: Vec<&LiveRun> = ctx.data.live.iter().collect();
        let start = |r: &LiveRun| match self.runs.get(&r.run_id) {
            Some(Ok(run)) => run.started_at.unwrap_or(run.created_at),
            _ => 0,
        };
        live.sort_by(|a, b| start(b).cmp(&start(a)).then_with(|| a.run_id.cmp(&b.run_id)));
        live
    }

    /// The selected run's place in `order`, choosing the first when none is (or the selected one ended).
    fn place(&mut self, order: &[&LiveRun]) -> Option<usize> {
        let at = self.selected.as_ref().and_then(|id| order.iter().position(|r| &r.run_id == id));
        match at {
            Some(i) => Some(i),
            None => {
                self.selected = order.first().map(|r| r.run_id.clone());
                order.first().map(|_| 0)
            }
        }
    }

    /// A run's lines at width `w` (one column of margin on each side included).
    fn run_lines(&self, r: &LiveRun, id_w: usize, w: usize, ctx: &Ctx) -> Vec<Line<'static>> {
        let t = ctx.theme;
        let task = ctx.data.tasks.iter().find(|x| x.id == r.task_id);
        let ident = task.map(|x| x.identifier.clone()).unwrap_or_default();
        let title = task.map(|x| x.title.clone()).unwrap_or_else(|| "A card that isn't on your boards".into());
        let column = task.map(|x| x.state_name.clone()).unwrap_or_default();
        let (agent, took) = match self.runs.get(&r.run_id) {
            Some(Ok(run)) => {
                let since = run.started_at.unwrap_or(run.created_at);
                (run.agent_name.clone(), if run.started_at.is_some() { text::minutes(ctx.data.now - since) } else { "Starting".into() })
            }
            _ => (String::new(), String::new()),
        };
        let last = match (self.last.get(&r.run_id), self.runs.get(&r.run_id)) {
            (_, Some(Err(e))) => Line::from(Span::styled(format!("Couldn't load the run: {e}"), t.danger())),
            (Some((_, line)), _) => line.clone(),
            (None, _) => Line::from(Span::styled("No output yet", t.faint())),
        };
        let mut last_spans = vec![Span::raw("   ")];
        last_spans.extend(last.spans);
        let mut out = Vec::new();
        let head = vec![Span::raw(" "), Span::styled("● ", t.live()), Span::styled(text::pad(&ident, id_w), t.dim()), Span::raw(" ")];
        if w >= WIDE {
            // card · agent · column · time, side by side: the title takes what the others leave
            let (agent_w, col_w, time_w) = (16, 14, 9);
            let title_w = w.saturating_sub(text::spans_width(&head) + agent_w + col_w + time_w + 4);
            let mut line = head;
            line.extend([
                Span::styled(text::pad(&title, title_w), t.text()),
                Span::raw("  "),
                Span::styled(text::pad(&agent, agent_w), t.text()),
                Span::raw(" "),
                Span::styled(text::pad(&column, col_w), t.dim()),
                Span::raw(" "),
                Span::styled(format!("{took:>time_w$}"), t.faint()),
            ]);
            out.push(cut_line(line, w));
        } else {
            let mut line = head;
            line.push(Span::styled(title, t.text()));
            out.push(cut_line(line, w));
            let mut second = vec![Span::raw("   ")];
            for (i, (s, style)) in [(agent, t.text()), (column, t.dim()), (took, t.faint())].into_iter().filter(|(s, _)| !s.is_empty()).enumerate() {
                if i > 0 {
                    second.push(Span::styled(" · ", t.faint()));
                }
                second.push(Span::styled(s, style));
            }
            out.push(cut_line(second, w));
        }
        out.push(cut_line(last_spans, w.saturating_sub(1)));
        out
    }
}

/// The line an event makes as a run's last line, on one line; None for one the log doesn't show.
pub fn last_line(e: &RunEvent, t: &Theme) -> Option<Line<'static>> {
    let one = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let say = |s: String, style: Style| Some(Line::from(Span::styled(s, style)));
    match e {
        RunEvent::Init { model } if model.is_empty() => say("Started".into(), t.faint()),
        RunEvent::Init { model } => say(format!("Started · {model}"), t.faint()),
        RunEvent::Text { text } => {
            let text = super::run::agent_text(text);
            let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
            say(one(line), t.dim())
        }
        RunEvent::ToolUse { name, summary } => {
            Some(Line::from(vec![Span::styled(name.clone(), t.dim()), Span::styled(format!(" {}", one(summary)), t.faint())]))
        }
        RunEvent::ToolResult { is_error: true, preview } => {
            let first = preview.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            say(if first.is_empty() { "Error".into() } else { format!("Error: {first}") }, t.danger())
        }
        RunEvent::ToolResult { .. } => None,
        RunEvent::Result { is_error: false, .. } => say("Done".into(), t.success()),
        RunEvent::Result { subtype, .. } => say(format!("Ended with {subtype}"), t.danger()),
        RunEvent::Note { text } => say(one(text), t.warning()),
        RunEvent::Refused { tool, input, .. } => say(one(&format!("Refused: {tool} {input}")), t.danger()),
        RunEvent::McpServers { .. } | RunEvent::Unknown => None,
        RunEvent::Other { raw_type } if raw_type.starts_with("cap_exceeded") => say("Stopped at a limit".into(), t.danger()),
        RunEvent::Other { .. } => None,
    }
}

impl View for Work {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    /// Runs that started load; the ones that ended go (the shared data has the runs at work already); the last lines take
    /// the runs' new events. After a reconnect, everything again.
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if !changed.only_run_events() {
            self.load(ctx, changed.all || changed.read("list_runs"), changed.all);
        }
        for (run_id, raw) in &changed.run_events {
            if !ctx.data.live.iter().any(|r| &r.run_id == run_id) {
                continue;
            }
            let events: Vec<SeqEvent> = raw.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
            self.take(run_id, &events, ctx.theme);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let order = self.ordered(ctx);
        let Some(at) = self.place(&order) else {
            return if k.code == KeyCode::Esc { Reply::Back } else { Reply::Ignored };
        };
        let last = order.len() - 1;
        let to = match (k.code, movement(&k)) {
            (KeyCode::Esc, _) => return Reply::Back,
            (KeyCode::Enter, _) => {
                let r = order[at];
                return Reply::Open(super::run::route(&r.task_id, &r.run_id));
            }
            (_, Some(Move::Up)) => at.saturating_sub(1),
            (_, Some(Move::Down)) => (at + 1).min(last),
            (_, Some(Move::Top)) => 0,
            (_, Some(Move::Bottom)) => last,
            (_, Some(Move::PageUp)) => at.saturating_sub(5),
            (_, Some(Move::PageDown)) => (at + 5).min(last),
            _ => return Reply::Ignored,
        };
        self.selected = Some(order[to].run_id.clone());
        Reply::Done
    }

    /// A click selects a run; a click on the selected run opens it. The wheel moves the selection.
    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let Some((_, id)) = self.rows.iter().find(|(r, _)| m.row >= r.y && m.row < r.y + r.height) else { return Reply::Ignored };
                if self.selected.as_ref() == Some(id)
                    && let Some(r) = ctx.data.live.iter().find(|r| &r.run_id == id)
                {
                    return Reply::Open(super::run::route(&r.task_id, &r.run_id));
                }
                self.selected = Some(id.clone());
                Reply::Done
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let order = self.ordered(ctx);
                if let Some(at) = self.place(&order) {
                    let to = if m.kind == MouseEventKind::ScrollUp { at.saturating_sub(1) } else { (at + 1).min(order.len() - 1) };
                    self.selected = Some(order[to].run_id.clone());
                }
                Reply::Done
            }
            _ => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        self.rows.clear();
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let order = self.ordered(ctx);
        let at = self.place(&order);
        let w = area.width as usize;
        let head = vec![
            Span::raw(" "),
            Span::styled("At work", if ctx.focused { t.focus() } else { t.strong() }),
            Span::styled(format!(" {}", order.len()), t.faint()),
        ];
        f.buffer_mut().set_line(area.x, area.y, &cut_line(head, w), area.width);
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        if order.is_empty() {
            if body.height > 0 {
                f.buffer_mut().set_line(body.x, body.y, &cut_line(vec![Span::styled(" No agent at work.", t.faint())], w), area.width);
            }
            return;
        }
        let id_w = order.iter().filter_map(|r| ctx.data.tasks.iter().find(|x| x.id == r.task_id)).map(|x| text::width(&x.identifier)).max().unwrap_or(0);
        let per = if w >= WIDE { 2 } else { 3 };
        // the runs in sight, the selected one among them
        let fits = (body.height as usize / per).max(1);
        let at = at.unwrap_or(0);
        if at < self.top {
            self.top = at;
        } else if at >= self.top + fits {
            self.top = at + 1 - fits;
        }
        self.top = self.top.min(order.len().saturating_sub(fits));
        let mut y = body.y;
        for (i, r) in order.iter().enumerate().skip(self.top).take(fits) {
            let lines = self.run_lines(r, id_w, w, ctx);
            let h = (lines.len() as u16).min(body.y + body.height - y);
            for (j, line) in lines.iter().take(h as usize).enumerate() {
                f.buffer_mut().set_line(area.x, y + j as u16, line, area.width);
            }
            let rect = Rect { x: area.x, y, width: area.width, height: h };
            if i == at {
                f.buffer_mut().set_style(rect, t.selected(ctx.focused));
            }
            self.rows.push((rect, r.run_id.clone()));
            y += h;
        }
        // what doesn't fit, on the header's right
        let above = self.top;
        let below = order.len().saturating_sub(self.top + fits);
        if above + below > 0 {
            let more = match (above, below) {
                (0, b) => format!("↓ {b} more "),
                (a, 0) => format!("↑ {a} more "),
                (a, b) => format!("↑ {a} ↓ {b} more "),
            };
            let mw = text::width(&more) as u16;
            if mw + 12 < area.width {
                f.buffer_mut().set_string(area.x + area.width - mw, area.y, &more, t.faint());
            }
        }
    }
}
