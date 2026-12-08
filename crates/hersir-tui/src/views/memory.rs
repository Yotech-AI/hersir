//! Memory (GA-415): Hersir's notes, as the window's Memory page (`src/pages/MemoryPage.tsx`) has them: every note in
//! its folder, a note as Markdown with its links, the search, Recently changed; a new note, editing one in your editor,
//! moving one, and Memory on or off for every agent (`src/components/MemorySetting.tsx`).
//!
//! - **The notes** (`memory_notes`), a group per folder (bold, with its count), each note's title and when it changed;
//!   Enter reads the selected one. Esc goes back (from a note to where it was opened, to the notes when Memory opened
//!   on it, then out of Memory).
//! - **A note:** its path, who saved it last and when, its properties (the frontmatter) as `name  value`, its text as
//!   Markdown, then its links: what it links to (`[[…]]`, found as the window finds them: by title, a path picking
//!   between notes of one title, its own folder first) and the notes that link to it. Enter selects a link (the first in
//!   sight), ↑ ↓ the next, Enter follows it; a link to no note yet makes that note.
//! - **The search** (`/`, typed on the bottom line): `memory_search` as you type, the window's words, "phrases",
//!   `path:` and `tag:`; each note found with the line that matched. Enter keeps the results; Esc stops.
//! - **Recently changed** (`r`, `memory_recent`): who wrote each note last, in a run on which card, and when.
//! - **New** (`n`, `>memory add`): its path on the bottom line, then your editor with the window's template; saving it
//!   makes the note (`memory_create`). **Edit** (`e`): the note in your editor, saved as a new version (`save_doc`, as
//!   the window's note editor; a note saved meanwhile by someone else is refused with Hersir's sentence). **Move** (`m`):
//!   a new path (`memory_move`). **Memory on or off** (`M`): for every agent (`set_memory_enabled`); off shows in the
//!   header.
use super::{Act, Ctx, Reply, Route, View, ViewInfo, Write};
use crate::cmdline::Preview;
use crate::commands::{Arg, Command};
use crate::finder::Item;
use crate::form::{Ask, Form, Question};
use crate::keys::{KeyHelp, Move, help, is, movement};
use crate::live::Changed;
use crate::markdown;
use crate::parts::{self, Listed, row};
use crate::source::Source;
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use gizai_core::memory::{Change, Hit, Note, Saved};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub const INFO: ViewInfo = ViewInfo { name: "memory", title: "Memory", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The note above, below; in a note: scroll, or the link above, below"),
    help("Enter", "Read the selected note; in a note: select a link, follow it"),
    help("/", "Search the notes: words, \"phrases\", path: and tag:"),
    help("r", "Recently changed: who wrote each note last"),
    help("n", "A new note: its path, then your editor"),
    help("e", "Edit the note in your editor"),
    help("m", "Move the note: a new path"),
    help("M", "Memory on or off, for every agent"),
    help("PgUp PgDn  Space", "A page up or down"),
    help("g G  Home End", "Top, bottom"),
    help("Esc", "Back: the link, the note, then out of Memory"),
];

pub const COMMANDS: &[Command] = &[
    Command {
        words: "memory",
        arg: Some(&NOTE),
        what: "Memory: its notes; with a note, read it (e edits it)",
        run: |call, _| Reply::Act(Act { view: "memory", card: None, command: "read", arg: call.arg.clone() }),
    },
    Command {
        words: "memory add",
        arg: None,
        what: "A new note: its path, then your editor",
        run: |_, _| Reply::Act(Act { view: "memory", card: None, command: "add", arg: None }),
    },
];

/// A note, by its path and title.
const NOTE: Arg = Arg { name: "note", title: "Note", items: |ctx, _| found(ctx), preview: Preview::None, free: false };

/// A found note's id starts with this.
const PREFIX: &str = "note:";

/// Every note as a row to pick or to find (`/`): its id is `note:<id>`, matched by its path (its folders and title).
pub fn found(ctx: &Ctx) -> Vec<Item> {
    let mut notes: Vec<Note> = ask(ctx.source, "memory_notes", json!({ "text": false })).unwrap_or_default();
    notes.sort_by_key(|n| n.path.to_lowercase());
    notes.into_iter().map(|n| Item::new(format!("{PREFIX}{}", n.id), n.path.clone(), n.path, " · Memory")).collect()
}

fn ask<T: DeserializeOwned>(source: &dyn Source, cmd: &str, args: Value) -> Result<T, String> {
    let v = source.call(cmd, args).map_err(|e| e.0)?;
    serde_json::from_value(v).map_err(|e| format!("Hersir's answer to {cmd} didn't fit: {e}"))
}

/// The note's title: its path after the last `/`.
fn title_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(_, t)| t).unwrap_or(path)
}

/// The note's folder: its path before the last `/`.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(f, _)| f).unwrap_or("")
}

/// What the window refuses in a title (`titleProblem`, src/lib/memory.ts).
const BAD: &[char] = &['*', '"', '\\', '<', '>', ':', '|', '?', '#', '^', '[', ']'];

/// Why a path can't be a note's, in the window's words; None when it can.
fn path_problem(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return Some("Give the note a path: its folder and title, like Lessons/Warehouse CSV.".into());
    }
    if folder_of(path).trim().is_empty() || title_of(path).trim().is_empty() {
        return Some("A note's path is its folder and title, like Lessons/Warehouse CSV.".into());
    }
    let title = title_of(path);
    if let Some(c) = title.chars().find(|c| BAD.contains(c)) {
        return Some(format!("A title can't have {c} in it."));
    }
    None
}

/// The window's template for a new note (`noteTemplate("note", …)`): its properties and its title.
fn template(path: &str) -> String {
    let today = today();
    format!("---\ntype: note\ntags: []\nupdated: {today}\n---\n# {}\n\n", title_of(path).trim())
}

/// Today as YYYY-MM-DD (UTC).
fn today() -> String {
    let days = crate::demo::now_ms().div_euclid(86_400_000);
    // the civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// A `[[link]]` in a note's text: the note it names (folder parts allowed), and how it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    target: String,
    heading: Option<String>,
}

/// The wikilinks in a text, as the window reads them (`wikilinks`, src/lib/memory.ts): `[[Note]]`, `[[Folder/Note|text]]`,
/// `[[Note#Heading]]`, `![[Note]]`; a link to a heading of the same note is left out. Each target once.
fn links(body: &str) -> Vec<Link> {
    let mut out: Vec<Link> = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(close) = after.find("]]") else { break };
        let inner = &after[..close];
        if inner.contains('\n') || inner.contains("[[") {
            rest = after;
            continue;
        }
        rest = &after[close + 2..];
        let link = inner.split('|').next().unwrap_or("");
        let (note, heading) = match link.split_once('#') {
            Some((n, h)) => (n, Some(h.trim().to_string())),
            None => (link, None),
        };
        let mut target = note.trim();
        target = target.strip_suffix(".md").unwrap_or(target);
        let target = target.trim().trim_matches('/').to_string();
        if !target.is_empty() && !out.iter().any(|l| l.target.eq_ignore_ascii_case(&target)) {
            out.push(Link { target, heading });
        }
    }
    out
}

/// Which note a link finds, as the window finds it (`resolveIn`): by title, case ignored; a path, or the end of one,
/// picks between notes with the same title; of several, the one in `folder` (the linking note's), else the shortest path.
fn resolve<'a>(notes: &'a [Note], target: &str, folder: &str) -> Option<&'a Note> {
    let t = target.trim().trim_matches('/').to_lowercase();
    let t = t.strip_suffix(".md").unwrap_or(&t).to_string();
    if t.is_empty() {
        return None;
    }
    let found: Vec<&Note> = notes
        .iter()
        .filter(|n| {
            let p = n.path.to_lowercase();
            if t.contains('/') { p == t || p.ends_with(&format!("/{t}")) } else { title_of(&p) == t }
        })
        .collect();
    let f = folder.to_lowercase();
    found.into_iter().min_by(|a, b| {
        let fa = folder_of(&a.path).to_lowercase() != f;
        let fb = folder_of(&b.path).to_lowercase() != f;
        fa.cmp(&fb).then(a.path.len().cmp(&b.path.len())).then(a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    })
}

/// Where a new note for a link that finds none goes (`newNotePath`): the link's path when it names a folder, else the
/// linking note's folder.
fn new_path(target: &str, from_folder: &str) -> String {
    let t = target.trim().trim_matches('/');
    if t.contains('/') {
        t.to_string()
    } else {
        format!("{}/{t}", if from_folder.is_empty() { "Lessons" } else { from_folder })
    }
}

/// A note's properties (its frontmatter, `---` lines at its start) as names and values, and its text after them.
fn frontmatter(body: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = body.strip_prefix("---\n").or_else(|| body.strip_prefix("---\r\n")) else { return (Vec::new(), body) };
    let mut end = None;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            end = Some(at + line.len());
            break;
        }
        at += line.len();
    }
    let Some(end) = end else { return (Vec::new(), body) };
    let mut props: Vec<(String, String)> = Vec::new();
    for line in rest[..at].lines() {
        let item = line.trim_start().strip_prefix("- ");
        match (item, line.split_once(':')) {
            (Some(v), _) if line.starts_with(' ') || line.starts_with('-') => {
                if let Some((_, value)) = props.last_mut() {
                    if !value.is_empty() {
                        value.push_str(", ");
                    }
                    value.push_str(v.trim().trim_matches('"'));
                }
            }
            (_, Some((k, v))) => {
                let v = v.trim().trim_start_matches('[').trim_end_matches(']').trim();
                let v = v.split(',').map(|s| s.trim().trim_matches('"')).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
                props.push((k.trim().to_string(), v));
            }
            _ => {}
        }
    }
    let text = rest[end..].trim_start_matches(['\n', '\r']);
    (props, text)
}

/// What a selected row is: a note, or a link that finds no note yet (a new note's path).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Note(String),
    Missing(String),
}

/// What the view shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    /// Every note, a group per folder.
    List,
    /// One note, by its id.
    Note(String),
    /// Recently changed.
    Recent,
    /// The search: what was searched.
    Search(String),
}

/// A place to come back to with Esc.
#[derive(Debug, Clone)]
struct Place {
    mode: Mode,
    sel: Option<usize>,
    top: usize,
}

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Memory {
        notes: Ok(Vec::new()),
        on: None,
        mode: Mode::List,
        back: Vec::new(),
        sel: Some(0),
        top: 0,
        page: 1,
        recent: Ok(Vec::new()),
        hits: Ok(Vec::new()),
        typing: None,
        said: None,
        listed: Listed::default(),
        targets: Vec::new(),
        built: None,
        body: Rect::default(),
    };
    v.load(ctx);
    if let Some(id) = route.id.as_deref().and_then(|i| i.strip_prefix(PREFIX)) {
        v.mode = Mode::Note(id.to_string());
        v.sel = None;
    }
    Box::new(v)
}

pub struct Memory {
    /// Every note, with its text (`memory_notes` with text, as the window's page reads them).
    notes: Result<Vec<Note>, String>,
    /// Memory is on for every agent (`memory_enabled`); None: unknown.
    on: Option<bool>,
    mode: Mode,
    /// Where Esc goes back to.
    back: Vec<Place>,
    /// The selected item (a note in a list, a link in a note); None in a note: scrolling.
    sel: Option<usize>,
    top: usize,
    page: usize,
    recent: Result<Vec<Change>, String>,
    hits: Result<Vec<Hit>, String>,
    /// The search being typed on the bottom line.
    typing: Option<String>,
    /// What Hersir answered to the last change made here (`true`: it went well), until the next key.
    said: Option<(bool, String)>,
    listed: Listed,
    targets: Vec<Target>,
    /// What `listed` was made for: the width and what it shows.
    built: Option<(u16, Mode)>,
    body: Rect,
}

impl Memory {
    fn load(&mut self, ctx: &Ctx) {
        self.notes = ask::<Vec<Note>>(ctx.source, "memory_notes", json!({ "text": true })).map(|mut n| {
            n.sort_by_key(|x| x.path.to_lowercase());
            n
        });
        self.on = ask::<bool>(ctx.source, "memory_enabled", json!({})).ok();
        self.built = None;
    }

    fn load_recent(&mut self, ctx: &Ctx) {
        self.recent = ask(ctx.source, "memory_recent", json!({ "limit": 60 }));
        self.built = None;
    }

    fn search(&mut self, query: &str, ctx: &Ctx) {
        self.hits = if query.trim().is_empty() { Ok(Vec::new()) } else { ask(ctx.source, "memory_search", json!({ "query": query.trim(), "limit": 40 })) };
        self.built = None;
    }

    fn notes(&self) -> &[Note] {
        self.notes.as_deref().unwrap_or(&[])
    }

    fn note(&self, id: &str) -> Option<&Note> {
        self.notes().iter().find(|n| n.id == id)
    }

    /// The note in view, or the one selected in a list.
    fn current(&self) -> Option<&Note> {
        match &self.mode {
            Mode::Note(id) => self.note(id),
            _ => match self.sel.and_then(|i| self.targets.get(i)) {
                Some(Target::Note(id)) => self.note(id),
                _ => None,
            },
        }
    }

    /// Goes to `mode`, keeping where it was for Esc.
    fn go(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.back.push(Place { mode: std::mem::replace(&mut self.mode, mode), sel: self.sel, top: self.top });
        self.sel = if matches!(self.mode, Mode::Note(_)) { None } else { Some(0) };
        self.top = 0;
        self.built = None;
    }

    fn read(&mut self, id: &str) {
        self.go(Mode::Note(id.to_string()));
    }

    /// Esc: back to where it was; false at the first place (out of Memory).
    fn pop(&mut self) -> bool {
        match self.back.pop() {
            Some(p) => {
                self.mode = p.mode;
                self.sel = p.sel;
                self.top = p.top;
                self.built = None;
                true
            }
            None if self.mode != Mode::List => {
                self.mode = Mode::List;
                self.sel = Some(0);
                self.top = 0;
                self.built = None;
                true
            }
            None => false,
        }
    }

    /// `n`, `>memory add`, a link to no note: asks the path (starting with `path`), then your editor with the template;
    /// saving makes the note and shows it.
    fn add(&self, path: String) -> Reply {
        let taken: Vec<String> = self.notes().iter().map(|n| n.path.to_lowercase()).collect();
        let q = Question::new("path", "Path", move |_, _| Ask::Text { default: path.clone(), need: Some("Give the note a path: its folder and title."), editor: false });
        let then = move |a: &crate::form::Answers, _: &Ctx| -> Result<Reply, String> {
            let path = a.text("path").trim().trim_matches('/').to_string();
            if let Some(why) = path_problem(&path) {
                return Err(why);
            }
            if taken.contains(&path.to_lowercase()) {
                return Err(format!("{path} exists already."));
            }
            let at = path.clone();
            Ok(Reply::Write(Write {
                text: template(&path),
                then: Box::new(move |saved, ctx| {
                    if saved.trim().is_empty() {
                        return Reply::Say("An empty note makes nothing.".into());
                    }
                    match ask::<Saved>(ctx.source, "memory_create", json!({ "path": at, "bodyMd": saved })) {
                        Ok(s) => Reply::All(vec![
                            Reply::Wrote(&["docs"]),
                            Reply::Act(Act { view: "memory", card: None, command: "read", arg: Some(format!("{PREFIX}{}", s.id)) }),
                        ]),
                        Err(why) => Reply::Say(why),
                    }
                }),
            }))
        };
        Reply::Form(Box::new(Form::new("New note", vec![q], "Make the note", "Enter makes the note in your editor · Esc makes nothing", Box::new(then))))
    }

    /// `e`: the note in your editor; saving it saves a new version, as the window's editor does (`save_doc`).
    fn edit(&self, note: &Note) -> Reply {
        let (id, body, version) = (note.id.clone(), note.body_md.clone(), note.current_version);
        let before = body.clone();
        Reply::Write(Write {
            text: body,
            then: Box::new(move |saved, ctx| {
                if saved == before {
                    return Reply::Done;
                }
                match ctx.source.call("save_doc", json!({ "id": id, "bodyMd": saved, "baseVersion": version })) {
                    Ok(_) => Reply::Wrote(&["docs"]),
                    Err(e) => Reply::Say(e.0),
                }
            }),
        })
    }

    /// `m`: a new path for the note (`memory_move`).
    fn mv(&self, note: &Note) -> Reply {
        let (id, now) = (note.id.clone(), note.path.clone());
        let q = Question::new("path", "Path", move |_, _| Ask::Text { default: now.clone(), need: Some("Give the note a path: its folder and title."), editor: false });
        let then = move |a: &crate::form::Answers, ctx: &Ctx| -> Result<Reply, String> {
            let to = a.text("path").trim().trim_matches('/').to_string();
            if let Some(why) = path_problem(&to) {
                return Err(why);
            }
            ask::<Note>(ctx.source, "memory_move", json!({ "id": id, "to": to }))?;
            Ok(Reply::Wrote(&["docs"]))
        };
        Reply::Form(Box::new(Form::new("Move the note", vec![q], "Move it", "Enter moves it · Esc keeps it", Box::new(then))))
    }

    /// `M`: Memory on or off for every agent.
    fn switch(&mut self, ctx: &Ctx) -> Reply {
        let next = !self.on.unwrap_or(true);
        match ctx.source.call("set_memory_enabled", json!({ "on": next })) {
            Ok(_) => {
                self.on = Some(next);
                let s = if next {
                    "Memory is on: runs and the Chief's chat get their notes. An agent's form can turn it off."
                } else {
                    "Memory is off for every agent: no notes in runs and chat, and nothing learned is kept."
                };
                self.said = Some((true, s.into()));
                Reply::Wrote(&["settings"])
            }
            Err(e) => Reply::Say(e.0),
        }
    }

    /// The lines of what it shows, at a width, and what each item is.
    fn build(&mut self, w: u16, t: &Theme, ctx: &Ctx) {
        let w = w as usize;
        let mut l = Listed::default();
        let mut targets = Vec::new();
        let now = ctx.data.now;
        match &self.mode {
            Mode::List => match &self.notes {
                Err(e) => push_wrapped(&mut l, &format!("Couldn't load the notes: {e}"), w, t.danger()),
                Ok(notes) if notes.is_empty() => {
                    l.line(Line::from(Span::styled("No notes yet", t.strong())));
                    push_wrapped(&mut l, "Agents keep what they learn here, and the Chief its notes. n makes a note.", w, t.faint());
                }
                Ok(notes) => {
                    let mut folder: Option<&str> = None;
                    for n in notes {
                        let f = folder_of(&n.path);
                        if folder != Some(f) {
                            folder = Some(f);
                            l.gap();
                            let count = notes.iter().filter(|x| folder_of(&x.path) == f).count();
                            let name = if f.is_empty() { "Notes".to_string() } else { f.to_string() };
                            l.line(cut_line(vec![Span::styled(name, t.strong()), Span::styled(format!(" {count}"), t.faint())], w));
                        }
                        let left = vec![Span::raw("  "), Span::styled(title_of(&n.path).to_string(), t.text())];
                        l.item(row(left, vec![Span::styled(text::ago(n.updated_at, now), t.faint())], w));
                        targets.push(Target::Note(n.id.clone()));
                    }
                }
            },
            Mode::Recent => {
                push_wrapped(&mut l, "Who wrote each note last, and when: review what the agents add here.", w, t.faint());
                l.gap();
                match &self.recent {
                    Err(e) => push_wrapped(&mut l, &format!("Couldn't load them: {e}"), w, t.danger()),
                    Ok(list) if list.is_empty() => l.line(Line::from(Span::styled("Nothing changed yet.", t.faint()))),
                    Ok(list) => {
                        for c in list.iter().take(30) {
                            let left = vec![Span::styled(title_of(&c.note.path).to_string(), t.text()), Span::styled(format!("  {}", folder_of(&c.note.path)), t.faint())];
                            l.item(row(left, vec![Span::styled(format!("{} · v{}", text::ago(c.at, now), c.version), t.faint())], w));
                            let who = if c.author_id.as_deref() == Some(ctx.data.you_id.as_str()) && !ctx.data.you_id.is_empty() {
                                "You".to_string()
                            } else {
                                c.author_name.clone().unwrap_or_else(|| "Someone".into())
                            };
                            let mut by = format!("  {who}");
                            if c.run_id.is_some() {
                                by.push_str(" in a run");
                                if let Some(card) = &c.task_identifier {
                                    by.push_str(&format!(" on {card}"));
                                }
                            }
                            l.line(cut_line(vec![Span::styled(by, t.dim())], w));
                            targets.push(Target::Note(c.note.id.clone()));
                        }
                    }
                }
            }
            Mode::Search(q) => {
                let q = self.typing.clone().unwrap_or_else(|| q.clone());
                match &self.hits {
                    Err(e) => push_wrapped(&mut l, &format!("Couldn't search: {e}"), w, t.danger()),
                    Ok(_) if q.trim().is_empty() => push_wrapped(&mut l, "Type to search: words, \"phrases\", path: and tag:.", w, t.faint()),
                    Ok(hits) if hits.is_empty() => l.line(Line::from(Span::styled("No note matches.", t.faint()))),
                    Ok(hits) => {
                        for h in hits {
                            let left = vec![Span::styled(title_of(&h.note.path).to_string(), t.text()), Span::styled(format!("  {}", folder_of(&h.note.path)), t.faint())];
                            l.item(row(left, vec![Span::styled(text::ago(h.note.updated_at, now), t.faint())], w));
                            if !h.snippet.trim().is_empty() {
                                l.line(cut_line(vec![Span::raw("  "), Span::styled(h.snippet.trim().to_string(), t.dim())], w));
                            }
                            targets.push(Target::Note(h.note.id.clone()));
                        }
                    }
                }
            }
            Mode::Note(id) => self.build_note(id.clone(), w, t, now, &mut l, &mut targets),
        }
        self.listed = l;
        self.targets = targets;
        self.built = Some((w as u16, self.mode.clone()));
        if let Some(s) = self.sel {
            self.sel = if self.targets.is_empty() { if matches!(self.mode, Mode::Note(_)) { None } else { Some(0) } } else { Some(s.min(self.targets.len() - 1)) };
        }
    }

    fn build_note(&self, id: String, w: usize, t: &Theme, now: i64, l: &mut Listed, targets: &mut Vec<Target>) {
        let Some(note) = self.note(&id) else {
            match &self.notes {
                Err(e) => push_wrapped(l, &format!("Couldn't load the note: {e}"), w, t.danger()),
                Ok(_) => push_wrapped(l, "This note isn't there any more: it was moved or removed.", w, t.faint()),
            }
            return;
        };
        let mut info = format!("Updated {}", text::ago(note.updated_at, now));
        if let Some(by) = &note.updated_by {
            info.push_str(&format!(" by {by}"));
        }
        info.push_str(&format!(" · version {}", note.current_version));
        push_wrapped(l, &info, w, t.faint());
        let (props, body) = frontmatter(&note.body_md);
        let props: Vec<_> = props.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        if !props.is_empty() {
            l.gap();
            for (k, v) in props {
                let pad = vec![Span::raw(" ".repeat(14.min(w / 2)))];
                let first = vec![Span::styled(text::pad(&text::cut(&k, 13), 14.min(w / 2)), t.faint())];
                for line in wrap(&[Span::styled(v, t.text())], w, &first, &pad) {
                    l.line(line);
                }
            }
        }
        l.gap();
        if body.trim().is_empty() {
            l.line(Line::from(Span::styled("This note is empty.", t.faint())));
        } else {
            for line in markdown::render(body, w, 0, t) {
                l.line(line);
            }
        }
        let notes = self.notes();
        let folder = folder_of(&note.path);
        let out = links(&note.body_md);
        if !out.is_empty() {
            l.gap();
            l.line(cut_line(vec![Span::styled("Links", t.strong()), Span::styled(format!(" {}", out.len()), t.faint())], w));
            for link in out {
                let heading = link.heading.as_ref().map(|h| format!(" # {h}")).unwrap_or_default();
                match resolve(notes, &link.target, folder) {
                    Some(n) => {
                        l.item(row(vec![Span::raw("  "), Span::styled(format!("{}{heading}", title_of(&n.path)), t.link())], vec![Span::styled(folder_of(&n.path).to_string(), t.faint())], w));
                        targets.push(Target::Note(n.id.clone()));
                    }
                    None => {
                        let path = new_path(&link.target, folder);
                        l.item(row(vec![Span::raw("  "), Span::styled(format!("{}{heading}", link.target), t.text())], vec![Span::styled("No note yet".to_string(), t.faint())], w));
                        targets.push(Target::Missing(path));
                    }
                }
            }
        }
        // the notes whose links find this one (the window's Backlinks)
        let from: Vec<&Note> = notes
            .iter()
            .filter(|n| n.id != note.id && links(&n.body_md).iter().any(|k| resolve(notes, &k.target, folder_of(&n.path)).is_some_and(|r| r.id == note.id)))
            .collect();
        if !from.is_empty() {
            l.gap();
            l.line(cut_line(vec![Span::styled("Linked from", t.strong()), Span::styled(format!(" {}", from.len()), t.faint())], w));
            for n in from {
                l.item(row(vec![Span::raw("  "), Span::styled(title_of(&n.path).to_string(), t.link())], vec![Span::styled(folder_of(&n.path).to_string(), t.faint())], w));
                targets.push(Target::Note(n.id.clone()));
            }
        }
    }

    /// Enter on a target: a note opens, a link to no note makes it.
    fn follow(&mut self, target: Target) -> Reply {
        match target {
            Target::Note(id) => {
                self.read(&id);
                Reply::Done
            }
            Target::Missing(path) => self.add(path),
        }
    }

    /// What the bottom line says the keys do now.
    fn hint(&self) -> String {
        if self.typing.is_some() {
            return String::new();
        }
        match &self.mode {
            Mode::Note(_) if self.sel.is_some() => "Enter follow the link · Esc scroll again · e edit · m move".into(),
            Mode::Note(_) if self.targets.is_empty() => "e edit · m move · n new note · Esc back".into(),
            Mode::Note(_) => "Enter a link · e edit · m move · n new note · Esc back".into(),
            Mode::List => "Enter read · / search · r recently changed · n new note".into(),
            _ => "Enter read · e edit · m move · Esc back".into(),
        }
    }

    /// A key in a note: scrolling, or the links once one is selected.
    fn note_key(&mut self, k: KeyEvent) -> Reply {
        let n = self.targets.len();
        if let Some(s) = self.sel {
            match movement(&k) {
                Some(Move::Up) => self.sel = Some(s.saturating_sub(1)),
                Some(Move::Down) => self.sel = Some((s + 1).min(n.saturating_sub(1))),
                Some(Move::Top) => self.sel = Some(0),
                Some(Move::Bottom) => self.sel = Some(n.saturating_sub(1)),
                _ => return Reply::Ignored,
            }
            return Reply::Done;
        }
        let max = self.listed.lines.len().saturating_sub(self.page);
        self.top = match movement(&k) {
            Some(Move::Up) => self.top.saturating_sub(1),
            Some(Move::Down) => (self.top + 1).min(max),
            Some(Move::PageUp) => self.top.saturating_sub(self.page),
            Some(Move::PageDown) => (self.top + self.page).min(max),
            Some(Move::Top) => 0,
            Some(Move::Bottom) => max,
            _ if k.code == KeyCode::Char(' ') => (self.top + self.page).min(max),
            _ => return Reply::Ignored,
        };
        Reply::Done
    }

    /// Enter in a note: the first link in sight (else the first), then following it.
    fn note_enter(&mut self) -> Reply {
        if let Some(s) = self.sel {
            return match self.targets.get(s).cloned() {
                Some(t) => self.follow(t),
                None => Reply::Done,
            };
        }
        if self.targets.is_empty() {
            return Reply::Done;
        }
        let rows = self.page;
        let in_sight = self.listed.items.iter().position(|&line| line >= self.top && line < self.top + rows);
        self.sel = Some(in_sight.unwrap_or(0));
        Reply::Done
    }

    fn typing_key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        let Some(q) = self.typing.as_mut() else { return Reply::Ignored };
        match k.code {
            KeyCode::Esc => {
                self.typing = None;
                if matches!(self.mode, Mode::Search(_)) {
                    self.pop();
                }
            }
            KeyCode::Enter => {
                let q = q.clone();
                self.typing = None;
                if q.trim().is_empty() {
                    self.pop();
                } else {
                    self.mode = Mode::Search(q);
                    self.sel = Some(0);
                }
            }
            KeyCode::Backspace => {
                q.pop();
                let q = q.clone();
                self.search(&q, ctx);
                self.sel = Some(0);
                self.top = 0;
            }
            KeyCode::Char(c) if !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
                q.push(c);
                let q = q.clone();
                self.search(&q, ctx);
                self.sel = Some(0);
                self.top = 0;
            }
            _ => {}
        }
        self.built = None;
        Reply::Done
    }
}

fn push_wrapped(l: &mut Listed, s: &str, w: usize, style: ratatui::style::Style) {
    for line in wrap(&[Span::styled(s.to_string(), style)], w, &[], &[]) {
        l.line(line);
    }
}

impl View for Memory {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn typing(&self) -> bool {
        self.typing.is_some()
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("memory_notes") || changed.read("memory_enabled") {
            self.load(ctx);
        }
        if matches!(self.mode, Mode::Recent) && changed.read("memory_recent") {
            self.load_recent(ctx);
        }
        if let Mode::Search(q) = &self.mode
            && changed.read("memory_search")
        {
            let q = self.typing.clone().unwrap_or_else(|| q.clone());
            self.search(&q, ctx);
        }
    }

    fn command(&mut self, name: &str, arg: Option<&str>, _ctx: &Ctx) -> Reply {
        match name {
            "read" => {
                match arg.map(|a| a.strip_prefix(PREFIX).unwrap_or(a)) {
                    Some(id) => self.read(id),
                    None => {
                        self.back.clear();
                        self.mode = Mode::List;
                        self.sel = Some(0);
                        self.top = 0;
                        self.built = None;
                    }
                }
                Reply::Done
            }
            "add" => {
                let folder = self.current().map(|n| folder_of(&n.path).to_string()).filter(|f| !f.is_empty()).unwrap_or_else(|| "Chief".into());
                self.add(format!("{folder}/"))
            }
            _ => Reply::Ignored,
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if self.typing.is_some() {
            return self.typing_key(k, ctx);
        }
        self.said = None;
        if k.code == KeyCode::Esc {
            if matches!(self.mode, Mode::Note(_)) && self.sel.is_some() {
                self.sel = None;
                return Reply::Done;
            }
            return if self.pop() { Reply::Done } else { Reply::Back };
        }
        if is(&k, '/') {
            let q = match &self.mode {
                Mode::Search(q) => q.clone(),
                _ => {
                    self.go(Mode::Search(String::new()));
                    self.hits = Ok(Vec::new());
                    String::new()
                }
            };
            self.typing = Some(q);
            self.built = None;
            return Reply::Done;
        }
        if is(&k, 'r') {
            self.load_recent(ctx);
            self.go(Mode::Recent);
            return Reply::Done;
        }
        if is(&k, 'n') {
            return self.command("add", None, ctx);
        }
        if is(&k, 'M') {
            return self.switch(ctx);
        }
        if is(&k, 'e') || is(&k, 'm') {
            let Some(note) = self.current().cloned() else { return Reply::Say("Select a note first.".into()) };
            return if is(&k, 'e') { self.edit(&note) } else { self.mv(&note) };
        }
        if matches!(self.mode, Mode::Note(_)) {
            if k.code == KeyCode::Enter {
                return self.note_enter();
            }
            return self.note_key(k);
        }
        let last = self.targets.len().saturating_sub(1);
        let s = self.sel.unwrap_or(0);
        if k.code == KeyCode::Enter {
            return match self.targets.get(s).cloned() {
                Some(t) => self.follow(t),
                None => Reply::Done,
            };
        }
        self.sel = Some(match movement(&k) {
            Some(Move::Up) => s.saturating_sub(1),
            Some(Move::Down) => (s + 1).min(last),
            Some(Move::PageUp) => s.saturating_sub(self.page),
            Some(Move::PageDown) => (s + self.page).min(last),
            Some(Move::Top) => 0,
            Some(Move::Bottom) => last,
            _ => return Reply::Ignored,
        });
        Reply::Done
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        let in_note = matches!(self.mode, Mode::Note(_));
        match m.kind {
            MouseEventKind::ScrollUp if in_note && self.sel.is_none() => self.top = self.top.saturating_sub(1),
            MouseEventKind::ScrollDown if in_note && self.sel.is_none() => {
                self.top = (self.top + 1).min(self.listed.lines.len().saturating_sub(self.page));
            }
            MouseEventKind::ScrollUp => self.sel = Some(self.sel.unwrap_or(0).saturating_sub(1)),
            MouseEventKind::ScrollDown => self.sel = Some((self.sel.unwrap_or(0) + 1).min(self.targets.len().saturating_sub(1))),
            MouseEventKind::Down(MouseButton::Left) => match self.listed.item_at(self.body, self.top, m.row) {
                Some(i) if self.sel == Some(i) => {
                    return match self.targets.get(i).cloned() {
                        Some(t) => self.follow(t),
                        None => Reply::Done,
                    };
                }
                Some(i) => self.sel = Some(i),
                None => return Reply::Ignored,
            },
            _ => return Reply::Ignored,
        }
        Reply::Done
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 8 || area.height < 2 {
            return;
        }
        let t = ctx.theme;
        let w = area.width.saturating_sub(2);
        if self.built.as_ref().is_none_or(|(bw, m)| *bw != w || *m != self.mode) {
            self.build(w, t, ctx);
        }
        // under the header: what Hersir answered; at the bottom: the search being typed, or what the keys do
        let said: Vec<Line<'static>> = match &self.said {
            Some((ok, s)) => wrap(&[Span::styled(s.clone(), if *ok { t.success() } else { t.danger() })], area.width.saturating_sub(2) as usize, &[], &[]),
            None => Vec::new(),
        };
        let said_h = (said.len() as u16).min(area.height.saturating_sub(2));
        let hint = self.hint();
        let foot = (self.typing.is_some() || !hint.is_empty()) && area.height >= 4;
        let body = Rect { x: area.x, y: area.y + 1 + said_h, width: area.width, height: area.height.saturating_sub(1 + said_h + foot as u16) };
        for (i, line) in said.iter().take(said_h as usize).enumerate() {
            f.buffer_mut().set_line(area.x + 1, area.y + 1 + i as u16, line, area.width.saturating_sub(2));
        }
        self.page = body.height.max(1) as usize;
        self.body = body;
        let selected = self.sel.unwrap_or(usize::MAX);
        self.listed.draw(f, body, selected, &mut self.top, ctx);
        // the header: Memory, what it shows; Memory off; where it is scrolled to
        let title = if ctx.focused { t.focus() } else { t.strong() };
        let what = match &self.mode {
            Mode::List => None,
            Mode::Note(id) => Some(self.note(id).map(|n| n.path.clone()).unwrap_or_else(|| "A note".into())),
            Mode::Recent => Some("Recently changed".into()),
            Mode::Search(q) if self.typing.is_none() && !q.trim().is_empty() => Some(format!("Search: {}", q.trim())),
            Mode::Search(_) => Some("Search".into()),
        };
        let mut left = vec![Span::raw(" "), Span::styled("Memory", title)];
        match &what {
            Some(s) => left.push(Span::styled(format!(" · {s}"), t.text())),
            None => {
                if let Ok(n) = &self.notes {
                    left.push(Span::styled(format!(" {}", n.len()), t.faint()));
                }
            }
        }
        let place = parts::place(self.top, body.height as usize, self.listed.lines.len());
        let mut right = Vec::new();
        if self.on == Some(false) {
            right.push(Span::styled("Memory off", t.warning()));
            if !place.is_empty() {
                right.push(Span::raw("  "));
            }
        }
        right.push(Span::styled(place, t.faint()));
        right.push(Span::raw(" "));
        f.buffer_mut().set_line(area.x, area.y, &row(left, right, area.width as usize), area.width);
        if foot {
            let y = area.y + area.height - 1;
            let line = match &self.typing {
                Some(q) => {
                    let spans = vec![Span::raw(" "), Span::styled("/", t.dim()), Span::styled(q.clone(), t.text())];
                    let x = area.x + text::spans_width(&spans) as u16;
                    if x < area.x + area.width {
                        f.set_cursor_position((x, y));
                    }
                    cut_line(spans, area.width as usize)
                }
                None => cut_line(vec![Span::raw(" "), Span::styled(hint, t.faint())], area.width as usize),
            };
            f.buffer_mut().set_line(area.x, y, &line, area.width);
        }
    }
}

