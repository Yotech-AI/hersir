//! A list to pick one item from, floating over a view: the board's team switcher and project filter.
use crate::keys::{Move, movement};
use crate::text;
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

pub struct Picker {
    pub title: &'static str,
    /// Each item's id and what it shows.
    pub items: Vec<(Option<String>, String)>,
    pub selected: usize,
    top: usize,
    /// Where its items were drawn, for the mouse.
    list: Rect,
}

pub enum Picked {
    /// Still open.
    Open,
    /// The item at this index.
    Chosen(usize),
    Closed,
}

impl Picker {
    pub fn new(title: &'static str, items: Vec<(Option<String>, String)>, selected: usize) -> Picker {
        Picker { title, selected: selected.min(items.len().saturating_sub(1)), items, top: 0, list: Rect::default() }
    }

    pub fn key(&mut self, k: &KeyEvent) -> Picked {
        match k.code {
            KeyCode::Enter => return Picked::Chosen(self.selected),
            KeyCode::Esc => return Picked::Closed,
            _ => {}
        }
        let last = self.items.len().saturating_sub(1);
        match movement(k) {
            Some(Move::Up) => self.selected = self.selected.saturating_sub(1),
            Some(Move::Down) => self.selected = (self.selected + 1).min(last),
            Some(Move::Top | Move::PageUp) => self.selected = 0,
            Some(Move::Bottom | Move::PageDown) => self.selected = last,
            _ => {}
        }
        Picked::Open
    }

    /// A click on an item picks it; a click outside closes; the wheel moves.
    pub fn mouse(&mut self, m: &MouseEvent) -> Picked {
        let at = Position { x: m.column, y: m.row };
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if !self.list.contains(at) {
                    return Picked::Closed;
                }
                let i = self.top + (m.row - self.list.y) as usize;
                if i < self.items.len() { Picked::Chosen(i) } else { Picked::Open }
            }
            MouseEventKind::ScrollUp => {
                self.selected = self.selected.saturating_sub(1);
                Picked::Open
            }
            MouseEventKind::ScrollDown => {
                self.selected = (self.selected + 1).min(self.items.len().saturating_sub(1));
                Picked::Open
            }
            _ => Picked::Open,
        }
    }

    /// Draws it centred in `within`.
    pub fn draw(&mut self, f: &mut Frame, within: Rect, theme: &Theme) {
        let longest = self.items.iter().map(|(_, s)| text::width(s)).max().unwrap_or(0).max(text::width(self.title) + 2);
        let w = (longest as u16 + 6).min(within.width).max(within.width.min(24));
        let h = (self.items.len() as u16 + 2).min(within.height);
        if w < 6 || h < 3 {
            return;
        }
        let area = Rect { x: within.x + (within.width - w) / 2, y: within.y + (within.height - h) / 3, width: w, height: h };
        f.render_widget(Clear, area);
        let block = Block::default().borders(Borders::ALL).border_style(theme.rule()).style(theme.float())
            .title(Span::styled(format!(" {} ", self.title), theme.strong()));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let rows = inner.height as usize;
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + rows {
            self.top = self.selected + 1 - rows;
        }
        self.list = inner;
        let lines: Vec<Line> = self.items.iter().enumerate().skip(self.top).take(rows).map(|(i, (_, label))| {
            let s = text::pad(&format!(" {label}"), inner.width as usize);
            if i == self.selected { Line::from(Span::styled(s, theme.selected(true))) } else { Line::from(Span::styled(s, theme.text())) }
        }).collect();
        f.render_widget(Paragraph::new(lines), inner);
    }
}
