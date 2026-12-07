//! The app: the data every view shares, the panes with their views, the focus, and where keys and the mouse go.
//!
//! Keys: Ctrl+C always closes. While `?` shows the keys, Esc or ? hides them. While a view takes typed text (a search),
//! every other key is the view's. Else q closes, ? shows the keys, Tab and Shift+Tab move the focus between panes, and
//! the rest goes to the focused pane's view; Esc that the view doesn't use goes back to the view under it.
use crate::keys::{self, Move, is, is_back_tab, is_ctrl_c, is_tab};
use crate::model::LiveRun;
use crate::source::{Commands, Source};
use crate::theme::Theme;
use crate::views::{self, Ctx, Reply, Route, View};
use gizai_core::model::{Project, Task, TaskFilter};
use gizai_core::team::TeamSummary;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

/// What every view may read: loaded once at the start (card 3 keeps it up to date).
#[derive(Debug, Clone, Default)]
pub struct Data {
    pub you_id: String,
    pub teams: Vec<TeamSummary>,
    pub projects: Vec<Project>,
    /// Every open card, on every team's board.
    pub tasks: Vec<Task>,
    /// The runs that work now.
    pub live: Vec<LiveRun>,
    /// What couldn't be loaded, as sentences.
    pub problems: Vec<String>,
    /// When it was loaded (ms): "2h ago" counts from here.
    pub now: i64,
}

impl Data {
    pub fn load(source: &dyn Source) -> Data {
        fn keep<T: Default>(answer: crate::source::Answer<T>, problems: &mut Vec<String>) -> T {
            answer.unwrap_or_else(|e| {
                problems.push(e.0);
                T::default()
            })
        }
        let mut problems = Vec::new();
        let you_id = keep(source.you_id(), &mut problems);
        let teams = keep(source.list_teams(), &mut problems);
        let projects = keep(source.list_projects(), &mut problems);
        let tasks = keep(source.list_tasks(&TaskFilter { project_id: None, open_only: false }), &mut problems);
        let live = keep(source.live_runs(), &mut problems);
        Data { you_id, teams, projects, tasks, live, problems, now: crate::demo::now_ms() }
    }

    /// An agent works on the card now.
    pub fn working(&self, task_id: &str) -> bool {
        self.live.iter().any(|r| r.task_id == task_id)
    }

    /// The card needs you: on hold (unless its question is with the Chief), or in Review or Deploy on you. The window's
    /// `needsYou` (src/lib/inbox.ts) and gizai-core's `tasks::needs_you`.
    pub fn needs_you(&self, t: &Task) -> bool {
        if t.state_category == "done" || t.state_category == "cancelled" {
            return false;
        }
        (t.hold.is_some() && !t.with_lead)
            || ((t.state_category == "review" || t.state_category == "deploy") && t.assignee_id.as_deref() == Some(self.you_id.as_str()))
    }

    /// How many cards need you.
    pub fn needs_count(&self) -> usize {
        self.tasks.iter().filter(|t| t.archived_at.is_none() && self.needs_you(t)).count()
    }

    /// How many agents work now.
    pub fn at_work(&self) -> usize {
        let mut agents: Vec<&str> = self.live.iter().map(|r| r.agent_id.as_str()).collect();
        agents.sort();
        agents.dedup();
        agents.len()
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }
}

/// A pane: its views, the top one shown.
pub struct Pane {
    pub stack: Vec<Box<dyn View>>,
}

impl Pane {
    pub fn top(&mut self) -> &mut Box<dyn View> {
        self.stack.last_mut().expect("a pane always has a view")
    }

    pub fn title(&self) -> &'static str {
        self.stack.first().map(|v| v.info().title).unwrap_or("")
    }
}

pub struct App {
    pub source: Box<dyn Source>,
    pub theme: Theme,
    pub data: Data,
    /// The panes, left to right: the Chief's, then the board's.
    pub panes: Vec<Pane>,
    pub focus: usize,
    /// `?`: the keys show, scrolled to this line.
    pub help: bool,
    pub help_top: usize,
    pub quit: bool,
    /// Where each pane was drawn last (empty when it didn't show), and the narrow layout's pane names.
    pub areas: Vec<Rect>,
    pub tabs: Vec<Rect>,
}

/// The panes and the view each starts with.
const PANES: &[&str] = &["chief", "board"];

impl App {
    pub fn new(source: Box<dyn Source>, theme: Theme) -> App {
        let data = Data::load(&*source);
        let panes = {
            let ctx = Ctx { source: &*source, data: &data, theme: &theme, focused: false };
            PANES.iter().filter_map(|name| views::open(&Route::to(name), &ctx)).map(|v| Pane { stack: vec![v] }).collect::<Vec<_>>()
        };
        let focus = panes.len().saturating_sub(1);
        App { source, theme, data, panes, focus, help: false, help_top: 0, quit: false, areas: Vec::new(), tabs: Vec::new() }
    }

    /// The focused pane's top view.
    pub fn view(&self) -> &dyn View {
        self.panes[self.focus].stack.last().expect("a pane always has a view").as_ref()
    }

    pub fn key(&mut self, k: KeyEvent) {
        if k.kind == KeyEventKind::Release {
            return;
        }
        if is_ctrl_c(&k) {
            self.quit = true;
            return;
        }
        if self.help {
            if k.code == KeyCode::Esc || is(&k, '?') {
                self.help = false;
            } else if is(&k, 'q') {
                self.quit = true;
            } else {
                // the list scrolls when the terminal is too short for it (ui::help keeps it in range)
                self.help_top = match keys::movement(&k) {
                    Some(Move::Up) => self.help_top.saturating_sub(1),
                    Some(Move::Down) => self.help_top.saturating_add(1),
                    Some(Move::PageUp | Move::Top) => 0,
                    Some(Move::PageDown | Move::Bottom) => usize::MAX,
                    _ => self.help_top,
                };
            }
            return;
        }
        if !self.view().typing() {
            if is(&k, 'q') {
                self.quit = true;
                return;
            }
            if is(&k, '?') {
                self.help = true;
                self.help_top = 0;
                return;
            }
            if is_tab(&k) {
                self.focus = (self.focus + 1) % self.panes.len();
                return;
            }
            if is_back_tab(&k) {
                self.focus = (self.focus + self.panes.len() - 1) % self.panes.len();
                return;
            }
        }
        let i = self.focus;
        let reply = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            self.panes[i].top().key(k, &ctx)
        };
        match reply {
            Reply::Ignored if k.code == KeyCode::Esc => self.back(i),
            other => self.reply(i, other),
        }
    }

    pub fn mouse(&mut self, m: MouseEvent) {
        let at = Position { x: m.column, y: m.row };
        let click = matches!(m.kind, MouseEventKind::Down(MouseButton::Left));
        if self.help {
            match m.kind {
                MouseEventKind::ScrollUp => self.help_top = self.help_top.saturating_sub(1),
                MouseEventKind::ScrollDown => self.help_top = self.help_top.saturating_add(1),
                _ if click => self.help = false,
                _ => {}
            }
            return;
        }
        if click && let Some(i) = self.tabs.iter().position(|r| r.contains(at)) {
            self.focus = i;
            return;
        }
        let Some(i) = self.areas.iter().position(|r| r.contains(at)) else { return };
        if click {
            self.focus = i;
        }
        let reply = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: i == self.focus };
            self.panes[i].top().mouse(m, &ctx)
        };
        self.reply(i, reply);
    }

    fn reply(&mut self, pane: usize, reply: Reply) {
        match reply {
            Reply::Ignored | Reply::Done => {}
            Reply::Back => self.back(pane),
            Reply::Open(route) => {
                let view = {
                    let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: pane == self.focus };
                    views::open(&route, &ctx)
                };
                if let Some(v) = view {
                    self.panes[pane].stack.push(v);
                }
            }
        }
    }

    /// Back to the view under the top one; the pane's first view stays.
    fn back(&mut self, pane: usize) {
        if self.panes[pane].stack.len() > 1 {
            self.panes[pane].stack.pop();
        }
    }

    /// The keys `?` shows: every view's, then the focused view's own.
    pub fn help_keys(&self) -> Vec<(&'static str, &'static [keys::KeyHelp])> {
        let info = self.view().info();
        let mut out = vec![("Every view", keys::GLOBAL)];
        if !info.keys.is_empty() {
            out.push((info.title, info.keys));
        }
        out
    }
}
