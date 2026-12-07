//! What the card's own views (Changes, Screenshots, Files) share: their header, a selected list that scrolls, and a
//! path cut from the left.
use crate::views::Ctx;
use crate::source::Commands;
use crate::text::{self, cut_line};
use gizai_core::model::Task;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The card a view of its own shows: from the shared data, else asked for.
pub fn task(id: &str, ctx: &Ctx) -> Option<Task> {
    ctx.data.tasks.iter().find(|t| t.id == id).cloned().or_else(|| ctx.source.get_task(id).ok())
}

/// The header: the card's mark and id (bold; in the focus colour while the pane has the focus), `·` and the view's name
/// (and what it shows, `what`), and on the right `place` ("1–20 of 40") when it scrolls.
pub fn header(f: &mut Frame, area: Rect, ctx: &Ctx, task: Option<&Task>, title: &str, what: Option<&str>, place: &str) {
    let t = ctx.theme;
    let mut head = vec![Span::raw(" ")];
    match task {
        Some(task) => {
            if ctx.data.working(&task.id) {
                head.push(Span::styled("● ", t.live()));
            } else if ctx.data.needs_you(task) {
                head.push(Span::styled("◆ ", t.needs()));
            }
            head.push(Span::styled(task.identifier.clone(), if ctx.focused { t.focus() } else { t.strong() }));
            head.push(Span::styled(" · ", t.faint()));
            head.push(Span::styled(title.to_string(), t.strong()));
        }
        None => head.push(Span::styled(title.to_string(), if ctx.focused { t.focus() } else { t.strong() })),
    }
    if let Some(what) = what {
        head.push(Span::styled(" · ", t.faint()));
        head.push(Span::styled(what.to_string(), t.dim()));
    }
    let pw = text::width(place) as u16;
    let hw = area.width.saturating_sub(pw);
    f.buffer_mut().set_line(area.x, area.y, &cut_line(head, hw as usize), hw);
    if pw > 0 && pw < area.width {
        f.buffer_mut().set_string(area.x + hw, area.y, place, t.faint());
    }
}

/// " 1–20 of 40 " when `n` lines don't fit in `shown`, else nothing.
pub fn place(top: usize, shown: usize, n: usize) -> String {
    if n > shown && shown > 0 { format!(" {}–{} of {} ", top + 1, (top + shown).min(n), n) } else { String::new() }
}

/// The first line to show so that `selected` is in sight, `rows` at a time, from `top`.
pub fn follow(top: usize, selected: usize, rows: usize) -> usize {
    let rows = rows.max(1);
    if selected < top {
        selected
    } else if selected >= top + rows {
        selected + 1 - rows
    } else {
        top
    }
}

/// A path at most `w` columns wide, cut from the left so its file name stays: `…components/PriceSlider.tsx`.
pub fn cut_left(s: &str, w: usize) -> String {
    if text::width(s) <= w {
        return s.to_string();
    }
    if w == 0 {
        return String::new();
    }
    let mut out: Vec<char> = Vec::new();
    let mut used = 1;
    for c in s.chars().rev() {
        let cw = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if used + cw > w {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.reverse();
    format!("…{}", out.into_iter().collect::<String>())
}

/// A list with headings, made at a width: its lines, and the line each item (what ↑ ↓ select) is on.
#[derive(Default)]
pub struct Listed {
    pub lines: Vec<ratatui::text::Line<'static>>,
    pub items: Vec<usize>,
}

impl Listed {
    pub fn line(&mut self, line: ratatui::text::Line<'static>) {
        self.lines.push(line);
    }

    /// A line that is an item.
    pub fn item(&mut self, line: ratatui::text::Line<'static>) {
        self.items.push(self.lines.len());
        self.lines.push(line);
    }

    /// An empty line between two parts (never two, never first).
    pub fn gap(&mut self) {
        if self.lines.last().is_some_and(|l| !l.spans.is_empty()) {
            self.lines.push(ratatui::text::Line::default());
        }
    }

    /// Draws it in `area` (one column of margin each side), scrolled from `top` so the item `selected` shows, with the
    /// `selected` fill on it. The item under a line, for the mouse: `item_at`.
    pub fn draw(&self, f: &mut Frame, area: Rect, selected: usize, top: &mut usize, ctx: &Ctx) {
        let rows = area.height as usize;
        let at = self.items.get(selected).copied();
        if let Some(at) = at {
            *top = follow(*top, at, rows);
            // the heading of the first item of a part shows with it
            if *top == at && at > 0 && !self.items.contains(&(at - 1)) && !self.lines[at - 1].spans.is_empty() {
                *top = at - 1;
            }
        }
        *top = (*top).min(self.lines.len().saturating_sub(rows));
        let w = area.width.saturating_sub(2);
        for (i, line) in self.lines.iter().enumerate().skip(*top).take(rows) {
            let y = area.y + (i - *top) as u16;
            f.buffer_mut().set_line(area.x + 1, y, line, w);
            if Some(i) == at {
                f.buffer_mut().set_style(Rect { x: area.x, y, width: area.width, height: 1 }, ctx.theme.selected(ctx.focused));
            }
        }
    }

    /// The item on the line drawn at `row` of `area`, scrolled from `top`.
    pub fn item_at(&self, area: Rect, top: usize, row: u16) -> Option<usize> {
        if row < area.y || row >= area.y + area.height {
            return None;
        }
        let line = top + (row - area.y) as usize;
        self.items.iter().position(|&l| l == line)
    }
}

/// A row of a list: `left` then `right` at the far end; when both don't fit, `left` is cut with … (and `right` left out
/// only when even a few characters of `left` wouldn't fit beside it).
pub fn row(left: Vec<Span<'static>>, right: Vec<Span<'static>>, w: usize) -> ratatui::text::Line<'static> {
    let rw = text::spans_width(&right);
    if right.is_empty() || rw + 2 + 8 > w {
        return cut_line(left, w);
    }
    let mut spans = cut_line(left, w - rw - 2).spans;
    let lw = text::spans_width(&spans);
    spans.push(Span::raw(" ".repeat(w - lw - rw)));
    spans.extend(right);
    cut_line(spans, w)
}
