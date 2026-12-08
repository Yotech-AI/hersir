//! A card's changes (`card_changes`), or one run's (`run_changes`, `r`): where they come from, as the window's Changes tab
//! says it, the totals, and the changed files with their added and removed lines. Enter shows a file's diff
//! (`card_file_diff`): added and removed lines in colour with their numbers, side by side from 160 columns, one column
//! below; unchanged stretches fold (`z` shows them). Esc goes back to the list, then to the card.
use crate::parts::{self, cut_left, follow, place};
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::diff::{self, Body, Item, Kind, Pair, Row};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::model::{CardChanges, FileChange, FileDiff};
use crate::picker::{Picked, Picker};
use crate::source::{Commands, SourceError};
use crate::text::{self, cut_line, pad};
use crate::theme::Theme;
use crate::views::card::run_state;
use gizai_core::model::{Run, Task};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

pub const INFO: ViewInfo = ViewInfo { name: "changes", title: "Changes", keys: KEYS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The file above, below; in a diff: scroll"),
    help("Enter", "The file's diff"),
    help("PgUp PgDn  Space", "A page up or down"),
    help("g G  Home End", "Top, bottom"),
    help("n p", "In a diff: the next, the previous file"),
    help("] [", "In a diff: the next, the previous change"),
    help("z", "In a diff: show or fold the unchanged lines"),
    help("r", "One run's changes, or all of them again"),
    help("Esc", "Back to the files, then to the card"),
];

/// From this many columns (the terminal's), a diff shows side by side.
pub const SIDE_BY_SIDE: u16 = 160;

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let id = route.id.clone().unwrap_or_default();
    Box::new(Changes {
        task: parts::task(&id, ctx),
        changes: ctx.source.card_changes(&id).map_err(err).map(in_window_order),
        runs: ctx.source.list_runs(&id).map_err(err),
        id,
        run: None,
        selected: 0,
        top: 0,
        page: 1,
        list: Rect::default(),
        file: None,
        picker: None,
    })
}

fn err(e: SourceError) -> String {
    e.0
}

pub struct Changes {
    id: String,
    task: Option<Task>,
    /// The run whose changes show; None: the card's.
    run: Option<String>,
    changes: Result<CardChanges, String>,
    runs: Result<Vec<Run>, String>,
    /// The selected file, and the list's first shown line.
    selected: usize,
    top: usize,
    page: usize,
    /// Where the files were drawn, for the mouse.
    list: Rect,
    /// The file whose diff shows.
    file: Option<Shown>,
    /// `r`: All changes, or one run's.
    picker: Option<Picker>,
}

/// A file's diff, as shown.
struct Shown {
    index: usize,
    diff: Result<FileDiff, String>,
    unfolded: bool,
    top: usize,
    /// Its lines, made for (width, side by side, unfolded), and where each change starts among them.
    lines: Vec<Line<'static>>,
    starts: Vec<usize>,
    built_for: Option<(u16, bool, bool)>,
}

impl Changes {
    fn files(&self) -> &[FileChange] {
        self.changes.as_ref().map(|c| c.files.as_slice()).unwrap_or(&[])
    }

    fn load(&mut self, ctx: &Ctx) {
        self.changes = match &self.run {
            Some(run) => ctx.source.run_changes(run).map_err(err),
            None => ctx.source.card_changes(&self.id).map_err(err),
        }
        .map(in_window_order);
        self.selected = self.selected.min(self.files().len().saturating_sub(1));
    }

    /// Shows the diff of the file at `index`.
    fn show(&mut self, index: usize, ctx: &Ctx) {
        let Ok(c) = &self.changes else { return };
        let Some(f) = c.files.get(index) else { return };
        // a pull request's diff has no commits to name; the worktree on disk is `to` None
        let from = if c.source == "pull" { String::new() } else { c.from.clone().unwrap_or_default() };
        let diff = ctx.source.card_file_diff(&self.id, &f.path, f.old_path.as_deref(), &from, c.to.as_deref()).map_err(err);
        let unfolded = self.file.as_ref().is_some_and(|s| s.unfolded);
        self.selected = index;
        self.file = Some(Shown { index, diff, unfolded, top: 0, lines: Vec::new(), starts: Vec::new(), built_for: None });
    }

    fn pick_run(&mut self, now: i64) {
        let mut items = vec![(None, "All changes".to_string())];
        let mut at = 0;
        if let Ok(runs) = &self.runs {
            for r in runs {
                if self.run.as_deref() == Some(r.id.as_str()) {
                    at = items.len();
                }
                let (state, _) = run_state(r, &Theme::new(crate::theme::Mode::Dark, crate::theme::Colors::Off));
                let when = r.started_at.unwrap_or(r.created_at);
                items.push((Some(r.id.clone()), format!("Run by {} · {state} · {}", r.agent_name, text::ago(when, now))));
            }
        }
        self.picker = Some(Picker::new("Changes", items, at));
    }

    fn list_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let n = self.files().len();
        if k.code == KeyCode::Enter {
            if n > 0 {
                self.show(self.selected, ctx);
            }
            return Reply::Done;
        }
        if is(&k, 'r') {
            self.pick_run(ctx.data.now);
            return Reply::Done;
        }
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        let last = n.saturating_sub(1);
        match movement(&k) {
            Some(Move::Up) => self.selected = self.selected.saturating_sub(1),
            Some(Move::Down) => self.selected = (self.selected + 1).min(last),
            Some(Move::PageUp) => self.selected = self.selected.saturating_sub(self.page),
            Some(Move::PageDown) => self.selected = (self.selected + self.page).min(last),
            Some(Move::Top) => self.selected = 0,
            Some(Move::Bottom) => self.selected = last,
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn diff_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let n = self.files().len();
        let Some(s) = self.file.as_mut() else { return Reply::Ignored };
        if k.code == KeyCode::Esc {
            self.file = None;
            return Reply::Done;
        }
        if is(&k, 'n') || is(&k, 'p') {
            let next = if is(&k, 'n') { (s.index + 1).min(n.saturating_sub(1)) } else { s.index.saturating_sub(1) };
            if next != s.index {
                self.show(next, ctx);
            }
            return Reply::Done;
        }
        if is(&k, 'z') {
            s.unfolded = !s.unfolded;
            s.built_for = None;
            s.top = 0;
            return Reply::Done;
        }
        // A change is shown two lines below the top, so the next one is the first whose place is below the top now,
        // and the previous one the last whose place is above it.
        if is(&k, ']') {
            if let Some(at) = s.starts.iter().map(|&i| change_top(i)).find(|&at| at > s.top) {
                s.top = at;
            }
            return Reply::Done;
        }
        if is(&k, '[') {
            if let Some(at) = s.starts.iter().rev().map(|&i| change_top(i)).find(|&at| at < s.top) {
                s.top = at;
            }
            return Reply::Done;
        }
        if is(&k, ' ') {
            s.top = s.top.saturating_add(self.page);
            return Reply::Done;
        }
        match movement(&k) {
            Some(Move::Up) => s.top = s.top.saturating_sub(1),
            Some(Move::Down) => s.top = s.top.saturating_add(1),
            Some(Move::PageUp) => s.top = s.top.saturating_sub(self.page),
            Some(Move::PageDown) => s.top = s.top.saturating_add(self.page),
            Some(Move::Top) => s.top = 0,
            Some(Move::Bottom) => s.top = usize::MAX,
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    /// Where the changes come from, as the window's heading says it (`sourceLine` in src/lib/changes.ts).
    fn source_line(&self, c: &CardChanges) -> String {
        if let Some(run) = &self.run {
            let r = self.runs.as_ref().ok().and_then(|rs| rs.iter().find(|r| &r.id == run));
            return match r {
                Some(r) => format!("Run by {}", r.agent_name),
                None => "One run".into(),
            };
        }
        let note = c.note.as_deref().map(|n| n.trim_end_matches('.').to_string());
        match c.source.as_str() {
            "worktree" => format!("Since {}", c.base_label),
            "branch" if self.task.as_ref().and_then(|t| t.branch.as_ref()).is_some() => {
                format!("From branch {} (its worktree was removed)", self.task.as_ref().and_then(|t| t.branch.clone()).unwrap_or_default())
            }
            "pull" => format!("{} (folds can't open)", note.unwrap_or_else(|| "From the pull request's diff".into())),
            _ => note.unwrap_or_else(|| format!("Since {}", c.base_label)),
        }
    }

    fn draw_list(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let w = area.width.saturating_sub(2) as usize;
        let x = area.x + 1;
        let mut y = area.y + 1;
        let bottom = area.y + area.height;
        let put = |f: &mut Frame, y: &mut u16, line: Line<'static>| {
            if *y < bottom {
                f.buffer_mut().set_line(x, *y, &line, w as u16);
                *y += 1;
            }
        };
        let c = match &self.changes {
            Err(e) => {
                for line in failed(e, w, t) {
                    put(f, &mut y, line);
                }
                return;
            }
            Ok(c) => c,
        };
        if c.source == "none" && self.run.is_none() {
            put(f, &mut y, Line::from(Span::styled("No changes yet", t.strong())));
            for line in text::wrap(&[Span::styled("The first run makes this card's branch.", t.dim())], w, &[], &[]) {
                put(f, &mut y, line);
            }
            return;
        }
        let source = self.source_line(c);
        for line in text::wrap(&[Span::styled(source, t.dim())], w, &[], &[]) {
            put(f, &mut y, line);
        }
        if self.run.is_some()
            && let Some(note) = &c.note
        {
            for line in text::wrap(&[Span::styled(note.clone(), t.faint())], w, &[], &[]) {
                put(f, &mut y, line);
            }
        }
        if c.files.is_empty() {
            put(f, &mut y, Line::default());
            put(f, &mut y, Line::from(Span::styled("No changes", t.strong())));
            let why = if self.run.is_some() {
                "This run committed no changes.".to_string()
            } else {
                c.note.clone().unwrap_or_else(|| format!("This card's branch has no changes against {}.", c.base_label))
            };
            for line in text::wrap(&[Span::styled(why, t.dim())], w, &[], &[]) {
                put(f, &mut y, line);
            }
            return;
        }
        let mut totals = vec![
            Span::styled(format!("+{}", c.additions), t.added()),
            Span::raw(" "),
            Span::styled(format!("−{}", c.deletions), t.removed()),
            Span::styled(" · ", t.faint()),
            Span::styled(files_count(c.files.len()), t.dim()),
        ];
        let unc = c.uncommitted();
        if unc > 0 {
            totals.push(Span::styled(" · ", t.faint()));
            totals.push(Span::styled(format!("* {} not committed yet", files_count(unc)), t.dim()));
        }
        put(f, &mut y, cut_line(totals, w));
        put(f, &mut y, Line::default());

        let rows = bottom.saturating_sub(y) as usize;
        self.page = rows.max(1);
        self.list = Rect { x: area.x, y, width: area.width, height: rows as u16 };
        self.top = follow(self.top, self.selected, rows).min(c.files.len().saturating_sub(rows));
        for (i, file) in c.files.iter().enumerate().skip(self.top).take(rows) {
            let line = file_line(file, w, t);
            f.buffer_mut().set_line(x, y, &line, w as u16);
            if i == self.selected {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: area.width, height: 1 }, t.selected(ctx.focused));
            }
            y += 1;
        }
    }

    fn draw_diff(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx, side: bool) {
        let t = ctx.theme;
        let w = area.width.saturating_sub(2);
        let Ok(c) = &self.changes else { return };
        let Some(s) = self.file.as_mut() else { return };
        let Some(file) = c.files.get(s.index) else { return };
        if area.height < 3 {
            return;
        }
        f.buffer_mut().set_line(area.x + 1, area.y + 1, &file_line(file, w as usize, t), w);
        let key = (w, side, s.unfolded);
        if s.built_for != Some(key) {
            let (lines, starts) = match &s.diff {
                Err(e) => (text::wrap(&[Span::styled(format!("Couldn't load the diff: {e}"), t.danger())], w as usize, &[], &[]), Vec::new()),
                Ok(d) => match diff::body(file, d, s.unfolded) {
                    Body::Note(note) => (text::wrap(&[Span::styled(note, t.dim())], w as usize, &[], &[]), Vec::new()),
                    Body::Items(items) if side => side_lines(&items, w as usize, t),
                    Body::Items(items) => unified_lines(&items, w as usize, t),
                },
            };
            s.lines = lines;
            s.starts = starts;
            s.built_for = Some(key);
        }
        let body_h = area.height.saturating_sub(2) as usize;
        self.page = body_h.max(1);
        let n = s.lines.len();
        s.top = s.top.min(n.saturating_sub(body_h));
        for (i, line) in s.lines.iter().skip(s.top).take(body_h).enumerate() {
            f.buffer_mut().set_line(area.x + 1, area.y + 2 + i as u16, line, w);
        }
    }
}

/// The files in the order the window's Changes tab lists them (`groupFiles` in src/lib/changes.ts): by folder, the
/// folders in name order and the files at the top level last, each folder's files in git's order.
fn in_window_order(mut c: CardChanges) -> CardChanges {
    let dir = |f: &FileChange| f.path.rfind('/').map(|i| f.path[..i].to_string()).unwrap_or_default();
    c.files.sort_by_key(|f| {
        let d = dir(f);
        (d.is_empty(), d)
    });
    c
}

/// "1 file", "20 files".
fn files_count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// The window's sentence when Hersir can't find what a card changed, else the error.
fn failed(e: &str, w: usize, t: &Theme) -> Vec<Line<'static>> {
    let found = e
        .strip_prefix("Hersir can't find what ")
        .and_then(|rest| rest.split_once(" changed: "))
        .map(|(_, why)| why.to_string());
    match found {
        Some(why) => {
            let mut why = why;
            if let Some(first) = why.get(..1) {
                why = first.to_uppercase() + &why[1..];
            }
            if !why.ends_with('.') {
                why.push('.');
            }
            let mut out = vec![Line::from(Span::styled("Hersir can't find what this card changed", t.strong()))];
            out.extend(text::wrap(&[Span::styled(why, t.dim())], w, &[], &[]));
            out
        }
        None => text::wrap(&[Span::styled(format!("Couldn't load the changes: {e}"), t.danger())], w, &[], &[]),
    }
}

/// A file in the list (and over its diff): its status letter, its path (the folder dimmer; `was → now` for a rename),
/// and on the right its counts, `Binary`, `Renamed` or `Copied`, and `*` when not committed yet.
pub fn file_line(f: &FileChange, w: usize, t: &Theme) -> Line<'static> {
    let (letter, style) = status_letter(&f.status, t);
    let mut right: Vec<Span<'static>> = Vec::new();
    if f.binary {
        right.push(Span::styled("Binary", t.faint()));
    } else if f.same_content() {
        right.push(Span::styled(if f.status == "copied" { "Copied" } else { "Renamed" }, t.faint()));
    } else {
        right.push(Span::styled(format!("+{}", f.additions.unwrap_or(0)), t.added()));
        right.push(Span::raw(" "));
        right.push(Span::styled(format!("−{}", f.deletions.unwrap_or(0)), t.removed()));
    }
    if f.uncommitted {
        right.push(Span::styled(" *", t.dim()));
    }
    let rw = text::spans_width(&right);
    let room = w.saturating_sub(2 + rw + 2);
    let path = match &f.old_path {
        Some(old) => format!("{old} → {}", f.path),
        None => f.path.clone(),
    };
    let path = cut_left(&path, room);
    let (dir, name) = match path.rfind('/') {
        Some(i) => (path[..=i].to_string(), path[i + 1..].to_string()),
        None => (String::new(), path),
    };
    let mut spans = vec![Span::styled(letter, style), Span::raw(" "), Span::styled(dir, t.faint()), Span::styled(name, t.text())];
    let used = text::spans_width(&spans);
    if used + rw < w {
        spans.push(Span::raw(" ".repeat(w - used - rw)));
        spans.extend(right);
    }
    cut_line(spans, w)
}

/// The window's status letters: A added, M modified, D deleted, R renamed, C copied, T changed type.
fn status_letter(status: &str, t: &Theme) -> (&'static str, Style) {
    match status {
        "added" => ("A", t.added()),
        "deleted" => ("D", t.removed()),
        "renamed" => ("R", t.dim()),
        "copied" => ("C", t.dim()),
        "typechange" => ("T", t.dim()),
        _ => ("M", t.dim()),
    }
}

/// The text of a fold bar.
fn fold_text(lines: usize, missing: bool) -> String {
    let n = format!("{lines}");
    match (lines == 1, missing) {
        (true, false) => "1 unchanged line".into(),
        (false, false) => format!("{n} unchanged lines"),
        (true, true) => "1 unchanged line isn't in the pull request's diff".into(),
        (false, true) => format!("{n} unchanged lines aren't in the pull request's diff"),
    }
}

/// A row's colours: its number and mark, and what is behind it.
fn row_styles(kind: Kind, t: &Theme) -> (Style, &'static str, Style) {
    match kind {
        Kind::Added => (t.added(), "+", t.added_line()),
        Kind::Removed => (t.removed(), "−", t.removed_line()),
        Kind::Same => (t.faint(), " ", Style::new()),
    }
}

/// The top line that shows a change starting at line `i`: two lines of context above it.
fn change_top(i: usize) -> usize {
    i.saturating_sub(2)
}

/// One column: each line's old number, new number, mark and text, wrapped under itself; the background of an added or
/// removed line across the whole width. Also where each change starts among the lines.
pub fn unified_lines(items: &[Item], w: usize, t: &Theme) -> (Vec<Line<'static>>, Vec<usize>) {
    let d = diff::digits(items);
    let gutter = 2 * d + 4;
    let code_w = w.saturating_sub(gutter).max(1);
    let mut out = Vec::new();
    let mut starts = Vec::new();
    let mut in_change = false;
    for item in items {
        match item {
            Item::Fold { lines, missing } => {
                in_change = false;
                let text = format!("{}  ⋯ {}", " ".repeat(2 * d + 1), fold_text(*lines, *missing));
                out.push(cut_line(vec![Span::styled(pad(&text, w), t.fold())], w));
            }
            Item::Line(row) => {
                let changed = row.kind != Kind::Same;
                if changed && !in_change {
                    starts.push(out.len());
                }
                in_change = changed;
                let (num, sign, bg) = row_styles(row.kind, t);
                let no = |n: Option<usize>| n.map(|n| format!("{n:>d$}")).unwrap_or_else(|| " ".repeat(d));
                let code = diff::printable(&row.text);
                for (k, piece) in diff::chunks(&code, code_w).into_iter().enumerate() {
                    let mut spans = if k == 0 {
                        vec![Span::styled(no(row.old), num.patch(bg)), Span::styled(" ", bg), Span::styled(no(row.new), num.patch(bg)),
                            Span::styled(format!(" {sign} "), num.patch(bg))]
                    } else {
                        vec![Span::styled(" ".repeat(gutter), bg)]
                    };
                    let rest = code_w.saturating_sub(text::width(&piece));
                    spans.push(Span::styled(piece, t.text().patch(bg)));
                    spans.push(Span::styled(" ".repeat(rest), bg));
                    out.push(cut_line(spans, w));
                }
            }
        }
    }
    (out, starts)
}

/// Side by side: the old text on the left, the new one on the right, ` │ ` between; each side its line number, mark and
/// text, wrapped under itself (the shorter side filled to the same height).
pub fn side_lines(items: &[Item], w: usize, t: &Theme) -> (Vec<Line<'static>>, Vec<usize>) {
    let d = diff::digits(items);
    let left_w = w.saturating_sub(3) / 2;
    let right_w = w.saturating_sub(3 + left_w);
    let mut out = Vec::new();
    let mut starts = Vec::new();
    let mut in_change = false;
    let half = |row: Option<&Row>, hw: usize, old: bool| -> Vec<Vec<Span<'static>>> {
        let code_w = hw.saturating_sub(d + 3).max(1);
        let Some(row) = row else { return vec![vec![Span::raw(" ".repeat(hw))]] };
        let (num, sign, bg) = row_styles(row.kind, t);
        let n = if old { row.old } else { row.new };
        let code = diff::printable(&row.text);
        diff::chunks(&code, code_w)
            .into_iter()
            .enumerate()
            .map(|(k, piece)| {
                let mut spans = if k == 0 {
                    vec![Span::styled(n.map(|n| format!("{n:>d$}")).unwrap_or_else(|| " ".repeat(d)), num.patch(bg)),
                        Span::styled(format!(" {sign} "), num.patch(bg))]
                } else {
                    vec![Span::styled(" ".repeat(d + 3), bg)]
                };
                let rest = code_w.saturating_sub(text::width(&piece));
                spans.push(Span::styled(piece, t.text().patch(bg)));
                spans.push(Span::styled(" ".repeat(rest), bg));
                spans
            })
            .collect()
    };
    for pair in diff::pairs(items) {
        match pair {
            Pair::Fold { lines, missing } => {
                in_change = false;
                let text = format!("{}  ⋯ {}", " ".repeat(d), fold_text(lines, missing));
                out.push(cut_line(vec![Span::styled(pad(&text, w), t.fold())], w));
            }
            Pair::Line { left, right } => {
                let changed = left.as_ref().is_some_and(|r| r.kind != Kind::Same) || right.as_ref().is_some_and(|r| r.kind != Kind::Same);
                if changed && !in_change {
                    starts.push(out.len());
                }
                in_change = changed;
                let l = half(left.as_ref(), left_w, true);
                let r = half(right.as_ref(), right_w, false);
                for i in 0..l.len().max(r.len()) {
                    let mut spans = l.get(i).cloned().unwrap_or_else(|| blank(left.as_ref(), left_w, t));
                    spans.push(Span::styled(" │ ", t.rule()));
                    spans.extend(r.get(i).cloned().unwrap_or_else(|| blank(right.as_ref(), right_w, t)));
                    out.push(cut_line(spans, w));
                }
            }
        }
    }
    (out, starts)
}

/// A side's empty continuation line, in its row's background.
fn blank(row: Option<&Row>, hw: usize, t: &Theme) -> Vec<Span<'static>> {
    let bg = row.map(|r| row_styles(r.kind, t).2).unwrap_or_default();
    vec![Span::styled(" ".repeat(hw), bg)]
}

impl View for Changes {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    /// As the window's Changes tab: again when a run starts or ends (its worktree and commits change then), and after
    /// your editor or shell (everything loads again).
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("list_runs") || changed.runs {
            self.runs = ctx.source.list_runs(&self.id).map_err(err);
        }
        if changed.read("get_task") {
            self.task = parts::task(&self.id, ctx).or(self.task.take());
        }
        if changed.all || changed.runs {
            self.load(ctx);
            if let Some(s) = &self.file {
                let (index, top, unfolded) = (s.index, s.top, s.unfolded);
                if index < self.files().len() {
                    self.show(index, ctx);
                    if let Some(s) = self.file.as_mut() {
                        s.top = top;
                        s.unfolded = unfolded;
                    }
                } else {
                    self.file = None;
                }
            }
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if let Some(p) = self.picker.as_mut() {
            match p.key(&k) {
                Picked::Open => {}
                Picked::Closed => self.picker = None,
                Picked::Chosen(i) => {
                    let run = p.items.get(i).and_then(|(id, _)| id.clone());
                    self.picker = None;
                    if run != self.run {
                        self.run = run;
                        self.file = None;
                        self.selected = 0;
                        self.top = 0;
                        self.load(ctx);
                    }
                }
            }
            return Reply::Done;
        }
        if self.file.is_some() { self.diff_key(k, ctx) } else { self.list_key(k, ctx) }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        if let Some(p) = self.picker.as_mut() {
            match p.mouse(&m) {
                Picked::Open => {}
                Picked::Closed => self.picker = None,
                Picked::Chosen(i) => {
                    let run = p.items.get(i).and_then(|(id, _)| id.clone());
                    self.picker = None;
                    if run != self.run {
                        self.run = run;
                        self.file = None;
                        self.selected = 0;
                        self.load(ctx);
                    }
                }
            }
            return Reply::Done;
        }
        if let Some(s) = self.file.as_mut() {
            match m.kind {
                MouseEventKind::ScrollUp => s.top = s.top.saturating_sub(3),
                MouseEventKind::ScrollDown => s.top = s.top.saturating_add(3),
                _ => return Reply::Ignored,
            }
            return Reply::Done;
        }
        let n = self.files().len();
        match m.kind {
            MouseEventKind::ScrollUp => self.selected = self.selected.saturating_sub(1),
            MouseEventKind::ScrollDown => self.selected = (self.selected + 1).min(n.saturating_sub(1)),
            MouseEventKind::Down(MouseButton::Left) if self.list.contains(Position { x: m.column, y: m.row }) => {
                let i = self.top + (m.row - self.list.y) as usize;
                if i < n {
                    if i == self.selected {
                        self.show(i, ctx);
                    } else {
                        self.selected = i;
                    }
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
        let side = f.area().width >= SIDE_BY_SIDE;
        let what = self.file.as_ref().map(|s| format!("{} of {}", s.index + 1, self.files().len()));
        let what = what.or_else(|| self.run.as_ref().map(|_| "One run".to_string()));
        if self.file.is_some() {
            self.draw_diff(f, area, ctx, side);
        } else {
            self.draw_list(f, area, ctx);
        }
        // where the diff is scrolled to, once its lines are made
        let place = self.file.as_ref().map(|s| place(s.top, area.height.saturating_sub(2) as usize, s.lines.len())).unwrap_or_default();
        parts::header(f, area, ctx, self.task.as_ref(), "Changes", what.as_deref(), &place);
        if let Some(p) = self.picker.as_mut() {
            p.draw(f, area, ctx.theme);
        }
    }
}
