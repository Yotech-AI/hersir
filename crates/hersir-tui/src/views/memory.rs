//! Memory (GA-415): Hersir's notes, as the window's Memory page (`src/pages/MemoryPage.tsx`).
use super::{Act, Ctx, Reply, Route, View, ViewInfo};
use crate::cmdline::Preview;
use crate::commands::{Arg, Command};
use crate::finder::Item;
use crate::keys::KeyHelp;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::Span;

pub const INFO: ViewInfo = ViewInfo { name: "memory", title: "Memory", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[];

pub const COMMANDS: &[Command] = &[
    Command {
        words: "memory",
        arg: Some(&NOTE),
        what: "Memory: its notes; with a note, read it (e edits it)",
        run: |call, _| Reply::Act(Act { view: "memory", card: None, command: "read", arg: call.arg.clone() }),
    },
    Command {
        words: "memory add",
        arg: None,
        what: "A new note: its path, then your editor",
        run: |_, _| Reply::Act(Act { view: "memory", card: None, command: "add", arg: None }),
    },
];

/// A note, by its path and title.
const NOTE: Arg = Arg { name: "note", title: "Note", items: |ctx, _| found(ctx), preview: Preview::None, free: false };

/// Every note as a row to pick or to find (`/`): its id is `note:<id>`.
pub fn found(_ctx: &Ctx) -> Vec<Item> {
    Vec::new()
}

fn open(_route: &Route, _ctx: &Ctx) -> Box<dyn View> {
    Box::new(Memory {})
}

pub struct Memory {}

impl View for Memory {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }
    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        f.buffer_mut().set_span(area.x + 1, area.y, &Span::styled("Memory", ctx.theme.strong()), area.width.saturating_sub(1));
    }
    fn key(&mut self, k: KeyEvent, _ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc { Reply::Back } else { Reply::Ignored }
    }
}
