//! The views. Each is a module here with an `INFO` (its name, its keys, its commands and how it opens) and a type that
//! implements `View`; `views!` below declares the modules and lists them in `VIEWS`. Adding a view: write its module,
//! then add its name to `views!`. A view opens another by name with `Reply::Open(Route)`, so it never needs the other's
//! module. Adding a command: a line in its view's `INFO.commands` (`crate::commands` has those of no view).
use crate::app::Data;
use crate::cmdline::Pick;
use crate::commands::Command;
use crate::handoff::Handoff;
use crate::keys::KeyHelp;
use crate::live::Changed;
use crate::source::Source;
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use std::time::Instant;

/// The view list: one name per view, each a module in this folder.
macro_rules! views {
    ($($name:ident),* $(,)?) => {
        $(pub mod $name;)*
        /// Every view, in the order `?` and design/terminal.md list their keys.
        pub const VIEWS: &[&ViewInfo] = &[$(&$name::INFO),*];
    };
}

views![board, card, chief, work, run, inbox, chat, changes, shots, files, projects, project, clients, client, teams, agents, agent, people, labels, memory, docs, usage, settings];

/// A view's entry in the view list.
pub struct ViewInfo {
    /// The name a `Route` opens it by.
    pub name: &'static str,
    /// Its name in the key list (`?`) and the narrow layout's pane names.
    pub title: &'static str,
    /// Its own keys, on top of `keys::GLOBAL`.
    pub keys: &'static [KeyHelp],
    /// Its commands (`>board show`, `>card`): `crate::commands` says how they run.
    pub commands: &'static [Command],
    /// Makes the view for a route (loading what it shows from the source).
    pub open: fn(&Route, &Ctx) -> Box<dyn View>,
}

/// Which view to open, and for what: `Route::item("card", task_id)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub view: &'static str,
    pub id: Option<String>,
}

impl Route {
    pub fn to(view: &'static str) -> Route {
        Route { view, id: None }
    }

    pub fn item(view: &'static str, id: impl Into<String>) -> Route {
        Route { view, id: Some(id.into()) }
    }
}

/// What a view gets to draw and to answer a key: the source, the data every view shares, the colours, and whether its
/// pane has the focus.
pub struct Ctx<'a> {
    pub source: &'a dyn Source,
    pub data: &'a Data,
    pub theme: &'a Theme,
    pub focused: bool,
}

/// What a view did with a key or the mouse.
pub enum Reply {
    /// Not a key of this view's: the app tries it (Esc goes back).
    Ignored,
    Done,
    /// Opens a view in this pane, over this one (Esc comes back here).
    Open(Route),
    /// Closes this view: back to the one under it.
    Back,
    /// Hands off to another program (your editor or shell in a folder, a file in its app, the browser): the program
    /// does it, and draws everything anew after.
    Hand(Handoff),
    /// A sentence for the status line until the next key: why a key can't do its thing now.
    Say(String),
    /// What happened, in as many lines as it takes, in a box over the status bar until the next key: nothing is wrong,
    /// but a sentence the status line would cut (the first-time setup closed, or there is no chat with the Chief yet).
    Note(String),
    /// It wrote (an Approve, a Clear hold, a message): what it shows of these tables loads again before the next draw,
    /// as when Hersir says they changed (also with `--demo`, which says nothing).
    Wrote(&'static [&'static str]),
    /// Suspends hersir-tui and opens `$VISUAL` or `$EDITOR` (`editor`) on this text; when it closes, the screen is back
    /// and the view gets what was saved (`View::edited`).
    Edit(String),
    /// Asks for a command's argument with the fuzzy finder: the command line opens with `>words ` and lists what it
    /// takes (`t` is `>team `, `>card` alone asks which card).
    Ask(Ask),
    /// A list to pick from in the command line (a project's files for `>edit`), and what picking one does.
    Pick(Box<Pick>),
    /// A view does a command (`>board show GFW`, `>changes`): that view comes to the top of the board's pane (opened
    /// for its card when it isn't there), with the focus, and gets `View::command`, through the same code as its key.
    Act(Act),
    /// One of Hersir's sections (the sidebar's `SECTIONS`, `>inbox`, `>runs`) in the board's pane, focused: `board`,
    /// `inbox` or `work`.
    Go(&'static str),
    /// Shows (focused) or hides the pane that starts with this view: `>board hide`.
    Pane(&'static str, bool),
    /// Shows or hides the sidebar (`>sidebar`).
    Sidebar,
    /// The keys and the commands (`?`, `>keys`).
    Keys,
    /// Closes hersir-tui (`q`, `>quit`).
    Quit,
    /// Opens Hersir's command line over this view (`>` in the Chief's pane, at any time). A `>` typed
    /// first in it closes it and goes back to this view as one plain `>` (`View::command("type", ">")`), so `>>` types
    /// a `>`.
    Cmd,
    /// One of a card's actions (`crate::actions`): the program does it, wherever it was asked (a key, the actions menu, a
    /// command, a pick).
    Do(crate::actions::Do),
    /// Questions (`crate::form`): they take the bottom line until they are done or Esc.
    Form(Box<crate::form::Form>),
    /// Your editor on a text (a card's description); what it saved goes to `then`.
    Write(Write),
    /// Several, in order: a write, then the list again (a label taken or left).
    All(Vec<Reply>),
}

/// A text to write in your editor, and what to do with what it saved.
pub struct Write {
    pub text: String,
    pub then: Saved,
}

/// What to do with the text your editor saved.
pub type Saved = Box<dyn Fn(String, &Ctx) -> Reply>;

/// A command whose argument the command line asks for, and the item to select first (the team or project shown).
pub struct Ask {
    pub command: &'static str,
    pub at: Option<String>,
}

impl Ask {
    pub fn new(command: &'static str) -> Ask {
        Ask { command, at: None }
    }
}

/// A command for a view: the view by its name (for this card, when it shows one), the command and its argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub view: &'static str,
    pub card: Option<String>,
    pub command: &'static str,
    pub arg: Option<String>,
}

/// What a view shows, for the commands that act on the one in view: its card, its project, its team, its client, its
/// agent (a list's selected row counts as in view).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    pub card: Option<String>,
    pub project: Option<String>,
    pub team: Option<String>,
    pub client: Option<String>,
    pub agent: Option<String>,
}

pub trait View {
    fn info(&self) -> &'static ViewInfo;
    /// Draws itself in `area` (its pane's whole area), and keeps what the mouse needs to know.
    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx);
    fn key(&mut self, key: KeyEvent, ctx: &Ctx) -> Reply;
    fn mouse(&mut self, _event: MouseEvent, _ctx: &Ctx) -> Reply {
        Reply::Ignored
    }
    /// It takes typed text now (a search): q, ? and Tab are letters for it, and Esc and Enter are its own.
    fn typing(&self) -> bool {
        false
    }
    /// Hersir says `changed` changed (the shared data in `ctx` is loaded again already): the view loads again what it
    /// shows of that (`Changed::read` says which of its reads), and stays where it is. A view that loads nothing of its
    /// own leaves this out: it draws from `ctx.data`.
    fn changed(&mut self, _changed: &Changed, _ctx: &Ctx) {}
    /// The text the editor saved, after `Reply::Edit` (or why it didn't open).
    fn edited(&mut self, _text: Result<String, String>, _ctx: &Ctx) -> Reply {
        Reply::Done
    }
    /// It shows pictures when the terminal can: the program asks the terminal once (`images::detect`), into
    /// `Data::images`.
    fn wants_images(&self) -> bool {
        false
    }
    /// The picture it draws now, by its id: when that changes or goes, the program clears the screen before it draws, so
    /// no part of a picture stays.
    fn picture(&self) -> Option<String> {
        None
    }
    /// One of its commands, named by `Act::command` (`show`, `changes`): what its key does. Ignored: not one of its.
    fn command(&mut self, _name: &str, _arg: Option<&str>, _ctx: &Ctx) -> Reply {
        Reply::Ignored
    }
    /// The card, project and team it shows, for the commands that take the one in view.
    fn about(&self) -> About {
        About::default()
    }
    /// It is a terminal now (the Chief's pane, its session open, also while it shows elsewhere: GA-423): while its pane
    /// has the focus every key is its, Ctrl+C, q, ?, i, Tab, Esc, `/` and `:` too, but the leave key (`keys::is_leave`);
    /// the command key (`>`, or where `[keys]` moved it) it answers with `Reply::Cmd`, at any time.
    fn terminal(&self) -> bool {
        false
    }
    /// An attached terminal's output (`Live::Output`): its id, its number from 1 after each attach, its bytes.
    fn output(&mut self, _terminal_id: &str, _seq: u64, _data: &[u8], _ctx: &Ctx) {}
    /// GA-423: another place took an attached terminal (`Live::Taken`): its id and that place ("window", "hersir-tui").
    fn taken(&mut self, _terminal_id: &str, _by: &str, _ctx: &Ctx) {}
    /// A paste while its pane has the focus and it is a terminal: the whole text at once.
    fn paste(&mut self, _text: &str, _ctx: &Ctx) -> Reply {
        Reply::Ignored
    }
    /// When it wants `tick` though nothing happens (Settings each second while a pairing's code runs out or a sign-in
    /// waits): the program comes back then, and draws after it.
    fn due(&self) -> Option<Instant> {
        None
    }
    /// What is due now (`due`); also after every key and paste.
    fn tick(&mut self, _ctx: &Ctx) {}
    /// What the program in it says about itself (the Chief's CLI, by its own OSC 7501): it waits for you, works, or
    /// neither. None: it said nothing, or nothing runs. Hersir's status for the terminal around it counts it
    /// (`outside::status`).
    fn reported(&self) -> Option<crate::outside::Reported> {
        None
    }
}

/// Opens a route's view, by the name in the view list.
pub fn open(route: &Route, ctx: &Ctx) -> Option<Box<dyn View>> {
    VIEWS.iter().find(|v| v.name == route.view).map(|v| (v.open)(route, ctx))
}

/// What the views add to the search (`/`, and words after `>` that are no command), after the cards: Memory's notes
/// (their id starts with `note:`), then the projects' docs (`doc:`) (GA-415).
pub fn found(ctx: &Ctx) -> Vec<crate::finder::Item> {
    let mut items = memory::found(ctx);
    items.extend(docs::found(ctx));
    items
}
