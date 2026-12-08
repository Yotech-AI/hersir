//! A project's page (GA-414), as the window's project page: its name with its key, number, client, status and team;
//! then its goal, its cards per column (the board's order), its repository (as `check_repo` finds the folder), its
//! budget, its docs, its files and its time tracking (per card its runs, agent time and tokens).
//!
//! Enter opens the selected card or file (a file in the app the system opens it with). `e` changes the project (the
//! window's form, on its summary), `d` writes its goal in your editor, `s` sets its status.
use super::{About, Ctx, Reply, Route, View, ViewInfo};
use crate::handoff::Handoff;
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, cap};
use crate::model::{DocRow, RepoCheck};
use crate::source::Commands;
use crate::table::{self, Out, Rows, Shown, field, heading};
use crate::text::{self, cut_line};
use gizai_core::model::{FileRow, Project};
use gizai_core::usage::ProjectTime;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use std::path::PathBuf;

pub const INFO: ViewInfo = ViewInfo { name: "project", title: "Project", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The card or file above, below"),
    help("PgUp PgDn  g G", "A page up or down; the top, the end"),
    help("Enter", "Open the selected card, or file in its app"),
    help("e", "Change the project (>project edit)"),
    help("d", "Write its goal in your editor"),
    help("s", "Set its status"),
    help("Esc", "Back"),
];

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = ProjectPage { id: route.id.clone().unwrap_or_default(), project: Err(String::new()), repo: None, docs: Ok(Vec::new()), files: Ok(Vec::new()), time: Err(String::new()), order: Vec::new(), rows: Rows::page() };
    v.load(ctx, true);
    Box::new(v)
}

pub struct ProjectPage {
    id: String,
    project: Result<Project, String>,
    /// What `check_repo` says of its folder (None: no folder, or not asked).
    repo: Option<Result<RepoCheck, String>>,
    docs: Result<Vec<DocRow>, String>,
    files: Result<Vec<FileRow>, String>,
    time: Result<ProjectTime, String>,
    /// Its team's columns (their ids), in the board's order.
    order: Vec<String>,
    rows: Rows,
}

impl ProjectPage {
    /// Loads what it shows; the folder's state only with `repo` (it reads the disk).
    fn load(&mut self, ctx: &Ctx, repo: bool) {
        let s = ctx.source;
        self.project = s.get_project(&self.id).map_err(|e| e.0);
        if repo {
            let folder = self.project.as_ref().ok().and_then(|p| p.repo_path.clone()).filter(|f| !f.trim().is_empty());
            self.repo = folder.map(|f| s.check_repo(&f).map_err(|e| e.0));
        }
        self.docs = s.list_docs(&self.id).map_err(|e| e.0);
        self.files = s.list_files("project", &self.id).map_err(|e| e.0);
        self.time = s.project_time(&self.id).map_err(|e| e.0);
        let team = self.project.as_ref().ok().and_then(|p| p.team_id.clone());
        self.order = s.get_team(team.as_deref()).map(|t| t.columns().iter().map(|c| c.id.clone()).collect()).unwrap_or_default();
        self.rows.set_order(self.ids(ctx));
    }

    /// The selectable rows' ids, in the page's order.
    fn ids(&self, ctx: &Ctx) -> Vec<String> {
        let mut ids: Vec<String> = self.cards(ctx).into_iter().flat_map(|(_, cards)| cards.into_iter().map(|c| format!("card:{}", c.id))).collect();
        if let Ok(files) = &self.files {
            ids.extend(files.iter().map(|f| format!("file:{}", f.id)));
        }
        if let Ok(time) = &self.time {
            ids.extend(time.cards.iter().filter(|c| c.runs > 0).map(|c| format!("time:{}", c.task_id)));
        }
        ids
    }

    /// Its open cards per column, in the board's order (columns without its cards left out).
    fn cards<'a>(&self, ctx: &'a Ctx) -> Vec<(String, Vec<&'a gizai_core::model::Task>)> {
        let mut out: Vec<(String, Vec<&gizai_core::model::Task>)> = Vec::new();
        let mut mine: Vec<&gizai_core::model::Task> = ctx.data.tasks.iter().filter(|t| t.project_id.as_deref() == Some(self.id.as_str()) && t.archived_at.is_none()).collect();
        let at = |t: &gizai_core::model::Task| self.order.iter().position(|s| *s == t.state_id).unwrap_or(usize::MAX);
        mine.sort_by(|a, b| (at(a), &a.state_id, &a.sort_key).cmp(&(at(b), &b.state_id, &b.sort_key)));
        let mut last = String::new();
        for t in mine {
            match out.last_mut() {
                Some((_, cards)) if last == t.state_id => cards.push(t),
                _ => {
                    last = t.state_id.clone();
                    out.push((t.state_name.clone(), vec![t]));
                }
            }
        }
        out
    }

    fn lines(&self, w: usize, ctx: &Ctx) -> Vec<Shown> {
        let t = ctx.theme;
        let mut lines: Vec<Shown> = Vec::new();
        let p = match &self.project {
            Ok(p) => p,
            Err(e) => {
                lines.push((Line::from(Span::styled(format!(" Couldn't load the project: {e}"), t.danger())), None));
                return lines;
            }
        };
        heading(&mut lines, "Goal", t);
        match p.goal_md.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
            Some(goal) => lines.extend(crate::markdown::render(goal, w.saturating_sub(4), 3, t).into_iter().map(|l| (l, None))),
            None => {
                // where it doesn't fit on one line, the key and what it does start a line of their own
                let hint = "No goal written yet. Agents read it with every card: d writes it.";
                let parts: &[&'static str] = if 3 + text::width(hint) <= w { &[hint] } else { &["No goal written yet. Agents read it with every card:", "d writes it."] };
                let indent = [Span::raw("   ")];
                for part in parts {
                    lines.extend(text::wrap(&[Span::styled(*part, t.faint())], w, &indent, &indent).into_iter().map(|l| (l, None)));
                }
            }
        }

        let cards = self.cards(ctx);
        heading(&mut lines, &format!("Cards  {} open · {} done", p.open_tasks, p.done_tasks), t);
        if cards.is_empty() {
            lines.push((Line::from(Span::styled("   No open cards.", t.faint())), None));
        }
        let id_w = cards.iter().flat_map(|(_, c)| c.iter().map(|x| text::width(&x.identifier))).max().unwrap_or(0);
        for (column, list) in &cards {
            lines.push((cut_line(vec![Span::raw("   "), Span::styled(column.clone(), t.dim()), Span::styled(format!(" {}", list.len()), t.faint())], w), None));
            for c in list {
                let mut spans = vec![Span::raw("     "), Span::styled(text::pad(&c.identifier, id_w), t.dim()), Span::raw("  "), Span::styled(c.title.clone(), t.text())];
                if ctx.data.live.iter().any(|r| r.task_id == c.id) {
                    spans.push(Span::styled("  ● at work", t.live()));
                } else if c.hold.is_some() {
                    spans.push(Span::styled("  needs you", t.needs()));
                } else if let Some(who) = &c.assignee_name {
                    spans.push(Span::styled(format!("  {who}"), t.faint()));
                }
                lines.push((cut_line(spans, w), Some(format!("card:{}", c.id))));
            }
        }

        heading(&mut lines, "Repository", t);
        lines.push((field("Folder", p.repo_path.clone(), w, t), None));
        let link = p.repo_url.clone().map(|u| u.trim_start_matches("https://").to_string());
        lines.push((field("Link", link.or_else(|| p.repo_path.as_ref().map(|_| "Not linked: cards start from the local branch".into())), w, t), None));
        lines.push((field("Main branch", Some(p.default_branch.clone()), w, t), None));
        lines.push((field("Merging", Some(if p.lead_may_merge { "Chief may merge" } else { "You merge" }.into()), w, t), None));
        if let Some(repo) = &self.repo {
            let (said, style) = match repo {
                Err(e) => (format!("Couldn't check: {e}"), t.danger()),
                Ok(r) if !r.is_git => ("Not a git repository".to_string(), t.danger()),
                Ok(r) if r.dirty => (format!("On {} · uncommitted changes", r.branch.clone().unwrap_or_else(|| "?".into())), t.warning()),
                Ok(r) => (format!("On {} · clean", r.branch.clone().unwrap_or_else(|| "?".into())), t.text()),
            };
            lines.push((cut_line(vec![Span::raw("   "), Span::styled(text::pad("Status", 16), t.faint()), Span::styled(said, style)], w), None));
        }

        heading(&mut lines, "Budget", t);
        lines.push((field("Amount", p.budget_amount_minor.map(|m| format!("€{}", euros(m))), w, t), None));
        lines.push((field("Hours", p.budget_hours.map(|h| format!("{h}")), w, t), None));

        heading(&mut lines, "Docs", t);
        match &self.docs {
            Err(e) => lines.push((Line::from(Span::styled(format!("   Couldn't load its docs: {e}"), t.danger())), None)),
            Ok(docs) if docs.is_empty() => lines.push((Line::from(Span::styled("   No docs yet (the window's Docs writes them).", t.faint())), None)),
            Ok(docs) => lines.extend(docs.iter().map(|d| {
                let after = format!("  v{} · {}", d.current_version, text::ago(d.updated_at, ctx.data.now));
                (cut_line(vec![Span::raw("   "), Span::styled(d.title.clone(), t.text()), Span::styled(after, t.faint())], w), None)
            })),
        }

        heading(&mut lines, "Files", t);
        match &self.files {
            Err(e) => lines.push((Line::from(Span::styled(format!("   Couldn't load its files: {e}"), t.danger())), None)),
            Ok(files) if files.is_empty() => lines.push((Line::from(Span::styled("   No files.", t.faint())), None)),
            Ok(files) => lines.extend(files.iter().map(|x| {
                let after = format!("  {} · {}", text::bytes(x.size_bytes), text::ago(x.created_at, ctx.data.now));
                (cut_line(vec![Span::raw("   "), Span::styled(x.name.clone(), t.text()), Span::styled(after, t.faint())], w), Some(format!("file:{}", x.id)))
            })),
        }

        heading(&mut lines, "Time tracking", t);
        match &self.time {
            Err(e) => lines.push((Line::from(Span::styled(format!("   Couldn't load its time: {e}"), t.danger())), None)),
            Ok(time) => {
                let worked: Vec<_> = time.cards.iter().filter(|c| c.runs > 0).collect();
                if worked.is_empty() {
                    lines.push((Line::from(Span::styled("   No runs yet.", t.faint())), None));
                }
                let total_ms: i64 = worked.iter().map(|c| c.time_ms).sum();
                let tokens: i64 = worked.iter().map(|c| c.input_tokens + c.output_tokens).sum();
                if !worked.is_empty() {
                    let sum = format!("   {} agent time · {} tokens · {} runs", text::minutes(total_ms), text::tokens_count(tokens), worked.iter().map(|c| c.runs).sum::<i64>());
                    lines.push((Line::from(Span::styled(sum, t.dim())), None));
                }
                let id_w = worked.iter().map(|c| text::width(&c.identifier)).max().unwrap_or(0);
                for c in worked {
                    let figures = format!("{:>8}  {:>9}", text::minutes(c.time_ms), format!("{} tok", text::tokens_count(c.input_tokens + c.output_tokens)));
                    let room = w.saturating_sub(5 + id_w + 2 + text::width(&figures) + 2);
                    let mut spans = vec![Span::raw("     "), Span::styled(text::pad(&c.identifier, id_w), t.dim()), Span::raw("  "), Span::styled(text::pad(&text::cut(&c.title, room), room), t.text()), Span::raw("  ")];
                    spans.push(Span::styled(figures, if c.running_since.is_some() { t.live() } else { t.faint() }));
                    lines.push((cut_line(spans, w), Some(format!("time:{}", c.task_id))));
                }
            }
        }
        lines
    }

    /// Opens a row: a card's page, or a file in its app.
    fn open_row(&self, id: &str, ctx: &Ctx) -> Reply {
        if let Some(task) = id.strip_prefix("card:").or_else(|| id.strip_prefix("time:")) {
            return Reply::Open(Route::item("card", task));
        }
        if let Some(file) = id.strip_prefix("file:") {
            let name = self.files.as_ref().ok().and_then(|fs| fs.iter().find(|x| x.id == file)).map(|x| x.name.clone()).unwrap_or_default();
            return match ctx.source.open_file(file) {
                Ok(here) => Reply::Hand(Handoff::Open { path: PathBuf::from(here.path), name }),
                Err(e) => Reply::Say(e.0),
            };
        }
        Reply::Done
    }
}

/// 125000 cents → "1,250".
fn euros(minor: i64) -> String {
    let whole = (minor / 100).to_string();
    let mut out = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) && ch.is_ascii_digit() {
            out.push(',');
        }
        out.push(ch);
    }
    if minor % 100 != 0 {
        out.push_str(&format!(".{:02}", (minor % 100).abs()));
    }
    out
}

impl View for ProjectPage {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if ["get_project", "get_team", "list_docs", "list_files", "project_time", "list_tasks"].iter().any(|r| changed.read(r)) {
            self.load(ctx, changed.all || changed.read("get_project"));
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'e') {
            return manage::project_edit(&self.id, ctx);
        }
        if is(&k, 'd') {
            return manage::edit_goal(&self.id, ctx);
        }
        if is(&k, 's') {
            return manage::pick_status(&self.id, ctx);
        }
        match self.rows.key(&k) {
            Out::Open(id) => self.open_row(&id, ctx),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => self.open_row(&id, ctx),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let w = area.width as usize;
        let head = match &self.project {
            Ok(p) => {
                let mut after = vec![p.key.clone(), p.number.clone(), p.client_name.clone().unwrap_or_else(|| "Internal".into()), cap(&p.status)];
                if ctx.data.teams.len() > 1
                    && let Some(team) = &p.team_name
                {
                    after.push(team.clone());
                }
                let mut spans = vec![Span::raw(" "), Span::styled("● ", t.swatch(p.color.as_deref()))];
                spans.extend(table::header(&p.name, &after.join(" · "), ctx.focused, t).into_iter().skip(1));
                spans
            }
            Err(_) => table::header("Project", "", ctx.focused, t),
        };
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        let lines = self.lines(w, ctx);
        self.rows.draw(f, body, lines, ctx.focused, t);
        table::head_line(f, Rect { height: 1, ..area }, head, &self.rows.more(), t);
    }

    fn about(&self) -> About {
        let p = self.project.as_ref().ok();
        let card = self.rows.selected.as_deref().and_then(|s| s.strip_prefix("card:").or_else(|| s.strip_prefix("time:"))).map(str::to_string);
        About { project: Some(self.id.clone()), team: p.and_then(|p| p.team_id.clone()), client: p.and_then(|p| p.client_id.clone()), card, ..About::default() }
    }
}
