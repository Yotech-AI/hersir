//! A run: its log as the window's run panel shows it (`src/components/RunPanel.tsx`'s `Stream`, `RunHistory.tsx`): the
//! agent's text as Markdown, its tool calls with their input in short and their results folded (Enter unfolds one), the
//! calls it was refused, Hersir's notes, and how it ended with its summary. Above the log, where it stays: the card, the
//! agent, the run's state, when it started, how long it ran, its tokens and its cost.
//!
//! - **Its events:** `run_events` (the last 500) when it opens, then live from `run-events` (`Changed::run_events`), in
//!   `seq` order and one copy each (`model::merge_events`), the last 500 kept. A batch that starts past the event after
//!   the last one it has, a connection that comes back and the run's end ask `run_events` for what came after its last
//!   one, so nothing is missed or doubled.
//! - **Following:** it opens at its end and stays there as lines come, as `tail -f` does: following is the cursor on the
//!   last line. Up, a page up or the top stops following; `G`, `End` or `f` goes to the end and follows again, as going
//!   down to the last line does.
//! - **Long logs:** each event's lines are made once per width (and per fold) and kept; only the lines in sight are
//!   drawn, so a log of thousands of lines scrolls as fast as a short one.
//!
//! Its route's id is `<card id>/<run id>`: `list_runs` finds the run by its card.
use super::card::run_state;
use super::{About, Ctx, Reply, Route, View, ViewInfo};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::markdown;
use crate::model::{RUN_EVENTS_KEPT, RunEvent, SeqEvent, merge_events};
use crate::source::{Commands, SourceError};
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use gizai_core::model::{Run, Task};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use std::collections::{HashMap, HashSet};

pub const INFO: ViewInfo = ViewInfo { name: "run", title: "Run", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The line above, below (up stops following)"),
    help("PgUp PgDn  Space", "A page up, down"),
    help("g  Home", "The first line"),
    help("G  End  f", "The end, and follow it while the run works"),
    help("Enter", "Unfold or fold a tool call's result"),
    help("S", "Stop this run while it works"),
    help("U", "Continue this run when it stopped part-way, with a note"),
    help("a", "The card's actions"),
    help("Esc", "Back"),
];

/// The route that opens a card's run.
pub fn route(task_id: &str, run_id: &str) -> Route {
    Route::item("run", format!("{task_id}/{run_id}"))
}

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let id = route.id.clone().unwrap_or_default();
    let (task_id, run_id) = match id.split_once('/') {
        Some((task, run)) => (task.to_string(), run.to_string()),
        // a run id alone: its card from the runs at work
        None => (ctx.data.live.iter().find(|r| r.run_id == id).map(|r| r.task_id.clone()).unwrap_or_default(), id),
    };
    let mut view = RunLog {
        task: None,
        run: Ok(None),
        events: Vec::new(),
        events_error: None,
        unfolded: HashSet::new(),
        shown: Vec::new(),
        made: HashMap::new(),
        starts: Vec::new(),
        tail: Vec::new(),
        total: 0,
        built_for: 0,
        dirty: true,
        cursor: 0,
        top: 0,
        follow: true,
        page: 1,
        body: Rect::default(),
        task_id,
        run_id,
    };
    if !ctx.data.tasks.iter().any(|t| t.id == view.task_id) {
        view.task = ctx.source.get_task(&view.task_id).ok();
    }
    view.load_run(ctx);
    match ctx.source.run_events(&view.run_id, None) {
        Ok(events) => {
            view.take(events);
        }
        Err(e) => view.events_error = Some(e.0),
    }
    Box::new(view)
}

pub struct RunLog {
    task_id: String,
    run_id: String,
    /// The card, when the shared data doesn't have it.
    task: Option<Task>,
    /// The run as its card's `list_runs` has it; None when it isn't there.
    run: Result<Option<Run>, String>,
    /// Its events, oldest first, the last `RUN_EVENTS_KEPT`.
    events: Vec<SeqEvent>,
    /// Why its events couldn't be loaded.
    events_error: Option<String>,
    /// The results unfolded, by their `seq`.
    unfolded: HashSet<u64>,
    /// The events the log shows (indexes into `events`), each with whether an empty line goes before it.
    shown: Vec<(usize, bool)>,
    /// Each shown event's lines, by its `seq`, as they were made.
    made: HashMap<u64, Made>,
    /// The line each shown event starts at.
    starts: Vec<usize>,
    /// After the events: a word when there are none, and how the run ended.
    tail: Vec<Line<'static>>,
    total: usize,
    built_for: u16,
    /// Something changed: the lines are counted again before the next draw.
    dirty: bool,
    /// The selected line.
    cursor: usize,
    top: usize,
    /// The cursor stays on the last line as lines come.
    follow: bool,
    page: usize,
    /// Where the log's lines were drawn, for the mouse.
    body: Rect,
}

/// An event's lines, and what they were made for.
struct Made {
    width: usize,
    open: bool,
    gap: bool,
    lines: Vec<Line<'static>>,
}

impl RunLog {
    fn load_run(&mut self, ctx: &Ctx) {
        self.run = ctx.source.list_runs(&self.task_id).map(|runs| runs.into_iter().find(|r| r.id == self.run_id)).map_err(|e: SourceError| e.0);
        self.dirty = true;
    }

    /// Takes events into the log (merged by `seq`); whether it changed. Past the last 500 the oldest go: scrolled up, the
    /// lines in sight stay in sight.
    fn take(&mut self, more: Vec<SeqEvent>) -> bool {
        let overflows = self.events.len() + more.len() > RUN_EVENTS_KEPT;
        let had: Vec<(u64, usize)> = if overflows {
            self.shown.iter().map(|&(i, _)| self.events[i].seq).map(|seq| (seq, self.made.get(&seq).map_or(0, |m| m.lines.len()))).collect()
        } else {
            Vec::new()
        };
        if !merge_events(&mut self.events, more, RUN_EVENTS_KEPT) {
            return false;
        }
        let first = self.events.first().map_or(0, |e| e.seq);
        let gone: usize = had.iter().filter(|(seq, _)| *seq < first).map(|(_, n)| n).sum();
        if !self.follow {
            self.cursor = self.cursor.saturating_sub(gone);
            self.top = self.top.saturating_sub(gone);
        }
        self.events_error = None;
        self.reshape();
        true
    }

    /// Asks Hersir for the events after `after` (all of them for None): the last one it had before what may be missing.
    fn catch_up(&mut self, after: Option<u64>, ctx: &Ctx) {
        match ctx.source.run_events(&self.run_id, after) {
            Ok(events) => {
                self.take(events);
            }
            Err(e) if self.events.is_empty() => self.events_error = Some(e.0),
            Err(_) => {}
        }
    }

    /// Which events show, and where an empty line goes (around the agent's text, before the end); forgets what was made
    /// for events no longer kept.
    fn reshape(&mut self) {
        let mut shown: Vec<(usize, bool)> = Vec::new();
        let mut prev_text = false;
        for (i, e) in self.events.iter().enumerate() {
            if !shows(&e.event) {
                continue;
            }
            let text = matches!(e.event, RunEvent::Text { .. });
            let gap = !shown.is_empty() && (text || prev_text || matches!(e.event, RunEvent::Result { .. }));
            shown.push((i, gap));
            prev_text = text;
        }
        self.shown = shown;
        if let Some(first) = self.events.first().map(|e| e.seq) {
            self.made.retain(|seq, _| *seq >= first);
            self.unfolded.retain(|seq| *seq >= first);
        }
        self.dirty = true;
    }

    /// The run works now.
    fn live(&self, ctx: &Ctx) -> bool {
        ctx.data.live.iter().any(|r| r.run_id == self.run_id)
            || matches!(&self.run, Ok(Some(r)) if r.status == "running" || r.status == "queued")
    }

    /// Makes the lines that aren't made for this width and fold yet, and counts them all.
    fn layout(&mut self, w: usize, ctx: &Ctx) {
        let t = ctx.theme;
        let mut starts = Vec::with_capacity(self.shown.len());
        let mut at = 0;
        for &(i, gap) in &self.shown {
            let e = &self.events[i];
            let open = self.unfolded.contains(&e.seq);
            let fresh = self.made.get(&e.seq).is_some_and(|m| m.width == w && m.open == open && m.gap == gap);
            if !fresh {
                let mut lines = if gap { vec![Line::default()] } else { Vec::new() };
                lines.extend(event_lines(&e.event, w, open, t));
                self.made.insert(e.seq, Made { width: w, open, gap, lines });
            }
            starts.push(at);
            at += self.made[&e.seq].lines.len();
        }
        self.starts = starts;
        let mut tail = Vec::new();
        let live = self.live(ctx);
        if self.shown.is_empty() {
            tail.push(match &self.events_error {
                Some(e) => Line::from(Span::styled(text::cut(&format!("Couldn't load its output: {e}"), w), t.danger())),
                None if live => Line::from(Span::styled("No output yet.", t.faint())),
                None => Line::from(Span::styled("No output.", t.faint())),
            });
        }
        if !live && let Ok(Some(run)) = &self.run {
            tail.extend(outcome_lines(run, w, t));
        }
        self.total = at + tail.len();
        self.tail = tail;
        self.dirty = false;
    }

    /// Line `i` of the log.
    fn line(&self, i: usize) -> Option<&Line<'static>> {
        let events_end = self.total - self.tail.len();
        if i >= events_end {
            return self.tail.get(i - events_end);
        }
        let k = self.starts.partition_point(|&s| s <= i).checked_sub(1)?;
        let seq = self.events[self.shown[k].0].seq;
        self.made.get(&seq).and_then(|m| m.lines.get(i - self.starts[k]))
    }

    /// The shown event line `i` belongs to.
    fn shown_at(&self, i: usize) -> Option<usize> {
        if i >= self.total - self.tail.len() {
            return None;
        }
        self.starts.partition_point(|&s| s <= i).checked_sub(1)
    }

    /// Enter: unfolds or folds the result on the cursor's line, or the one right after the tool call there.
    fn toggle(&mut self) {
        let Some(k) = self.shown_at(self.cursor) else { return };
        let result = |k: usize| self.shown.get(k).map(|&(i, _)| i).filter(|&i| matches!(self.events[i].event, RunEvent::ToolResult { .. }));
        let target = match self.events[self.shown[k].0].event {
            RunEvent::ToolResult { .. } => result(k),
            RunEvent::ToolUse { .. } => result(k + 1),
            _ => None,
        };
        if let Some(i) = target {
            let seq = self.events[i].seq;
            if !self.unfolded.remove(&seq) {
                self.unfolded.insert(seq);
            }
            // the cursor stays on the result's first line
            if matches!(self.events[self.shown[k].0].event, RunEvent::ToolUse { .. }) {
                self.cursor = self.starts.get(k + 1).copied().unwrap_or(self.cursor) + self.shown[k + 1].1 as usize;
            }
            self.dirty = true;
        }
    }

    /// Lines counted for what changed since the last draw (events can come between a draw and a key), at the width drawn.
    fn fresh(&mut self, ctx: &Ctx) {
        if self.dirty && self.built_for > 0 {
            self.layout(self.built_for as usize, ctx);
        }
    }

    /// The cursor to line `to`; at the last line it follows.
    fn go(&mut self, to: usize) {
        let last = self.total.saturating_sub(1);
        self.cursor = to.min(last);
        self.follow = self.cursor >= last;
    }

    fn header(&self, w: usize, place: &str, ctx: &Ctx) -> Vec<Line<'static>> {
        let t = ctx.theme;
        let mut out = Vec::new();
        let task = ctx.data.tasks.iter().find(|x| x.id == self.task_id).or(self.task.as_ref());
        let mut head = vec![Span::raw(" ")];
        if self.live(ctx) {
            head.push(Span::styled("● ", t.live()));
        }
        let id_style = if ctx.focused { t.focus() } else { t.strong() };
        head.push(Span::styled(task.map(|x| x.identifier.clone()).unwrap_or_else(|| "Run".into()), id_style));
        if let Ok(Some(run)) = &self.run {
            let (state, style) = run_state(run, t);
            head.extend([Span::styled(" · ", t.faint()), Span::styled(run.agent_name.clone(), t.text()), Span::styled(" · ", t.faint()),
                Span::styled(state, style)]);
        }
        let room = w.saturating_sub(text::width(place));
        let mut first = cut_line(head, room);
        if !place.is_empty() {
            first.spans.push(Span::raw(" ".repeat(room.saturating_sub(first.width()))));
            first.spans.push(Span::styled(place.to_string(), t.faint()));
        }
        out.push(first);
        if let Some(task) = task {
            let pad = vec![Span::raw(" ")];
            out.extend(wrap(&[Span::styled(task.title.clone(), t.text())], w.saturating_sub(1), &pad, &pad));
        }
        match &self.run {
            Ok(Some(run)) => out.extend(pack(&facts(run, &self.events, ctx.data.now), w, t.faint(), t)),
            Ok(None) => out.push(Line::from(Span::styled(text::cut(" This run isn't among its card's runs.", w), t.danger()))),
            Err(e) => out.push(Line::from(Span::styled(text::cut(&format!(" Couldn't load the run: {e}"), w), t.danger()))),
        }
        out.push(Line::from(Span::styled("─".repeat(w), t.rule())));
        out
    }
}

/// Whether the log shows a line for the event (the window's `lineOf` doesn't return null), and a result that went well
/// too: folded.
fn shows(e: &RunEvent) -> bool {
    match e {
        RunEvent::Text { text } => !agent_text(text).is_empty(),
        RunEvent::Other { raw_type } => raw_type.starts_with("cap_exceeded"),
        RunEvent::Unknown => false,
        _ => true,
    }
}

/// The agent's text without its result line (`HERSIR_RESULT:`, or `GIZAI_RESULT:` before GA-434).
pub fn agent_text(text: &str) -> String {
    match text.lines().position(|l| l.starts_with("HERSIR_RESULT:") || l.starts_with("GIZAI_RESULT:")) {
        Some(at) => text.lines().enumerate().filter(|(i, _)| *i != at).map(|(_, l)| l).collect::<Vec<_>>().join("\n").trim().to_string(),
        None => text.trim().to_string(),
    }
}

/// Hersir's notes are warnings, except what it pushed after the run: the window's `noteIsGood`.
fn note_is_good(text: &str) -> bool {
    text.starts_with("Hersir pushed ") || text.starts_with("Gizai pushed ")
}

/// What a run that hit a cap says: the window's.
fn cap_text(raw_type: &str) -> &'static str {
    if raw_type.ends_with(":time") {
        "Stopped at the time limit"
    } else if raw_type.ends_with(":tools") {
        "Stopped at the tool-call limit"
    } else {
        "Stopped at the time or tool-call limit"
    }
}

/// An event's lines in the log, `w` columns wide. A result is one line folded, its output under it unfolded.
fn event_lines(e: &RunEvent, w: usize, open: bool, t: &Theme) -> Vec<Line<'static>> {
    let hang = [Span::raw("  ")];
    let says = |s: String, style: Style| wrap(&[Span::styled(s, style)], w, &[], &hang);
    match e {
        RunEvent::Init { model } if model.is_empty() => says("Started".into(), t.faint()),
        RunEvent::Init { model } => says(format!("Started · {model}"), t.faint()),
        RunEvent::Text { text } => markdown::render(&agent_text(text), w, 0, t),
        RunEvent::ToolUse { name, summary } => {
            wrap(&[Span::styled(name.clone(), t.strong()), Span::raw(" "), Span::styled(summary.clone(), t.dim())], w, &[], &hang)
        }
        RunEvent::ToolResult { is_error, preview } => {
            let style = if *is_error { t.danger() } else { t.faint() };
            let body = preview.trim_end();
            if !open {
                let mut rest = body.lines().map(str::trim).filter(|l| !l.is_empty());
                let first = rest.next().unwrap_or("").to_string();
                let more = rest.next().is_some();
                let what = match (*is_error, first.is_empty()) {
                    (true, true) => "Error".to_string(),
                    (true, false) => format!("Error: {first}"),
                    (false, true) => "No output".to_string(),
                    (false, false) => first,
                };
                let what = if more { format!("{what} …") } else { what };
                return vec![cut_line(vec![Span::styled("  ▸ ", t.faint()), Span::styled(what, style)], w)];
            }
            let mut out = vec![Line::from(vec![Span::styled("  ▾ ", t.faint()), Span::styled(if *is_error { "Error" } else { "Output" }, style)])];
            if body.trim().is_empty() {
                out.push(Line::from(vec![Span::raw("    "), Span::styled("No output", t.faint())]));
            } else {
                out.extend(text::pre(body, w, 4, if *is_error { t.danger() } else { t.dim() }));
            }
            out
        }
        RunEvent::Result { is_error: false, num_turns, .. } => says(format!("Done · {}", turns(*num_turns)), t.success()),
        RunEvent::Result { subtype, num_turns, .. } => says(format!("Ended with {subtype} · {}", turns(*num_turns)), t.danger()),
        RunEvent::Note { text } => says(text.clone(), if note_is_good(text) { t.success() } else { t.warning() }),
        RunEvent::Refused { tool, input, reason } => {
            let mut spans = vec![Span::styled("Refused: ", t.danger()), Span::styled(tool.clone(), t.danger().add_modifier(Modifier::BOLD))];
            if !input.is_empty() {
                spans.push(Span::styled(format!(" {input}"), t.danger()));
            }
            if !reason.is_empty() {
                spans.push(Span::styled(format!(" ({reason})"), t.danger()));
            }
            wrap(&spans, w, &[], &hang)
        }
        RunEvent::McpServers { servers } => {
            let list: Vec<String> = servers.iter().map(|s| {
                let status = if s.status == "connected" { "connected" } else if s.status.is_empty() { "failed" } else { s.status.as_str() };
                format!("{} ({status})", s.name)
            }).collect();
            says(format!("MCP servers: {}", list.join(", ")), t.faint())
        }
        RunEvent::Other { raw_type } => says(cap_text(raw_type).into(), t.danger()),
        RunEvent::Unknown => Vec::new(),
    }
}

fn turns(n: i64) -> String {
    if n == 1 { "1 turn".into() } else { format!("{n} turns") }
}

/// How the run ended: its state in words, its summary (or why it ended), as the window's run panel shows it.
fn outcome_lines(run: &Run, w: usize, t: &Theme) -> Vec<Line<'static>> {
    let (state, style) = run_state(run, t);
    let mut out = vec![Line::default(), Line::from(Span::styled(state, style.add_modifier(Modifier::BOLD)))];
    match run.summary_md.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(summary) => {
            out.extend(markdown::render(summary, w, 0, t));
            if let Some(error) = &run.error {
                out.extend(wrap(&[Span::styled(error.clone(), t.warning())], w, &[], &[]));
            }
        }
        None => {
            let (why, style) = match reason(run) {
                Some(why) => (why, t.dim()),
                None => ("No summary.".to_string(), t.faint()),
            };
            out.extend(wrap(&[Span::styled(why, style)], w, &[], &[]));
        }
    }
    out
}

/// Why a run ended as it did; None for a run that reported its result. The window's `runReason`.
fn reason(r: &Run) -> Option<String> {
    if let Some(e) = &r.error {
        return Some(e.clone());
    }
    let outcome = r.outcome.as_deref();
    Some(
        if r.status == "cancelled" {
            "Stopped before it finished."
        } else if outcome == Some("no_result") {
            "It ended without reporting a result (no HERSIR_RESULT line), so the card went back for another try or on hold."
        } else if r.status == "failed" || r.status == "timed_out" || outcome == Some("error") {
            "It failed with no error message. Its output above shows how far it got."
        } else {
            return None;
        }
        .to_string(),
    )
}

/// The facts under the title: when it started, how long it ran, its tokens and its cost. A live run's tokens and cost
/// come from its result once it has one, as the window's live panel has them.
fn facts(run: &Run, events: &[SeqEvent], now: i64) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(start) = run.started_at {
        out.push(format!("Started {}", text::ago(start, now)));
        out.push(text::minutes(run.ended_at.unwrap_or(now) - start));
    } else {
        out.push(format!("Asked {}", text::ago(run.created_at, now)));
    }
    let (mut input, mut output, mut cost) = (run.input_tokens, run.output_tokens, run.cost_usd_micros);
    if input == 0 && output == 0 {
        let result = events.iter().rev().find_map(|e| match &e.event {
            RunEvent::Result { input_tokens, output_tokens, cost_usd, .. } => Some((*input_tokens, *output_tokens, *cost_usd)),
            _ => None,
        });
        if let Some((i, o, c)) = result {
            (input, output) = (i, o);
            if cost == 0 {
                cost = c.map(|usd| (usd * 1e6).round() as i64).unwrap_or(0);
            }
        }
    }
    out.push(format!("{} in · {} out", text::tokens_count(input), text::tokens_count(output)));
    out.push(text::cost(cost));
    out
}

/// Items after one space, split by ` · `, on as few lines as hold them whole.
fn pack(items: &[String], w: usize, style: Style, t: &Theme) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut line: Vec<Span<'static>> = vec![Span::raw(" ")];
    let mut used = 1;
    for item in items {
        let iw = text::width(item);
        if used > 1 && used + 3 + iw > w {
            out.push(Line::from(std::mem::replace(&mut line, vec![Span::raw(" ")])));
            used = 1;
        }
        if used > 1 {
            line.push(Span::styled(" · ", t.faint()));
            used += 3;
        }
        line.push(Span::styled(item.clone(), style));
        used += iw;
    }
    out.push(cut_line(line, w));
    out
}

impl View for RunLog {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    /// Its card, for the commands that act on the card in view.
    fn about(&self) -> About {
        About { card: Some(self.task_id.clone()), project: self.task.as_ref().and_then(|t| t.project_id.clone()), team: None, ..About::default() }
    }

    /// Its new events from `run-events`, merged; the run again when runs changed; and after a reconnect, a gap or the
    /// run's end, the events after the last one it has.
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        let was_live = matches!(&self.run, Ok(Some(r)) if r.status == "running" || r.status == "queued");
        if changed.runs || changed.read("list_runs") {
            self.load_run(ctx);
        }
        // the last event it had before these: what may be missing comes after it (after a reconnect, the first batch
        // can come before the reconnect itself is told)
        let had = self.events.last().map(|e| e.seq);
        let mut gap = false;
        if let Some(raw) = changed.run_events.get(&self.run_id) {
            let more: Vec<SeqEvent> = raw.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
            // events it doesn't have between its last one and these, or none at all after its history failed
            gap = match (had, more.iter().map(|e| e.seq).min()) {
                (Some(last), Some(first)) => first > last + 1,
                (None, Some(_)) => self.events_error.is_some(),
                _ => false,
            };
            self.take(more);
        }
        let ended = was_live && !matches!(&self.run, Ok(Some(r)) if r.status == "running" || r.status == "queued");
        if gap || changed.all || ended {
            self.catch_up(had, ctx);
        }
        // the run's state, the card's title or the runs at work may have changed: the tail is made again
        if !changed.only_run_events() {
            self.dirty = true;
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        self.fresh(ctx);
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if k.code == KeyCode::Enter {
            self.toggle();
            return Reply::Done;
        }
        if is(&k, 'f') {
            self.follow = true;
            return Reply::Done;
        }
        // Stop and Continue this run, and the card's actions (GA-412)
        for (c, action) in [('S', "stop"), ('U', "continue"), ('a', "menu")] {
            if is(&k, c) {
                let run = (action != "menu").then(|| self.run_id.clone());
                return Reply::Do(crate::actions::Do::new(self.task_id.clone(), action).run(run));
            }
        }
        if is(&k, ' ') {
            self.go(self.cursor.saturating_add(self.page));
            return Reply::Done;
        }
        match movement(&k) {
            Some(Move::Up) => self.go(self.cursor.saturating_sub(1)),
            Some(Move::Down) => self.go(self.cursor.saturating_add(1)),
            Some(Move::PageUp) => self.go(self.cursor.saturating_sub(self.page)),
            Some(Move::PageDown) => self.go(self.cursor.saturating_add(self.page)),
            Some(Move::Top) => self.go(0),
            Some(Move::Bottom) => self.follow = true,
            Some(Move::Left | Move::Right) | None => return Reply::Ignored,
        }
        Reply::Done
    }

    /// The wheel scrolls (up stops following; down to the end follows again); a click selects a line, and a click on the
    /// selected one unfolds or folds its result.
    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        self.fresh(ctx);
        let page = self.page.max(1);
        match m.kind {
            MouseEventKind::ScrollUp => {
                self.top = self.top.saturating_sub(3);
                self.cursor = self.cursor.min(self.top + page - 1);
                self.follow = false;
            }
            MouseEventKind::ScrollDown => {
                let bottom = self.total.saturating_sub(page);
                self.top = (self.top + 3).min(bottom);
                if self.top >= bottom {
                    self.follow = true;
                } else {
                    self.cursor = self.cursor.max(self.top);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let b = self.body;
                if m.row < b.y || m.row >= b.y + b.height {
                    return Reply::Ignored;
                }
                let line = self.top + (m.row - b.y) as usize;
                if line >= self.total {
                    return Reply::Done;
                }
                if line == self.cursor {
                    self.toggle();
                } else {
                    self.go(line);
                }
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
        // the log has one column of margin on each side
        let w = area.width - 2;
        if self.dirty || self.built_for != w {
            self.layout(w as usize, ctx);
            self.built_for = w;
        }
        let live = self.live(ctx);
        // the header with the place it is scrolled to: its height doesn't depend on the place's width
        let probe = self.header(area.width as usize, "", ctx).len() as u16;
        let paused_line = (live && !self.follow) as u16;
        let body_h = area.height.saturating_sub(probe + paused_line) as usize;
        self.page = body_h.max(1);
        let n = self.total;
        if self.follow {
            self.cursor = n.saturating_sub(1);
        }
        self.cursor = self.cursor.min(n.saturating_sub(1));
        if self.follow {
            self.top = n.saturating_sub(body_h);
        } else if self.cursor < self.top {
            self.top = self.cursor;
        } else if body_h > 0 && self.cursor >= self.top + body_h {
            self.top = self.cursor + 1 - body_h;
        }
        self.top = self.top.min(n.saturating_sub(body_h));

        let place = if n > body_h && body_h > 0 { format!(" {}–{} of {} ", self.top + 1, (self.top + body_h).min(n), n) } else { String::new() };
        let head = self.header(area.width as usize, &place, ctx);
        for (i, line) in head.iter().take(area.height as usize).enumerate() {
            f.buffer_mut().set_line(area.x, area.y + i as u16, line, area.width);
        }

        let body_y = area.y + probe.min(area.height);
        self.body = Rect { x: area.x, y: body_y, width: area.width, height: body_h as u16 };
        for row in 0..body_h {
            let i = self.top + row;
            let y = body_y + row as u16;
            if let Some(line) = self.line(i) {
                f.buffer_mut().set_line(area.x + 1, y, line, w);
            }
            if i == self.cursor && i < n {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: area.width, height: 1 }, t.selected(ctx.focused));
            }
        }

        if paused_line > 0 && area.height > probe {
            let y = area.y + area.height - 1;
            let below = n.saturating_sub(self.top + body_h);
            let mut spans = vec![Span::styled(" Not following", t.dim())];
            if below > 0 {
                spans.push(Span::styled(format!(" · {below} more below"), t.faint()));
            }
            spans.push(Span::styled(" · G follows the end", t.faint()));
            f.buffer_mut().set_line(area.x, y, &cut_line(spans, area.width as usize), area.width);
        }
    }
}
