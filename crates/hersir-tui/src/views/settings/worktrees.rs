//! Settings → Worktrees (GA-415): the window's Worktrees of finished cards (`src/components/OldWorktrees.tsx`): each Done
//! or Cancelled card's worktree with its disk use and uncommitted changes; `x` removes the selected one after asking
//! (`remove_old_worktrees`), or, with uncommitted changes, asks to Remove anyway, which puts them in git's stash first
//! (`remove_old_worktree_anyway`). A worktree an agent works in can't be removed. Enter on Remove all removes every
//! other one after asking. Where the worktrees are: the data folder's `worktrees` (`get_settings`).
use super::{Part, Row, confirm, get_settings, heading, note, said};
use crate::live::Changed;
use crate::parts::row;
use crate::text::{self, wrap};
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::crossterm::event::KeyEvent;
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// How many of a worktree's uncommitted files show under its row.
const SHOWN: usize = 10;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Old {
    task_id: String,
    identifier: String,
    title: String,
    category: String,
    project_name: String,
    bytes: i64,
    uncommitted: i64,
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    live: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct Change {
    path: String,
    change: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Removed {
    identifier: String,
    removed: bool,
    note: String,
}

#[derive(Default)]
pub struct Worktrees {
    list: Option<Result<Vec<Old>, String>>,
    data_dir: Option<String>,
    /// What the last removal said; shared with the question's answer, which runs after this part answered.
    said: Rc<RefCell<Option<(bool, String)>>>,
}

/// `name  value` as `field` lays it out, with a long value (a path) wrapped under itself rather than cut.
fn field_lines(name: &str, value: &str, w: usize, t: &Theme) -> Vec<ratatui::text::Line<'static>> {
    let label = super::LABEL.min(w / 2).max(1);
    let first = vec![Span::styled(text::pad(&text::cut(name, label.saturating_sub(1)), label), t.faint())];
    let rest = vec![Span::raw(" ".repeat(label))];
    text::wrap(&[Span::styled(value.to_string(), t.text())], w, &first, &rest)
}

fn changes(n: i64) -> String {
    format!("{n} uncommitted {}", if n == 1 { "change" } else { "changes" })
}

fn size(ws: &[&Old]) -> String {
    text::bytes(ws.iter().map(|w| w.bytes).sum())
}

impl Worktrees {
    fn items(&self) -> &[Old] {
        match &self.list {
            Some(Ok(l)) => l,
            _ => &[],
        }
    }

    /// Removes these cards' worktrees: what was removed, and why some stayed.
    fn remove(ids: Vec<String>, said: Rc<RefCell<Option<(bool, String)>>>) -> impl Fn(&Ctx) -> Result<Reply, String> {
        move |ctx| {
            let out: Vec<Removed> = ctx
                .source
                .call("remove_old_worktrees", json!({ "taskIds": ids }))
                .map_err(|e| e.0)
                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))?;
            let n = out.iter().filter(|r| r.removed).count();
            let mut parts = vec![format!("Removed {n} {}.", if n == 1 { "worktree" } else { "worktrees" })];
            parts.extend(out.iter().filter(|r| !r.removed).map(|r| format!("{}: {}.", r.identifier, r.note)));
            *said.borrow_mut() = Some((true, parts.join(" ")));
            Ok(Reply::Wrote(&["tasks", "runs"]))
        }
    }

    fn ask_remove(&self, id: &str) -> Reply {
        let Some(w) = self.items().iter().find(|w| w.task_id == id) else { return Reply::Done };
        if w.live {
            return Reply::Say(format!("An agent is working in {}'s worktree: it can be removed when the run ends.", w.identifier));
        }
        let said = self.said.clone();
        if w.uncommitted > 0 {
            let task = w.task_id.clone();
            let them = if w.uncommitted == 1 { "change goes" } else { "changes go" };
            let q = format!("Remove {}'s worktree anyway? Its {} uncommitted {them} to git's stash.", w.identifier, w.uncommitted);
            return confirm(q, "Enter removes it anyway · Esc keeps it", move |ctx| {
                let r: Removed = ctx
                    .source
                    .call("remove_old_worktree_anyway", json!({ "taskId": task }))
                    .map_err(|e| e.0)
                    .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))?;
                *said.borrow_mut() = Some((r.removed, format!("{}: {}.", r.identifier, r.note)));
                Ok(Reply::Wrote(&["tasks", "runs"]))
            });
        }
        let q = format!("Remove {}'s worktree ({})? Committed work stays on its branch.", w.identifier, size(&[w]));
        confirm(q, "Enter removes it · Esc keeps it", Self::remove(vec![w.task_id.clone()], said))
    }
}

impl Part for Worktrees {
    fn key(&self) -> &'static str {
        "worktrees"
    }

    fn title(&self) -> &'static str {
        "Worktrees"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.list = Some(
            ctx.source
                .call("list_old_worktrees", json!({}))
                .map_err(|e| e.0)
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Hersir's answer didn't fit: {e}"))),
        );
        self.data_dir = get_settings(ctx.source).ok().and_then(|s| s["dataDir"].as_str().map(str::to_string));
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.any(&["tasks", "runs", "workflow_states"]) {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, _ctx: &Ctx) -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(dir) = &self.data_dir {
            rows.extend(field_lines("Worktrees", &format!("{dir}/worktrees"), w, t).into_iter().map(Row::text));
            rows.push(Row::gap());
        }
        rows.push(heading("Worktrees of finished cards", w, t));
        rows.extend(note("A new card of the same project can take one over; remove ones you don't need.", w, t.faint()));
        rows.extend(said(&self.said.borrow(), w, t));
        let list = match &self.list {
            None => {
                rows.extend(note("Counting disk use…", w, t.faint()));
                return rows;
            }
            Some(Err(e)) => {
                rows.extend(note(e, w, t.danger()));
                return rows;
            }
            Some(Ok(l)) => l,
        };
        if list.is_empty() {
            rows.extend(note("No Done or Cancelled card has a worktree.", w, t.faint()));
            return rows;
        }
        let pad = vec![Span::raw("    ")];
        for o in list {
            let left = vec![Span::styled(o.identifier.clone(), t.dim()), Span::raw(" "), Span::styled(o.title.clone(), t.text())];
            rows.push(Row::act(o.task_id.clone(), row(left, vec![Span::styled(text::bytes(o.bytes), t.faint())], w)));
            let mut about = format!("{} · {}", o.project_name, if o.category == "done" { "Done" } else { "Cancelled" });
            if o.uncommitted > 0 {
                about.push_str(&format!(" · {}", changes(o.uncommitted)));
            }
            if o.live {
                about.push_str(" · an agent is working in it");
            }
            rows.extend(wrap(&[Span::styled(about, t.faint())], w, &pad, &pad).into_iter().map(Row::text));
            for c in o.changes.iter().take(SHOWN) {
                let line = vec![Span::raw("    "), Span::styled(format!("{:<8}", c.change), t.dim()), Span::styled(c.path.clone(), t.text())];
                rows.push(Row::text(text::cut_line(line, w)));
            }
            if o.uncommitted as usize > o.changes.len().min(SHOWN) {
                let more = o.uncommitted as usize - o.changes.len().min(SHOWN);
                rows.push(Row::text(text::cut_line(vec![Span::styled(format!("    and {more} more"), t.faint())], w)));
            }
        }
        let removable: Vec<&Old> = list.iter().filter(|o| !o.live).collect();
        if removable.len() > 1 {
            rows.push(Row::gap());
            rows.push(Row::act("all", text::cut_line(vec![Span::styled(format!("Remove all {} ({})", removable.len(), size(&removable)), t.text())], w)));
        }
        rows
    }

    fn enter(&mut self, id: &str, _ctx: &Ctx) -> Reply {
        if id != "all" {
            return self.ask_remove(id);
        }
        let removable: Vec<&Old> = self.items().iter().filter(|o| !o.live).collect();
        let ids = removable.iter().map(|o| o.task_id.clone()).collect();
        let q = format!(
            "Remove {} worktrees ({})? Committed work stays on its branch; one with uncommitted changes stays.",
            removable.len(),
            size(&removable)
        );
        confirm(q, "Enter removes them · Esc keeps them", Self::remove(ids, self.said.clone()))
    }

    fn key_on(&mut self, id: Option<&str>, k: KeyEvent, _ctx: &Ctx) -> Reply {
        match id {
            Some(id) if id != "all" && crate::keys::is(&k, 'x') => self.ask_remove(id),
            _ => Reply::Ignored,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("all") => "Enter remove them all (asks first)".into(),
            Some(_) => "Enter or x remove (asks first)".into(),
            None => String::new(),
        }
    }
}
