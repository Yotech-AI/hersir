//! Docs (GA-415): a project's docs and its decision records, as the window's Docs page (`src/pages/DocsPage.tsx`).
use super::{Act, Ctx, Reply, Route, View, ViewInfo};
use crate::cmdline::Preview;
use crate::commands::{Arg, Command};
use crate::finder::Item;
use crate::keys::KeyHelp;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::Span;

pub const INFO: ViewInfo = ViewInfo { name: "docs", title: "Docs", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[];

pub const COMMANDS: &[Command] = &[
    Command {
        words: "doc",
        arg: Some(&DOC),
        what: "Docs: the project's docs; with a doc, read it",
        run: |call, _| Reply::Act(Act { view: "docs", card: None, command: "read", arg: call.arg.clone().or(call.about.project.clone().map(|p| format!("project:{p}"))) }),
    },
    Command {
        words: "doc add",
        arg: None,
        what: "A new doc in the project in view: its title, then your editor",
        run: |call, _| Reply::Act(Act { view: "docs", card: None, command: "add", arg: call.about.project.clone() }),
    },
];

/// A doc, by its title and project.
const DOC: Arg = Arg { name: "title", title: "Doc", items: |ctx, _| found(ctx), preview: Preview::None, free: false };

/// Every project's docs as rows to pick or to find (`/`): its id is `doc:<id>`.
pub fn found(_ctx: &Ctx) -> Vec<Item> {
    Vec::new()
}

fn open(_route: &Route, _ctx: &Ctx) -> Box<dyn View> {
    Box::new(Docs {})
}

pub struct Docs {}

impl View for Docs {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }
    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        f.buffer_mut().set_span(area.x + 1, area.y, &Span::styled("Docs", ctx.theme.strong()), area.width.saturating_sub(1));
    }
    fn key(&mut self, k: KeyEvent, _ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc { Reply::Back } else { Reply::Ignored }
    }
}
