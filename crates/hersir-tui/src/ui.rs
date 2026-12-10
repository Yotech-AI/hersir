//! The layout. From 120 columns: the Chief's pane on the left (a third, 40 columns at least), the board or a card on the
//! right, the status bar at the bottom. Under 120 columns: one pane at a time, its name among the panes' on the top line
//! (Tab shows the next). The sidebar (`>sidebar`), when shown, comes first: beside the panes, and under 80 columns over
//! the pane. A hidden pane (`>board hide`, `z`) takes no room. `hersir-tui chief` shows only the Chief's pane, without
//! the panes' names and without the status bar (GA-432): the pane's header line shows what needs you and the agents at
//! work, and the CLI gets the bottom row. The command line covers the bottom line (the status bar, or the pane's last
//! row), its list above it; `?` shows the keys and the commands over everything.
use crate::app::{App, Data};
use crate::keys::KeyHelp;
use crate::sidebar::{self, FLOATS_UNDER};
use crate::text::{self, cut_line};
use crate::theme::Theme;
use crate::views::Ctx;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

/// From this many columns, the panes show side by side.
pub const WIDE: u16 = 120;
/// The Chief's pane's least width, side by side, by default (`layout.chief_width = "auto"`).
pub const CHIEF_MIN: u16 = crate::config::CHIEF_MIN;

pub fn draw(f: &mut Frame, app: &mut App) {
    // what the source said by itself (the demo's terminal) reaches the views first; a view that opened something as it
    // drew (the Chief's pane, its session) may have output already: drawn again with it
    app.pump();
    draw_once(f, app);
    if app.pump() {
        f.render_widget(Clear, f.area());
        draw_once(f, app);
    }
}

fn draw_once(f: &mut Frame, app: &mut App) {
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
    let shown: Vec<usize> = (0..app.panes.len()).filter(|&i| !app.panes[i].hidden).collect();
    // GA-432: `hersir-tui chief` has no status bar: the Chief's header line shows what needs you and the agents at work,
    // and the CLI gets the bottom row
    let alone = app.only_chief && shown.len() == 1;
    app.data.chief_alone = alone;
    app.data.notice = app.notice.clone();
    let mut main = Rect { height: area.height - u16::from(!alone), ..area };
    let status = Rect { y: area.y + area.height - 1, height: 1, ..area };
    app.side.area = Rect::default();
    // the sidebar beside the panes from 80 columns (with its line on the right); under 80 it floats over the pane
    let side_w = (sidebar::WIDTH + 1).min(main.width / 2);
    let side_beside = app.side.shown && area.width >= FLOATS_UNDER;
    if side_beside {
        let open = app.open_section_index();
        app.side.draw(f, Rect { width: side_w, ..main }, open, &app.data, &t, false);
        main = Rect { x: main.x + side_w, width: main.width - side_w, ..main };
    }
    if alone {
        draw_pane(f, app, shown[0], main);
    } else if area.width >= WIDE {
        // the Chief's pane at its width (`layout.chief_width`: a third, 40 columns at least, by default), on the left or
        // the right as `layout.chief` puts it; the others sharing the rest, a line between each; one pane alone takes all
        let n = shown.len() as u16;
        let chief = app.pane_of("chief").filter(|c| n > 1 && shown.contains(c));
        let chief_w = chief.map_or(0, |_| app.data.settings.chief_width.columns(main.width));
        let others = n - u16::from(chief.is_some());
        let rest = main.width.saturating_sub(chief_w + n.saturating_sub(1));
        let mut x = main.x;
        for (k, &i) in shown.iter().enumerate() {
            let w = if Some(i) == chief { chief_w } else if k + 1 == shown.len() { main.x + main.width - x } else { rest / others.max(1) };
            draw_pane(f, app, i, Rect { x, width: w, ..main });
            x += w;
            if k + 1 < shown.len() {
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
            if pane.hidden || x + w > main.x + main.width {
                app.tabs.push(Rect::default());
                continue;
            }
            let style = if i == app.focus && !app.side.focused { t.focus() } else { t.faint() };
            f.buffer_mut().set_string(x, main.y, name, style);
            app.tabs.push(Rect { x, y: main.y, width: w, height: 1 });
            x += w + 2;
        }
        let body = Rect { y: main.y + 1, height: main.height.saturating_sub(1), ..main };
        draw_pane(f, app, app.focus, body);
        if app.side.shown && !side_beside {
            let open = app.open_section_index();
            app.side.draw(f, Rect { width: side_w, ..body }, open, &app.data, &t, true);
        }
    }
    if !alone {
        app.at_work = status_bar(f, app, status);
    }
    if let Some(says) = &app.note {
        note(f, says, area, &t);
    }
    if let Some(cmd) = app.cmd.as_mut() {
        cmd.draw(f, area, &app.data, &*app.source, &t);
    }
    if let Some(form) = app.form.as_mut() {
        form.draw(f, area, &app.data, &*app.source, &t);
    }
    if app.help {
        help(f, app, area);
    }
}

/// What happened (`App::note`), whole: in a box over the status bar, as many lines as it takes.
fn note(f: &mut Frame, says: &str, area: Rect, t: &Theme) {
    if area.height < 5 || area.width < 8 {
        return;
    }
    let mut lines = text::wrap(&[Span::styled(says.to_string(), t.text())], area.width as usize - 4, &[], &[]);
    lines.truncate(area.height as usize - 4);
    let h = lines.len() as u16 + 2;
    let rect = Rect { x: area.x, y: area.y + area.height - 1 - h, width: area.width, height: h };
    f.render_widget(Clear, rect);
    let block = Block::default().borders(Borders::ALL).border_style(t.rule()).style(t.float());
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    for (i, line) in lines.iter().enumerate() {
        f.buffer_mut().set_line(inner.x + 1, inner.y + i as u16, line, inner.width.saturating_sub(1));
    }
}

fn draw_pane(f: &mut Frame, app: &mut App, i: usize, area: Rect) {
    app.areas[i] = area;
    let ctx = Ctx { source: &*app.source, data: &app.data, theme: &app.theme, focused: i == app.focus && !app.side.focused };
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
    let long = |short: bool| counts(&app.data, t, short);
    let conn = app.source.connection();
    let conn_span = Span::styled(conn.text, if conn.problem { t.danger() } else { t.dim() });
    // `?`, or where `[keys]` moved it
    let help_key = app.data.settings.keys.now(crate::bindings::Chord::plain('?')).label();
    let keys = Span::styled(format!("   {help_key} keys "), t.faint());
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

/// The status bar's left part: a space, what needs you, three spaces, and the agents at work (its last span: a click on
/// it opens At work); `short`: `◆ 4` and `● 3`. GA-432: the Chief's header line in `hersir-tui chief` starts with it.
pub fn counts(data: &Data, t: &Theme, short: bool) -> Vec<Span<'static>> {
    let needs = data.needs_count();
    let work = data.at_work();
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
}

/// The keys: every view's, then the focused view's own, then the mouse, then the commands. It scrolls when the terminal
/// is too short.
fn help(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let w = area.width.saturating_sub(4).min(76);
    if w < 24 || area.height < 5 {
        return;
    }
    let inner = w as usize - 2;
    let mut lines: Vec<Line> = Vec::new();
    let row = |keys: &str, what: &str, key_w: usize| {
        let first = vec![Span::raw(" "), Span::styled(text::pad(keys, key_w), t.text()), Span::raw(" ")];
        let rest = vec![Span::raw(" ".repeat(key_w + 2))];
        text::wrap(&[Span::styled(what.to_string(), t.dim())], inner, &first, &rest)
    };
    let mut sections = app.help_keys();
    sections.push(("Mouse", MOUSE));
    for (i, (title, keys)) in sections.into_iter().enumerate() {
        if i > 0 {
            lines.push(Line::default());
        }
        lines.push(Line::from(Span::styled(format!(" {title}"), t.strong())));
        // each key as `[keys]` moved it
        let moved = &app.data.settings.keys;
        lines.extend(keys.iter().flat_map(|k: &KeyHelp| row(&moved.shown(k.keys), k.what, 19)));
    }
    // the commands, after the keys: how each is written (its column as wide as the longest, at most half the list)
    let commands = app.help_commands();
    let cmd_w = commands.iter().map(|(u, _)| text::width(u)).max().unwrap_or(0).min(inner / 2).max(19);
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(" Commands", t.strong())));
    for (usage, what) in &commands {
        lines.extend(row(usage, what, cmd_w));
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
    crate::keys::help("Wheel", "Scrolls (with Shift, the board's columns sideways); in the Chief's pane its history"),
];
