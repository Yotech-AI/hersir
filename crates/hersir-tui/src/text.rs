//! Text in terminal columns: widths, cutting with …, and wrapping styled text into lines.
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

pub fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|s| width(&s.content)).sum()
}

/// `s` in at most `max` columns, ending with … when it had to be cut.
pub fn cut(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > max - 1 {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

/// `s` padded with spaces to `w` columns (cut with … when longer).
pub fn pad(s: &str, w: usize) -> String {
    let s = cut(s, w);
    let n = w.saturating_sub(width(&s));
    format!("{s}{}", " ".repeat(n))
}

/// A line of spans cut to `max` columns, the last one ending with … when cut.
pub fn cut_line(spans: Vec<Span<'static>>, max: usize) -> Line<'static> {
    if spans_width(&spans) <= max {
        return Line::from(spans);
    }
    let mut out = Vec::new();
    let mut used = 0;
    for s in spans {
        let w = width(&s.content);
        if used + w < max {
            used += w;
            out.push(s);
            continue;
        }
        // this span reaches the end: what fits of it before the …
        let room = max - used;
        let mut kept = String::new();
        let mut taken = 0;
        for ch in s.content.chars() {
            let cw = ch.width().unwrap_or(0);
            if taken + cw > room.saturating_sub(1) {
                break;
            }
            kept.push(ch);
            taken += cw;
        }
        if room > 0 {
            kept.push('…');
            out.push(Span::styled(kept, s.style));
        }
        break;
    }
    Line::from(out)
}

/// Styled text wrapped into lines of at most `max` columns. Words stay whole where they fit; a word longer than a line is
/// broken. The first line starts with `first`, the others with `rest` (a hanging indent).
pub fn wrap(spans: &[Span<'static>], max: usize, first: &[Span<'static>], rest: &[Span<'static>]) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let max = max.max(spans_width(first).max(spans_width(rest)) + 1);
    let mut line: Vec<Span<'static>> = first.to_vec();
    let mut used = spans_width(first);
    let mut empty = true;
    let mut newline = |line: &mut Vec<Span<'static>>, used: &mut usize, empty: &mut bool| {
        while line.last().is_some_and(|s| s.content.trim().is_empty() && !s.content.is_empty()) && !*empty {
            line.pop();
        }
        out.push(Line::from(std::mem::replace(line, rest.to_vec())));
        *used = spans_width(rest);
        *empty = true;
    };
    // a word is the pieces between two spaces, also when they differ in style ("**browser**," stays one word)
    let mut words: Vec<(Vec<(String, Style)>, bool)> = Vec::new();
    for (tok, style, space) in tokens(spans) {
        match words.last_mut() {
            Some((parts, last_space)) if *last_space == space => parts.push((tok, style)),
            _ => words.push((vec![(tok, style)], space)),
        }
    }
    for (parts, space) in words {
        let w: usize = parts.iter().map(|(p, _)| width(p)).sum();
        if space {
            if empty {
                continue;
            }
            if used + w > max {
                newline(&mut line, &mut used, &mut empty);
                continue;
            }
            line.extend(parts.into_iter().map(|(p, style)| Span::styled(p, style)));
            used += w;
            continue;
        }
        if used + w > max && !empty {
            newline(&mut line, &mut used, &mut empty);
        }
        for (tok, style) in parts {
            let mut word = tok.as_str();
            while used + width(word) > max {
                let room = max - used;
                if room == 0 && !empty {
                    // the line is full: the rest of the word goes on the next
                    newline(&mut line, &mut used, &mut empty);
                    continue;
                }
                let mut split = 0;
                let mut taken = 0;
                for (i, ch) in word.char_indices() {
                    let cw = ch.width().unwrap_or(0);
                    if taken + cw > room {
                        break;
                    }
                    taken += cw;
                    split = i + ch.len_utf8();
                }
                if split == 0 {
                    // not even one character fits after the indent: put it on a line of its own
                    split = word.chars().next().map(char::len_utf8).unwrap_or(word.len());
                }
                line.push(Span::styled(word[..split].to_string(), style));
                empty = false;
                newline(&mut line, &mut used, &mut empty);
                word = &word[split..];
            }
            if !word.is_empty() {
                used += width(word);
                line.push(Span::styled(word.to_string(), style));
                empty = false;
            }
        }
    }
    if !empty || out.is_empty() {
        out.push(Line::from(line));
    }
    out
}

/// The spans' text cut into words and runs of spaces, each with its span's style.
fn tokens(spans: &[Span<'static>]) -> Vec<(String, Style, bool)> {
    let mut out = Vec::new();
    for s in spans {
        let mut cur = String::new();
        let mut cur_space = false;
        for ch in s.content.chars() {
            let space = ch.is_whitespace();
            if !cur.is_empty() && space != cur_space {
                out.push((std::mem::take(&mut cur), s.style, cur_space));
            }
            cur_space = space;
            cur.push(if space { ' ' } else { ch });
        }
        if !cur.is_empty() {
            out.push((cur, s.style, cur_space));
        }
    }
    out
}

/// "just now", "5m ago", "3h ago", "yesterday", "4d ago": the window's `relTime` (src/lib/format.ts).
pub fn ago(ms: i64, now: i64) -> String {
    let s = ((now - ms) as f64 / 1000.0).round() as i64;
    if s < 60 {
        return "just now".into();
    }
    let m = (s as f64 / 60.0).round() as i64;
    if m < 60 {
        return format!("{m}m ago");
    }
    let h = (m as f64 / 60.0).round() as i64;
    if h < 24 {
        return format!("{h}h ago");
    }
    let d = (h as f64 / 24.0).round() as i64;
    if d == 1 { "yesterday".into() } else { format!("{d}d ago") }
}

/// "47 min", "1 h 47 min": how long a run took (or has taken).
pub fn minutes(ms: i64) -> String {
    let m = (ms.max(0) as f64 / 60_000.0).round() as i64;
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}

/// "5200", "410k", "2.4M": the window's `formatTokens` (src/lib/runs.ts).
pub fn tokens_count(n: i64) -> String {
    if n < 1000 {
        n.to_string()
    } else if n < 1_000_000 {
        format!("{}k", (n as f64 / 1000.0).round() as i64)
    } else {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    }
}

/// "48 B", "1.3 KB", "178 KB": the window's `formatBytes` (src/lib/format.ts).
pub fn bytes(n: i64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = n as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v < 10.0 { format!("{v:.1} {}", units[i]) } else { format!("{} {}", v.round() as i64, units[i]) }
}

/// "$0.62": the window's `formatCost` (src/lib/runs.ts), from millionths of a dollar.
pub fn cost(micros: i64) -> String {
    format!("${:.2}", micros as f64 / 1_000_000.0)
}

/// Preformatted text (a tool's output, code, JSON) in lines of at most `max` columns, each after `indent` spaces: its
/// lines as they are (tabs as four spaces), so code and JSON keep their indent. A longer line is broken, and what follows
/// keeps that line's own indent. Empty lines at its end are left out.
pub fn pre(s: &str, max: usize, indent: usize, style: Style) -> Vec<Line<'static>> {
    let room = max.saturating_sub(indent).max(4);
    let mut out = Vec::new();
    for raw in s.trim_end().split('\n') {
        let raw = raw.trim_end_matches('\r').replace('\t', "    ");
        // its own indent, kept on the lines it breaks into, as long as half the room is left for the text
        let lead = raw.chars().take_while(|c| *c == ' ').count().min(room / 2);
        let mut cur = String::new();
        let mut used = 0;
        let mut first = true;
        for ch in raw.chars() {
            let cw = ch.width().unwrap_or(0);
            if used + cw > room && !cur.is_empty() {
                out.push(Line::from(vec![Span::raw(" ".repeat(indent)), Span::styled(std::mem::take(&mut cur), style)]));
                first = false;
                cur = " ".repeat(lead);
                used = lead;
            }
            cur.push(ch);
            used += cw;
        }
        if first || cur.len() > lead {
            out.push(Line::from(vec![Span::raw(" ".repeat(indent)), Span::styled(cur, style)]));
        }
    }
    out
}
