//! Hersir's commands, typed after `>` (`/` stays Claude Code's and Codex's, `:` vim's: Jefsev, 7 Dec 2026).
//!
//! A command is a line in its view's module, in its `INFO.commands`, as a view is a line in `views![…]`: its words
//! (separate, so `>card ` lists the card commands), its argument and where the argument's items come from, a
//! description, and a `run` function that answers a `Reply`. The commands that belong to no view (`>sidebar`, `>edit`,
//! `>setup`, `>keys`, `>quit`) are `OWN`, here. `all` lists them in the order `?` and design/terminal.md do.
//!
//! A command that acts on a card or a project takes the one in view (`About`), else asks for it with the fuzzy finder
//! (`Reply::Ask`). The command line (`cmdline`) reads what you type, finds the command and runs it.
use crate::app::Data;
use crate::cmdline::{Pick, Preview};
use crate::finder::{Finder, Item};
use crate::handoff::Handoff;
use crate::views::{self, About, Ask, Ctx, Reply, Route, VIEWS};
use std::path::PathBuf;

/// A command: `>words [arg]`.
pub struct Command {
    /// Its words, separated by one space: `board show`.
    pub words: &'static str,
    /// What it takes after its words, when it takes something.
    pub arg: Option<&'static Arg>,
    /// What it does, in a line (`?`, the command line's list, design/terminal.md's Commands table).
    pub what: &'static str,
    pub run: fn(&Call, &Ctx) -> Reply,
}

impl Command {
    /// How it is written: `>board show [project]`.
    pub fn usage(&self) -> String {
        match self.arg {
            Some(arg) => format!(">{} [{}]", self.words, arg.name),
            None => format!(">{}", self.words),
        }
    }
}

/// A command's argument: its name (`[project]`), the title of the list it is picked from, and that list.
pub struct Arg {
    pub name: &'static str,
    pub title: &'static str,
    /// The items to pick from, best first when nothing is typed; an item's id is what the command gets.
    pub items: fn(&Ctx, &About) -> Vec<Item>,
    /// What shows beside the list from 120 columns.
    pub preview: Preview,
    /// Free text, not an item (`>card continue [note]`): what follows the command's words is the argument, and no list
    /// floats.
    pub free: bool,
}

/// What a command runs with: its argument (the picked item's id, or the item whose key was typed), and what is in view.
pub struct Call {
    pub arg: Option<String>,
    pub about: About,
}

/// The commands of no view.
pub const OWN: &[Command] = &[
    Command { words: "sidebar", arg: None, what: "Show or hide the sidebar", run: |_, _| Reply::Sidebar },
    Command { words: "edit", arg: Some(&PROJECT), what: "Open a file of the project's folder in your editor", run: edit },
    Command { words: "setup", arg: None, what: "The first-time setup: your name, projects, team and what your agents may do", run: |_, ctx| crate::setup::open(ctx) },
    Command { words: "setup skip", arg: None, what: "Leave the first-time setup for good", run: |_, ctx| crate::setup::skip(ctx) },
    Command { words: "keys", arg: None, what: "The keys and the commands (as ?)", run: |_, _| Reply::Keys },
    Command { words: "quit", arg: None, what: "Close hersir-tui (as q); Hersir keeps running", run: |_, _| Reply::Quit },
];

/// Every command: each view's, in the view list's order, then those of no view.
pub fn all() -> impl Iterator<Item = &'static Command> {
    VIEWS.iter().flat_map(|v| v.commands.iter()).chain(OWN.iter())
}

/// The command with these words.
pub fn named(words: &str) -> Option<&'static Command> {
    all().find(|c| c.words == words)
}

/// A card: every open card, by id and title.
pub const CARD: Arg = Arg { name: "id", title: "Card", items: |ctx, _| cards(ctx.data), preview: Preview::Cards, free: false };

/// A project: every project, by key and name.
pub const PROJECT: Arg = Arg { name: "project", title: "Project", items: |ctx, _| projects(ctx.data), preview: Preview::None, free: false };

/// Every open card as a row to pick: `GFW-5  Wishlist: save a bike for later · To do · Groene Fiets webshop`, matched by
/// its id and title, in the order of their ids (GFW-2 before GFW-10).
pub fn cards(data: &Data) -> Vec<Item> {
    let mut open: Vec<_> = data.tasks.iter().filter(|t| t.archived_at.is_none()).collect();
    open.sort_by_cached_key(|t| id_order(&t.identifier));
    open.into_iter().map(|t| {
        let mut extra = format!(" · {}", t.state_name);
        if let Some(p) = &t.project_name {
            extra.push_str(&format!(" · {p}"));
        }
        Item::new(t.id.clone(), t.identifier.clone(), format!("{}  {}", t.identifier, t.title), extra)
    }).collect()
}

/// What the search finds (`/`, and words after `>` that are no command): every open card, then Memory's notes and the
/// projects' docs (GA-415), then every project (by key and name) and every client (by name) (GA-414), each matched by
/// its own words. A note's id starts with `note:`, a doc's with `doc:`, a project's with `project:`, a client's with
/// `client:`.
pub fn found(ctx: &Ctx) -> Vec<Item> {
    let mut items = cards(ctx.data);
    items.extend(views::found(ctx));
    items.extend(projects_and_clients(ctx.data));
    items
}

/// The search's finder over what it finds: once something is typed, the projects and clients come after every card,
/// note and doc that matches (GA-414); the cards, notes and docs rank among themselves by how well they match (GA-415).
pub fn search(ctx: &Ctx) -> Finder {
    let items = found(ctx);
    let later = items.len() - ctx.data.projects.len() - ctx.data.clients.len();
    Finder::new(items).later_from(later)
}

/// The search's projects (by key and name, in the list's order) and clients (by name, A to Z).
fn projects_and_clients(data: &Data) -> Vec<Item> {
    let mut items: Vec<Item> = data.projects.iter().map(|p| Item::new(format!("project:{}", p.id), p.key.clone(), format!("{}  {}", p.key, p.name), " · Project")).collect();
    let mut clients: Vec<_> = data.clients.iter().collect();
    clients.sort_by_key(|c| c.name.to_lowercase());
    items.extend(clients.into_iter().map(|c| Item::new(format!("client:{}", c.id), c.name.clone(), c.name.clone(), " · Client")));
    items
}

/// What a found item opens: a note in Memory, a doc in Docs, a project's or a client's page, else the card.
pub fn found_route(id: &str) -> Route {
    if id.starts_with("note:") {
        Route::item("memory", id)
    } else if id.starts_with("doc:") {
        Route::item("docs", id)
    } else if let Some(project) = id.strip_prefix("project:") {
        Route::item("project", project)
    } else if let Some(client) = id.strip_prefix("client:") {
        Route::item("client", client)
    } else {
        Route::item("card", id)
    }
}

/// `GFW-10` sorts as ("GFW", 10): after GFW-9.
fn id_order(id: &str) -> (String, u64, String) {
    match id.rsplit_once('-') {
        Some((key, n)) => (key.to_string(), n.parse().unwrap_or(u64::MAX), id.to_string()),
        None => (id.to_string(), u64::MAX, id.to_string()),
    }
}

/// Every project as a row: `GFW  Groene Fiets webshop`, its client after it.
pub fn projects(data: &Data) -> Vec<Item> {
    data.projects.iter().map(|p| {
        let extra = p.client_name.as_ref().map(|c| format!(" · {c}")).unwrap_or_default();
        Item::new(p.id.clone(), p.key.clone(), format!("{}  {}", p.key, p.name), extra)
    }).collect()
}

/// `>edit [project]`: the fuzzy finder over the project's files, in its linked folder, as git sees them; Enter opens the
/// file in your editor in that folder. Without a project: the one in view (the card's, the board's), else it asks.
fn edit(call: &Call, ctx: &Ctx) -> Reply {
    let Some(id) = call.arg.clone().or_else(|| call.about.project.clone()) else { return Reply::Ask(Ask::new("edit")) };
    let Some(project) = ctx.data.project(&id) else { return Reply::Ask(Ask::new("edit")) };
    let Some(folder) = project.repo_path.as_deref().map(str::trim).filter(|p| !p.is_empty()) else {
        return Reply::Say(format!("{} has no folder.", project.key));
    };
    let dir = PathBuf::from(folder);
    if !dir.is_dir() {
        return Reply::Say(format!("{}'s folder isn't there: {folder}", project.key));
    }
    let then_dir = dir.clone();
    Reply::Pick(Box::new(Pick {
        title: format!("{} files", project.key),
        prompt: format!(">edit {} ", project.key),
        finder: Finder::paths(crate::folder::files(dir.clone())),
        then: Box::new(move |item: &Item| Reply::Hand(Handoff::Edit { dir: then_dir.clone(), file: item.id.clone() })),
        preview: Preview::Files(dir),
        at: None,
    }))
}
