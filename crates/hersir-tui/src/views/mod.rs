//! The views. Each is a module here with an `INFO` (its name, its keys and how it opens) and a type that implements
//! `View`; `views!` below declares the modules and lists them in `VIEWS`. Adding a view: write its module, then add its
//! name to `views!`. A view opens another by name with `Reply::Open(Route)`, so it never needs the other's module.
use crate::app::Data;
use crate::handoff::Handoff;
use crate::keys::KeyHelp;
use crate::live::Changed;
use crate::source::Source;
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::layout::Rect;

/// The view list: one name per view, each a module in this folder.
macro_rules! views {
    ($($name:ident),* $(,)?) => {
        $(pub mod $name;)*
        /// Every view, in the order `?` and design/terminal.md list their keys.
        pub const VIEWS: &[&ViewInfo] = &[$(&$name::INFO),*];
    };
}

views![board, card, chief, work, run, inbox, chat, changes, shots, files];

/// A view's entry in the view list.
pub struct ViewInfo {
    /// The name a `Route` opens it by.
    pub name: &'static str,
    /// Its name in the key list (`?`) and the narrow layout's pane names.
    pub title: &'static str,
    /// Its own keys, on top of `keys::GLOBAL`.
    pub keys: &'static [KeyHelp],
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
    /// It wrote (an Approve, a Clear hold, a message): what it shows of these tables loads again before the next draw,
    /// as when Hersir says they changed (also with `--demo`, which says nothing).
    Wrote(&'static [&'static str]),
    /// Suspends hersir-tui and opens `$VISUAL` or `$EDITOR` (`editor`) on this text; when it closes, the screen is back
    /// and the view gets what was saved (`View::edited`).
    Edit(String),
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
}

/// Opens a route's view, by the name in the view list.
pub fn open(route: &Route, ctx: &Ctx) -> Option<Box<dyn View>> {
    VIEWS.iter().find(|v| v.name == route.view).map(|v| (v.open)(route, ctx))
}
