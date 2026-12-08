//! A card's screenshots (`list_screenshots`): its runs' sets, newest run first, each with whose run it was, its answer,
//! when and its commit, then its screenshots by caption and size, and what was left out or why the preview didn't start.
//!
//! Enter shows the selected screenshot in the terminal when it draws pictures (kitty's graphics protocol, iTerm2's
//! inline images or sixel: `images`), filling the pane, ← → the previous and next; elsewhere Enter opens it in the system
//! viewer, and `o` always does. Esc goes back to the list, then to the card.
use crate::parts::{self, Listed, row};
use super::{About, Ctx, Reply, Route, View, ViewInfo};
use crate::handoff::Handoff;
use crate::images;
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::source::{Commands, SourceError};
use crate::text::{self, wrap};
use crate::theme::Theme;
use gizai_core::model::Task;
use gizai_core::screenshots::{Screenshot, ScreenshotSet};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui_image::StatefulImage;
use ratatui_image::protocol::StatefulProtocol;
use std::path::PathBuf;

pub const INFO: ViewInfo = ViewInfo { name: "shots", title: "Screenshots", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The screenshot above, below"),
    help("Enter", "Show it (in the system viewer when the terminal can't)"),
    help("o", "Open it in the system viewer"),
    help("← →  h l", "Showing one: the previous, the next"),
    help("g G  Home End", "The first, the last"),
    help("Esc", "Back to the list, then to the card"),
];

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let id = route.id.clone().unwrap_or_default();
    Box::new(Shots {
        task: parts::task(&id, ctx),
        sets: ctx.source.list_screenshots(&id).map_err(err),
        id,
        selected: 0,
        top: 0,
        page: 1,
        listed: Listed::default(),
        built_for: None,
        list: Rect::default(),
        shown: None,
    })
}

fn err(e: SourceError) -> String {
    e.0
}

pub struct Shots {
    id: String,
    task: Option<Task>,
    sets: Result<Vec<ScreenshotSet>, String>,
    /// The selected screenshot, among all the sets' in order.
    selected: usize,
    top: usize,
    page: usize,
    listed: Listed,
    built_for: Option<u16>,
    /// Where the list was drawn, for the mouse.
    list: Rect,
    /// The screenshot shown in the terminal.
    shown: Option<Shown>,
}

struct Shown {
    index: usize,
    file_id: String,
    /// Ready to draw (made at the pane's size each time it changes), or why not.
    picture: Result<StatefulProtocol, String>,
}

impl Shots {
    /// Every screenshot, in the sets' order: newest run first, each set's by file name.
    fn all(&self) -> Vec<(&ScreenshotSet, &Screenshot)> {
        self.sets.as_ref().map(|sets| sets.iter().flat_map(|s| s.shots.iter().map(move |shot| (s, shot))).collect()).unwrap_or_default()
    }

    fn shot(&self, index: usize) -> Option<Screenshot> {
        self.all().get(index).map(|(_, s)| (*s).clone())
    }

    /// Where Hersir keeps the screenshot, as a file to hand off: the system viewer gets a copy under its name.
    fn file(&self, shot: &Screenshot, ctx: &Ctx) -> Result<(PathBuf, String), String> {
        let here = ctx.source.screenshot_bytes(&shot.file_id).map_err(err)?;
        Ok((PathBuf::from(here.path), shot.name.clone()))
    }

    fn open_in_viewer(&self, index: usize, ctx: &Ctx) -> Reply {
        let Some(shot) = self.shot(index) else { return Reply::Done };
        match self.file(&shot, ctx) {
            Ok((path, name)) => Reply::Hand(Handoff::Open { path, name }),
            Err(why) => Reply::Say(why),
        }
    }

    /// Shows the screenshot at `index` in the terminal.
    fn show(&mut self, index: usize, ctx: &Ctx) {
        let Some(picker) = ctx.data.images.picker() else { return };
        let Some(shot) = self.shot(index) else { return };
        let picture = self.file(&shot, ctx).and_then(|(path, _)| images::load(&path)).map(|img| picker.new_resize_protocol(img));
        self.selected = index;
        self.shown = Some(Shown { index, file_id: shot.file_id, picture });
    }

    fn build(&mut self, w: u16, t: &Theme, now: i64) {
        let w = w as usize;
        let mut l = Listed::default();
        match &self.sets {
            Err(e) => {
                for line in wrap(&[Span::styled(format!("Couldn't load the screenshots: {e}"), t.danger())], w, &[], &[]) {
                    l.line(line);
                }
            }
            Ok(sets) if sets.is_empty() => {
                l.line(Line::from(Span::styled("No screenshots yet.", t.strong())));
                let why = "Agents with the browser save screenshots of the screens they changed at the end of their run.";
                for line in wrap(&[Span::styled(why, t.dim())], w, &[], &[]) {
                    l.line(line);
                }
            }
            Ok(sets) => {
                for set in sets {
                    l.gap();
                    let (answer, style) = answer(set, t);
                    let mut head = vec![Span::styled(set.agent_name.clone(), t.strong()), Span::styled(" · ", t.faint()),
                        Span::styled(answer, style), Span::styled(" · ", t.faint()), Span::styled(text::ago(set.ended_at, now), t.faint())];
                    if let Some(commit) = set.commit.as_deref().filter(|c| !c.is_empty()) {
                        head.push(Span::styled(" · ", t.faint()));
                        head.push(Span::styled(commit.chars().take(7).collect::<String>(), t.dim()));
                    }
                    l.line(text::cut_line(head, w));
                    for shot in &set.shots {
                        let left = vec![Span::raw("  "), Span::styled(shot.caption.clone(), t.text())];
                        let right = if shot.width > 0 && shot.height > 0 {
                            vec![Span::styled(format!("{}×{}", shot.width, shot.height), t.faint())]
                        } else {
                            Vec::new()
                        };
                        l.item(row(left, right, w));
                    }
                    let pad = vec![Span::raw("  ")];
                    for (note, style) in notes(set, t) {
                        for line in wrap(&[Span::styled(note, style)], w, &pad, &pad) {
                            l.line(line);
                        }
                    }
                }
            }
        }
        self.listed = l;
        self.built_for = Some(w as u16);
    }

    fn move_to(&mut self, m: Move, n: usize) {
        let last = n.saturating_sub(1);
        self.selected = match m {
            Move::Up | Move::Left => self.selected.saturating_sub(1),
            Move::Down | Move::Right => (self.selected + 1).min(last),
            Move::PageUp => self.selected.saturating_sub(self.page),
            Move::PageDown => (self.selected + self.page).min(last),
            Move::Top => 0,
            Move::Bottom => last,
        };
    }
}

/// A run's answer in the window's words and colours (`answerOf` in src/lib/screenshots.ts).
fn answer(s: &ScreenshotSet, t: &Theme) -> (String, Style) {
    let (text, style) = match (s.status.as_str(), s.outcome.as_deref()) {
        ("timed_out", _) => ("Stopped at the time limit", t.warning()),
        ("cancelled", _) => ("Stopped", t.faint()),
        (_, Some("ready_for_testing")) => ("Ready for testing", t.success()),
        (_, Some("qa_pass")) => ("QA passed", t.success()),
        (_, Some("qa_fail")) => ("QA failed", t.needs()),
        (_, Some("needs_decision")) => ("Needs a decision", t.needs()),
        (_, Some("deployed")) => ("Deployed", t.success()),
        ("failed", _) => ("Failed", t.danger()),
        _ => ("Ended without a result", t.faint()),
    };
    (text.to_string(), style)
}

/// Under a set: why it has none, the preview that didn't start, what was left out (the window's sentences).
fn notes(s: &ScreenshotSet, t: &Theme) -> Vec<(String, Style)> {
    let mut out = Vec::new();
    let preview = s.preview.as_deref().map(|p| p.trim().trim_end_matches('.').to_string()).filter(|p| !p.is_empty());
    if s.shots.is_empty() {
        if let Some(why) = &preview {
            let mut why = why.clone();
            if let Some(first) = why.get(..1) {
                why = first.to_lowercase() + &why[1..];
            }
            out.push((format!("The preview didn't start: {why}, so the agent took none. Its last lines are in the run."), t.danger()));
        } else if s.left_out.is_empty() {
            let none = match s.status.as_str() {
                "timed_out" => "It stopped at the time limit before it saved any.",
                "failed" => "It failed before it saved any.",
                "cancelled" => "It was stopped before it saved any.",
                _ => "No screen changed, the agent says, so it took none.",
            };
            out.push((none.to_string(), t.faint()));
        }
    } else if let Some(why) = &preview {
        out.push((format!("The preview didn't start: {why}."), t.danger()));
    }
    if !s.left_out.is_empty() {
        let lines: Vec<String> = s.left_out.iter().map(|l| left_out_line(l)).collect();
        out.push((format!("Left out {}: {}.", s.left_out.len(), lines.join("; ")), t.warning()));
    }
    out
}

/// "notes.txt: not an image" as "notes.txt isn't an image" (the window's `leftOutLine`).
fn left_out_line(line: &str) -> String {
    let l = line.trim().trim_end_matches('.');
    let Some((name, why)) = l.split_once(": ") else { return l.to_string() };
    if let Some(rest) = why.strip_prefix("not ") {
        format!("{name} isn't {rest}")
    } else if ["over ", "under ", "too "].iter().any(|p| why.starts_with(p)) {
        format!("{name} is {why}")
    } else if why.starts_with("couldn't ") || why.starts_with("couldn’t ") {
        format!("{name} {why}")
    } else {
        l.to_string()
    }
}

impl View for Shots {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    /// Its card, for the commands that act on the card in view.
    fn about(&self) -> About {
        About { card: Some(self.id.clone()), project: self.task.as_ref().and_then(|t| t.project_id.clone()), team: None, ..About::default() }
    }

    fn wants_images(&self) -> bool {
        true
    }

    fn picture(&self) -> Option<String> {
        self.shown.as_ref().filter(|s| s.picture.is_ok()).map(|s| s.file_id.clone())
    }

    /// As the window's Screenshots tab: again when a run ends (its set arrives then).
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.all || changed.runs || changed.read("list_files") {
            self.sets = ctx.source.list_screenshots(&self.id).map_err(err);
            self.built_for = None;
            let n = self.all().len();
            self.selected = self.selected.min(n.saturating_sub(1));
            if self.shown.as_ref().is_some_and(|s| s.index >= n) {
                self.shown = None;
            }
        }
        if changed.read("get_task") {
            self.task = parts::task(&self.id, ctx).or(self.task.take());
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let n = self.all().len();
        if let Some(s) = &self.shown {
            let index = s.index;
            if k.code == KeyCode::Esc {
                self.shown = None;
                return Reply::Done;
            }
            if is(&k, 'o') {
                return self.open_in_viewer(index, ctx);
            }
            let next = match movement(&k) {
                Some(Move::Left | Move::Up) => index.saturating_sub(1),
                Some(Move::Right | Move::Down) => (index + 1).min(n.saturating_sub(1)),
                Some(Move::Top) => 0,
                Some(Move::Bottom) => n.saturating_sub(1),
                _ => return Reply::Ignored,
            };
            if next != index {
                self.show(next, ctx);
            }
            return Reply::Done;
        }
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if n == 0 {
            return Reply::Ignored;
        }
        if k.code == KeyCode::Enter {
            if ctx.data.images.picker().is_some() {
                self.show(self.selected, ctx);
                return Reply::Done;
            }
            return self.open_in_viewer(self.selected, ctx);
        }
        if is(&k, 'o') {
            return self.open_in_viewer(self.selected, ctx);
        }
        match movement(&k) {
            Some(m) => self.move_to(m, n),
            None => return Reply::Ignored,
        }
        Reply::Done
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        let n = self.all().len();
        if self.shown.is_some() {
            return Reply::Ignored;
        }
        match m.kind {
            MouseEventKind::ScrollUp => self.move_to(Move::Up, n),
            MouseEventKind::ScrollDown => self.move_to(Move::Down, n),
            MouseEventKind::Down(MouseButton::Left) => match self.listed.item_at(self.list, self.top, m.row) {
                Some(i) if i == self.selected => {
                    if ctx.data.images.picker().is_some() {
                        self.show(i, ctx);
                    } else {
                        return self.open_in_viewer(i, ctx);
                    }
                }
                Some(i) => self.selected = i,
                None => return Reply::Ignored,
            },
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let n = self.all().len();
        let w = area.width.saturating_sub(2);
        if let Some(s) = self.shown.as_mut() {
            let what = format!("{} of {n}", s.index + 1);
            parts::header(f, area, ctx, self.task.as_ref(), "Screenshots", Some(&what), "");
            let shot = self.sets.as_ref().ok().and_then(|sets| sets.iter().flat_map(|s| s.shots.iter()).nth(s.index)).cloned();
            if area.height < 3 {
                return;
            }
            if let Some(shot) = &shot {
                let size = if shot.width > 0 { vec![Span::styled(format!("{}×{}", shot.width, shot.height), t.faint())] } else { Vec::new() };
                f.buffer_mut().set_line(area.x + 1, area.y + 1, &row(vec![Span::styled(shot.caption.clone(), t.strong())], size, w as usize), w);
            }
            let body = Rect { x: area.x + 1, y: area.y + 2, width: w, height: area.height - 2 };
            match &mut s.picture {
                Ok(picture) => f.render_stateful_widget(StatefulImage::default(), body, picture),
                Err(why) => {
                    let lines = wrap(&[Span::styled(why.clone(), t.danger()), Span::styled(" o opens it in the system viewer.", t.dim())], w as usize, &[], &[]);
                    for (i, line) in lines.iter().take(body.height as usize).enumerate() {
                        f.buffer_mut().set_line(body.x, body.y + i as u16, line, w);
                    }
                }
            }
            return;
        }
        let what = (n > 0).then(|| format!("{n} {}", if n == 1 { "screenshot" } else { "screenshots" }));
        if self.built_for != Some(w) {
            self.build(w, t, ctx.data.now);
        }
        let body = Rect { x: area.x, y: area.y + 1, width: area.width, height: area.height.saturating_sub(1) };
        self.page = body.height.max(1) as usize;
        self.list = body;
        self.listed.draw(f, body, self.selected, &mut self.top, ctx);
        let place = parts::place(self.top, body.height as usize, self.listed.lines.len());
        parts::header(f, area, ctx, self.task.as_ref(), "Screenshots", what.as_deref(), &place);
    }
}
