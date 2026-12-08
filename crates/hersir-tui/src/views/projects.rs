//! Projects (GA-414): every project as the window's Projects page lists it, a row each: its key, its name, its client
//! (Internal without one), its status, its team (with more than one) and its open cards. `f` shows another status
//! (Active first, as the window); Enter opens the selected project's page, `n` makes a new one (`>project add`), `e`
//! changes the selected one (`>project edit`).
//!
//! It loads its own list, with the counts, as the window's Projects page: again when Hersir says projects, clients, cards
//! or runs changed (`live::reads`), so a card's write changes its Open column. The shared data's projects (the board's,
//! the sidebar's, the pickers') leave the counts out and don't load again for a card.
use super::{About, Ask, Ctx, Reply, Route, View, ViewInfo};
use crate::commands::{Call, Command, PROJECT};
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, cap};
use crate::source::Commands;
use crate::table::{self, Col, Out, Rows, col, grows, number};
use gizai_core::model::Project;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;

pub const INFO: ViewInfo = ViewInfo { name: "projects", title: "Projects", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The project above, below"),
    help("Enter", "Open the selected project"),
    help("n", "New project (>project add)"),
    help("e", "Change the selected project (>project edit)"),
    help("f", "Show another status: Active, Paused, Done, All, Planned"),
    help("Esc", "Back"),
];

const COMMANDS: &[Command] = &[
    Command { words: "project", arg: Some(&PROJECT), what: "A project's page (without one: the Projects list)", run: page },
    Command { words: "project add", arg: None, what: "A new project, one question at a time, then a summary", run: |call, ctx| Reply::Form(Box::new(manage::project_add(&call.about, ctx))) },
    Command { words: "project edit", arg: Some(&PROJECT), what: "Change a project: the one in view, else pick one", run: edit },
];

/// `>project [project]`: its page; without one, the list.
fn page(call: &Call, _: &Ctx) -> Reply {
    match &call.arg {
        Some(id) => Reply::Open(Route::item("project", id.clone())),
        None => Reply::Go("projects"),
    }
}

/// `>project edit [project]`: the one named, else the one in view, else it asks.
fn edit(call: &Call, ctx: &Ctx) -> Reply {
    match call.arg.clone().or_else(|| call.about.project.clone()) {
        Some(id) => manage::project_edit(&id, ctx),
        None => Reply::Ask(Ask::new("project edit")),
    }
}

/// The statuses `f` goes through, from the window's chips (None: all of them).
const SHOWN: [Option<&str>; 5] = [Some("active"), Some("paused"), Some("done"), None, Some("planned")];

const COLS: &[Col] = &[col("Key", 9), grows("Project"), col("Client", 6), col("Status", 7), col("Team", 4), number("Open", 5)];

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    Box::new(Projects { projects: ctx.source.list_projects().map_err(|e| e.0), rows: Rows::default(), shown: 0 })
}

pub struct Projects {
    /// Every project, with its counts (`list_projects`).
    projects: Result<Vec<Project>, String>,
    rows: Rows,
    /// Which of `SHOWN`.
    shown: usize,
}

impl Projects {
    /// The projects shown, by key.
    fn listed(&self) -> Vec<&Project> {
        let status = SHOWN[self.shown];
        let mut ps: Vec<&Project> = self.projects.as_deref().unwrap_or_default().iter().filter(|p| status.is_none_or(|s| p.status == s)).collect();
        ps.sort_by_key(|p| p.key.clone());
        ps
    }
}

impl View for Projects {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("list_projects") {
            // what fails keeps what it had
            match ctx.source.list_projects() {
                Ok(ps) => self.projects = Ok(ps),
                Err(e) if self.projects.is_err() => self.projects = Err(e.0),
                Err(_) => {}
            }
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        self.rows.set_order(self.listed().iter().map(|p| p.id.clone()).collect());
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'n') {
            return Reply::Form(Box::new(manage::project_add(&About::default(), ctx)));
        }
        if is(&k, 'f') {
            self.shown = (self.shown + 1) % SHOWN.len();
            return Reply::Done;
        }
        if is(&k, 'e') {
            return match &self.rows.selected {
                Some(id) => manage::project_edit(id, ctx),
                None => Reply::Say("No project to change here.".into()),
            };
        }
        match self.rows.key(&k) {
            Out::Open(id) => Reply::Open(Route::item("project", id)),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => Reply::Open(Route::item("project", id)),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let listed = self.listed();
        let several = ctx.data.teams.len() > 1;
        let status = SHOWN[self.shown].map(cap).unwrap_or_else(|| "All".into());
        let head = table::header("Projects", &format!("{} · {status} · f shows another", listed.len()), ctx.focused, t);
        let items = listed.iter().map(|p| {
            let client = match &p.client_name {
                Some(c) => (c.clone(), t.text()),
                None => ("Internal".to_string(), t.faint()),
            };
            let team = if several { p.team_name.clone().unwrap_or_default() } else { String::new() };
            let open = (p.open_tasks.to_string(), if p.open_tasks > 0 { t.text() } else { t.faint() });
            (p.id.clone(), vec![(p.key.clone(), t.swatch(p.color.as_deref())), (p.name.clone(), t.text()), client, (cap(&p.status), t.dim()), (team, t.dim()), open])
        }).collect();
        let cols: Vec<Col> = COLS.iter().copied().filter(|c| several || c.title != "Team").collect();
        let items: Vec<(String, Vec<_>)> = if several { items } else { items_without(items, 4) };
        let empty = match &self.projects {
            Err(e) => format!("Couldn't load the projects: {e}"),
            Ok(ps) if ps.is_empty() => "No projects yet: n makes one.".to_string(),
            Ok(_) => "No projects with this status: f shows another.".to_string(),
        };
        table::draw_list(f, area, &mut self.rows, head, &cols, items, &empty, ctx.focused, t);
    }

    fn about(&self) -> About {
        About { project: self.rows.selected.clone(), ..About::default() }
    }
}

/// The rows without their cell at `at` (a column left out).
pub fn items_without<S>(items: Vec<(String, Vec<S>)>, at: usize) -> Vec<(String, Vec<S>)> {
    items.into_iter().map(|(id, mut c)| {
        if at < c.len() {
            c.remove(at);
        }
        (id, c)
    }).collect()
}
