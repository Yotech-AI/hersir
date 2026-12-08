//! Clients (GA-414): every client as the window's Clients page lists it: its name, its main contact, city, KvK and
//! BTW-nummer, its projects and open cards, its status. `f` shows one status (All first, as the window); Enter opens the
//! selected client, `n` makes a new one (`>client add`), `e` changes the selected one (`>client edit`).
//!
//! It draws from the shared data (`Data::clients`, loaded again when Hersir says clients or contacts changed).
use super::{About, Ask, Ctx, Reply, Route, View, ViewInfo};
use crate::cmdline::Preview;
use crate::commands::{Arg, Call, Command};
use crate::finder::Item;
use crate::keys::{KeyHelp, help, is};
use crate::manage::{self, cap};
use crate::table::{self, Col, Out, Rows, col, grows, number};
use gizai_core::model::Client;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;

pub const INFO: ViewInfo = ViewInfo { name: "clients", title: "Clients", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The client above, below"),
    help("Enter", "Open the selected client"),
    help("n", "New client (>client add)"),
    help("e", "Change the selected client (>client edit)"),
    help("f", "Show one status: All, Active, Lead, Inactive"),
    help("Esc", "Back"),
];

/// Every client, by name.
pub const CLIENT: Arg = Arg { name: "client", title: "Client", items: |ctx, _| items(ctx), preview: Preview::None, free: false };

const COMMANDS: &[Command] = &[
    Command { words: "client", arg: Some(&CLIENT), what: "A client's page (without one: the Clients list)", run: page },
    Command { words: "client add", arg: None, what: "A new client: its name, then each field (Enter skips one)", run: |_, _| Reply::Form(Box::new(manage::client_add())) },
    Command { words: "client edit", arg: Some(&CLIENT), what: "Change a client: the one in view, else pick one", run: edit },
];

fn items(ctx: &Ctx) -> Vec<Item> {
    let mut cs: Vec<&Client> = ctx.data.clients.iter().collect();
    cs.sort_by_key(|c| c.name.to_lowercase());
    cs.into_iter().map(|c| Item::new(c.id.clone(), c.name.clone(), c.name.clone(), format!(" · {}", cap(&c.status)))).collect()
}

fn page(call: &Call, _: &Ctx) -> Reply {
    match &call.arg {
        Some(id) => Reply::Open(Route::item("client", id.clone())),
        None => Reply::Go("clients"),
    }
}

fn edit(call: &Call, ctx: &Ctx) -> Reply {
    match call.arg.clone().or_else(|| call.about.client.clone()) {
        Some(id) => manage::client_edit(&id, ctx),
        None => Reply::Ask(Ask::new("client edit")),
    }
}

/// The statuses `f` goes through (None: all).
const SHOWN: [Option<&str>; 4] = [None, Some("active"), Some("lead"), Some("inactive")];

const COLS: &[Col] = &[grows("Client"), col("Main contact", 6), col("City", 4), col("KvK", 2), col("BTW-nummer", 1), number("Projects", 5), number("Open", 7), col("Status", 3)];

fn open(_route: &Route, _ctx: &Ctx) -> Box<dyn View> {
    Box::new(Clients { rows: Rows::default(), shown: 0 })
}

pub struct Clients {
    rows: Rows,
    shown: usize,
}

impl Clients {
    fn listed<'a>(&self, ctx: &'a Ctx) -> Vec<&'a Client> {
        let status = SHOWN[self.shown];
        let mut cs: Vec<&Client> = ctx.data.clients.iter().filter(|c| status.is_none_or(|s| c.status == s)).collect();
        cs.sort_by_key(|c| c.name.to_lowercase());
        cs
    }
}

impl View for Clients {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        self.rows.set_order(self.listed(ctx).iter().map(|c| c.id.clone()).collect());
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'n') {
            return Reply::Form(Box::new(manage::client_add()));
        }
        if is(&k, 'f') {
            self.shown = (self.shown + 1) % SHOWN.len();
            return Reply::Done;
        }
        if is(&k, 'e') {
            return match &self.rows.selected {
                Some(id) => manage::client_edit(id, ctx),
                None => Reply::Say("No client to change here.".into()),
            };
        }
        match self.rows.key(&k) {
            Out::Open(id) => Reply::Open(Route::item("client", id)),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => Reply::Open(Route::item("client", id)),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let listed = self.listed(ctx);
        let status = SHOWN[self.shown].map(cap).unwrap_or_else(|| "All".into());
        let head = table::header("Clients", &format!("{} · {status} · f shows another", listed.len()), ctx.focused, t);
        let s = |v: &Option<String>| v.clone().unwrap_or_default();
        let items = listed.iter().map(|c| {
            let contact = match &c.main_contact {
                Some(m) => (m.clone(), t.text()),
                None => ("—".to_string(), t.faint()),
            };
            (c.id.clone(), vec![
                (c.name.clone(), t.text()),
                contact,
                (s(&c.city), t.dim()),
                (s(&c.coc_number), t.faint()),
                (s(&c.vat_number), t.faint()),
                (c.projects.to_string(), t.dim()),
                (c.open_tasks.to_string(), if c.open_tasks > 0 { t.text() } else { t.faint() }),
                (cap(&c.status), t.dim()),
            ])
        }).collect();
        let empty = if ctx.data.clients.is_empty() { "No clients yet: n adds one." } else { "No clients with this status: f shows another." };
        table::draw_list(f, area, &mut self.rows, head, COLS, items, empty, ctx.focused, t);
    }

    fn about(&self) -> About {
        About { client: self.rows.selected.clone(), ..About::default() }
    }
}
