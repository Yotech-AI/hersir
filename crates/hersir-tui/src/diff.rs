//! A changed file's diff as rows, without the screen: git's hunks (`card_file_diff`) over the file's two texts become
//! unchanged, removed and added lines with their numbers, line for line as the window's Changes view (src/lib/changes.ts),
//! so the counts, the window and GitHub agree. Long stretches of unchanged lines fold, keeping `CONTEXT` lines next to a
//! change. A pull request's diff (source "pull") has no texts: its patch's rows, with the lines it leaves out as folds.
//! Side by side, each removed line pairs with the added line at the same place in its hunk.
use crate::model::{DiffHunk, FileChange, FileDiff};
use crate::text;

/// Unchanged lines kept in sight around a change (the window's `CONTEXT`).
pub const CONTEXT: usize = 3;
/// The fewest unchanged lines a fold hides (the window's `MIN_FOLD`).
pub const MIN_FOLD: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Added,
    Removed,
}

/// One line of the diff: its number in the old text and in the new one (an added line has no old number, a removed one
/// no new number), and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
}

/// A line of the diff, or unchanged lines folded away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Line(Row),
    /// This many unchanged lines; `missing`: a pull request's diff leaves them out, so they can't be shown.
    Fold { lines: usize, missing: bool },
}

/// What the diff view shows for a file: its rows, or a sentence instead (binary, too big, renamed without changes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Items(Vec<Item>),
    Note(String),
}

/// The file's diff as the view shows it; `unfolded`: every unchanged line, no folds.
pub fn body(f: &FileChange, d: &FileDiff, unfolded: bool) -> Body {
    if d.binary || f.binary {
        return Body::Note(match f.status.as_str() {
            "added" => format!("Binary file added: {}.", text::bytes(d.new_size)),
            "deleted" => format!("Binary file deleted: {}.", text::bytes(d.old_size)),
            _ => format!("Binary file changed: {} → {}.", text::bytes(d.old_size), text::bytes(d.new_size)),
        });
    }
    if let Some(patch) = &d.patch {
        return Body::Items(patch_items(patch));
    }
    if d.too_large {
        return Body::Note(format!(
            "Too big to show here: {}. Open it in your editor to read it.",
            text::bytes(d.old_size.max(d.new_size))
        ));
    }
    if f.same_content() {
        return Body::Note(if f.status == "copied" { "Copied, no changes." } else { "Renamed, no changes." }.into());
    }
    if f.status == "typechange" {
        return Body::Note("Changed type.".into());
    }
    let old = lines(d.old_text.as_deref().unwrap_or(""));
    let new = lines(d.new_text.as_deref().unwrap_or(""));
    match rows(&old, &new, &d.hunks) {
        Some(rows) if unfolded => Body::Items(rows.into_iter().map(Item::Line).collect()),
        Some(rows) => Body::Items(fold(rows)),
        None => Body::Note("The file changed on disk while it loaded: Esc, then Enter loads it again.".into()),
    }
}

/// A text's lines, without the empty one after a last line break (git counts no such line), and without `\r`.
pub fn lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    body.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect()
}

/// Every line of both texts, from git's hunks; None when a hunk doesn't lie inside both texts in order (the file changed
/// on disk between git's diff and reading it).
pub fn rows(old: &[String], new: &[String], hunks: &[DiffHunk]) -> Option<Vec<Row>> {
    let mut out = Vec::new();
    // the next unchanged line's number in each text
    let (mut o, mut n) = (1usize, 1usize);
    for h in hunks {
        if h.old_start < 0 || h.new_start < 0 || h.old_lines < 0 || h.new_lines < 0 {
            return None;
        }
        let (os, ol, ns, nl) = (h.old_start as usize, h.old_lines as usize, h.new_start as usize, h.new_lines as usize);
        // a side without lines starts at the line before the change
        let new_from = if nl > 0 { ns } else { ns + 1 };
        let old_from = if ol > 0 { os } else { os + 1 };
        if new_from < n || old_from < o || (ol > 0 && (os < 1 || os + ol - 1 > old.len())) || (nl > 0 && (ns < 1 || ns + nl - 1 > new.len())) {
            return None;
        }
        // the unchanged lines before it move in step in both texts
        if new_from - n != old_from - o {
            return None;
        }
        while n < new_from {
            out.push(Row { kind: Kind::Same, old: Some(o), new: Some(n), text: new[n - 1].clone() });
            o += 1;
            n += 1;
        }
        for i in 0..ol {
            out.push(Row { kind: Kind::Removed, old: Some(os + i), new: None, text: old[os + i - 1].clone() });
        }
        for i in 0..nl {
            out.push(Row { kind: Kind::Added, old: None, new: Some(ns + i), text: new[ns + i - 1].clone() });
        }
        o = old_from + ol;
        n = new_from + nl;
    }
    // the unchanged lines after the last change, the same number in both
    if (new.len() + 1).checked_sub(n)? != (old.len() + 1).checked_sub(o)? {
        return None;
    }
    while n <= new.len() {
        out.push(Row { kind: Kind::Same, old: Some(o), new: Some(n), text: new[n - 1].clone() });
        o += 1;
        n += 1;
    }
    Some(out)
}

/// Folds every stretch of unchanged lines that hides at least `MIN_FOLD`, keeping `CONTEXT` lines next to a change. A
/// file without changes isn't folded.
pub fn fold(rows: Vec<Row>) -> Vec<Item> {
    if rows.iter().all(|r| r.kind == Kind::Same) {
        return rows.into_iter().map(Item::Line).collect();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        if rows[i].kind != Kind::Same {
            out.push(Item::Line(rows[i].clone()));
            i += 1;
            continue;
        }
        let start = i;
        while i < rows.len() && rows[i].kind == Kind::Same {
            i += 1;
        }
        let (at_top, at_end) = (start == 0, i == rows.len());
        let keep_before = if at_top { 0 } else { CONTEXT };
        let keep_after = if at_end { 0 } else { CONTEXT };
        let len = i - start;
        if len >= keep_before + keep_after + MIN_FOLD {
            out.extend(rows[start..start + keep_before].iter().cloned().map(Item::Line));
            out.push(Item::Fold { lines: len - keep_before - keep_after, missing: false });
            out.extend(rows[i - keep_after..i].iter().cloned().map(Item::Line));
        } else {
            out.extend(rows[start..i].iter().cloned().map(Item::Line));
        }
    }
    out
}

/// A pull request's diff of one file (no texts): removed lines with their old number, added and unchanged ones with both,
/// and the unchanged lines before and between hunks that the diff leaves out (the window's `patchRows`).
pub fn patch_items(patch: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let (mut old_no, mut new_no) = (0usize, 0usize);
    let mut started = false;
    let text = patch.replace("\r\n", "\n");
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for line in lines {
        if let Some((o, n)) = hunk_header(line) {
            let next_new = if n.1 == 0 { n.0 } else { n.0.saturating_sub(1) };
            if next_new > new_no {
                out.push(Item::Fold { lines: next_new - new_no, missing: true });
            }
            old_no = if o.1 == 0 { o.0 } else { o.0.saturating_sub(1) };
            new_no = next_new;
            started = true;
            continue;
        }
        if !started || line.starts_with('\\') {
            continue;
        }
        let (kind, body) = match line.chars().next() {
            Some('+') => (Kind::Added, &line[1..]),
            Some('-') => (Kind::Removed, &line[1..]),
            Some(' ') => (Kind::Same, &line[1..]),
            _ => (Kind::Same, line),
        };
        match kind {
            Kind::Added => {
                new_no += 1;
                out.push(Item::Line(Row { kind, old: None, new: Some(new_no), text: body.into() }));
            }
            Kind::Removed => {
                old_no += 1;
                out.push(Item::Line(Row { kind, old: Some(old_no), new: None, text: body.into() }));
            }
            Kind::Same => {
                old_no += 1;
                new_no += 1;
                out.push(Item::Line(Row { kind, old: Some(old_no), new: Some(new_no), text: body.into() }));
            }
        }
    }
    out
}

/// `@@ -12,3 +12,5 @@`: each side's start and line count (1 when left out).
fn hunk_header(line: &str) -> Option<((usize, usize), (usize, usize))> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let side = |s: &str| -> Option<(usize, usize)> {
        match s.split_once(',') {
            Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
            None => Some((s.parse().ok()?, 1)),
        }
    };
    Some((side(old)?, side(new)?))
}

/// Side by side: each row's left (the old text) and right (the new one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pair {
    Line { left: Option<Row>, right: Option<Row> },
    Fold { lines: usize, missing: bool },
}

/// The items side by side: an unchanged line on both sides; in each change, the n-th removed line beside the n-th added
/// one (as the window compares them), the rest beside nothing.
pub fn pairs(items: &[Item]) -> Vec<Pair> {
    let mut out = Vec::new();
    let mut removed: Vec<Row> = Vec::new();
    let mut added: Vec<Row> = Vec::new();
    let flush = |removed: &mut Vec<Row>, added: &mut Vec<Row>, out: &mut Vec<Pair>| {
        let n = removed.len().max(added.len());
        let (mut r, mut a) = (removed.drain(..), added.drain(..));
        for _ in 0..n {
            out.push(Pair::Line { left: r.next(), right: a.next() });
        }
    };
    for item in items {
        match item {
            Item::Line(row) if row.kind == Kind::Removed => {
                // a removed line after added ones starts a new change
                if !added.is_empty() {
                    flush(&mut removed, &mut added, &mut out);
                }
                removed.push(row.clone());
            }
            Item::Line(row) if row.kind == Kind::Added => added.push(row.clone()),
            Item::Line(row) => {
                flush(&mut removed, &mut added, &mut out);
                out.push(Pair::Line { left: Some(row.clone()), right: Some(row.clone()) });
            }
            Item::Fold { lines, missing } => {
                flush(&mut removed, &mut added, &mut out);
                out.push(Pair::Fold { lines: *lines, missing: *missing });
            }
        }
    }
    flush(&mut removed, &mut added, &mut out);
    out
}

/// The widest line number, in digits (at least 2).
pub fn digits(items: &[Item]) -> usize {
    let most = items
        .iter()
        .filter_map(|i| match i {
            Item::Line(r) => Some(r.old.unwrap_or(0).max(r.new.unwrap_or(0))),
            Item::Fold { .. } => None,
        })
        .max()
        .unwrap_or(0);
    most.to_string().len().max(2)
}

/// The index of each change's first line among `items`: where `]` and `[` go.
pub fn change_starts(items: &[Item]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut in_change = false;
    for (i, item) in items.iter().enumerate() {
        let changed = matches!(item, Item::Line(r) if r.kind != Kind::Same);
        if changed && !in_change {
            out.push(i);
        }
        in_change = changed;
    }
    out
}

/// Code as the terminal shows it: a tab as four spaces, other control characters as a space.
pub fn printable(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\t' => out.push_str("    "),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// `s` broken into pieces at most `w` columns wide (at least one piece, maybe empty).
pub fn chunks(s: &str, w: usize) -> Vec<String> {
    let w = w.max(1);
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0;
    for c in s.chars() {
        let cw = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if cur_w + cw > w && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            cur_w = 0;
        }
        cur.push(c);
        cur_w += cw;
    }
    out.push(cur);
    out
}
