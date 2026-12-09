//! Markdown (a card's description and acceptance criteria, comments) as terminal lines: bold headings, emphasis, `code`,
//! lists and checkboxes (☐ ☑), numbered lists, quotes, code blocks on a recess, tables as rows, links underlined with
//! their address after them (a Hersir item's as `hersir:task/GA-12`, whichever name it was written with), images as their
//! alt text.
use crate::text::{self, wrap};
use crate::theme::Theme;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// `md` as lines of at most `width` columns, each after `indent` spaces.
pub fn render(md: &str, width: usize, indent: usize, theme: &Theme) -> Vec<Line<'static>> {
    let mut r = Renderer { theme, width: width.max(indent + 8), indent, out: Vec::new(), inline: Vec::new(), styles: vec![theme.text()],
        items: Vec::new(), lists: Vec::new(), quotes: 0, code: None, links: Vec::new(), cells: Vec::new() };
    let opts = Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
    for ev in Parser::new_ext(md, opts) {
        r.event(ev);
    }
    r.flush();
    while r.out.last().is_some_and(|l| l.spans.is_empty()) {
        r.out.pop();
    }
    r.out
}

/// How many of the text's checkboxes are ticked, and how many it has: "2 of 4".
pub fn checkboxes(md: &str) -> (usize, usize) {
    let (mut done, mut all) = (0, 0);
    for ev in Parser::new_ext(md, Options::ENABLE_TASKLISTS) {
        if let Event::TaskListMarker(checked) = ev {
            all += 1;
            done += checked as usize;
        }
    }
    (done, all)
}

/// A link's address as it shows after the link: a link to a Hersir item as `hersir:task/GA-12`, also one an older Hersir
/// wrote as `gizai:task/GA-12` (`ITEM_LINK_SCHEMES`), and any other address as it is.
fn item_address(url: String) -> String {
    let [own, older] = gizai_core::chat::ITEM_LINK_SCHEMES;
    match url.strip_prefix(older) {
        Some(rest) if gizai_core::chat::ITEM_KINDS.iter().any(|k| rest.strip_prefix(k).is_some_and(|r| r.starts_with('/'))) => {
            format!("{own}{rest}")
        }
        _ => url,
    }
}

struct Item {
    marker: String,
    /// Its first line was written, so what follows in it is indented under its text.
    started: bool,
}

struct Renderer<'t> {
    theme: &'t Theme,
    width: usize,
    indent: usize,
    out: Vec<Line<'static>>,
    /// The text of the block being read.
    inline: Vec<Span<'static>>,
    styles: Vec<Style>,
    items: Vec<Item>,
    /// Each open list: the next number of a numbered one.
    lists: Vec<Option<u64>>,
    quotes: usize,
    code: Option<String>,
    links: Vec<String>,
    cells: Vec<Vec<Span<'static>>>,
}

impl Renderer<'_> {
    fn style(&self) -> Style {
        *self.styles.last().unwrap_or(&Style::new())
    }

    fn push_style(&mut self, f: impl FnOnce(Style) -> Style) {
        let s = f(self.style());
        self.styles.push(s);
    }

    fn pop_style(&mut self) {
        if self.styles.len() > 1 {
            self.styles.pop();
        }
    }

    fn text(&mut self, s: &str) {
        let style = self.style();
        self.inline.push(Span::styled(s.to_string(), style));
    }

    /// An empty line between blocks, never two, never first.
    fn blank(&mut self) {
        if self.out.last().is_some_and(|l| !l.spans.is_empty()) {
            self.out.push(Line::default());
        }
    }

    /// The start of a block's lines: the indent, the quotes' bars, the items' indents and, on an item's first line, its
    /// marker.
    fn prefixes(&mut self) -> (Vec<Span<'static>>, Vec<Span<'static>>) {
        let mut first = vec![Span::raw(" ".repeat(self.indent))];
        let mut rest = first.clone();
        for _ in 0..self.quotes {
            first.push(Span::styled("│ ", self.theme.faint()));
            rest.push(Span::styled("│ ", self.theme.faint()));
        }
        let n = self.items.len();
        for (i, item) in self.items.iter_mut().enumerate() {
            let blank = " ".repeat(text::width(&item.marker));
            if i + 1 == n && !item.started {
                let style = if item.marker.starts_with('☑') { self.theme.success() } else { self.theme.dim() };
                first.push(Span::styled(item.marker.clone(), style));
                item.started = true;
            } else {
                first.push(Span::raw(blank.clone()));
            }
            rest.push(Span::raw(blank));
        }
        (first, rest)
    }

    /// Writes the block read so far, wrapped.
    fn flush(&mut self) {
        if self.inline.is_empty() {
            return;
        }
        let spans = std::mem::take(&mut self.inline);
        let (first, rest) = self.prefixes();
        let lines = wrap(&spans, self.width, &first, &rest);
        self.out.extend(lines);
    }

    fn event(&mut self, ev: Event<'_>) {
        match ev {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => {
                if let Some(code) = self.code.as_mut() {
                    code.push_str(&t);
                } else {
                    self.text(&t);
                }
            }
            Event::Code(t) => {
                let style = self.theme.code_inline();
                let s = if self.theme.has_color() { t.to_string() } else { format!("`{t}`") };
                self.inline.push(Span::styled(s, style));
            }
            Event::Html(t) | Event::InlineHtml(t) => self.text(t.trim_end_matches('\n')),
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.flush(),
            Event::Rule => {
                self.flush();
                self.blank();
                let w = self.width.saturating_sub(self.indent).min(40);
                self.out.push(Line::from(vec![Span::raw(" ".repeat(self.indent)), Span::styled("─".repeat(w), self.theme.rule())]));
                self.out.push(Line::default());
            }
            Event::TaskListMarker(checked) => {
                if let Some(item) = self.items.last_mut() {
                    item.marker = if checked { "☑ ".into() } else { "☐ ".into() };
                }
            }
            Event::FootnoteReference(t) => self.text(&format!("[{t}]")),
            Event::InlineMath(t) | Event::DisplayMath(t) => self.text(&t),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                if self.items.last().is_none_or(|i| i.started) {
                    self.blank();
                }
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.blank();
                let underline = matches!(level, HeadingLevel::H1);
                self.push_style(|s| {
                    let s = s.add_modifier(Modifier::BOLD);
                    if underline { s.add_modifier(Modifier::UNDERLINED) } else { s }
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.blank();
                self.quotes += 1;
                let faint = self.theme.dim();
                self.push_style(|s| s.patch(faint));
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.blank();
                self.code = Some(String::new());
            }
            Tag::List(start) => {
                self.flush();
                if self.items.is_empty() {
                    self.blank();
                }
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        let m = format!("{n}. ");
                        *n += 1;
                        m
                    }
                    _ => "• ".into(),
                };
                self.items.push(Item { marker, started: false });
            }
            Tag::Emphasis => self.push_style(|s| s.add_modifier(Modifier::ITALIC)),
            Tag::Strong => self.push_style(|s| s.add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => self.push_style(|s| s.add_modifier(Modifier::CROSSED_OUT)),
            Tag::Link { dest_url, .. } => {
                self.links.push(dest_url.to_string());
                let link = self.theme.link();
                self.push_style(|s| s.patch(link));
            }
            Tag::Image { .. } => self.push_style(|s| s.add_modifier(Modifier::ITALIC)),
            Tag::Table(_) => {
                self.flush();
                self.blank();
            }
            Tag::TableHead => self.push_style(|s| s.add_modifier(Modifier::BOLD)),
            Tag::TableRow => self.cells.clear(),
            Tag::TableCell => self.inline.clear(),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush(),
            TagEnd::Heading(_) => {
                self.flush();
                self.pop_style();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
                self.pop_style();
                self.blank();
            }
            TagEnd::CodeBlock => {
                let code = self.code.take().unwrap_or_default();
                self.code_lines(&code);
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                if self.items.is_empty() {
                    self.blank();
                }
            }
            TagEnd::Item => {
                self.flush();
                // an item without text (an empty checkbox) still shows its marker
                if self.items.last().is_some_and(|i| !i.started) {
                    let (first, _) = self.prefixes();
                    self.out.push(Line::from(first));
                }
                self.items.pop();
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Image => self.pop_style(),
            TagEnd::Link => {
                self.pop_style();
                let url = item_address(self.links.pop().unwrap_or_default());
                let shown: String = self.inline.iter().rev().take(1).map(|s| s.content.to_string()).collect();
                if !url.is_empty() && shown != url && !url.starts_with('#') {
                    let faint = self.theme.faint();
                    self.inline.push(Span::styled(format!(" ({url})"), faint));
                }
            }
            TagEnd::TableHead => {
                self.table_row();
                self.pop_style();
            }
            TagEnd::TableRow => self.table_row(),
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                self.cells.push(cell);
            }
            TagEnd::Table => self.blank(),
            _ => {}
        }
    }

    /// A table's row: its cells after each other, split by │.
    fn table_row(&mut self) {
        let cells = std::mem::take(&mut self.cells);
        let mut spans = Vec::new();
        for (i, cell) in cells.into_iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" │ ", self.theme.faint()));
            }
            spans.extend(cell);
        }
        self.inline = spans;
        self.flush();
    }

    /// A code block's lines on the recess, as they are; a line wider than the text is broken, not cut.
    fn code_lines(&mut self, code: &str) {
        let (first, rest) = self.prefixes();
        let lead = first;
        let pad = text::spans_width(&rest);
        let inner = self.width.saturating_sub(pad + 2).max(4);
        let style = self.theme.code();
        let mut lines: Vec<String> = Vec::new();
        for raw in code.trim_end_matches('\n').split('\n') {
            let raw = raw.replace('\t', "    ");
            let mut cur = String::new();
            let mut w = 0;
            for ch in raw.chars() {
                let cw = text::width(ch.encode_utf8(&mut [0; 4]));
                if w + cw > inner {
                    lines.push(std::mem::take(&mut cur));
                    w = 0;
                }
                cur.push(ch);
                w += cw;
            }
            lines.push(cur);
        }
        for (i, l) in lines.into_iter().enumerate() {
            let mut spans = if i == 0 { lead.clone() } else { rest.clone() };
            let fill = inner.saturating_sub(text::width(&l));
            spans.push(Span::styled(format!(" {l}{} ", " ".repeat(fill)), style));
            self.out.push(Line::from(spans));
        }
    }
}
