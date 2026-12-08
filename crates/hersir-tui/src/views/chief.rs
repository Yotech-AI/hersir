//! The Chief's pane, on the left from 120 columns. Card 9 puts the Chief's Claude Code or Codex session here; until then
//! it says where it will be.
use super::{Ctx, Reply, Route, View, ViewInfo};
use ratatui::Frame;
use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

pub const INFO: ViewInfo = ViewInfo { name: "chief", title: "Chief", keys: &[], commands: &[], open };

fn open(_route: &Route, _ctx: &Ctx) -> Box<dyn View> {
    Box::new(Chief)
}

pub struct Chief;

impl View for Chief {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let head = if ctx.focused { t.focus() } else { t.strong() };
        f.render_widget(Paragraph::new(Line::from(Span::styled(" Chief", head))), Rect { height: 1, ..area });
        if area.height > 2 {
            let y = area.y + area.height / 2;
            let line = Line::from(Span::styled("The Chief opens here.", t.faint())).centered();
            f.render_widget(Paragraph::new(line), Rect { y, height: 1, ..area });
        }
    }

    fn key(&mut self, _key: KeyEvent, _ctx: &Ctx) -> Reply {
        Reply::Ignored
    }
}
