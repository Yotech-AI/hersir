//! The app: the data every view shares, the panes with their views, the focus, and where keys and the mouse go.
//!
//! Keys: while the Chief's pane has the focus with its session open (`View::terminal`), every key is its CLI's (Ctrl+C
//! too) but Ctrl+], which leaves the pane (in `hersir-tui chief`: closes, the session running on); `>`, at any time,
//! the pane answers with the command line, where `>` typed first goes back to the CLI as one `>`. A command run
//! from there that asks questions (`>card add`) or a list to pick from takes the keys and a paste, Ctrl+] too, until it
//! closes. Ctrl+C in the command line or the questions over the Chief's pane closes them, as Esc; else Ctrl+C always
//! closes. While `?` shows the keys, Esc or ? hides them. While the questions or the command line are open (`>`, `/`,
//! a pick), every other key is theirs. While a view takes typed text (a find, an answer), every other key is the view's.
//! Else q closes, ? shows the keys, i opens the Inbox (in the board's pane), `>` opens the command line, Tab and
//! Shift+Tab move the focus between the sidebar (while shown) and the panes, and the rest goes to the focused pane's view
//! (or the sidebar); Esc that the view doesn't use goes back to the view under it, `/` it doesn't use opens the search
//! over the cards, `z` the Chief's pane full screen (`zoom`) and `y` the Chief's calls that wait for your OK (`a` is a
//! card's actions on the board, a card and a run's log). Each of these keys is where `[keys]` in config.toml put it
//! (`Bindings::read`; the command key and Ctrl+] in the Chief's pane too). GA-432: Alt+1…9, Ctrl+PgDn and Ctrl+PgUp show
//! one of the Chief's sessions (its pane's tabs), from anywhere but the keys, the command line and the questions, the
//! Chief's pane included; they never reach its CLI.
use crate::cmdline::{self, CmdLine, Out};
use crate::config::{ChiefSide, Settings, Start, State};
use crate::form::{self, Form};
use crate::commands::{Call, Command};
use crate::handoff::Handoff;
use crate::images::Images;
use crate::keys::{self, Move, is, is_back_tab, is_ctrl_c, is_tab};
use crate::live::{Changed, Live};
use crate::outside::Reported;
use crate::model::{ChatThread, LiveRun};
use crate::source::{Answer, Commands, Source};
use crate::sidebar::{SECTIONS, Sidebar};
use crate::theme::Theme;
use crate::views::{self, About, Act, Ctx, Reply, Route, View, Write};
use gizai_core::model::{Client, Project, Task, TaskFilter};
use gizai_core::team::TeamSummary;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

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
    /// Every client: the search finds them, and the project questions pick from them.
    pub clients: Vec<Client>,
    /// What couldn't be loaded, as sentences.
    pub problems: Vec<String>,
    /// What couldn't be loaded, by its command: `problems` comes from it.
    failed: BTreeMap<&'static str, String>,
    /// When it was loaded (ms): "2h ago" counts from here.
    pub now: i64,
    /// Whether this terminal draws pictures: not Hersir's data, the terminal's; asked once, when a view first wants
    /// them (`App::wants_images`), and never loaded again.
    pub images: Images,
    /// hersir-tui's settings (`config.toml`): not Hersir's data either; the views read your keys (`keys`) and the CLI
    /// the Chief in the terminal runs on (`runs_on`) here. The defaults until `App::configure`.
    pub settings: Settings,
    /// GA-432: `hersir-tui chief` (`App::only_chief`, its one pane shown): the Chief's pane draws what needs you and the
    /// agents at work in its header line, as the status bar does, and there is no status bar. Set before each draw
    /// (`ui::draw`).
    pub chief_alone: bool,
    /// The status line's message (`App::notice`) as it was at the draw: in `hersir-tui chief` the Chief's header shows it
    /// in place of the counts.
    pub notice: Option<String>,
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
        // the board, the sidebar and the pickers don't show a project's counts: a card's write doesn't load them again
        // (the Projects list, a project's page and a client's page load their own, with the counts)
        if changed.read_without_counts("list_projects") {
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
        // the search's and the pickers' clients: as the chats, what can't be loaded says nothing (the board doesn't need
        // them); their counts aren't shown, so a card's or a project's write doesn't load them again (the Clients list
        // loads its own, with the counts)
        if changed.read_without_counts("list_clients") && let Ok(clients) = source.list_clients() {
            self.clients = clients;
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

/// A pane: its views, the top one shown; hidden (`>board hide`) it takes no room and Tab passes it.
pub struct Pane {
    pub stack: Vec<Box<dyn View>>,
    pub hidden: bool,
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
    /// What happened (`Reply::Note`), in a box over the status bar until the next key or click.
    pub note: Option<String>,
    /// What a view asked to hand off (your editor, your shell, a file's app, the browser): the program does it
    /// (`main.rs`), never a test.
    pub handoff: Option<Handoff>,
    /// The pictures the last draw showed (`View::picture`).
    pub pictures: Vec<String>,
    /// A view asked for `$EDITOR` (`Reply::Edit`): its pane and the text to start with. The program suspends the screen,
    /// runs the editor and hands the text back (`edited`); a test can do the same.
    pub edit: Option<(usize, String)>,
    /// The command line (`>`), the search (`/`) or a list to pick from, while open.
    pub cmd: Option<CmdLine>,
    /// The commands run this session, oldest first: ↑ on an empty prompt's first row brings them back.
    pub history: Vec<String>,
    /// The sidebar (`>sidebar`).
    pub side: Sidebar,
    /// The command line was opened from this pane's terminal (`>`, at any time): `>` typed first goes back to it.
    pub cmd_term: Option<usize>,
    /// `hersir-tui chief`: only the Chief's pane, full screen; Ctrl+] closes hersir-tui (the session keeps running in
    /// Hersir). A command that shows another pane (`>board show`, `>card GA-12`) turns it into the full layout.
    pub only_chief: bool,
    /// Questions (`Reply::Form`: a new card, a title, a comment, a confirmation), while open: every key is theirs.
    pub form: Option<Form>,
    /// What to do with the text your editor saves (`Reply::Write`: a card's description).
    write_then: Option<views::Saved>,
    /// Whether the terminal has the focus, as it says (focus events, asked for with `bell = true`); None until it says.
    pub terminal_focus: Option<bool>,
    /// `state.toml`, where whether the sidebar shows is kept (`keep_state_in`); None: nowhere (tests, the demo's screens).
    state_file: Option<PathBuf>,
    /// Whether the sidebar showed as `state_file` last kept it.
    kept_sidebar: bool,
}

/// `App::edit`'s pane for the questions' editor (`Form::edited`) and for a `Reply::Write`: no pane's view gets it.
const FORM_EDIT: usize = usize::MAX;
const WRITE_EDIT: usize = usize::MAX - 1;

/// The panes and the view each starts with.
const PANES: &[&str] = &["chief", "board"];

impl App {
    pub fn new(source: Box<dyn Source>, theme: Theme) -> App {
        let data = Data::load(&*source);
        let panes = {
            let ctx = Ctx { source: &*source, data: &data, theme: &theme, focused: false };
            PANES.iter().filter_map(|name| views::open(&Route::to(name), &ctx)).map(|v| Pane { stack: vec![v], hidden: false }).collect::<Vec<_>>()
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
            note: None,
            handoff: None,
            pictures: Vec::new(),
            edit: None,
            cmd: None,
            history: Vec::new(),
            side: Sidebar::default(),
            cmd_term: None,
            only_chief: false,
            form: None,
            write_then: None,
            terminal_focus: None,
            state_file: None,
            kept_sidebar: false,
        }
    }

    /// `hersir-tui chief`: only the Chief's pane, full screen, with the focus, on the default session.
    pub fn chief_only(&mut self) {
        self.chief_only_on(None);
    }

    /// GA-432: `hersir-tui chief [<name>]`: only the Chief's pane, full screen, with the focus, on the session `name` (`DSO`)
    /// or the default (None). It opens at the pane's first draw.
    pub fn chief_only_on(&mut self, name: Option<&str>) {
        let Some(chief) = self.pane_of("chief") else { return };
        for (i, pane) in self.panes.iter_mut().enumerate() {
            pane.hidden = i != chief;
        }
        self.focus = chief;
        self.only_chief = true;
        if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            if let Some(view) = self.panes[chief].stack.first_mut() {
                view.command("own", Some(name), &ctx);
            }
        }
    }

    /// `config.toml`'s settings: the views read them from `data.settings` (your keys, the Chief's CLI); the layout is set
    /// here: the Chief's pane on the right (after the board's, for Tab and the panes' names too) or hidden (`off`, until
    /// `>chief` or `z`), and the view it opens on (the board, the Inbox, or the Chief's pane with the focus).
    pub fn configure(&mut self, settings: Settings) {
        if let Some(chief) = self.pane_of("chief") {
            match settings.chief {
                ChiefSide::Left => {}
                ChiefSide::Right => {
                    let pane = self.panes.remove(chief);
                    self.panes.push(pane);
                }
                ChiefSide::Off => self.panes[chief].hidden = true,
            }
        }
        let start = settings.start;
        self.data.settings = settings;
        self.focus = self.main_pane();
        match start {
            Start::Board => {}
            Start::Inbox => self.open_inbox(),
            Start::Chief => {
                if let Some(chief) = self.pane_of("chief") {
                    self.show_pane(chief);
                }
            }
        }
    }

    /// Keeps whether the sidebar shows in `path` (`state.toml`) from now on, written each time it changes; it starts as
    /// it was kept there (`show`: false for `hersir-tui chief`, which starts with the Chief's pane alone).
    pub fn keep_state_in(&mut self, path: PathBuf, show: bool) {
        let shown = show && State::read(&path).sidebar;
        self.side.shown = shown;
        self.kept_sidebar = shown;
        self.state_file = Some(path);
    }

    /// The sidebar was shown or hidden since it was last kept: `state.toml` says so now. Why it couldn't shows in the
    /// status line.
    fn keep_sidebar(&mut self) {
        let Some(path) = &self.state_file else { return };
        if self.side.shown == self.kept_sidebar {
            return;
        }
        self.kept_sidebar = self.side.shown;
        if let Err(e) = (State { sidebar: self.side.shown }).write(path) {
            self.notice = Some(format!("Couldn't keep whether the sidebar shows in {}: {e}", path.display()));
        }
    }

    /// What the Chief's CLI says about itself in its pane (its own OSC 7501), while its session is open.
    pub fn chief_reported(&self) -> Option<Reported> {
        let i = self.pane_of("chief")?;
        self.panes[i].stack.iter().find_map(|v| v.reported())
    }

    /// The pane that starts with the view `name`.
    pub fn pane_of(&self, name: &str) -> Option<usize> {
        self.panes.iter().position(|p| p.stack.first().is_some_and(|v| v.info().name == name))
    }

    /// The focused pane's top view is a terminal (the Chief's, its session open), and the keys go to it: not while the
    /// keys, the command line or the questions (`>card add` typed in the pane) are open over it.
    pub fn in_terminal(&self) -> bool {
        !self.help && self.cmd.is_none() && self.form.is_none() && !self.side.focused && self.view().terminal()
    }

    /// The focused pane's top view.
    pub fn view(&self) -> &dyn View {
        self.panes[self.focus].stack.last().expect("a pane always has a view").as_ref()
    }

    /// What the source said (from its own thread, through the program's loop): an event adds what it changed to
    /// `pending`, which `refresh` loads before the next draw; a lost connection shows in the status bar by itself.
    pub fn live(&mut self, live: Live) {
        match &live {
            Live::Output { id, seq, data } => return self.output(id, *seq, data),
            Live::Taken { id, by } => return self.taken(id, by),
            _ => {}
        }
        self.pending.add(&live);
        self.take_notice();
    }

    /// A terminal's output, to every view (the Chief's pane takes its own terminal's), at once: nothing loads again.
    fn output(&mut self, id: &str, seq: u64, bytes: &[u8]) {
        let focus = self.focus;
        let App { source, data, theme, panes, .. } = self;
        for (i, pane) in panes.iter_mut().enumerate() {
            let ctx = Ctx { source: &**source, data, theme, focused: i == focus };
            for view in pane.stack.iter_mut() {
                view.output(id, seq, bytes, &ctx);
            }
        }
    }

    /// GA-423: another place took a terminal (`terminal-taken`), to every view, at once and in its order with the
    /// output: the Chief's pane says where its terminal shows now.
    fn taken(&mut self, id: &str, by: &str) {
        let focus = self.focus;
        let App { source, data, theme, panes, .. } = self;
        for (i, pane) in panes.iter_mut().enumerate() {
            let ctx = Ctx { source: &**source, data, theme, focused: i == focus };
            for view in pane.stack.iter_mut() {
                view.taken(id, by, &ctx);
            }
        }
    }

    /// What the source said by itself without a thread (`Source::take_live`: the demo's terminal), as `live`; whether
    /// anything came.
    pub fn pump(&mut self) -> bool {
        let lives = self.source.take_live();
        let any = !lives.is_empty();
        for live in lives {
            self.live(live);
        }
        any
    }

    /// Loads again what changed since the last time (`pending`): the shared data, then each view in each pane (also
    /// those under the top one, which show again on Esc), each where it was: the same card, the same place.
    pub fn refresh(&mut self) {
        self.pump();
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
        self.note = None;
        self.key_inner(k);
        // what the key wrote loads again at once (Hersir's own events say so too, a moment later)
        self.refresh();
        self.take_notice();
        self.tick();
        self.keep_sidebar();
    }

    /// The first-time setup over the board, when it waits (GA-444): the program asks once, as it starts, and not with
    /// `--demo` or in `hersir chief`.
    pub fn offer_setup(&mut self) {
        let offered = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            crate::setup::offer(&ctx)
        };
        if let Some(form) = offered {
            self.command_reply(form);
        }
    }

    /// The command line's finder still matches, or its items still come in, or the questions look something up or make
    /// something: the program draws again soon (`tick`).
    pub fn busy(&self) -> bool {
        self.cmd.as_ref().is_some_and(|c| c.busy()) || self.form.as_ref().is_some_and(|f| f.busy())
    }

    /// When a pane's view wants `tick` though nothing happens (`View::due`): the program comes back then.
    pub fn due(&self) -> Option<Instant> {
        self.panes.iter().filter_map(|p| p.stack.last()?.due()).min()
    }

    /// Whether a view comes back by itself (`View::due`): Settings while a pairing or a sign-in waits.
    pub fn ticking(&self) -> bool {
        self.due().is_some()
    }

    /// What the panes' views have due (`View::tick`), then matches for a moment (`cmdline::WORK`) so drawing and keys
    /// never wait for it; whether what the command line shows changed.
    pub fn tick(&mut self) -> bool {
        for (i, pane) in self.panes.iter_mut().enumerate() {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: i == self.focus };
            pane.top().tick(&ctx);
        }
        let form = self.form.as_mut().is_some_and(|f| f.work(Some(cmdline::WORK)));
        // what the questions look up, or make (the first-time setup): the next step of it
        let out = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            self.form.as_mut().and_then(|f| f.go_on(&ctx))
        };
        let went_on = out.is_some();
        if let Some(out) = out {
            self.form_out(out);
            self.refresh();
        }
        self.cmd.as_mut().is_some_and(|c| c.work(Some(cmdline::WORK))) || form || went_on
    }

    /// The editor closed (`edit`): the text it saved goes to the view that asked for it, or why it didn't open.
    pub fn edited(&mut self, pane: usize, text: Result<String, String>) {
        if pane == FORM_EDIT || pane == WRITE_EDIT {
            self.edited_here(pane, text);
            self.refresh();
            self.take_notice();
            return;
        }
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

    /// What the editor saved for the questions, or for a `Reply::Write`.
    fn edited_here(&mut self, pane: usize, text: Result<String, String>) {
        let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
        if pane == FORM_EDIT {
            let Some(f) = self.form.as_mut() else { return };
            let out = f.edited(text, &ctx);
            self.form_out(out);
            return;
        }
        let Some(then) = self.write_then.take() else { return };
        let reply = match text {
            Ok(saved) => then(saved, &ctx),
            Err(why) => Reply::Say(why),
        };
        self.command_reply(reply);
    }

    /// A key while the questions are open.
    fn form_key(&mut self, k: KeyEvent) {
        let out = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            match self.form.as_mut() {
                Some(f) => f.key(k, &ctx),
                None => return,
            }
        };
        self.form_out(out);
    }

    fn form_out(&mut self, out: form::Out) {
        match out {
            form::Out::Stay => {}
            form::Out::Close => self.form = None,
            form::Out::Edit(text) => self.edit = Some((FORM_EDIT, text)),
            form::Out::Reply(reply) => {
                self.form = None;
                self.command_reply(reply);
            }
        }
    }

    /// `i`: the Inbox, in the board's pane, focused. One open already comes to the top (the views over it close).
    pub fn open_inbox(&mut self) {
        let pane = self.main_pane();
        self.show_pane(pane);
        if let Some(at) = self.panes[pane].stack.iter().position(|v| v.info().name == "inbox") {
            self.panes[pane].stack.truncate(at + 1);
            return;
        }
        self.reply(pane, Reply::Open(Route::to("inbox")));
    }

    fn key_inner(&mut self, k: KeyEvent) {
        // Ctrl+] leaves the Chief's pane, whatever it shows (in `hersir-tui chief` it closes hersir-tui); not while the
        // keys, the command line or the questions are open over it: they have every key
        let over = self.help || self.cmd.is_some() || self.form.is_some();
        if self.data.settings.keys.is_leave(&k) && !over && !self.side.focused && self.view().info().name == "chief" {
            self.leave();
            return;
        }
        // GA-432: the Chief's tabs' keys (Alt+1…9, Ctrl+PgDn, Ctrl+PgUp) show one of its sessions, from anywhere, the
        // Chief's pane with the focus; they never reach its CLI
        if !over && let Some(tab) = self.data.settings.keys.tab(&k) {
            self.act(Act { view: "chief", card: None, command: "tab", arg: Some(tab.arg()) });
            return;
        }
        // the Chief's CLI gets every other key, Ctrl+C too
        if self.in_terminal() {
            let i = self.focus;
            let reply = {
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                self.panes[i].top().key(k, &ctx)
            };
            self.reply(i, reply);
            return;
        }
        // Ctrl+C in the command line opened from the Chief's pane closes it, as Esc: the CLI's Ctrl+C is close at hand
        if is_ctrl_c(&k) && self.cmd.is_some() && self.cmd_term.is_some() {
            self.cmd = None;
            self.cmd_term = None;
            return;
        }
        // so does it close the questions a command typed there asked (`>card add`): nothing is made, the pane has the keys
        if is_ctrl_c(&k) && !self.help && !self.side.focused && self.view().terminal() && let Some(form) = &self.form {
            let out = form.close();
            self.form_out(out);
            return;
        }
        if is_ctrl_c(&k) {
            self.quit = true;
            return;
        }
        // hersir-tui's own keys from here, as `[keys]` moved them (`Bindings::read`); what takes text (the questions, the
        // command line, a view's find) gets each key as it is
        let text = !self.help && (self.form.is_some() || self.cmd.is_some() || (self.view().typing() && !self.side.focused));
        let k = if text { k } else { self.data.settings.keys.read(k) };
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
        if self.form.is_some() {
            self.form_key(k);
            return;
        }
        if self.cmd.is_some() {
            self.cmd_key(k);
            return;
        }
        if !self.view().typing() || self.side.focused {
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
            if is(&k, '>') {
                self.open_cmd(">", None);
                return;
            }
            if is_tab(&k) {
                self.cycle(true);
                return;
            }
            if is_back_tab(&k) {
                self.cycle(false);
                return;
            }
            if self.side.focused {
                self.side_key(k);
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
            Reply::Ignored if is(&k, '/') => self.open_cmd("/", None),
            Reply::Ignored if is(&k, 'z') => self.zoom(),
            Reply::Ignored if is(&k, 'y') => self.chief_calls(),
            other => self.reply(i, other),
        }
    }

    /// Ctrl+] in the Chief's pane: the board's pane gets the focus, shown again when it was hidden (`z`, `>board
    /// hide`). In `hersir-tui chief`: hersir-tui closes; the session keeps running in Hersir.
    fn leave(&mut self) {
        if self.only_chief {
            self.quit = true;
            return;
        }
        let board = self.main_pane();
        self.show_pane(board);
    }

    /// `z`: the Chief's pane full screen, with the focus (the board's pane hidden); with the board hidden, it comes back.
    pub fn zoom(&mut self) {
        let Some(chief) = self.pane_of("chief") else { return };
        let board = self.main_pane();
        if board == chief {
            return;
        }
        if self.panes[board].hidden {
            self.show_pane(board);
        } else {
            self.panes[board].hidden = true;
            self.show_pane(chief);
        }
    }

    /// `y`: the Chief's calls that wait for your OK, in its pane.
    fn chief_calls(&mut self) {
        self.act(Act { view: "chief", card: None, command: "approve", arg: None });
    }

    /// A paste (the terminal's bracketed paste): the Chief's CLI takes it whole while you type there; the questions, the
    /// command line or a view that takes text gets its characters (a line break as a space); elsewhere it does nothing.
    pub fn paste(&mut self, text: &str) {
        self.notice = None;
        self.note = None;
        let chars = || text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).filter(|c| !c.is_control());
        if self.help {
        } else if self.form.is_some() {
            for c in chars() {
                self.form_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
        } else if self.cmd.is_some() {
            for c in chars() {
                self.cmd_key_inner(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
        } else if self.in_terminal() {
            let i = self.focus;
            let reply = {
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                self.panes[i].top().paste(text, &ctx)
            };
            self.reply(i, reply);
        } else if !self.side.focused && self.view().typing() {
            for c in chars() {
                self.key_inner(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
        }
        self.refresh();
        self.take_notice();
        self.tick();
        self.keep_sidebar();
    }

    /// Tab (forward) and Shift+Tab: the sidebar while shown, then each pane not hidden.
    fn cycle(&mut self, forward: bool) {
        let mut stops: Vec<Option<usize>> = Vec::new();
        if self.side.shown {
            stops.push(None);
        }
        stops.extend((0..self.panes.len()).filter(|&i| !self.panes[i].hidden).map(Some));
        if stops.is_empty() {
            return;
        }
        let now = if self.side.focused { None } else { Some(self.focus) };
        let at = stops.iter().position(|s| *s == now).unwrap_or(0);
        let n = stops.len();
        match stops[if forward { (at + 1) % n } else { (at + n - 1) % n }] {
            None => self.side.focused = true,
            Some(i) => {
                self.side.focused = false;
                self.focus = i;
            }
        }
    }

    /// A key while the sidebar has the focus: ↑ ↓ (k j), g G choose a section, Enter opens it, Esc gives the focus
    /// back to the pane, `/` searches.
    fn side_key(&mut self, k: KeyEvent) {
        let last = SECTIONS.len() - 1;
        match keys::movement(&k) {
            Some(Move::Up) => self.side.at = self.side.at.saturating_sub(1),
            Some(Move::Down) => self.side.at = (self.side.at + 1).min(last),
            Some(Move::Top | Move::PageUp) => self.side.at = 0,
            Some(Move::Bottom | Move::PageDown) => self.side.at = last,
            _ if k.code == KeyCode::Enter => self.open_section(self.side.at),
            _ if k.code == KeyCode::Esc => self.side.focused = false,
            _ if is(&k, '/') => self.open_cmd("/", None),
            _ => {}
        }
    }

    /// Opens a section in the main pane, which gets the focus; a floating sidebar hides.
    pub fn open_section(&mut self, i: usize) {
        let Some(s) = SECTIONS.get(i) else { return };
        self.side.at = i;
        self.go(s.route);
        if self.side.floating {
            self.side.shown = false;
        }
    }

    /// The section open in the main pane: the last of its views that opens one (an Inbox over the board: Inbox).
    pub fn open_section_index(&self) -> Option<usize> {
        let pane = self.panes.get(self.main_pane())?;
        pane.stack.iter().rev().find_map(|v| SECTIONS.iter().position(|s| s.route == v.info().name))
    }

    /// What is in view, for the commands that take the one in view: the focused pane's top view, then the main pane's,
    /// then its first (the board: its project and team).
    pub fn about(&self) -> About {
        let mut about = About::default();
        let main = self.main_pane();
        let views = [self.panes[self.focus].stack.last(), self.panes[main].stack.last(), self.panes[main].stack.first()];
        for v in views.into_iter().flatten() {
            let a = v.about();
            about.card = about.card.or(a.card);
            about.project = about.project.or(a.project);
            about.team = about.team.or(a.team);
            about.client = about.client.or(a.client);
            about.agent = about.agent.or(a.agent);
        }
        about
    }

    /// Opens the command line: `>` with `text` after it (`>card ` asks for a card), or `/` the search.
    pub fn open_cmd(&mut self, how: &str, at: Option<String>) {
        let about = self.about();
        let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
        self.cmd = Some(match how.strip_prefix('>') {
            Some(text) => CmdLine::command(text, at, &ctx, &about),
            None => CmdLine::search(&ctx, &about),
        });
    }

    /// A key for the command line: what it chose runs here. Opened from the Chief's terminal, `>` typed first closes it
    /// and types one `>` there.
    fn cmd_key(&mut self, k: KeyEvent) {
        if let Some(pane) = self.cmd_term
            && self.data.settings.keys.is_command(&k)
            && self.cmd.as_ref().is_some_and(|c| c.text.is_empty())
        {
            self.cmd = None;
            self.cmd_term = None;
            // the command key typed again: the CLI gets it as a character (`>>` types a `>`)
            let KeyCode::Char(c) = k.code else { return };
            let reply = {
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: pane == self.focus };
                self.panes[pane].top().command("type", Some(&c.to_string()), &ctx)
            };
            self.reply(pane, reply);
            return;
        }
        self.cmd_key_inner(k);
    }

    fn cmd_key_inner(&mut self, k: KeyEvent) {
        let about = self.about();
        let out = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            match self.cmd.as_mut() {
                Some(cmd) => cmd.key(k, &ctx, &about, &self.history),
                None => return,
            }
        };
        self.cmd_out(out, about);
    }

    fn cmd_out(&mut self, out: Out, about: About) {
        if !matches!(out, Out::Stay) {
            self.cmd_term = None;
        }
        match out {
            Out::Stay | Out::Chosen(_) => {}
            Out::Close => self.cmd = None,
            Out::Say(sentence) => {
                self.cmd = None;
                self.notice = Some(sentence);
            }
            Out::Run(command, arg, line) => {
                self.cmd = None;
                self.remember(line);
                self.run_command(command, arg, about);
            }
            Out::Reply(reply, line) => {
                self.cmd = None;
                if let Some(line) = line {
                    self.remember(line);
                }
                self.command_reply(reply);
            }
        }
    }

    fn remember(&mut self, line: String) {
        self.history.retain(|l| *l != line);
        self.history.push(line);
    }

    /// Runs a command with its argument (an item's id); what it answers happens in the main pane.
    pub fn run_command(&mut self, command: &'static Command, arg: Option<String>, about: About) {
        let reply = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            (command.run)(&Call { arg, about }, &ctx)
        };
        self.command_reply(reply);
    }

    /// What a command or a picked item answered: a view to open goes to the main pane, which gets the focus.
    fn command_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Open(_) | Reply::Back | Reply::Edit(_) => {
                let pane = self.main_pane();
                self.show_pane(pane);
                self.reply(pane, reply);
            }
            Reply::All(replies) => {
                for r in replies {
                    self.command_reply(r);
                }
            }
            other => self.reply(self.focus, other),
        }
    }

    /// The board's pane: where the Inbox, At work, cards and commands open.
    pub fn main_pane(&self) -> usize {
        self.panes.iter().position(|p| p.stack.first().is_some_and(|v| v.info().name == "board")).unwrap_or(self.focus)
    }

    /// Shows a pane (when hidden) and gives it the focus.
    fn show_pane(&mut self, i: usize) {
        self.panes[i].hidden = false;
        self.focus = i;
        self.side.focused = false;
        // `hersir-tui chief`: another pane shown turns it into the full layout
        if self.only_chief && self.pane_of("chief") != Some(i) {
            self.only_chief = false;
        }
    }

    /// One of Hersir's sections in the main pane: the board (the views over it close), the Inbox, At work, or another
    /// section's view (Projects, Clients, Team, Agents, People, Labels, Memory, Docs, Usage, Settings): one open there
    /// already comes to the top, else it opens over the board (Esc goes back to the board).
    fn go(&mut self, route: &str) {
        match route {
            "inbox" => self.open_inbox(),
            "work" => self.open_at_work(),
            "board" => {
                let pane = self.main_pane();
                self.show_pane(pane);
                self.panes[pane].stack.truncate(1);
            }
            other => {
                let pane = self.main_pane();
                self.show_pane(pane);
                if let Some(at) = self.panes[pane].stack.iter().rposition(|v| v.info().name == other) {
                    self.panes[pane].stack.truncate(at + 1);
                    return;
                }
                let Some(info) = views::VIEWS.iter().find(|v| v.name == other) else { return };
                // Team shows the board's team
                let route = if info.name == "teams" { Route { view: info.name, id: self.about().team } } else { Route::to(info.name) };
                self.panes[pane].stack.truncate(1);
                self.reply(pane, Reply::Open(route));
            }
        }
    }

    /// A view's command: the view comes to the top of the main pane (opened for its card when it isn't there), focused,
    /// and does it.
    fn act(&mut self, act: Act) {
        let pane = self.pane_of(act.view).unwrap_or_else(|| self.main_pane());
        self.show_pane(pane);
        let at = self.panes[pane].stack.iter().rposition(|v| v.info().name == act.view && (act.card.is_none() || v.about().card == act.card));
        match at {
            Some(i) => self.panes[pane].stack.truncate(i + 1),
            None => {
                let route = Route { view: act.view, id: act.card.clone() };
                let view = {
                    let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                    views::open(&route, &ctx)
                };
                match view {
                    Some(v) => self.panes[pane].stack.push(v),
                    None => return,
                }
            }
        }
        let reply = {
            let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
            self.panes[pane].top().command(act.command, act.arg.as_deref(), &ctx)
        };
        self.reply(pane, reply);
    }

    /// Shows (focused) or hides the pane that starts with `view`. A hidden pane's place goes to the others; the focus
    /// moves to the first one shown.
    fn set_pane(&mut self, view: &str, shown: bool) {
        let Some(i) = self.panes.iter().position(|p| p.stack.first().is_some_and(|v| v.info().name == view)) else { return };
        if shown {
            self.show_pane(i);
            return;
        }
        if self.panes.iter().enumerate().all(|(j, p)| j == i || p.hidden) {
            return;
        }
        self.panes[i].hidden = true;
        if self.focus == i {
            self.focus = (0..self.panes.len()).find(|&j| !self.panes[j].hidden).unwrap_or(0);
        }
    }

    pub fn mouse(&mut self, m: MouseEvent) {
        if matches!(m.kind, MouseEventKind::Down(_)) {
            self.note = None;
        }
        self.mouse_inner(m);
        self.refresh();
        self.take_notice();
        self.tick();
        self.keep_sidebar();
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
        if self.form.is_some() {
            let out = {
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                match self.form.as_mut() {
                    Some(f) => f.mouse(&m, &ctx),
                    None => return,
                }
            };
            self.form_out(out);
            return;
        }
        if self.cmd.is_some() {
            let about = self.about();
            let out = {
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                match self.cmd.as_mut() {
                    Some(cmd) => cmd.mouse(&m, &ctx),
                    None => return,
                }
            };
            self.cmd_out(out, about);
            return;
        }
        if self.side.shown && let Some(i) = self.side.section_at(at) {
            if click {
                self.side.focused = true;
                self.open_section(i);
            }
            return;
        }
        if click && self.at_work.contains(at) {
            self.open_at_work();
            return;
        }
        if click && let Some(i) = self.tabs.iter().position(|r| r.contains(at)) {
            self.focus = i;
            self.side.focused = false;
            return;
        }
        let Some(i) = self.areas.iter().position(|r| r.contains(at)) else { return };
        if click {
            self.focus = i;
            self.side.focused = false;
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
            Reply::Note(sentence) => self.note = Some(sentence),
            Reply::Wrote(tables) => self.pending.tables.extend(tables.iter().map(|t| t.to_string())),
            Reply::Edit(text) => self.edit = Some((pane, text)),
            Reply::Ask(ask) => self.open_cmd(&format!(">{} ", ask.command), ask.at),
            Reply::Pick(pick) => {
                let about = self.about();
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                self.cmd = Some(CmdLine::pick(*pick, &ctx, &about));
            }
            Reply::Act(act) => self.act(act),
            Reply::Go(route) => self.go(route),
            Reply::Pane(view, shown) => self.set_pane(view, shown),
            Reply::Sidebar => {
                self.side.shown = !self.side.shown;
                self.side.focused = false;
            }
            Reply::Keys => {
                self.help = true;
                self.help_top = 0;
            }
            Reply::Quit => self.quit = true,
            Reply::Cmd => {
                self.open_cmd(">", None);
                self.cmd_term = Some(pane);
            }
            Reply::Do(d) => {
                let reply = {
                    let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                    crate::actions::run(&d, &ctx)
                };
                self.command_reply(reply);
            }
            Reply::Form(mut f) => {
                let ctx = Ctx { source: &*self.source, data: &self.data, theme: &self.theme, focused: true };
                f.begin(&ctx);
                self.cmd = None;
                self.form = Some(*f);
            }
            Reply::Write(Write { text, then }) => {
                self.write_then = Some(then);
                self.edit = Some((WRITE_EDIT, text));
            }
            Reply::All(replies) => {
                for r in replies {
                    self.reply(pane, r);
                }
            }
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
        let pane = self.main_pane();
        self.show_pane(pane);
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

    /// The commands `?` lists after the keys: how each is written, and what it does.
    pub fn help_commands(&self) -> Vec<(String, &'static str)> {
        crate::commands::all().map(|c| (c.usage(), c.what)).collect()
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
