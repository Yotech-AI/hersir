//! Usage (GA-415): tokens and cost, as the window's Usage page (`src/pages/UsagePage.tsx`).
use super::{Ctx, Reply, Route, View, ViewInfo};
use crate::commands::Command;
use crate::keys::KeyHelp;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::Span;

pub const INFO: ViewInfo = ViewInfo { name: "usage", title: "Usage", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[];

pub const COMMANDS: &[Command] =
    &[Command { words: "usage", arg: None, what: "Usage: tokens and cost, and the subscriptions' limits", run: |_, _| Reply::Go("usage") }];

fn open(_route: &Route, _ctx: &Ctx) -> Box<dyn View> {
    Box::new(Usage {})
}

pub struct Usage {}

impl View for Usage {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }
    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        f.buffer_mut().set_span(area.x + 1, area.y, &Span::styled("Usage", ctx.theme.strong()), area.width.saturating_sub(1));
    }
    fn key(&mut self, k: KeyEvent, _ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc { Reply::Back } else { Reply::Ignored }
    }
}
