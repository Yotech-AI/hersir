//! The cards that may have a worktree. Settings → Data lists every card's worktree and removes the ones you choose; Hersir
//! removes the ones a card is done with by itself (HT-116), and a new card of the same project can take a finished card's
//! one over. Finding and removing them on disk is the app's (gizai-agents' `worktree`). Here: the cards, the two settings
//! of Settings → Data (`IDLE_DAYS`, `CAP`) and the lines the clean-up wrote on a card (`cleanups`).
use crate::db::Db;
use crate::screenshots::Setting;
use crate::{Result, settings};

/// A card with a branch, in a project linked to a local repository.
#[derive(Debug, Clone, PartialEq)]
pub struct BranchCard {
    pub task_id: String,
    pub identifier: String,
    pub title: String,
    /// Its column's category: backlog, ready, in_progress, testing, review, deploy, done or cancelled.
    pub category: String,
    pub branch: String,
    pub project_id: String,
    pub project_name: String,
    pub project_key: String,
    /// The project's main checkout.
    pub repo_path: String,
    /// The branch new cards start from.
    pub default_branch: String,
    /// When it was finished (else last changed), Unix ms.
    pub finished_at: i64,
    /// Its column's name, as the board shows it ("Done", "Work").
    pub column: String,
    /// Archived (from Done): it left the board.
    pub archived: bool,
    /// When it or one of its runs last changed (the card, or a run's start or end), Unix ms: what makes a worktree idle.
    pub touched_at: i64,
}

/// A Done or Cancelled card with a branch (`finished`).
pub type FinishedCard = BranchCard;

const SELECT: &str =
    "SELECT t.id, t.identifier, t.title, t.state_category, t.branch, p.id, p.name, p.key, r.local_path,
            coalesce(r.default_branch, 'main'), coalesce(t.completed_at, t.updated_at), coalesce(s.name, ''), t.deleted_at IS NOT NULL,
            max(t.updated_at, coalesce((SELECT max(coalesce(ru.ended_at, ru.started_at, ru.created_at)) FROM runs ru WHERE ru.task_id = t.id), 0))
     FROM tasks t
     JOIN projects p ON p.id = t.project_id
     JOIN repos r ON r.project_id = p.id AND r.deleted_at IS NULL
     LEFT JOIN workflow_states s ON s.id = t.state_id
     WHERE coalesce(t.branch, '') <> '' AND coalesce(r.local_path, '') <> '' AND (?1 IS NULL OR p.id = ?1)";

fn query(db: &Db, project_id: Option<&str>, filter: &str) -> Result<Vec<BranchCard>> {
    db.read(|c| {
        let sql = format!("{SELECT} {filter} ORDER BY coalesce(t.completed_at, t.updated_at) DESC, t.identifier");
        let mut st = c.prepare(&sql)?;
        let rows = st.query_map([project_id], |r| Ok(BranchCard {
            task_id: r.get(0)?, identifier: r.get(1)?, title: r.get(2)?, category: r.get(3)?, branch: r.get(4)?,
            project_id: r.get(5)?, project_name: r.get(6)?, project_key: r.get(7)?, repo_path: r.get(8)?,
            default_branch: r.get(9)?, finished_at: r.get(10)?, column: r.get(11)?, archived: r.get(12)?, touched_at: r.get(13)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// The finished cards that have a branch, of one project or of all; the most recently finished first. Archived cards
/// count too (they were archived from Done), so archiving never leaves a worktree behind for good.
pub fn finished(db: &Db, project_id: Option<&str>) -> Result<Vec<FinishedCard>> {
    query(db, project_id, "AND t.state_category IN ('done', 'cancelled')")
}

/// HT-116: every card that has a branch, in any column, archived ones included, of one project or of all; the most
/// recently finished (else changed) first.
pub fn cards(db: &Db, project_id: Option<&str>) -> Result<Vec<BranchCard>> {
    query(db, project_id, "")
}

/// HT-116: whether a card in this column category (`archived`: archived from Done) is done with its worktree: Deploy, Done
/// or Cancelled. Hersir removes such a card's worktree by itself, and a new card may take it over.
pub fn is_finished(category: &str, archived: bool) -> bool {
    archived || matches!(category, "deploy" | "done" | "cancelled")
}

/// HT-116: whether agents work on a card in this column category: Work and Testing. A worktree of a card elsewhere (Backlog,
/// To do, Review) goes after `IDLE_DAYS` untouched.
pub fn is_work_column(category: &str) -> bool {
    matches!(category, "in_progress" | "testing")
}

/// Settings → Data: an idle card's worktree (in no work column, untouched) goes after this many days; 0 keeps them.
pub const IDLE_DAYS: Setting = Setting {
    key: "worktree_idle_days", default: 14, range: 0..=365, name: "Remove an idle card's worktree after", unit: " days",
};
/// Settings → Data: the worktrees a project keeps at most before a new card takes over or replaces a finished one.
pub const CAP: Setting = Setting { key: "worktree_cap", default: 10, range: 1..=100, name: "Worktrees per project", unit: "" };

/// The two settings of Settings → Data, as saved; each its default until it is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// `IDLE_DAYS`: 0 keeps an idle card's worktree.
    pub idle_days: u32,
    /// `CAP`: worktrees per project.
    pub cap: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { idle_days: IDLE_DAYS.default, cap: CAP.default }
    }
}

/// The saved values; one missing or outside its range is its default.
pub fn limits(db: &Db) -> Limits {
    let get = |s: &Setting| settings::get::<u32>(db, s.key).ok().flatten().filter(|v| s.range.contains(v)).unwrap_or(s.default);
    Limits { idle_days: get(&IDLE_DAYS), cap: get(&CAP) }
}

/// Why these values can't be saved: one outside its range, in plain words.
pub fn check_limits(l: &Limits) -> std::result::Result<(), String> {
    for (s, v) in [(&IDLE_DAYS, l.idle_days), (&CAP, l.cap)] {
        if !s.range.contains(&v) {
            return Err(format!("{} must be from {} to {}{}.", s.name, s.range.start(), s.range.end(), s.unit));
        }
    }
    Ok(())
}

/// Saves them, after `check_limits`.
pub fn save_limits(db: &Db, l: &Limits) -> Result<()> {
    check_limits(l).map_err(crate::Error::Invalid)?;
    settings::set(db, IDLE_DAYS.key, &l.idle_days)?;
    settings::set(db, CAP.key, &l.cap)
}

/// HT-116: the clean-up lines in the card's activity (what `pulls::note_cleanup` wrote, and every other line under that
/// key), the newest first, at most `limit`: so a worktree that stays says why once, not at every check.
pub fn cleanups(db: &Db, task_id: &str, limit: usize) -> Result<Vec<String>> {
    db.read(|c| {
        let mut st = c.prepare(
            "SELECT diff_json FROM changes WHERE table_name = 'tasks' AND row_id = ?1 AND op = 'update'
               AND diff_json LIKE '%\"cleanup\":%' ORDER BY seq DESC LIMIT ?2")?;
        let rows = st.query_map(rusqlite::params![task_id, limit as i64], |r| r.get::<_, Option<String>>(0))?;
        let mut out = vec![];
        for diff in rows {
            let Some(v) = diff?.and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok()) else { continue };
            if let Some(s) = v.get("cleanup").and_then(|s| s.as_str()) {
                out.push(s.to_string());
            }
        }
        Ok(out)
    })
}
