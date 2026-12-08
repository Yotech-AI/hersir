//! The sidebar (`>sidebar` shows it, `>sidebar` again hides it): Hersir's sections at the left edge, as the window's
//! sidebar has them. Each is a line in `SECTIONS`, with the route it opens; a later card adds its section there.
//!
//! Enter or a click opens a section in the main pane (the board's); the open one is in the focus colour. While shown it
//! comes first for Tab and Shift+Tab. From 120 columns: sidebar, Chief, board; under 120 beside the one pane shown;
//! under 80 it floats over the pane and hides after a pick. hersir-tui starts with it as it was at the last close (kept in
//! `state.toml`, `App::keep_state_in`); hidden the first time.
use crate::app::Data;
use crate::text::{self, cut_line};
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// Its width, without the line on its right.
pub const WIDTH: u16 = 18;
/// Under this many columns it floats over the pane, and hides after a pick.
pub const FLOATS_UNDER: u16 = 80;

/// A count beside a section's name, in the colour of what it counts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Needs you: gold.
    Needs,
    /// At work: teal.
    Live,
}

/// How many a section counts, from the shared data.
pub type Count = fn(&Data) -> usize;

/// A section: its name, the route it opens (`Reply::Go`; it is open while that view is in the main pane), and what it
/// counts.
pub struct Section {
    pub name: &'static str,
    pub route: &'static str,
    pub count: Option<(Count, Tone)>,
}

/// Hersir's sections, in the sidebar's order.
pub const SECTIONS: &[Section] = &[
    Section { name: "Board", route: "board", count: None },
    Section { name: "Inbox", route: "inbox", count: Some((Data::needs_count, Tone::Needs)) },
    Section { name: "Runs", route: "work", count: Some((Data::at_work, Tone::Live)) },
    // GA-414
    Section { name: "Projects", route: "projects", count: None },
    Section { name: "Clients", route: "clients", count: None },
    Section { name: "Team", route: "teams", count: None },
    Section { name: "Agents", route: "agents", count: None },
    Section { name: "People", route: "people", count: None },
    Section { name: "Labels", route: "labels", count: None },
    // GA-415
    Section { name: "Memory", route: "memory", count: None },
    Section { name: "Docs", route: "docs", count: None },
    Section { name: "Usage", route: "usage", count: None },
    Section { name: "Settings", route: "settings", count: None },
];

/// Whether it shows, has the focus, which section is selected, and where it was drawn.
#[derive(Debug, Clone, Default)]
pub struct Sidebar {
    pub shown: bool,
    pub focused: bool,
    pub at: usize,
    pub area: Rect,
    /// It floated over the pane at the last draw (under 80 columns).
    pub floating: bool,
}

impl Sidebar {
    /// The section at a point, from the last draw.
    pub fn section_at(&self, at: Position) -> Option<usize> {
        if !self.area.contains(at) {
            return None;
        }
        let i = (at.y - self.area.y) as usize;
        (i < SECTIONS.len()).then_some(i)
    }

    /// Draws it in `area` (its line on the right included): each section's name, the open one in the focus colour, its
    /// count on the right; the selected one on the `selected` fill while it has the focus.
    pub fn draw(&mut self, f: &mut Frame, area: Rect, open: Option<usize>, data: &Data, t: &Theme, floating: bool) {
        self.floating = floating;
        if area.width < 3 || area.height == 0 {
            self.area = Rect::default();
            return;
        }
        let w = area.width - 1;
        if floating {
            f.buffer_mut().set_style(Rect { width: w, ..area }, t.float());
            for y in area.y..area.y + area.height {
                f.buffer_mut().set_string(area.x, y, " ".repeat(w as usize), t.float());
            }
        }
        for y in area.y..area.y + area.height {
            f.buffer_mut().set_string(area.x + w, y, "│", t.rule());
        }
        self.area = Rect { width: w, ..area };
        self.at = self.at.min(SECTIONS.len() - 1);
        for (i, s) in SECTIONS.iter().enumerate().take(area.height as usize) {
            let y = area.y + i as u16;
            let name_style = if open == Some(i) { t.focus() } else { t.text() };
            let count = s.count.map(|(n, tone)| (n(data), tone)).filter(|(n, _)| *n > 0);
            let right: Vec<Span<'static>> = match count {
                Some((n, tone)) => vec![Span::styled(n.to_string(), tone_style(tone, t)), Span::raw(" ")],
                None => Vec::new(),
            };
            let rw = text::spans_width(&right);
            let room = (w as usize).saturating_sub(rw);
            let left = cut_line(vec![Span::raw(" "), Span::styled(s.name, name_style)], room);
            f.buffer_mut().set_line(area.x, y, &left, room as u16);
            if rw > 0 && rw <= w as usize {
                f.buffer_mut().set_line(area.x + w - rw as u16, y, &Line::from(right), rw as u16);
            }
            if self.focused && i == self.at {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: w, height: 1 }, t.selected(true));
            }
        }
    }
}

fn tone_style(tone: Tone, t: &Theme) -> Style {
    match tone {
        Tone::Needs => t.needs(),
        Tone::Live => t.live(),
    }
}
