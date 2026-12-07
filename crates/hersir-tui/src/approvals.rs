//! The calls of the Chief's that wait for your Approve (GA-102), as a part a view shows: the Inbox under each chat that
//! has them, and the Chief's pane (card 9) for its own thread. As the window's `PendingActions` (src/components/chat):
//! why they wait, then each call with its one plain line, its tool, what it is about and what changes, the text it saves
//! or the diff against the current version (long unchanged runs folded), and why approving fails as things are now.
//!
//! - **Approve** (`approve`) runs exactly that call, once (`approve_pending_action`); **Discard** (`discard`) runs nothing.
//! - **Approve all** (`approve_all`) runs exactly the calls shown, in the order shown (`approve_pending_actions` with their
//!   ids): a call that came after they were drawn isn't in it.
//! - Each answers what Hersir said (`Said`): the call's `resultMd` ("Approved: … It failed: …", "Discarded: …"), or
//!   Hersir's sentence when the call no longer waits.
use crate::model::{DiffLine, PendingCall};
use crate::source::{Commands, Source};
use crate::text::{self, cut_line, wrap};
use crate::theme::Theme;
use ratatui::text::{Line, Span};
use std::collections::BTreeMap;

/// The `outsideTool` of a call kept because it gives an agent commands the Chief may only add with your OK (GA-323): the
/// same text as gizai-core's `pending::NEW_COMMANDS`.
pub const NEW_COMMANDS: &str = "new commands";

/// At most this many lines of a call's text or diff show; the rest is counted.
pub const MAX_TEXT_LINES: usize = 12;

/// What Hersir answered to an Approve, a Discard or another write, as a sentence: `ok` when it did what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub ok: bool,
}

impl Said {
    pub fn ok(text: impl Into<String>) -> Said {
        Said { text: text.into(), ok: true }
    }

    pub fn failed(text: impl Into<String>) -> Said {
        Said { text: text.into(), ok: false }
    }

    /// The line it shows as: `success` when it went, `danger` when it didn't.
    pub fn line(&self, w: usize, t: &Theme) -> Vec<Line<'static>> {
        let style = if self.ok { t.success() } else { t.danger() };
        wrap(&[Span::styled(self.text.clone(), style)], w, &[Span::raw(" ")], &[Span::raw(" ")])
    }
}

/// The calls that wait in each of these chats (`pending_actions`), by chat; what couldn't be loaded, as its sentence.
pub fn load(source: &dyn Source, threads: &[&str]) -> BTreeMap<String, Result<Vec<PendingCall>, String>> {
    threads.iter().map(|id| (id.to_string(), source.pending_actions(id).map_err(|e| e.0))).collect()
}

/// Approve: runs exactly this call, once. What it did, or Hersir's sentence when it no longer waits.
pub fn approve(source: &dyn Source, id: &str) -> Said {
    match source.approve_pending_action(id) {
        Ok(a) => result(&a, "Approved."),
        Err(e) => Said::failed(e.0),
    }
}

/// Discard: nothing runs. What was discarded, or Hersir's sentence when the call no longer waits.
pub fn discard(source: &dyn Source, id: &str) -> Said {
    match source.discard_pending_action(id) {
        Ok(a) => result(&a, "Discarded."),
        Err(e) => Said::failed(e.0),
    }
}

/// Approve all: exactly the calls `ids` (those shown), one after the other in that order. What each did; Hersir skips a
/// call that no longer waits.
pub fn approve_all(source: &dyn Source, ids: &[String]) -> Said {
    if ids.is_empty() {
        return Said::failed("No call waits for your Approve here.");
    }
    match source.approve_pending_actions(ids) {
        Ok(done) => {
            let failed = done.iter().any(|a| a.status == "failed");
            let mut parts: Vec<String> = done.iter().map(|a| a.result_md.clone().unwrap_or_else(|| "Approved.".into())).collect();
            if done.len() < ids.len() {
                let skipped = ids.len() - done.len();
                parts.push(if skipped == 1 { "1 call no longer waited.".into() } else { format!("{skipped} calls no longer waited.") });
            }
            Said { text: parts.join(" "), ok: !failed && done.len() == ids.len() }
        }
        Err(e) => Said::failed(e.0),
    }
}

fn result(a: &PendingCall, plain: &str) -> Said {
    let text = a.result_md.clone().filter(|r| !r.trim().is_empty()).unwrap_or_else(|| plain.into());
    Said { text, ok: a.status != "failed" }
}

/// Why these calls wait, as the window says it above them (`why` in PendingActions.tsx, without the cards).
pub fn why(calls: &[PendingCall], outside_tool: Option<&str>) -> String {
    let n = calls.len();
    let commands = calls.iter().filter(|a| a.outside_tool == NEW_COMMANDS).count();
    if commands > 0 && commands == n {
        return if n == 1 {
            "Hersir didn't run this: it gives an agent commands the Chief may only add with your OK.".into()
        } else {
            "Hersir didn't run these: each gives an agent commands the Chief may only add with your OK.".into()
        };
    }
    let outside = calls.iter().map(|a| a.outside_tool.as_str()).find(|t| !t.is_empty() && *t != NEW_COMMANDS).or(outside_tool).unwrap_or("");
    let used = if outside.is_empty() {
        "This chat used a tool from outside Hersir".to_string()
    } else {
        format!("This chat used {}, a tool from outside Hersir", outside_label(outside))
    };
    format!("{used}, so Hersir didn't run {}.", if n == 1 { "this" } else { "these" })
}

/// A tool from outside Hersir in words (the window's `outsideLabel`): "search on the otus server", "web search",
/// "fetching a web page".
pub fn outside_label(tool: &str) -> String {
    match tool {
        "WebSearch" => return "web search".into(),
        "WebFetch" => return "fetching a web page".into(),
        _ => {}
    }
    if let Some(rest) = tool.strip_prefix("mcp__")
        && let Some((server, name)) = rest.split_once("__")
        && !server.is_empty()
        && !name.is_empty()
    {
        return format!("{} on the {server} server", name.replace('_', " "));
    }
    tool.to_string()
}

/// A diff as it reads: each run of unchanged lines longer than `keep` lines on each side of a change (and at the start or
/// end) folded to the lines next to the changes and a count of the rest (the window's `foldDiff`). `Err(n)`: n lines
/// left out.
pub fn fold_diff(lines: &[DiffLine], keep: usize) -> Vec<Result<&DiffLine, usize>> {
    let mut out = Vec::new();
    if !lines.iter().any(|l| l.kind != "same") {
        // no change at all: the start of the text
        if lines.len() > keep + 1 {
            out.extend(lines[..keep].iter().map(Ok));
            out.push(Err(lines.len() - keep));
            return out;
        }
        return lines.iter().map(Ok).collect();
    }
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != "same" {
            out.push(Ok(&lines[i]));
            i += 1;
            continue;
        }
        let mut j = i;
        while j < lines.len() && lines[j].kind == "same" {
            j += 1;
        }
        let run = &lines[i..j];
        let before = if i == 0 { 0 } else { keep };
        let after = if j == lines.len() { 0 } else { keep };
        if run.len() > before + after + 1 {
            out.extend(run[..before].iter().map(Ok));
            out.push(Err(run.len() - before - after));
            out.extend(run[run.len() - after..].iter().map(Ok));
        } else {
            out.extend(run.iter().map(Ok));
        }
        i = j;
    }
    out
}

/// A call's lines at width `w`, after `indent` spaces: its line (bold) and tool, what it is about and what changes, why
/// approving fails now, and its text or diff (at most `MAX_TEXT_LINES`).
pub fn call_lines(call: &PendingCall, w: usize, indent: usize, t: &Theme) -> Vec<Line<'static>> {
    let pad = vec![Span::raw(" ".repeat(indent))];
    let pad2 = vec![Span::raw(" ".repeat(indent + 2))];
    let mut out = Vec::new();
    let line = call.preview.as_ref().map(|p| p.line.clone()).filter(|l| !l.trim().is_empty()).unwrap_or_else(|| call.tool.clone());
    let mut first = vec![Span::styled(line, t.strong())];
    if call.status == "running" {
        first.push(Span::styled("  Approved: running…", t.live()));
    }
    out.extend(wrap(&first, w, &pad, &pad));
    out.push(cut_line([pad2.clone(), vec![Span::styled(call.tool.clone(), t.faint())]].concat(), w));
    let Some(p) = &call.preview else { return out };
    let label_w = p.fields.iter().map(|f| text::width(&f.label)).max().unwrap_or(0).min(16) + 2;
    for f in &p.fields {
        let first = [pad2.clone(), vec![Span::styled(text::pad(&f.label, label_w), t.faint())]].concat();
        let rest = [pad2.clone(), vec![Span::raw(" ".repeat(label_w))]].concat();
        let mut value = Vec::new();
        if let Some(from) = &f.from {
            value.push(Span::styled(from.clone(), t.faint()));
            value.push(Span::styled(" → ", t.faint()));
        }
        value.push(Span::styled(f.value.clone(), t.text()));
        out.extend(wrap(&value, w, &first, &rest));
    }
    if let Some(warning) = p.warning.as_ref().filter(|s| !s.trim().is_empty()) {
        out.extend(wrap(&[Span::styled(warning.clone(), t.warning())], w, &pad2, &pad2));
    }
    let mut body: Vec<Line<'static>> = Vec::new();
    if let Some(diff) = p.diff.as_ref().filter(|d| !d.is_empty()) {
        for part in fold_diff(diff, 2) {
            match part {
                Err(n) => body.push(cut_line([pad2.clone(), vec![Span::styled(lines_word(n, "unchanged line"), t.faint())]].concat(), w)),
                Ok(l) => {
                    let (sign, style) = match l.kind.as_str() {
                        "add" => ("+ ", t.success()),
                        "del" => ("− ", t.danger()),
                        _ => ("  ", t.dim()),
                    };
                    body.push(cut_line([pad2.clone(), vec![Span::styled(format!("{sign}{}", l.text), style)]].concat(), w));
                }
            }
        }
    } else if let Some(text) = p.text.as_ref().filter(|s| !s.trim().is_empty()) {
        for l in text.lines() {
            body.extend(wrap(&[Span::styled(l.to_string(), t.code())], w, &pad2, &pad2));
        }
    }
    if body.len() > MAX_TEXT_LINES {
        let more = body.len() - (MAX_TEXT_LINES - 1);
        body.truncate(MAX_TEXT_LINES - 1);
        body.push(cut_line([pad2.clone(), vec![Span::styled(format!("{} more", lines_word(more, "line")), t.faint())]].concat(), w));
    }
    out.extend(body);
    out
}

/// "1 unchanged line", "12 unchanged lines".
fn lines_word(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}
