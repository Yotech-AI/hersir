//! The app: the data every view shares, the panes with their views, the focus, and where keys and the mouse go.
//!
//! Keys: Ctrl+C always closes. While `?` shows the keys, Esc or ? hides them. While a view takes typed text (a search, an
//! answer), every other key is the view's. Else q closes, ? shows the keys, i opens the Inbox (in the board's pane), Tab
//! and Shift+Tab move the focus between panes, and the rest goes to the focused pane's view; Esc that the view doesn't use
//! goes back to the view under it.
use crate::handoff::Handoff;
use crate::images::Images;
use crate::keys::{self, Move, is, is_back_tab, is_ctrl_c, is_tab};
use crate::live::{Changed, Live};
use crate::model::{ChatThread, LiveRun};
use crate::source::{Answer, Commands, Source};
use crate::theme::Theme;
use crate::views::{self, Ctx, Reply, Route, View};
use gizai_core::model::{Project, Task, TaskFilter};
use gizai_core::team::TeamSummary;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::collections::BTreeMap;

/// What every view may read: loaded at the start, and again as Hersir says it changed (`App::refresh`).
#[derive(Debug, Clone, Default)]
pub struct Data {
    pub you_id: String,
    pub teams: Vec<TeamSummary>,
    pub projects: Vec<Project>,
    /// Every open card, on every team's board.
    pub tasks: Vec<Task>,
    /// The runs that work now.
    pub live: Vec<LiveRun>,
    /// Every chat: the Inbox counts those that wait for you.
    pub chats: Vec<ChatThread>,
    /// What couldn't be loaded, as sentences.
    pub problems: Vec<String>,
    /// What couldn't be loaded, by its command: `problems` comes from it.
    failed: BTreeMap<&'static str, String>,
    /// When it was loaded (ms): "2h ago" counts from here.
    pub now: i64,
    /// Whether this terminal draws pictures: not Hersir's data, the terminal's; asked once, when a view first wants
    /// them (`App::wants_images`), and never loaded again.
    pub images: Images,
}

/// The commands `Data` loads whose failure it shows, in the order `problems` lists them.
const LOADS: &[&str] = &["you_id", "list_teams", "list_projects", "list_tasks", "live_runs"];

impl Data {
    pub fn load(source: &dyn Source) -> Data {
        let mut data = Data::default();
        data.refresh(source, &Changed::everything());
        data
    }

    /// Loads again what `changed` may have changed: each read whose tables it names (`live::reads`), the runs at work
    /// after `runs-changed`, everything after `Changed::everything`. What fails keeps what it had, and says why in
    /// `problems` until it loads again.
    pub fn refresh(&mut self, source: &dyn Source, changed: &Changed) {
        fn keep<T>(answer: Answer<T>, into: &mut T, cmd: &'static str, failed: &mut BTreeMap<&'static str, String>) {
            match answer {
                Ok(value) => {
                    *into = value;
                    failed.remove(cmd);
                }
                Err(e) => {
                    failed.insert(cmd, e.0);
                }
            }
        }
        let failed = &mut self.failed;
        if changed.all {
            keep(source.you_id(), &mut self.you_id, "you_id", failed);
        }
        if changed.read("list_teams") {
            keep(source.list_teams(), &mut self.teams, "list_teams", failed);
        }
        if changed.read("list_projects") {
            keep(source.list_projects(), &mut self.projects, "list_projects", failed);
        }
        if changed.read("list_tasks") {
            keep(source.list_tasks(&TaskFilter { project_id: None, open_only: false }), &mut self.tasks, "list_tasks", failed);
        }
        if changed.all || changed.runs {
            keep(source.live_runs(), &mut self.live, "live_runs", failed);
        }
        // as the window's Inbox: chats that can't be loaded count as none, and say nothing
        if changed.read("list_chat_threads") {
            self.chats = source.list_chat_threads().unwrap_or_default();
        }
        self.problems = LOADS.iter().filter_map(|cmd| self.failed.get(cmd).cloned()).collect();
        self.now = crate::demo::now_ms();
    }

    /// An agent works on the card now.
    pub fn working(&self, task_id: &str) -> bool {
        self.live.iter().any(|r| r.task_id == task_id)
    }

    /// The card needs you: on hold (unless its question is with the Chief), or in Review or Deploy on you. The window's
    /// `needsYou` (src/lib/inbox.ts, ported in `inbox`) and gizai-core's `tasks::needs_you`.
    pub fn needs_you(&self, t: &Task) -> bool {
        crate::inbox::needs_you(t, &self.you_id)
    }

    /// What needs you, as the window's Inbox counts it (`inboxCount` in src/lib/inbox.ts): the cards that need you and
    /// the chats that wait for you. The Inbox lists as many (`inbox::Sections::count`).
    pub fn needs_count(&self) -> usize {
        let open: Vec<&Task> = self.tasks.iter().filter(|t| t.archived_at.is_none()).collect();
        open.iter().filter(|t| self.needs_you(t)).count() + crate::inbox::waiting_chats(&self.chats).len()
    }

    /// How many agents work now: the runs that work now (`live_runs`).
    pub fn at_work(&self) -> usize {
        self.live.len()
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
    /// Where the status bar's "at work" count was drawn: a click opens At work.
    pub at_work: Rect,
    /// What Hersir said changed since the last `refresh`.
    pub pending: Changed,
    /// The status line's message, until the next key: Hersir's sentence for a call it refused, or why reconnecting
    /// doesn't work (`Source::take_notice`).
    pub notice: Option<String>,
    /// What a view asked to hand off (your editor, your shell, a file's app, the browser): the program does it
    /// (`main.rs`), never a test.
    pub handoff: Option<Handoff>,
    /// The pictures the last draw showed (`View::picture`).
    pub pictures: Vec<String>,
    /// A view asked for `$EDITOR` (`Reply::Edit`): its pane and the text to start with. The program suspends the screen,
    /// runs the editor and hands the text back (`edited`); a test can do the same.
    pub edit: Option<(usize, String)>,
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
        let notice = source.take_notice();
        App {
            source,
            theme,
            data,
            panes,
            focus,
            help: false,
            help_top: 0,
            quit: false,
            areas: Vec::new(),
            tabs: Vec::new(),
            at_work: Rect::default(),
            pending: Changed::default(),
            notice,
            handoff: None,
            pictures: Vec::new(),
            edit: None,
        }
    }

    /// The focused pane's top view.
    pub fn view(&self) -> &dyn View {
        self.panes[self.focus].stack.last().expect("a pane always has a view").as_ref()
    }

    /// What the source said (from its own thread, through the program's loop): an event adds what it changed to
    /// `pending`, which `refresh` loads before the next draw; a lost connection shows in the status bar by itself.
    pub fn live(&mut self, live: Live) {
        self.pending.add(&live);
        self.take_notice();
    }

    /// Loads again what changed since the last time (`pending`): the shared data, then each view in each pane (also
    /// those under the top one, which show again on Esc), each where it was: the same card, the same place.
    pub fn refresh(&mut self) {
        let changed = std::mem::take(&mut self.pending);
        if changed.is_empty() {
            return;
        }
        self.data.refresh(&*self.source, &changed);
        let focus = self.focus;
        let App { source, data, theme, panes, .. } = self;
        for (i, pane) in panes.iter_mut().enumerate() {
            let ctx = Ctx { source: &**source, data, theme, focused: i == focus };
            for view in pane.stack.iter_mut() {
                view.changed(&changed, &ctx);
            }
        }
        self.take_notice();
    }

    /// The source's newest message for the status line, when it has one.
    fn take_notice(&mut self) {
        if let Some(notice) = self.source.take_notice() {
            self.notice = Some(notice);
        }
    }

    pub fn key(&mut self, k: KeyEvent) {
        if k.kind == KeyEventKind::Release {
            return;
        }
        // a key: the last message has been seen; a call this key makes may say a new one
        self.notice = None;
        self.key_inner(k);
        // what the key wrote loads again at once (Hersir's own events say so too, a moment later)
        self.refresh();
        self.take_notice();
    }

    /// The editor closed (`edit`): the text it saved goes to the view that asked for it, or why it didn't open.
    pub fn edited(&mut self, pane: usize, text: Result<String, String>) {
        if pane >= self.panes.len() {
            return;
        }
        let reply = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: pane == self.focus };
            self.panes[pane].top().edited(text, &ctx)
        };
        self.reply(pane, reply);
        self.refresh();
        self.take_notice();
    }

    /// `i`: the Inbox, in the board's pane, focused. One open already comes to the top (the views over it close).
    pub fn open_inbox(&mut self) {
        let pane = self.panes.iter().position(|p| p.stack.first().is_some_and(|v| v.info().name == "board")).unwrap_or(self.focus);
        self.focus = pane;
        if let Some(at) = self.panes[pane].stack.iter().position(|v| v.info().name == "inbox") {
            self.panes[pane].stack.truncate(at + 1);
            return;
        }
        self.reply(pane, Reply::Open(Route::to("inbox")));
    }

    fn key_inner(&mut self, k: KeyEvent) {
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
            if is(&k, 'i') {
                self.open_inbox();
                return;
            }
            if is(&k, 'w') {
                self.open_at_work();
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
        self.mouse_inner(m);
        self.refresh();
        self.take_notice();
    }

    fn mouse_inner(&mut self, m: MouseEvent) {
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
        if click && self.at_work.contains(at) {
            self.open_at_work();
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
            Reply::Hand(handoff) => self.handoff = Some(handoff),
            Reply::Say(sentence) => self.notice = Some(sentence),
            Reply::Wrote(tables) => self.pending.tables.extend(tables.iter().map(|t| t.to_string())),
            Reply::Edit(text) => self.edit = Some((pane, text)),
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

    /// At work (`w`, or a click on the status bar's count): in the board's pane, which gets the focus; over the view it
    /// shows, unless that is At work already.
    pub fn open_at_work(&mut self) {
        let pane = self.panes.iter().position(|p| p.stack.first().is_some_and(|v| v.info().name == "board")).unwrap_or(self.focus);
        self.focus = pane;
        if self.panes[pane].top().info().name != "work" {
            self.reply(pane, Reply::Open(Route::to("work")));
        }
    }

    /// Back to the view under the top one; the pane's first view stays.
    fn back(&mut self, pane: usize) {
        if self.panes[pane].stack.len() > 1 {
            self.panes[pane].stack.pop();
        }
    }

    /// A view wants pictures and the terminal hasn't been asked yet: the program asks it (`images::detect`).
    pub fn wants_images(&self) -> bool {
        matches!(self.data.images, Images::Unknown) && self.panes.iter().any(|p| p.stack.last().is_some_and(|v| v.wants_images()))
    }

    /// After your editor or shell: everything loads again (a worktree may have changed), on the same views.
    pub fn back_from_handoff(&mut self) {
        self.pending = Changed::everything();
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
