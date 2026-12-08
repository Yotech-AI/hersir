//! People (GA-414): the people as the window's Users page lists them: name, @handle, email and open cards. `n` adds a
//! person (`>person add`): their name becomes their @handle. Agents are on the Agents list.
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::commands::Command;
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage;
use crate::source::Commands;
use crate::table::{self, Col, Out, Rows, col, grows, number};
use gizai_core::model::Person;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;

pub const INFO: ViewInfo = ViewInfo { name: "people", title: "People", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[help("↑ ↓  j k", "The person above, below"), help("n", "Add a person (>person add)"), help("Esc", "Back")];

const COMMANDS: &[Command] = &[Command { words: "person add", arg: None, what: "Add a person: their name (their @handle) and email", run: |_, _| Reply::Form(Box::new(manage::person_add())) }];

const COLS: &[Col] = &[grows("Name"), col("Handle", 6), col("Email", 4), number("Open", 5)];

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = People { people: Ok(Vec::new()), rows: Rows::default() };
    v.load(ctx);
    Box::new(v)
}

pub struct People {
    people: Result<Vec<Person>, String>,
    rows: Rows,
}

impl People {
    fn load(&mut self, ctx: &Ctx) {
        self.people = ctx.source.list_users().map(|mut p| {
            p.sort_by_key(|x| x.name.to_lowercase());
            p
        }).map_err(|e| e.0);
        if let Ok(p) = &self.people {
            self.rows.set_order(p.iter().map(|x| x.id.clone()).collect());
        }
    }
}

impl View for People {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("list_users") {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, _ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'n') {
            return Reply::Form(Box::new(manage::person_add()));
        }
        match self.rows.key(&k) {
            Out::Moved => Reply::Done,
            _ => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Ignored => Reply::Ignored,
            _ => Reply::Done,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let (people, empty) = match &self.people {
            Ok(p) => (p.as_slice(), "No people yet: n adds one.".to_string()),
            Err(e) => (&[][..], format!("Couldn't load the people: {e}")),
        };
        let head = table::header("People", &people.len().to_string(), ctx.focused, t);
        let items = people.iter().map(|p| {
            let email = match &p.email {
                Some(e) if !e.is_empty() => (e.clone(), t.dim()),
                _ => ("—".to_string(), t.faint()),
            };
            (p.id.clone(), vec![(p.name.clone(), t.text()), (format!("@{}", p.handle), t.faint()), email, (p.open_tasks.to_string(), if p.open_tasks > 0 { t.text() } else { t.faint() })])
        }).collect();
        table::draw_list(f, area, &mut self.rows, head, COLS, items, &empty, ctx.focused, t);
    }
}
