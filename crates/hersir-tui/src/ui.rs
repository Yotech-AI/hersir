//! The layout. From 120 columns: the Chief's pane on the left (a third, 40 columns at least), the board or a card on the
//! right, the status bar at the bottom. Under 120 columns: one pane at a time, its name among the panes' on the top line
//! (Tab shows the next). `?` shows the keys over everything.
use crate::app::App;
use crate::keys::KeyHelp;
use crate::text::{self, cut_line};
use crate::views::Ctx;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

/// From this many columns, the panes show side by side.
pub const WIDE: u16 = 120;
/// The Chief's pane's least width, side by side.
pub const CHIEF_MIN: u16 = 40;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let t = app.theme;
    f.buffer_mut().set_style(area, t.base());
    app.areas = vec![Rect::default(); app.panes.len()];
    app.pictures.clear();
    app.tabs.clear();
    app.at_work = Rect::default();
    if area.width < 20 || area.height < 3 {
        let msg = text::cut("Make the terminal larger", area.width as usize);
        f.buffer_mut().set_string(area.x, area.y, msg, t.faint());
        return;
    }
    let main = Rect { height: area.height - 1, ..area };
    let status = Rect { y: area.y + area.height - 1, height: 1, ..area };
    if area.width >= WIDE {
        // the first pane (the Chief's) at a third, the others sharing the rest, a line between each
        let n = app.panes.len() as u16;
        let first = (area.width / 3).max(CHIEF_MIN);
        let rest = area.width.saturating_sub(first + n.saturating_sub(1));
        let mut x = main.x;
        for i in 0..app.panes.len() {
            let w = if i == 0 { first } else if i + 1 == app.panes.len() { main.x + main.width - x } else { rest / (n - 1) };
            draw_pane(f, app, i, Rect { x, width: w, ..main });
            x += w;
            if i + 1 < app.panes.len() {
                for y in main.y..main.y + main.height {
                    f.buffer_mut().set_string(x, y, "│", t.rule());
                }
                x += 1;
            }
        }
    } else {
        // the panes' names, the shown one in the focus colour
        let mut x = main.x + 1;
        for (i, pane) in app.panes.iter().enumerate() {
            let name = pane.title();
            let w = text::width(name) as u16;
            if x + w > main.x + main.width {
                break;
            }
            let style = if i == app.focus { t.focus() } else { t.faint() };
            f.buffer_mut().set_string(x, main.y, name, style);
            app.tabs.push(Rect { x, y: main.y, width: w, height: 1 });
            x += w + 2;
        }
        let body = Rect { y: main.y + 1, height: main.height.saturating_sub(1), ..main };
        draw_pane(f, app, app.focus, body);
    }
    app.at_work = status_bar(f, app, status);
    if app.help {
        help(f, app, area);
    }
}

fn draw_pane(f: &mut Frame, app: &mut App, i: usize, area: Rect) {
    app.areas[i] = area;
    let ctx = Ctx { source: &*app.source, data: &app.data, theme: &app.theme, focused: i == app.focus };
    let view = app.panes[i].stack.last_mut().expect("a pane always has a view");
    view.draw(f, area, &ctx);
    if let Some(picture) = view.picture() {
        app.pictures.push(format!("{i}:{picture}"));
    }
}

/// What needs you and the agents at work on the left, the connection and `? keys` on the right; shorter when narrow.
/// Where the "at work" count is (a click on it opens At work), when it shows.
fn status_bar(f: &mut Frame, app: &App, area: Rect) -> Rect {
    let t = &app.theme;
    let needs = app.data.needs_count();
    let work = app.data.at_work();
    let long = |short: bool| -> Vec<Span<'static>> {
        let mut s = vec![Span::raw(" ")];
        s.push(match (needs, short) {
            (0, false) => Span::styled("Nothing needs you", t.faint()),
            (0, true) => Span::styled("◆ 0", t.faint()),
            (1, false) => Span::styled("◆ 1 needs you", t.needs()),
            (n, false) => Span::styled(format!("◆ {n} need you"), t.needs()),
            (n, true) => Span::styled(format!("◆ {n}"), t.needs()),
        });
        s.push(Span::raw("   "));
        s.push(match (work, short) {
            (0, false) => Span::styled("No agent at work", t.faint()),
            (0, true) => Span::styled("● 0", t.faint()),
            (n, false) => Span::styled(format!("● {n} at work"), t.live()),
            (n, true) => Span::styled(format!("● {n}"), t.live()),
        });
        s
    };
    let conn = app.source.connection();
    let conn_span = Span::styled(conn.text, if conn.problem { t.danger() } else { t.dim() });
    let keys = Span::styled("   ? keys ", t.faint());
    let w = area.width as usize;
    let options = [
        (long(false), vec![conn_span.clone(), keys.clone()]),
        (long(false), vec![conn_span.clone(), Span::raw(" ")]),
        (long(true), vec![conn_span.clone(), keys.clone()]),
        (long(true), vec![conn_span.clone(), Span::raw(" ")]),
    ];
    let (mut left, mut right) = options.iter().find(|(l, r)| text::spans_width(l) + text::spans_width(r) + 2 <= w).cloned()
        .unwrap_or_else(|| (long(true), Vec::new()));
    // a message (Hersir's sentence for a refused call) in place of the counts until the next key, as much as fits beside
    // the connection
    if let Some(notice) = &app.notice {
        right = if text::spans_width(&[conn_span.clone(), keys.clone()]) * 2 <= w {
            vec![conn_span.clone(), keys.clone()]
        } else {
            vec![conn_span.clone(), Span::raw(" ")]
        };
        let room = w.saturating_sub(text::spans_width(&right) + 2);
        left = cut_line(vec![Span::raw(" "), Span::styled(notice.clone(), t.danger())], room).spans;
    }
    let rw = text::spans_width(&right) as u16;
    // the count is the left side's last part, after the space, what needs you and the gap
    let work_at = match (app.notice.is_none(), left.len()) {
        (true, 4) => {
            let x = text::spans_width(&left[..3]) as u16;
            let cw = (text::width(&left[3].content) as u16).min(area.width.saturating_sub(x));
            Rect { x: area.x + x, y: area.y, width: cw, height: 1 }
        }
        _ => Rect::default(),
    };
    f.buffer_mut().set_line(area.x, area.y, &cut_line(left, w), area.width);
    if rw > 0 && rw <= area.width {
        f.buffer_mut().set_line(area.x + area.width - rw, area.y, &Line::from(right), rw);
    }
    work_at
}

/// The keys: every view's, then the focused view's own, then the mouse. It scrolls when the terminal is too short.
fn help(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let w = area.width.saturating_sub(4).min(76);
    if w < 24 || area.height < 5 {
        return;
    }
    let key_w = 19usize;
    let inner = w as usize - 2;
    let mut lines: Vec<Line> = Vec::new();
    let row = |k: &KeyHelp| {
        let first = vec![Span::raw(" "), Span::styled(text::pad(k.keys, key_w), t.text()), Span::raw(" ")];
        let rest = vec![Span::raw(" ".repeat(key_w + 2))];
        text::wrap(&[Span::styled(k.what.to_string(), t.dim())], inner, &first, &rest)
    };
    let mut sections = app.help_keys();
    sections.push(("Mouse", MOUSE));
    for (i, (title, keys)) in sections.into_iter().enumerate() {
        if i > 0 {
            lines.push(Line::default());
        }
        lines.push(Line::from(Span::styled(format!(" {title}"), t.strong())));
        lines.extend(keys.iter().flat_map(row));
    }
    let h = (lines.len() as u16 + 2).min(area.height);
    let rows = (h - 2) as usize;
    app.help_top = app.help_top.min(lines.len().saturating_sub(rows));
    let more = lines.len() > rows;
    let rect = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, rect);
    let bottom = if more { " ↑ ↓ scroll · Esc or ? closes " } else { " Esc or ? closes " };
    let block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float())
        .title(Span::styled(" Keys ", t.strong())).title_bottom(Span::styled(bottom, t.faint()));
    let shown: Vec<Line> = lines.into_iter().skip(app.help_top).take(rows).collect();
    f.render_widget(Paragraph::new(shown).block(block), rect);
}

/// The mouse, in every view.
pub const MOUSE: &[KeyHelp] = &[
    crate::keys::help("Click", "Selects; a click on the selected card or run opens it (in a run's log: unfolds its result)"),
    crate::keys::help("Wheel", "Scrolls (with Shift, the board's columns sideways)"),
];
