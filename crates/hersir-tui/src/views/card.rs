//! A card: its title, its properties (column, assignee, priority, labels, builds on and needed by, a hold and its reason,
//! its pull request), its description and acceptance criteria as Markdown, its comments (newest last), its runs and its
//! files. It scrolls; `/` finds a word in it. Enter selects one of its runs (the first in sight, else the newest), ↑ ↓
//! move between them, and Enter opens the selected run's log.
use super::{About, Act, Ask, Ctx, Reply, Route, View, ViewInfo};
use crate::actions::{self, Do};
use crate::cmdline::Preview;
use crate::commands::{Arg, CARD, Call, Command};
use crate::handoff::Handoff;
use crate::keys::{KeyHelp, Move, Typed, help, is, movement, type_into};
use crate::live::Changed;
use crate::markdown;
use crate::source::Commands;
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use crate::model::priority_name;
use gizai_core::builds_on::{BuildsOn, Linked};
use gizai_core::model::{Comment, FileRow, Run, Task};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

pub const INFO: ViewInfo = ViewInfo { name: "card", title: "Card", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "Scroll a line"),
    help("PgUp PgDn  Space", "Scroll a page"),
    help("g G  Home End", "Top, bottom"),
    help("/", "Find in this card; Enter goes to it"),
    help("n", "The next one found"),
    help("Enter", "Select a run (the first in sight, else the newest); on a run: open its log"),
    help("↑ ↓  j k on a run", "The run above, below"),
    help("Esc", "Back to the board, on this card (on a run: scroll again)"),
    help("c", "Its changes"),
    help("s", "Its screenshots"),
    help("f", "Its files, its project's and its client's"),
    help("e", "Your editor in its worktree"),
    help("!", "Your shell in its worktree"),
    help("p", "Its pull request in the browser"),
    help("a", "Its actions: every one, with its key"),
    help("r", "Rename: edit the title"),
    help("d", "Edit the description in your editor"),
    help("A", "Edit the acceptance criteria in your editor"),
    help("m", "Move to another column"),
    help("K J", "Move up, down in its column"),
    help("@", "Assignee: a person or an agent"),
    help("#", "Labels"),
    help("P", "Priority"),
    help("b", "Builds on: the cards it waits for"),
    help("t", "Testing on or off"),
    help("C", "Add a comment (Tab: in your editor)"),
    help("R", "Run: start an agent on it"),
    help("S", "Stop the agent that works on it (on a run: that run)"),
    help("U", "Continue its stopped run, with a note (on a run: that run)"),
    help("H", "Clear hold"),
    help("o", "OK: take off the hold that waits for your OK"),
    help("x", "Archive a card in Done; restore an archived one"),
];

/// The card's commands: `>card` opens one; the others do what the card's key does, on the card in view (else they ask
/// which).
const COMMANDS: &[Command] = &[
    Command { words: "card", arg: Some(&CARD), what: "Open a card", run: open_card },
    Command { words: "card add", arg: None, what: "A new card: asks for each field, then makes it", run: |c, _| Reply::Form(Box::new(actions::new_card(&c.about))) },
    Command { words: "card edit", arg: Some(&CARD), what: "The card's actions, each with its key (as a)", run: edit },
    Command { words: "card title", arg: None, what: "Edit the title (as r)", run: |c, ctx| on(c, ctx, "title", None) },
    Command { words: "card description", arg: None, what: "Edit the description in your editor (as d)", run: |c, ctx| on(c, ctx, "description", None) },
    Command { words: "card criteria", arg: None, what: "Edit the acceptance criteria in your editor (as A)", run: |c, ctx| on(c, ctx, "criteria", None) },
    Command { words: "card move", arg: Some(&COLUMN), what: "Move to another column (as m)", run: |c, ctx| on(c, ctx, "move", c.arg.clone()) },
    Command { words: "card up", arg: None, what: "Move up in its column (as K)", run: |c, ctx| on(c, ctx, "up", None) },
    Command { words: "card down", arg: None, what: "Move down in its column (as J)", run: |c, ctx| on(c, ctx, "down", None) },
    Command { words: "card assign", arg: Some(&WHO), what: "The assignee: a person or an agent (as @)", run: |c, ctx| on(c, ctx, "assign", c.arg.clone()) },
    Command { words: "card label", arg: None, what: "Take or leave labels (as #)", run: |c, ctx| on(c, ctx, "label", None) },
    Command { words: "card priority", arg: None, what: "The priority (as P)", run: |c, ctx| on(c, ctx, "priority", None) },
    Command { words: "card builds-on", arg: None, what: "The cards it builds on (as b)", run: |c, ctx| on(c, ctx, "builds-on", None) },
    Command { words: "card testing", arg: None, what: "Testing on or off (as t)", run: |c, ctx| on(c, ctx, "testing", None) },
    Command { words: "card comment", arg: None, what: "Add a comment (as C)", run: |c, ctx| on(c, ctx, "comment", None) },
    Command { words: "card run", arg: Some(&AGENT), what: "Run: start an agent on it (as R)", run: |c, ctx| on(c, ctx, "run", c.arg.clone()) },
    Command { words: "card stop", arg: None, what: "Stop the agent that works on it (as S)", run: |c, ctx| on(c, ctx, "stop", None) },
    Command { words: "card continue", arg: Some(&NOTE), what: "Continue its stopped run, with a note (as U)", run: |c, ctx| on(c, ctx, "continue", Some(c.arg.clone().unwrap_or_default())) },
    Command { words: "card archive", arg: None, what: "Archive a card in Done (as x)", run: |c, ctx| on(c, ctx, "archive", None) },
    Command { words: "card archive-done", arg: None, what: "Archive every card in Done (asks first, with how many)", run: |c, ctx| actions::archive_done(ctx, &c.about) },
    Command { words: "card restore", arg: None, what: "Restore an archived card (as x on one; else the archived cards)", run: restore },
    Command { words: "card clear-hold", arg: None, what: "Clear hold (as H)", run: |c, ctx| on(c, ctx, "clear-hold", None) },
    Command { words: "card ok", arg: None, what: "OK: take off the hold that waits for your OK (as o)", run: |c, ctx| on(c, ctx, "ok", None) },
    Command { words: "changes", arg: Some(&CARD), what: "The card's changes (as c on a card)", run: |c, _| on_card(c, "changes") },
    Command { words: "screenshots", arg: Some(&CARD), what: "The card's screenshots (as s)", run: |c, _| on_card(c, "screenshots") },
    Command { words: "files", arg: Some(&CARD), what: "The card's files, its project's and its client's (as f)", run: |c, _| on_card(c, "files") },
    Command { words: "shell", arg: Some(&CARD), what: "Your shell in the card's worktree (as !)", run: |c, _| on_card(c, "shell") },
    Command { words: "pr", arg: Some(&CARD), what: "The card's pull request in the browser (as p)", run: |c, _| on_card(c, "pr") },
];

/// A column of the card's team (the board's when no card is in view).
const COLUMN: Arg = Arg { name: "column", title: "Column", items: |ctx, about| team_in_view(ctx, about).map(|t| actions::columns(&t)).unwrap_or_default(), preview: Preview::None, free: false };
/// Nobody, a person or an agent.
const WHO: Arg = Arg { name: "who", title: "Assignee", items: |ctx, about| actions::who(project_in_view(ctx, about).as_deref(), ctx), preview: Preview::None, free: false };
/// An active agent of the card's team, the suggested one first.
const AGENT: Arg = Arg { name: "agent", title: "Agent", items: |ctx, about| actions::run_agents(about.card.as_deref(), project_in_view(ctx, about).as_deref(), ctx), preview: Preview::None, free: false };
/// A note for Continue: free text.
const NOTE: Arg = Arg { name: "note", title: "Note", items: |_, _| Vec::new(), preview: Preview::None, free: true };

/// The project in view: the card's, else the board's.
fn project_in_view(ctx: &Ctx, about: &About) -> Option<String> {
    let card = about.card.as_deref().and_then(|id| ctx.data.tasks.iter().find(|t| t.id == id));
    card.and_then(|t| t.project_id.clone()).or_else(|| about.project.clone())
}

/// The team in view: the card's project's, else the board's.
fn team_in_view(ctx: &Ctx, about: &About) -> Option<crate::model::Team> {
    match project_in_view(ctx, about) {
        Some(p) => actions::team_of(Some(&p), ctx),
        None => ctx.source.get_team(about.team.as_deref()).ok(),
    }
}

/// A card action's command: on the card in view, else on the card picked with the finder.
fn on(call: &Call, ctx: &Ctx, action: &'static str, arg: Option<String>) -> Reply {
    match &call.about.card {
        Some(id) => Reply::Do(Do::new(id.clone(), action).arg(arg)),
        None => actions::pick_card(action, arg, ctx),
    }
}

/// `>card edit [id]`: the card's actions menu; the card given, else the one in view, else it asks which.
fn edit(call: &Call, _ctx: &Ctx) -> Reply {
    match call.arg.clone().or_else(|| call.about.card.clone()) {
        Some(id) => Reply::Do(Do::new(id, "menu")),
        None => Reply::Ask(Ask::new("card edit")),
    }
}

/// `>card restore`: the archived card in view, else the archived cards to pick from.
fn restore(call: &Call, ctx: &Ctx) -> Reply {
    let archived = call.about.card.as_deref().and_then(|id| ctx.source.get_task(id).ok()).filter(|t| t.archived_at.is_some());
    match archived {
        Some(t) => Reply::Do(Do::new(t.id, "restore")),
        None => actions::pick_archived(ctx),
    }
}

/// `>card [id]`: opens the card; without one, asks which.
fn open_card(call: &Call, _ctx: &Ctx) -> Reply {
    match &call.arg {
        Some(id) => Reply::Open(Route::item("card", id.clone())),
        None => Reply::Ask(Ask::new("card")),
    }
}

/// A command of the card's keys: on the card given, else the one in view, else it asks which.
fn on_card(call: &Call, words: &'static str) -> Reply {
    match call.arg.clone().or_else(|| call.about.card.clone()) {
        Some(id) => Reply::Act(Act { view: "card", card: Some(id), command: words, arg: None }),
        None => Reply::Ask(Ask::new(words)),
    }
}

/// The card's keys that open something, and the command each is: the key and the command run the same code (`act`).
const ACTS: &[(char, &str)] = &[('c', "changes"), ('s', "screenshots"), ('f', "files"), ('e', "editor"), ('!', "shell"), ('p', "pr")];

/// Why the editor and the shell don't open now.
pub const AGENT_WORKS: &str = "An agent is working on it: you can open it when the run ends.";
pub const NO_WORKTREE: &str = "This card has no worktree yet.";
pub const WORKTREE_GONE: &str = "This card's worktree was removed.";
pub const NO_PULL_REQUEST: &str = "This card has no pull request yet.";

/// The width of a property's name: "Pull request" and a space.
const LABEL: usize = 14;

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let id = route.id.clone().unwrap_or_default();
    let s = ctx.source;
    let err = |e: crate::source::SourceError| e.0;
    Box::new(Card {
        task: s.get_task(&id).map_err(err),
        builds_on: s.get_builds_on(&id).map_err(err),
        comments: s.list_comments(&id).map_err(err),
        runs: s.list_runs(&id).map(newest_first).map_err(err),
        files: s.list_files("task", &id).map_err(err),
        id,
        lines: Vec::new(),
        built_for: 0,
        top: 0,
        page: 1,
        find: String::new(),
        finding: false,
        found: None,
        run_rows: Vec::new(),
        run_sel: None,
        reveal: false,
        body: Rect::default(),
    })
}

pub struct Card {
    /// The card's id: what it shows loads again by it (`changed`).
    id: String,
    task: Result<Task, String>,
    builds_on: Result<BuildsOn, String>,
    comments: Result<Vec<Comment>, String>,
    runs: Result<Vec<Run>, String>,
    files: Result<Vec<FileRow>, String>,
    /// Its lines at the width they were made for.
    lines: Vec<Line<'static>>,
    built_for: u16,
    top: usize,
    page: usize,
    find: String,
    finding: bool,
    /// The line the search found.
    found: Option<usize>,
    /// Each run's lines in `lines`: its id, its first line and how many.
    run_rows: Vec<(String, usize, usize)>,
    /// The selected run (Enter opens it); None: the keys scroll.
    run_sel: Option<String>,
    /// The selected run comes into sight at the next draw.
    reveal: bool,
    /// Where the lines were drawn, for the mouse.
    body: Rect,
}

impl Card {
    /// The card's worktree: its latest run's (`worktreePath`); why not when an agent works on the card now (a live
    /// run), when no run made one, or when it was removed.
    fn worktree(&self, ctx: &Ctx) -> Result<std::path::PathBuf, &'static str> {
        if ctx.data.working(&self.id) {
            return Err(AGENT_WORKS);
        }
        let runs = self.runs.as_ref().map(|r| r.as_slice()).unwrap_or(&[]);
        let latest = runs.iter().filter_map(|r| r.worktree_path.as_deref()).find(|p| !p.trim().is_empty()).ok_or(NO_WORKTREE)?;
        let dir = std::path::PathBuf::from(latest);
        if dir.is_dir() { Ok(dir) } else { Err(WORKTREE_GONE) }
    }

    /// The first line from `from` with `find` in it (any case), from the top again after the last.
    fn next_found(&self, from: usize) -> Option<usize> {
        let q = self.find.to_lowercase();
        if q.is_empty() || self.lines.is_empty() {
            return None;
        }
        let n = self.lines.len();
        (0..n).map(|i| (from + i) % n).find(|&i| line_text(&self.lines[i]).to_lowercase().contains(&q))
    }

    fn go_to_found(&mut self, from: usize) {
        self.found = self.next_found(from);
        if let Some(i) = self.found {
            self.top = i.saturating_sub(2);
        }
    }

    /// Its lines at width `w`, and where each run's are.
    fn build(&self, w: usize, ctx: &Ctx) -> (Vec<Line<'static>>, Vec<(String, usize, usize)>) {
        let t = ctx.theme;
        let mut rows = Vec::new();
        let task = match &self.task {
            Ok(task) => task,
            Err(e) => return (wrap(&[Span::styled(format!("Couldn't load the card: {e}"), t.danger())], w, &[], &[]), rows),
        };
        let mut out: Vec<Line<'static>> = Vec::new();
        out.extend(wrap(&[Span::styled(task.title.clone(), t.strong())], w, &[], &[]));
        out.push(Line::default());
        self.properties(task, w, ctx, &mut out);

        section(&mut out, "Description", None, t);
        if task.description_md.trim().is_empty() {
            out.push(Line::from(Span::styled("  No description.", t.faint())));
        } else {
            out.extend(markdown::render(&task.description_md, w, 2, t));
        }

        let acceptance = task.acceptance_md.as_deref().unwrap_or("").trim();
        let (done, all) = markdown::checkboxes(acceptance);
        section(&mut out, "Acceptance criteria", (all > 0).then(|| format!("{done} of {all}")), t);
        if acceptance.is_empty() {
            out.push(Line::from(Span::styled("  No acceptance criteria.", t.faint())));
        } else {
            out.extend(markdown::render(acceptance, w, 2, t));
        }

        self.comments_section(w, ctx, &mut out);
        self.runs_section(w, ctx, &mut out, &mut rows);
        self.files_section(w, t, &mut out);
        (out, rows)
    }

    /// The runs in order, by id.
    fn run_ids(&self) -> Vec<String> {
        self.runs.as_ref().map(|rs| rs.iter().map(|r| r.id.clone()).collect()).unwrap_or_default()
    }

    /// Selects run `id` and brings it into sight.
    fn select_run(&mut self, id: String) {
        self.run_sel = Some(id);
        self.reveal = true;
    }

    /// The run whose lines hold line `i`.
    fn run_at_line(&self, i: usize) -> Option<&str> {
        self.run_rows.iter().find(|(_, first, n)| i >= *first && i < first + n).map(|(id, _, _)| id.as_str())
    }

    /// What a key in `ACTS` (or its command) opens: Changes, Screenshots or Files over the card, your editor or shell in its
    /// worktree, its pull request in the browser.
    fn act(&mut self, name: &str, ctx: &Ctx) -> Reply {
        match name {
            "changes" => Reply::Open(Route::item("changes", self.id.clone())),
            "screenshots" => Reply::Open(Route::item("shots", self.id.clone())),
            "files" => Reply::Open(Route::item("files", self.id.clone())),
            "editor" | "shell" => match self.worktree(ctx) {
                Ok(dir) if name == "editor" => Reply::Hand(Handoff::Editor { dir }),
                Ok(dir) => Reply::Hand(Handoff::Shell { dir }),
                Err(why) => Reply::Say(why.to_string()),
            },
            "pr" => match self.task.as_ref().ok().and_then(|t| t.pr_url.clone()) {
                Some(url) => Reply::Hand(Handoff::Browser { url }),
                None => Reply::Say(NO_PULL_REQUEST.to_string()),
            },
            _ => Reply::Ignored,
        }
    }

    /// Enter: opens the selected run; else selects the first run in sight, or else the newest.
    fn enter(&mut self) -> Reply {
        if let Some(id) = &self.run_sel {
            return Reply::Open(super::run::route(&self.id, id));
        }
        let in_sight = self.run_rows.iter().find(|(_, first, n)| first + n > self.top && *first < self.top + self.page).map(|(id, _, _)| id.clone());
        match in_sight.or_else(|| self.run_ids().into_iter().next()) {
            Some(id) => {
                self.select_run(id);
                Reply::Done
            }
            None => Reply::Ignored,
        }
    }

    /// ↑ ↓ on a run: the run above or below (it stays on the first or the last).
    fn step_run(&mut self, down: bool) {
        let ids = self.run_ids();
        let Some(at) = self.run_sel.as_ref().and_then(|id| ids.iter().position(|x| x == id)) else { return };
        let to = if down { (at + 1).min(ids.len() - 1) } else { at.saturating_sub(1) };
        self.select_run(ids[to].clone());
    }

    fn properties(&self, task: &Task, w: usize, ctx: &Ctx, out: &mut Vec<Line<'static>>) {
        let t = ctx.theme;
        let none = |s: &str| vec![Span::styled(s.to_string(), t.faint())];

        let mut column = vec![Span::styled(task.state_name.clone(), t.text())];
        if ctx.data.working(&task.id) {
            let agent = self.runs.as_ref().ok().and_then(|rs| rs.iter().find(|r| r.status == "running")).map(|r| r.agent_name.clone());
            column.push(Span::raw("  "));
            column.push(Span::styled(format!("● {} works on it", agent.unwrap_or_else(|| "An agent".into())), t.live()));
        }
        prop(out, w, "Column", column, t);

        let assignee = match &task.assignee_name {
            Some(name) if task.assignee_id.as_deref() == Some(ctx.data.you_id.as_str()) => {
                vec![Span::styled(name.clone(), t.text()), Span::styled(" (you)", t.faint())]
            }
            Some(name) => vec![Span::styled(name.clone(), t.text())],
            None => none("Nobody"),
        };
        prop(out, w, "Assignee", assignee, t);

        let priority = match priority_name(task.priority) {
            Some(p) => vec![Span::styled(p, if task.priority == 1 { t.danger() } else { t.text() })],
            None => none("None"),
        };
        prop(out, w, "Priority", priority, t);

        let labels = if task.labels.is_empty() {
            none("None")
        } else {
            vec![Span::styled(task.labels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(" · "), t.text())]
        };
        prop(out, w, "Labels", labels, t);
        prop(out, w, "Testing", vec![Span::styled(if task.testing { "On" } else { "Off" }, t.text())], t);

        match &self.builds_on {
            Ok(b) => {
                linked(out, w, "Builds on", &b.builds_on, t);
                linked(out, w, "Needed by", &b.needed_by, t);
            }
            Err(e) => prop(out, w, "Builds on", vec![Span::styled(format!("Couldn't load it: {e}"), t.danger())], t),
        }

        match &task.hold {
            None => prop(out, w, "Hold", none("None"), t),
            Some(hold) => {
                let name = hold_name(hold);
                let value = if task.with_lead {
                    vec![Span::styled(format!("{name}, with the Chief"), t.dim())]
                } else {
                    vec![Span::styled(format!("◆ {name}"), t.needs())]
                };
                prop(out, w, "Hold", value, t);
                if let Some(reason) = task.hold_reason.as_deref().filter(|r| !r.trim().is_empty()) {
                    let pad = vec![Span::raw(" ".repeat(LABEL))];
                    out.extend(wrap(&[Span::styled(reason.to_string(), t.text())], w, &pad, &pad));
                }
            }
        }

        match &task.pr_url {
            Some(url) => {
                let mut value = Vec::new();
                if let Some(number) = pr_number(url) {
                    value.push(Span::styled(format!("#{number}"), t.text()));
                    value.push(Span::styled(" · ", t.faint()));
                }
                value.push(Span::styled(pr_state(task.pr_state.as_deref()), t.text()));
                prop(out, w, "Pull request", value, t);
                let pad = vec![Span::raw(" ".repeat(LABEL))];
                out.extend(wrap(&[Span::styled(url.clone(), t.link())], w, &pad, &pad));
            }
            None => prop(out, w, "Pull request", none("None yet"), t),
        }
        if let Some(branch) = &task.branch {
            prop(out, w, "Branch", vec![Span::styled(branch.clone(), t.dim())], t);
        }
        if let Some(at) = task.archived_at {
            let by = task.archived_by.as_ref().map(|b| format!(" by {b}")).unwrap_or_default();
            prop(out, w, "Archived", vec![Span::styled(format!("{}{by} · x restores it", text::ago(at, ctx.data.now)), t.text())], t);
        }
    }

    fn comments_section(&self, w: usize, ctx: &Ctx, out: &mut Vec<Line<'static>>) {
        let t = ctx.theme;
        match &self.comments {
            Err(e) => {
                section(out, "Comments", None, t);
                out.push(Line::from(Span::styled(format!("  Couldn't load them: {e}"), t.danger())));
            }
            Ok(comments) => {
                section(out, "Comments", Some(comments.len().to_string()), t);
                if comments.is_empty() {
                    out.push(Line::from(Span::styled("  No comments yet.", t.faint())));
                }
                let mut sorted: Vec<&Comment> = comments.iter().collect();
                sorted.sort_by_key(|c| c.created_at);
                for (i, c) in sorted.iter().enumerate() {
                    if i > 0 {
                        out.push(Line::default());
                    }
                    out.push(cut_line(vec![Span::raw("  "), Span::styled(c.author_name.clone(), t.strong()), Span::styled(" · ", t.faint()),
                        Span::styled(text::ago(c.created_at, ctx.data.now), t.faint())], w));
                    out.extend(markdown::render(&c.body_md, w, 2, t));
                }
            }
        }
    }

    fn runs_section(&self, w: usize, ctx: &Ctx, out: &mut Vec<Line<'static>>, rows: &mut Vec<(String, usize, usize)>) {
        let t = ctx.theme;
        let runs = match &self.runs {
            Err(e) => {
                section(out, "Runs", None, t);
                out.push(Line::from(Span::styled(format!("  Couldn't load them: {e}"), t.danger())));
                return;
            }
            Ok(runs) => runs,
        };
        section(out, "Runs", Some(runs.len().to_string()), t);
        if runs.is_empty() {
            out.push(Line::from(Span::styled("  No runs yet.", t.faint())));
        }
        // agent, outcome, minutes and tokens side by side when they fit, else on two lines
        let one_line = w >= 2 + 18 + 22 + 12 + 22;
        for r in runs {
            let (state, style) = run_state(r, t);
            let took = match r.started_at {
                Some(start) => text::minutes(r.ended_at.unwrap_or(ctx.data.now) - start),
                None => "–".into(),
            };
            let tokens = format!("{} in · {} out", text::tokens_count(r.input_tokens), text::tokens_count(r.output_tokens));
            let first = out.len();
            if one_line {
                out.push(cut_line(vec![Span::raw("  "), Span::styled(text::pad(&r.agent_name, 18), t.text()), Span::styled(text::pad(&state, 22), style),
                    Span::styled(text::pad(&took, 12), t.dim()), Span::styled(tokens, t.faint())], w));
            } else {
                out.push(cut_line(vec![Span::raw("  "), Span::styled(r.agent_name.clone(), t.text()), Span::styled(" · ", t.faint()), Span::styled(state, style)], w));
                out.push(cut_line(vec![Span::raw("    "), Span::styled(took, t.dim()), Span::styled(" · ", t.faint()), Span::styled(tokens, t.faint())], w));
            }
            rows.push((r.id.clone(), first, out.len() - first));
        }
    }

    fn files_section(&self, w: usize, t: &Theme, out: &mut Vec<Line<'static>>) {
        match &self.files {
            Err(e) => {
                section(out, "Files", None, t);
                out.push(Line::from(Span::styled(format!("  Couldn't load them: {e}"), t.danger())));
            }
            Ok(files) => {
                section(out, "Files", Some(files.len().to_string()), t);
                if files.is_empty() {
                    out.push(Line::from(Span::styled("  No files.", t.faint())));
                }
                for file in files {
                    out.push(cut_line(vec![Span::raw("  "), Span::styled(file.name.clone(), t.text()), Span::raw("  "),
                        Span::styled(text::bytes(file.size_bytes), t.faint())], w));
                }
            }
        }
    }
}

/// A card's runs newest first, as Hersir lists them (`runs::list_for_task`), whatever order they came in.
fn newest_first(mut runs: Vec<Run>) -> Vec<Run> {
    runs.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    runs
}

/// A section's heading, after an empty line: "Comments 2".
fn section(out: &mut Vec<Line<'static>>, name: &str, count: Option<String>, t: &Theme) {
    if out.last().is_some_and(|l| !l.spans.is_empty()) {
        out.push(Line::default());
    }
    let mut spans = vec![Span::styled(name.to_string(), t.strong())];
    if let Some(c) = count {
        spans.push(Span::styled(format!(" {c}"), t.faint()));
    }
    out.push(Line::from(spans));
}

/// A property: its name, then its value wrapped under itself.
fn prop(out: &mut Vec<Line<'static>>, w: usize, name: &str, value: Vec<Span<'static>>, t: &Theme) {
    let first = vec![Span::styled(text::pad(name, LABEL), t.faint())];
    let rest = vec![Span::raw(" ".repeat(LABEL))];
    out.extend(wrap(&value, w, &first, &rest));
}

/// Builds on or Needed by: a card per line, its id, title and column.
fn linked(out: &mut Vec<Line<'static>>, w: usize, name: &str, cards: &[Linked], t: &Theme) {
    if cards.is_empty() {
        prop(out, w, name, vec![Span::styled("None", t.faint())], t);
        return;
    }
    for (i, c) in cards.iter().enumerate() {
        let label = if i == 0 { text::pad(name, LABEL) } else { " ".repeat(LABEL) };
        let state = if c.merged { "merged".to_string() } else { c.column.clone() };
        let mut spans = vec![Span::styled(label, t.faint()), Span::styled(c.identifier.clone(), t.dim()), Span::raw(" ")];
        let tail = vec![Span::styled(" · ", t.faint()), Span::styled(state, t.dim())];
        let room = w.saturating_sub(text::spans_width(&spans) + text::spans_width(&tail));
        spans.push(Span::styled(text::cut(&c.title, room.max(4)), t.text()));
        spans.extend(tail);
        if c.hold.is_some() {
            spans.push(Span::styled(" · On hold", t.needs()));
        }
        out.push(cut_line(spans, w));
    }
}

/// The window's hold names (src/lib/holds.ts).
pub fn hold_name(hold: &str) -> String {
    match hold {
        "needs_decision" => "Needs your decision",
        "stalled" => "Stalled",
        "merge_conflict" => "Merge conflict",
        "waiting_approval" => "Waiting for approval",
        "rate_limited" => "Rate limited",
        "blocked" => "Blocked",
        other => other,
    }
    .to_string()
}

fn pr_number(url: &str) -> Option<String> {
    let tail = url.trim_end_matches('/').rsplit('/').next()?;
    tail.chars().all(|c| c.is_ascii_digit()).then(|| tail.to_string())
}

fn pr_state(state: Option<&str>) -> String {
    match state {
        Some("open") => "Open",
        Some("draft") => "Draft",
        Some("merged") => "Merged",
        Some("closed") => "Closed",
        _ => "Opened",
    }
    .to_string()
}

/// A run's state in words and its colour: the window's `badgeOf` (src/lib/runs.ts).
pub fn run_state(r: &Run, t: &Theme) -> (String, Style) {
    let s = |text: &str, style: Style| (text.to_string(), style);
    match r.status.as_str() {
        "running" => return s("Running", t.live()),
        "queued" => return s("Starting", t.live()),
        "cancelled" => return s("Stopped", t.faint()),
        "timed_out" => return s("Hit a limit", t.warning()),
        _ => {}
    }
    let outcome = r.outcome.as_deref();
    let lead = r.lead.as_ref().map(|l| l.state.as_str());
    if outcome == Some("needs_decision") && matches!(lead, Some("asking" | "answering")) {
        return s("With the Chief", t.live());
    }
    if outcome == Some("needs_decision") && lead == Some("answered") {
        return s("Chief answered", t.success());
    }
    let ok = r.status == "succeeded" && outcome != Some("no_result");
    let style = if matches!(outcome, Some("needs_decision" | "qa_fail")) { t.needs() } else if ok { t.success() } else { t.danger() };
    let text = if r.trigger == "chat" && r.status == "succeeded" {
        "answered"
    } else {
        match outcome {
            Some("ready_for_testing") => "Ready for testing",
            Some("qa_pass") => "QA passed",
            Some("qa_fail") => "QA failed",
            Some("needs_decision") => "Needs your decision",
            Some("deployed") => "Deployed",
            Some("no_result") => "Ended without a result",
            Some("error") => "Failed",
            _ => match r.status.as_str() {
                "failed" => "Failed",
                "succeeded" => "Done",
                other => other,
            },
        }
    };
    (text.to_string(), style)
}

fn line_text(l: &Line) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
}

impl View for Card {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn typing(&self) -> bool {
        self.finding
    }

    fn command(&mut self, name: &str, _arg: Option<&str>, ctx: &Ctx) -> Reply {
        self.act(name, ctx)
    }

    fn about(&self) -> About {
        About { card: Some(self.id.clone()), project: self.task.as_ref().ok().and_then(|t| t.project_id.clone()), team: None, ..About::default() }
    }

    /// Loads again each part that may have changed, as the window's card page does for the same tables; it is drawn
    /// again (who works on it comes from the shared data), at the same place.
    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        // a live run's new events change nothing a card shows
        if changed.only_run_events() {
            return;
        }
        let s = ctx.source;
        let id = self.id.as_str();
        let err = |e: crate::source::SourceError| e.0;
        if changed.read("get_task") {
            self.task = s.get_task(id).map_err(err);
        }
        if changed.read("get_builds_on") {
            self.builds_on = s.get_builds_on(id).map_err(err);
        }
        if changed.read("list_comments") {
            self.comments = s.list_comments(id).map_err(err);
        }
        if changed.read("list_runs") || changed.runs {
            self.runs = s.list_runs(id).map(newest_first).map_err(err);
            if let Some(sel) = &self.run_sel
                && !self.run_ids().contains(sel)
            {
                self.run_sel = None;
            }
        }
        if changed.read("list_files") {
            self.files = s.list_files("task", id).map_err(err);
        }
        self.lines.clear();
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        // the run selected now, for Stop and Continue on it
        let on_run = self.run_sel.clone();
        if self.finding {
            match type_into(&mut self.find, &k) {
                Typed::Done => {
                    self.finding = false;
                    self.go_to_found(self.top);
                }
                Typed::Cancel => {
                    self.finding = false;
                    self.find.clear();
                    self.found = None;
                }
                Typed::Changed | Typed::Ignored => {}
            }
            return Reply::Done;
        }
        if self.run_sel.is_some() {
            match k.code {
                KeyCode::Esc => {
                    self.run_sel = None;
                    return Reply::Done;
                }
                KeyCode::Enter => return self.enter(),
                _ => {}
            }
            match movement(&k) {
                Some(Move::Up) => {
                    self.step_run(false);
                    return Reply::Done;
                }
                Some(Move::Down) => {
                    self.step_run(true);
                    return Reply::Done;
                }
                // any other key scrolls again, from the run
                _ => self.run_sel = None,
            }
        }
        if k.code == KeyCode::Enter {
            return self.enter();
        }
        if is(&k, '/') {
            self.finding = true;
            self.find.clear();
            return Reply::Done;
        }
        if is(&k, 'n') && !self.find.is_empty() {
            let from = self.found.map(|i| i + 1).unwrap_or(self.top);
            self.go_to_found(from);
            return Reply::Done;
        }
        if k.code == KeyCode::Esc {
            if self.found.is_some() || !self.find.is_empty() {
                self.found = None;
                self.find.clear();
                return Reply::Done;
            }
            return Reply::Back;
        }
        if is(&k, ' ') {
            self.top = self.top.saturating_add(self.page);
            return Reply::Done;
        }
        if let Some((_, name)) = ACTS.iter().find(|(c, _)| is(&k, *c)) {
            return self.act(name, ctx);
        }
        // its actions (GA-412): `a` the menu, and each action's key
        if is(&k, 'a') {
            return Reply::Do(Do::new(self.id.clone(), "menu"));
        }
        if let (KeyCode::Char(c), Ok(task)) = (k.code, &self.task)
            && !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && let Some(a) = actions::by_key(c, task, ctx)
        {
            let run = if matches!(a.name, "stop" | "continue") { on_run } else { None };
            return Reply::Do(Do::new(self.id.clone(), a.name).run(run));
        }
        match movement(&k) {
            Some(Move::Up) => self.top = self.top.saturating_sub(1),
            Some(Move::Down) => self.top = self.top.saturating_add(1),
            Some(Move::PageUp) => self.top = self.top.saturating_sub(self.page),
            Some(Move::PageDown) => self.top = self.top.saturating_add(self.page),
            Some(Move::Top) => self.top = 0,
            Some(Move::Bottom) => self.top = usize::MAX,
            Some(Move::Left | Move::Right) | None => return Reply::Ignored,
        }
        Reply::Done
    }

    /// The wheel scrolls; a click on a run selects it, a click on the selected run opens it.
    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match m.kind {
            MouseEventKind::ScrollUp => self.top = self.top.saturating_sub(3),
            MouseEventKind::ScrollDown => self.top = self.top.saturating_add(3),
            MouseEventKind::Down(MouseButton::Left) => {
                let b = self.body;
                if m.row < b.y || m.row >= b.y + b.height {
                    return Reply::Ignored;
                }
                let Some(id) = self.run_at_line(self.top + (m.row - b.y) as usize).map(str::to_string) else {
                    self.run_sel = None;
                    return Reply::Done;
                };
                if self.run_sel.as_deref() == Some(id.as_str()) {
                    return Reply::Open(super::run::route(&self.id, &id));
                }
                self.run_sel = Some(id);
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
        // one column of margin on each side
        let w = area.width - 2;
        if self.built_for != w || self.lines.is_empty() {
            (self.lines, self.run_rows) = self.build(w as usize, ctx);
            self.built_for = w;
        }
        let find_line = self.finding || !self.find.is_empty();
        let body_h = area.height.saturating_sub(1 + find_line as u16) as usize;
        self.page = body_h.max(1);
        let n = self.lines.len();
        let selected = self.run_sel.as_ref().and_then(|id| self.run_rows.iter().find(|(r, _, _)| r == id)).map(|(_, first, len)| (*first, *len));
        if self.reveal
            && let Some((first, len)) = selected
        {
            if first < self.top {
                self.top = first;
            } else if first + len > self.top + body_h {
                self.top = (first + len).saturating_sub(body_h);
            }
        }
        self.reveal = false;
        self.top = self.top.min(n.saturating_sub(body_h));
        self.body = Rect { x: area.x, y: area.y + 1, width: area.width, height: body_h as u16 };

        // the header: mark, id and project (the title is the first line under it), and where it is scrolled to
        let mut head = vec![Span::raw(" ")];
        if let Ok(task) = &self.task {
            if ctx.data.working(&task.id) {
                head.push(Span::styled("● ", t.live()));
            } else if ctx.data.needs_you(task) {
                head.push(Span::styled("◆ ", t.needs()));
            }
            head.push(Span::styled(task.identifier.clone(), if ctx.focused { t.focus() } else { t.strong() }));
            if let Some(p) = &task.project_name {
                head.push(Span::styled(" · ", t.faint()));
                head.push(Span::styled(p.clone(), t.dim()));
            }
        } else {
            head.push(Span::styled("Card", if ctx.focused { t.focus() } else { t.strong() }));
        }
        let place = if n > body_h && body_h > 0 { format!(" {}–{} of {} ", self.top + 1, (self.top + body_h).min(n), n) } else { String::new() };
        let pw = text::width(&place) as u16;
        let hw = area.width.saturating_sub(pw);
        f.buffer_mut().set_line(area.x, area.y, &cut_line(head, hw as usize), hw);
        if pw > 0 && pw < area.width {
            f.buffer_mut().set_string(area.x + hw, area.y, &place, t.faint());
        }

        for (i, line) in self.lines.iter().skip(self.top).take(body_h).enumerate() {
            let y = area.y + 1 + i as u16;
            f.buffer_mut().set_line(area.x + 1, y, line, w);
            let at = self.top + i;
            if self.found == Some(at) || selected.is_some_and(|(first, len)| at >= first && at < first + len) {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: area.width, height: 1 }, t.selected(ctx.focused));
            }
        }

        if find_line {
            let y = area.y + area.height - 1;
            let mut spans = vec![Span::styled(" /", t.faint()), Span::styled(self.find.clone(), t.text())];
            if !self.finding {
                let hint = if self.found.is_some() { "   n next · Esc done" } else { "   Not in this card · Esc done" };
                spans.push(Span::styled(hint, t.faint()));
            }
            let cursor_x = area.x + text::spans_width(&spans[..2]) as u16;
            f.buffer_mut().set_line(area.x, y, &cut_line(spans, area.width as usize), area.width);
            if self.finding && cursor_x < area.x + area.width {
                f.set_cursor_position((cursor_x, y));
            }
        }
    }
}
