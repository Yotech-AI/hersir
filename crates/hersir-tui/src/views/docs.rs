//! Docs (GA-415): a project's docs and its decision records, as the window has them: the docs of the project's Docs tab
//! (`list_docs`, `get_doc`; the window's `DocPage.tsx`) and the decisions of its Docs page (`docs_index`'s `decisions`:
//! `src/docs/Sections.tsx`; the page's local web server, `docs_serve`, stays the window's).
//!
//! - **The list:** the project's docs (title, version, when saved), then its decisions, the latest first (date, number,
//!   title, status). Enter reads the selected one; `e` writes a doc in your editor, `n` makes a new one, `r` renames it,
//!   `p` shows another project's.
//! - **A doc** as Markdown (as a card's description). `e`: your editor on its text (`$VISUAL`, `$EDITOR`, else nano);
//!   what you save is a new version (`save_doc` from the version you read). When someone saved meanwhile, Hersir's
//!   sentence asks whether to save yours as a new version anyway, as the window's conflict bar does; closing the editor
//!   without a change saves nothing.
//! - **A decision** with its status, date and file, then its parts (Context, Decision, Consequences…) as text.
//! - The route's id: `project:<id>` (that project's list), `doc:<id>` (that doc, from the search), else the first
//!   project's list.
use super::{About, Act, Ctx, Reply, Route, View, ViewInfo, Write};
use crate::cmdline::{Pick, Preview};
use crate::commands::{self, Arg, Command};
use crate::finder::{Finder, Item};
use crate::form::{Ask, Form, Question};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::markdown;
use crate::parts::{self, Listed};
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use gizai_core::model::Doc;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use serde::Deserialize;
use serde_json::{Value, json};

pub const INFO: ViewInfo = ViewInfo { name: "docs", title: "Docs", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The doc or decision above, below; reading one: scroll a line"),
    help("Enter", "Read the selected doc or decision"),
    help("e", "Write the doc in your editor: saving it saves a new version"),
    help("n", "A new doc: its title, then your editor"),
    help("r", "Rename the doc"),
    help("p", "Another project's docs"),
    help("PgUp PgDn  Space", "A page up, down"),
    help("g G  Home End", "The first, the last; reading: top, bottom"),
    help("Esc", "Back to the list, then back"),
];

pub const COMMANDS: &[Command] = &[
    Command {
        words: "doc",
        arg: Some(&DOC),
        what: "Docs: the project's docs; with a doc, read it",
        run: |call, _| Reply::Act(Act { view: "docs", card: None, command: "read", arg: call.arg.clone().or(call.about.project.clone().map(|p| format!("project:{p}"))) }),
    },
    Command {
        words: "doc add",
        arg: None,
        what: "A new doc in the project in view: its title, then your editor",
        run: |call, _| Reply::Act(Act { view: "docs", card: None, command: "add", arg: call.about.project.clone() }),
    },
];

/// A doc, by its title and project.
const DOC: Arg = Arg { name: "title", title: "Doc", items: |ctx, _| found(ctx), preview: Preview::None, free: false };

/// Every project's docs as rows to pick or to find (`/`): its id is `doc:<id>`, matched by its title and project key.
pub fn found(ctx: &Ctx) -> Vec<Item> {
    let mut items = Vec::new();
    for p in &ctx.data.projects {
        for d in list(ctx, &p.id).unwrap_or_default() {
            items.push(Item::new(format!("doc:{}", d.id), d.title.clone(), format!("{}  {}", d.title, p.key), ""));
        }
    }
    items
}

/// A project's docs, without memory notes, as Hersir lists them.
fn list(ctx: &Ctx, project: &str) -> Result<Vec<Doc>, String> {
    let v = ctx.source.call("list_docs", json!({ "projectId": project })).map_err(|e| e.0)?;
    let docs: Vec<Doc> = serde_json::from_value(v).map_err(|e| format!("Hersir's answer to list_docs didn't fit: {e}"))?;
    Ok(docs.into_iter().filter(|d| d.kind != "memory").collect())
}

fn get(ctx: &Ctx, id: &str) -> Result<Doc, String> {
    let v = ctx.source.call("get_doc", json!({ "id": id })).map_err(|e| e.0)?;
    serde_json::from_value(v).map_err(|e| format!("Hersir's answer to get_doc didn't fit: {e}"))
}

/// A decision of the project's Docs page (gizai-docs' index: `Decision`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Decision {
    number: String,
    title: String,
    date: String,
    status: String,
    file: String,
    html: String,
    related_files: Vec<String>,
    sections: Vec<Part>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Part {
    heading: String,
    html: String,
}

/// What the view shows.
enum Mode {
    List,
    /// A doc, or a decision: Esc goes to the project's list (`from_list`), else back out.
    Doc { doc: Result<Doc, String>, from_list: bool },
    Decision { at: usize, from_list: bool },
}

/// What an item of the list is.
#[derive(Clone)]
enum Entry {
    Doc(String),
    Decision(usize),
}

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Docs {
        project: None,
        docs: Ok(Vec::new()),
        decisions: None,
        mode: Mode::List,
        sel: 0,
        top: 0,
        read_top: 0,
        page: 1,
        listed: Listed::default(),
        entries: Vec::new(),
        lines: Vec::new(),
        body: Rect::default(),
    };
    match route.id.as_deref() {
        Some(id) => {
            v.read(Some(id), ctx);
        }
        None => {
            v.project = ctx.data.projects.first().map(|p| p.id.clone());
            v.load(ctx);
        }
    }
    Box::new(v)
}

pub struct Docs {
    project: Option<String>,
    docs: Result<Vec<Doc>, String>,
    /// The decisions of the project's Docs page; None while its Docs is off.
    decisions: Option<Result<Vec<Decision>, String>>,
    mode: Mode,
    sel: usize,
    top: usize,
    /// Where a doc or a decision being read is scrolled to.
    read_top: usize,
    page: usize,
    listed: Listed,
    entries: Vec<Entry>,
    /// A doc's or a decision's lines, as last drawn.
    lines: Vec<Line<'static>>,
    body: Rect,
}

impl Docs {
    /// The project's docs and decisions.
    fn load(&mut self, ctx: &Ctx) {
        let Some(project) = self.project.clone() else {
            self.docs = Ok(Vec::new());
            self.decisions = None;
            return;
        };
        self.docs = list(ctx, &project);
        self.load_decisions(ctx);
    }

    /// The decisions of the project's Docs page (`docs_index`); None when its Docs is off (Hersir says so).
    fn load_decisions(&mut self, ctx: &Ctx) {
        let Some(project) = self.project.clone() else {
            self.decisions = None;
            return;
        };
        let index = ctx.source.call("docs_index", json!({ "projectId": project })).map_err(|e| e.0);
        self.decisions = match index {
            Err(e) if e.starts_with("Docs is off") => None,
            Err(e) => Some(Err(e)),
            Ok(index) => Some(
                serde_json::from_value(index.get("decisions").cloned().unwrap_or(Value::Array(Vec::new())))
                    .map_err(|e| format!("Hersir's answer to docs_index didn't fit: {e}")),
            ),
        };
    }

    /// Shows `doc:<id>` (and its project's list under it), `project:<id>`'s list, or the list.
    fn read(&mut self, what: Option<&str>, ctx: &Ctx) {
        match what {
            Some(id) if id.starts_with("doc:") => {
                let doc = get(ctx, &id["doc:".len()..]);
                let project = doc.as_ref().ok().and_then(|d| d.project_id.clone());
                if project.is_some() && project != self.project {
                    self.project = project;
                    self.sel = 0;
                    self.load(ctx);
                }
                self.read_top = 0;
                // Esc goes to its project's list, then back; a doc that couldn't load goes back at once
                self.mode = Mode::Doc { doc, from_list: self.project.is_some() };
            }
            Some(id) if id.starts_with("project:") => {
                let project = id["project:".len()..].to_string();
                if self.project.as_deref() != Some(&project) {
                    self.project = Some(project);
                    self.sel = 0;
                    self.top = 0;
                }
                self.load(ctx);
                self.mode = Mode::List;
            }
            _ => self.mode = Mode::List,
        }
    }

    fn project_name(&self, ctx: &Ctx) -> String {
        self.project.as_deref().and_then(|p| ctx.data.project(p)).map(|p| format!("{} {}", p.key, p.name)).unwrap_or_else(|| "No project".into())
    }

    /// The list's items as they are now: its docs, then its decisions.
    fn entries_now(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = self.docs.as_ref().map(|d| d.iter().map(|d| Entry::Doc(d.id.clone())).collect()).unwrap_or_default();
        if let Some(Ok(all)) = &self.decisions {
            out.extend((0..all.len()).map(Entry::Decision));
        }
        out
    }

    fn selected(&self) -> Option<Entry> {
        self.entries.get(self.sel).cloned()
    }

    /// The doc to act on: the one read, else the one selected.
    fn doc_here(&self, ctx: &Ctx) -> Option<Result<Doc, String>> {
        match &self.mode {
            Mode::Doc { doc, .. } => Some(doc.clone()),
            Mode::List => match self.selected() {
                Some(Entry::Doc(id)) => Some(get(ctx, &id)),
                _ => None,
            },
            Mode::Decision { .. } => None,
        }
    }

    /// Enter on the list: read the selected doc or decision.
    fn enter(&mut self, ctx: &Ctx) {
        match self.selected() {
            Some(Entry::Doc(id)) => {
                self.read_top = 0;
                self.mode = Mode::Doc { doc: get(ctx, &id), from_list: true };
            }
            Some(Entry::Decision(at)) => {
                self.read_top = 0;
                self.mode = Mode::Decision { at, from_list: true };
            }
            None => {}
        }
    }

    fn build_list(&mut self, w: usize, ctx: &Ctx) {
        let t = ctx.theme;
        let mut l = Listed::default();
        let mut entries = Vec::new();
        if self.project.is_none() {
            l.line(cut_line(vec![Span::styled("No project yet: docs belong to a project.", t.dim())], w));
        }
        match &self.docs {
            Err(e) => {
                l.line(cut_line(vec![Span::styled("Docs", t.strong())], w));
                for line in wrap(&[Span::styled(format!("Couldn't load them: {e}"), t.danger())], w, &[Span::raw("  ")], &[Span::raw("  ")]) {
                    l.line(line);
                }
            }
            Ok(docs) if self.project.is_some() => {
                l.line(cut_line(vec![Span::styled("Docs", t.strong()), Span::styled(format!(" {}", docs.len()), t.faint())], w));
                if docs.is_empty() {
                    l.line(cut_line(vec![Span::styled("  No docs yet: n writes one.", t.faint())], w));
                }
                for d in docs {
                    let right = vec![Span::styled(format!("v{} · {}", d.current_version, text::ago(d.updated_at, ctx.data.now)), t.faint())];
                    l.item(parts::row(vec![Span::raw("  "), Span::styled(d.title.clone(), t.text())], right, w));
                    entries.push(Entry::Doc(d.id.clone()));
                }
            }
            Ok(_) => {}
        }
        if self.project.is_some() {
            l.gap();
            match &self.decisions {
                None => {
                    l.line(cut_line(vec![Span::styled("Decisions", t.strong())], w));
                    let pad = vec![Span::raw("  ")];
                    for line in wrap(&[Span::styled("Docs is off for this project: turn it on in the project's settings, under Docs.", t.faint())], w, &pad, &pad) {
                        l.line(line);
                    }
                }
                Some(Err(e)) => {
                    l.line(cut_line(vec![Span::styled("Decisions", t.strong())], w));
                    let pad = vec![Span::raw("  ")];
                    for line in wrap(&[Span::styled(format!("Couldn't load them: {e}"), t.danger())], w, &pad, &pad) {
                        l.line(line);
                    }
                }
                Some(Ok(all)) => {
                    l.line(cut_line(vec![Span::styled("Decisions", t.strong()), Span::styled(format!(" {}", all.len()), t.faint())], w));
                    if all.is_empty() {
                        let pad = vec![Span::raw("  ")];
                        let why = "No decisions yet: they come from docs/decisions/NNNN-title.md, the Chief's records and the decision notes in Memory.";
                        for line in wrap(&[Span::styled(why, t.faint())], w, &pad, &pad) {
                            l.line(line);
                        }
                    }
                    for (i, d) in all.iter().enumerate() {
                        let mut left = vec![Span::raw("  "), Span::styled(format!("{}  ", d.date), t.faint())];
                        if !d.number.is_empty() {
                            left.push(Span::styled(format!("{} ", d.number), t.dim()));
                        }
                        left.push(Span::styled(d.title.clone(), t.text()));
                        l.item(parts::row(left, vec![Span::styled(d.status.clone(), t.dim())], w));
                        entries.push(Entry::Decision(i));
                    }
                }
            }
        }
        self.listed = l;
        self.entries = entries;
        self.sel = self.sel.min(self.entries.len().saturating_sub(1));
    }

    /// A doc's lines: its project, version and when it was saved, then its text as Markdown.
    fn doc_lines(&self, doc: &Result<Doc, String>, w: usize, ctx: &Ctx) -> Vec<Line<'static>> {
        let t = ctx.theme;
        let mut out = Vec::new();
        match doc {
            Err(e) => out.extend(wrap(&[Span::styled(format!("Couldn't load the doc: {e}"), t.danger())], w, &[], &[])),
            Ok(d) => {
                out.extend(wrap(&[Span::styled(d.title.clone(), t.strong())], w, &[], &[]));
                let what = format!("{} · version {} · saved {}", self.project_name(ctx), d.current_version, text::ago(d.updated_at, ctx.data.now));
                out.extend(wrap(&[Span::styled(what, t.faint())], w, &[], &[]));
                out.push(Line::default());
                if d.body_md.trim().is_empty() {
                    out.push(Line::from(Span::styled("This doc is empty: e writes it in your editor.", t.faint())));
                } else {
                    out.extend(markdown::render(without_title(&d.body_md, &d.title), w, 0, t));
                }
            }
        }
        out
    }

    /// A decision's lines: its number and title, its status, date and file, its parts, its related files.
    fn decision_lines(&self, at: usize, w: usize, t: &Theme) -> Vec<Line<'static>> {
        let mut out = Vec::new();
        let Some(Ok(all)) = &self.decisions else { return out };
        let Some(d) = all.get(at) else { return out };
        let title = if d.number.is_empty() { d.title.clone() } else { format!("{} · {}", d.number, d.title) };
        out.extend(wrap(&[Span::styled(title, t.strong())], w, &[], &[]));
        let mut by = d.status.clone();
        if !d.date.is_empty() {
            by.push_str(&format!(" · Decided {}", d.date));
        }
        if !d.file.is_empty() {
            by.push_str(&if d.file.starts_with("by ") { format!(" {}", d.file) } else { format!(" · {}", d.file) });
        }
        out.extend(wrap(&[Span::styled(by, t.faint())], w, &[], &[]));
        if d.sections.is_empty() {
            out.push(Line::default());
            out.extend(markdown::render(&html_to_markdown(&without_lead_heading(&d.html)), w, 0, t));
        }
        for s in &d.sections {
            out.push(Line::default());
            out.push(cut_line(vec![Span::styled(s.heading.clone(), t.strong())], w));
            out.extend(markdown::render(&html_to_markdown(&s.html), w, 0, t));
        }
        if !d.related_files.is_empty() {
            out.push(Line::default());
            out.push(cut_line(vec![Span::styled("Related files", t.strong())], w));
            for f in &d.related_files {
                out.push(cut_line(vec![Span::raw("  "), Span::styled(f.clone(), t.dim())], w));
            }
        }
        out
    }

    fn scroll(&mut self, m: Move) {
        let last = self.lines.len().saturating_sub(self.page);
        self.read_top = match m {
            Move::Up => self.read_top.saturating_sub(1),
            Move::Down => (self.read_top + 1).min(last),
            Move::PageUp => self.read_top.saturating_sub(self.page),
            Move::PageDown => (self.read_top + self.page).min(last),
            Move::Top => 0,
            Move::Bottom => last,
            Move::Left | Move::Right => self.read_top,
        };
    }

    /// `e`: the doc in your editor; what you save is a new version.
    fn edit(&self, ctx: &Ctx) -> Reply {
        match self.doc_here(ctx) {
            Some(Ok(d)) => write(d.id, d.body_md, d.current_version),
            Some(Err(e)) => Reply::Say(e),
            None => Reply::Say("Choose a doc first: decisions are read here and written in the repository.".into()),
        }
    }

    /// `n`: a new doc in the project shown: its title, then your editor.
    fn add(&self) -> Reply {
        match &self.project {
            Some(p) => new_doc(p.clone()),
            None => Reply::Say("A doc belongs to a project: make a project first.".into()),
        }
    }

    /// `r`: the doc's title in a one-line box.
    fn rename(&self, ctx: &Ctx) -> Reply {
        let doc = match self.doc_here(ctx) {
            Some(Ok(d)) => d,
            Some(Err(e)) => return Reply::Say(e),
            None => return Reply::Done,
        };
        let now = doc.title.clone();
        let id = doc.id.clone();
        let q = Question::new("title", "Title", move |_, _| Ask::Text { default: now.clone(), need: Some("Give the doc a title."), editor: false });
        Reply::Form(Box::new(Form::new(
            "Rename the doc",
            vec![q],
            "Rename",
            "Enter renames it · Esc changes nothing",
            Box::new(move |a, ctx| {
                let title = a.text("title").trim().to_string();
                if title == doc.title {
                    return Ok(Reply::Done);
                }
                ctx.source.call("rename_doc", json!({ "id": id, "title": title })).map_err(|e| e.0)?;
                Ok(Reply::Wrote(&["docs"]))
            }),
        )))
    }

    /// `p`: the projects, the one shown selected; Enter shows its docs.
    fn pick_project(&self, ctx: &Ctx) -> Reply {
        Reply::Pick(Box::new(Pick {
            title: "Project".into(),
            prompt: ">doc ".into(),
            finder: Finder::new(commands::projects(ctx.data)),
            then: Box::new(|item: &Item| Reply::Act(Act { view: "docs", card: None, command: "read", arg: Some(format!("project:{}", item.id)) })),
            preview: Preview::None,
            at: self.project.clone(),
        }))
    }

    /// Esc while reading: the list (or back out when it opened on its own).
    fn leave(&mut self) -> Reply {
        let from_list = match &self.mode {
            Mode::Doc { from_list, .. } | Mode::Decision { from_list, .. } => *from_list,
            Mode::List => return Reply::Back,
        };
        if from_list {
            // back on the doc or decision it showed
            let shown = match &self.mode {
                Mode::Doc { doc: Ok(d), .. } => self.entries_now().iter().position(|e| matches!(e, Entry::Doc(id) if *id == d.id)),
                Mode::Decision { at, .. } => self.entries_now().iter().position(|e| matches!(e, Entry::Decision(i) if i == at)),
                _ => None,
            };
            if let Some(i) = shown {
                self.sel = i;
            }
            self.mode = Mode::List;
            Reply::Done
        } else {
            Reply::Back
        }
    }
}

/// Your editor on a doc's text; what you save is saved as a new version from `base`, or, when someone saved meanwhile,
/// after you say so.
fn write(id: String, text: String, base: i64) -> Reply {
    let original = text.clone();
    Reply::Write(Write { text, then: Box::new(move |saved, ctx| save(&id, &original, base, saved, ctx)) })
}

fn save(id: &str, original: &str, base: i64, saved: String, ctx: &Ctx) -> Reply {
    if saved.trim_end() == original.trim_end() {
        return Reply::Done;
    }
    match ctx.source.call("save_doc", json!({ "id": id, "bodyMd": saved, "baseVersion": base })) {
        Ok(_) => Reply::Wrote(&["docs"]),
        // someone saved after you read it: as the window's conflict bar, yours is kept until you say
        Err(e) if e.0.contains("changed since") => {
            let id = id.to_string();
            // Hersir's sentence ("doc changed since you opened it") ends without a full stop
            let said = e.0.trim_end();
            let stop = if said.ends_with(['.', '!', '?']) { "" } else { "." };
            let question = format!("{said}{stop} Save yours as a new version?");
            Reply::Form(Box::new(Form::confirm(
                question,
                "Enter saves yours as a new version · Esc discards yours",
                Box::new(move |_, ctx| {
                    let now = get(ctx, &id)?.current_version;
                    ctx.source.call("save_doc", json!({ "id": id, "bodyMd": saved, "baseVersion": now })).map_err(|e| e.0)?;
                    Ok(Reply::Wrote(&["docs"]))
                }),
            )))
        }
        Err(e) => Reply::Say(e.0),
    }
}

/// A new doc in `project`: its title, then it shows and your editor opens on it.
fn new_doc(project: String) -> Reply {
    let q = Question::new("title", "Title", |_, _| Ask::Text { default: String::new(), need: Some("Give the doc a title."), editor: false });
    Reply::Form(Box::new(Form::new(
        "New doc",
        vec![q],
        "Make the doc",
        "Enter makes it and opens your editor · Esc makes nothing",
        Box::new(move |a, ctx| {
            let title = a.text("title").trim().to_string();
            let id: String = ctx
                .source
                .call("create_doc", json!({ "projectId": project, "title": title }))
                .map_err(|e| e.0)
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer to create_doc didn't fit: {e}")))?;
            let doc = get(ctx, &id)?;
            Ok(Reply::All(vec![
                Reply::Wrote(&["docs"]),
                Reply::Act(Act { view: "docs", card: None, command: "read", arg: Some(format!("doc:{id}")) }),
                write(doc.id, doc.body_md, doc.current_version),
            ]))
        }),
    )))
}

impl View for Docs {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn about(&self) -> About {
        About { project: self.project.clone(), ..About::default() }
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("list_docs") || changed.read_without_counts("list_projects") {
            if let Some(project) = self.project.clone() {
                self.docs = list(ctx, &project);
            }
            if let Mode::Doc { doc: Ok(d), from_list } = &self.mode {
                let (id, from_list) = (d.id.clone(), *from_list);
                self.mode = Mode::Doc { doc: get(ctx, &id), from_list };
            }
        }
        if changed.all {
            self.load_decisions(ctx);
        }
    }

    fn command(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        match name {
            "read" => {
                self.read(arg, ctx);
                Reply::Done
            }
            "add" => {
                if let Some(p) = arg
                    && self.project.as_deref() != Some(p)
                {
                    self.read(Some(&format!("project:{p}")), ctx);
                }
                self.add()
            }
            _ => Reply::Ignored,
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return self.leave();
        }
        if is(&k, 'e') {
            return self.edit(ctx);
        }
        if is(&k, 'n') {
            return self.add();
        }
        if is(&k, 'r') {
            return self.rename(ctx);
        }
        if is(&k, 'p') {
            return self.pick_project(ctx);
        }
        if matches!(self.mode, Mode::List) {
            if k.code == KeyCode::Enter {
                self.enter(ctx);
                return Reply::Done;
            }
            let last = self.entries.len().saturating_sub(1);
            self.sel = match movement(&k) {
                Some(Move::Up) => self.sel.saturating_sub(1),
                Some(Move::Down) => (self.sel + 1).min(last),
                Some(Move::PageUp) => self.sel.saturating_sub(self.page),
                Some(Move::PageDown) => (self.sel + self.page).min(last),
                Some(Move::Top) => 0,
                Some(Move::Bottom) => last,
                _ => return Reply::Ignored,
            };
            return Reply::Done;
        }
        if k.code == KeyCode::Char(' ') {
            self.scroll(Move::PageDown);
            return Reply::Done;
        }
        match movement(&k) {
            Some(Move::Left) => self.leave(),
            Some(m) => {
                self.scroll(m);
                Reply::Done
            }
            None => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, ctx: &Ctx) -> Reply {
        let list = matches!(self.mode, Mode::List);
        match m.kind {
            MouseEventKind::ScrollUp if list => self.sel = self.sel.saturating_sub(1),
            MouseEventKind::ScrollDown if list => self.sel = (self.sel + 1).min(self.entries.len().saturating_sub(1)),
            MouseEventKind::ScrollUp => self.scroll(Move::Up),
            MouseEventKind::ScrollDown => self.scroll(Move::Down),
            MouseEventKind::Down(MouseButton::Left) if list => match self.listed.item_at(self.body, self.top, m.row) {
                Some(i) if i == self.sel => self.enter(ctx),
                Some(i) => self.sel = i,
                None => return Reply::Ignored,
            },
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 6 || area.height < 3 {
            return;
        }
        let t = ctx.theme;
        let w = area.width.saturating_sub(2) as usize;
        let body = Rect { x: area.x, y: area.y + 1, width: area.width, height: area.height - 2 };
        self.body = body;
        self.page = body.height.max(1) as usize;
        let place = match &self.mode {
            Mode::List => {
                self.build_list(w, ctx);
                let inner = Ctx { source: ctx.source, data: ctx.data, theme: ctx.theme, focused: ctx.focused };
                let selected = if self.entries.is_empty() { usize::MAX } else { self.sel };
                self.listed.draw(f, body, selected, &mut self.top, &inner);
                parts::place(self.top, body.height as usize, self.listed.lines.len())
            }
            Mode::Doc { doc, .. } => {
                let doc = doc.clone();
                self.lines = self.doc_lines(&doc, w, ctx);
                self.draw_lines(f, body, w)
            }
            Mode::Decision { at, .. } => {
                self.lines = self.decision_lines(*at, w, t);
                self.draw_lines(f, body, w)
            }
        };
        // the bottom line says what the keys do here
        let hint = match &self.mode {
            Mode::List => match self.selected() {
                Some(Entry::Doc(_)) => "Enter read · e edit · r rename · n new doc · p project",
                Some(Entry::Decision(_)) => "Enter read · n new doc · p project",
                None => "n new doc · p project",
            },
            Mode::Doc { .. } => "e edit in your editor · r rename · Esc back",
            Mode::Decision { .. } => "Esc back",
        };
        let mut left = vec![Span::raw(" "), Span::styled("Docs", if ctx.focused { t.focus() } else { t.strong() })];
        left.push(Span::styled(format!(" · {}", self.project_name(ctx)), t.text()));
        f.buffer_mut().set_line(area.x, area.y, &parts::row(left, vec![Span::styled(place, t.faint())], area.width as usize), area.width);
        let y = area.y + area.height - 1;
        f.buffer_mut().set_line(area.x, y, &cut_line(vec![Span::raw(" "), Span::styled(hint, t.faint())], area.width as usize), area.width);
    }
}

impl Docs {
    /// Draws the lines being read from `read_top`; where they are scrolled to.
    fn draw_lines(&mut self, f: &mut Frame, body: Rect, w: usize) -> String {
        self.read_top = self.read_top.min(self.lines.len().saturating_sub(body.height as usize));
        for (i, line) in self.lines.iter().skip(self.read_top).take(body.height as usize).enumerate() {
            f.buffer_mut().set_line(body.x + 1, body.y + i as u16, line, w as u16);
        }
        parts::place(self.read_top, body.height as usize, self.lines.len())
    }
}

/// A doc's text without a first heading that only repeats its title (shown above it).
fn without_title<'a>(md: &'a str, title: &str) -> &'a str {
    let s = md.trim_start();
    match s.split_once('\n') {
        Some((first, rest)) if first.trim() == format!("# {}", title.trim()) => rest,
        None if s.trim() == format!("# {}", title.trim()) => "",
        _ => md,
    }
}

/// A decision's HTML without its first heading (the title shows above it), as the window's `withoutLeadHeading`.
fn without_lead_heading(html: &str) -> String {
    let s = html.trim_start();
    if let Some(rest) = s.strip_prefix("<h1")
        && let Some(end) = rest.find("</h1>")
    {
        return rest[end + "</h1>".len()..].to_string();
    }
    html.to_string()
}

/// The decision records' HTML (gizai-docs renders their Markdown) as Markdown again, to draw as a card's description is:
/// paragraphs, headings, lists, bold, italic, code, code blocks, links and quotes; other tags leave their text.
pub fn html_to_markdown(html: &str) -> String {
    let mut out = String::new();
    let mut lists: Vec<(bool, usize)> = Vec::new();
    let mut links: Vec<String> = Vec::new();
    let mut pre = false;
    let mut quote = 0usize;
    let mut rest = html;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            push_text(&mut out, rest, pre);
            break;
        };
        push_text(&mut out, &rest[..lt], pre);
        let Some(gt) = rest[lt..].find('>') else {
            push_text(&mut out, &rest[lt..], pre);
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        match (name.as_str(), closing) {
            ("p" | "div" | "table", false) => block(&mut out, quote),
            ("p" | "div" | "table", true) => out.push_str("\n\n"),
            ("br", _) => out.push_str("  \n"),
            (h, false) if h.len() == 2 && h.starts_with('h') && h[1..].parse::<usize>().is_ok() => {
                block(&mut out, quote);
                out.push_str(&"#".repeat(h[1..].parse::<usize>().unwrap_or(2).clamp(1, 6)));
                out.push(' ');
            }
            (h, true) if h.len() == 2 && h.starts_with('h') && h[1..].parse::<usize>().is_ok() => out.push_str("\n\n"),
            ("ul", false) => {
                if lists.is_empty() {
                    block(&mut out, quote);
                }
                lists.push((false, 0));
            }
            ("ol", false) => {
                if lists.is_empty() {
                    block(&mut out, quote);
                }
                lists.push((true, 0));
            }
            ("ul" | "ol", true) => {
                lists.pop();
                if lists.is_empty() {
                    out.push_str("\n\n");
                }
            }
            ("li", false) => {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                let depth = lists.len().saturating_sub(1);
                out.push_str(&"  ".repeat(depth));
                match lists.last_mut() {
                    Some((true, n)) => {
                        *n += 1;
                        out.push_str(&format!("{n}. "));
                    }
                    _ => out.push_str("- "),
                }
            }
            ("strong" | "b", _) => out.push_str("**"),
            ("em" | "i", _) => out.push('*'),
            ("code", _) if !pre => out.push('`'),
            ("pre", false) => {
                block(&mut out, quote);
                out.push_str("```\n");
                pre = true;
            }
            ("pre", true) => {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("```\n\n");
                pre = false;
            }
            ("a", false) => {
                links.push(attr(tag, "href").unwrap_or_default());
                out.push('[');
            }
            ("a", true) => {
                let href = links.pop().unwrap_or_default();
                out.push_str(&format!("]({href})"));
            }
            ("blockquote", false) => {
                quote += 1;
                block(&mut out, quote);
            }
            ("blockquote", true) => {
                quote = quote.saturating_sub(1);
                out.push_str("\n\n");
            }
            ("tr", true) => out.push('\n'),
            ("td" | "th", true) => out.push_str(" · "),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// A new block: an empty line before it (none first), and `> ` for each quote it is in.
fn block(out: &mut String, quote: usize) {
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
    }
    for _ in 0..quote {
        out.push_str("> ");
    }
}

/// Text between tags: entities read, and outside `<pre>` its white space as one space.
fn push_text(out: &mut String, s: &str, pre: bool) {
    let s = entities(s);
    if pre {
        out.push_str(&s);
        return;
    }
    let mut last_space = out.ends_with(' ') || out.ends_with('\n') || out.is_empty();
    for c in s.chars() {
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(c);
            last_space = false;
        }
    }
}

fn entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// An attribute's value in a tag: `href="…"`.
fn attr(tag: &str, name: &str) -> Option<String> {
    let at = tag.find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let end = rest[1..].find(quote)?;
        Some(entities(&rest[1..1 + end]))
    } else {
        Some(rest.split_whitespace().next().unwrap_or("").to_string())
    }
}
