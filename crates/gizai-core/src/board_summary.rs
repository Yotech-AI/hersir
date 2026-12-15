//! HT-73: a quiet chat shows what moved on the boards, by itself. At a beat of the Chief's heartbeat (HT-72) Hersir posts one
//! summary in the main chat, built from the boards in code, with no model turn: a message of the Chief's, "What moved on the
//! boards since 14:05.", whose `meta` holds the rows per project (the contract below). The app's `board_summary::post` decides
//! with what this module reads:
//!
//! - When (`since`): your last message in the main chat (without one, the chat's start) is at least `QUIET_MS` old, and no
//!   summary came since it, unless `MOVED_AGAIN` cards changed column (finishing is a move into Deploy or Done) since that
//!   summary. A turn running in the main chat or a message in its queue stops it too (the app knows those).
//! - Something changed on the boards since then (`changed_since`): a card changed column, a run on a card started or ended, or
//!   a hold was set or taken off.
//! - What it holds (`projects`): per project, the cards with a run working (and its agent), what waits for you as Waiting for
//!   you counts it (a review, a question, an OK), what is on hold and doesn't wait for you, and what finished (reached Deploy or
//!   Done) since then. Each card once, in that order. Projects with the most rows first.
//! - At least `MIN_ROWS` rows over all projects, else nothing is posted.
//!
//! The message (contract, word for word): text `text(since)`, meta `{"kind": "board_summary", "since": <ms>, "projects": [{"id",
//! "key", "name", "color", "rows": [{"taskId", "identifier", "title", "group", "column", "agent"}]}]}`, at most `MAX_PROJECTS`
//! projects; with more, `"more": ["<KEY>", …]` names the others. `group` is running, waiting, held or finished; `agent` is the
//! running agent's name, else null. It doesn't go to the Chief's CLI session and isn't a message of yours (`is_summary`).
use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Result;
use crate::db::Db;

/// The `meta.kind` of a summary.
pub const KIND: &str = "board_summary";
/// Your last message (or the chat's start) is at least this old before a summary may come.
pub const QUIET_MS: i64 = 30 * 60_000;
/// After a summary, the next waits until you wrote again, or until this many cards changed column (or finished) since it.
pub const MOVED_AGAIN: usize = 5;
/// A summary with fewer rows over all projects isn't posted.
pub const MIN_ROWS: usize = 3;
/// The most projects a summary holds; the others are named in `more`.
pub const MAX_PROJECTS: usize = 5;
/// A row's group, in the order a project's rows come.
pub const GROUPS: [&str; 4] = [RUNNING, WAITING, HELD, FINISHED];
pub const RUNNING: &str = "running";
pub const WAITING: &str = "waiting";
pub const HELD: &str = "held";
pub const FINISHED: &str = "finished";

/// One card in a summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub task_id: String,
    /// Like HT-12.
    pub identifier: String,
    pub title: String,
    /// running | waiting | held | finished (`GROUPS`).
    pub group: String,
    /// The column it was in then.
    pub column: String,
    /// The running agent's name; None for a card with no run working.
    pub agent: Option<String>,
}

/// One project in a summary, with its rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRows {
    pub id: String,
    pub key: String,
    pub name: String,
    pub color: Option<String>,
    pub rows: Vec<Row>,
}

/// A summary: since when it tells (Unix ms), and every project with something to show, the most rows first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub since: i64,
    pub projects: Vec<ProjectRows>,
}

impl Summary {
    /// Its rows over all projects, those past `MAX_PROJECTS` too.
    pub fn rows(&self) -> usize {
        self.projects.iter().map(|p| p.rows.len()).sum()
    }

    /// Whether it may be posted: at least `MIN_ROWS` rows.
    pub fn enough(&self) -> bool {
        self.rows() >= MIN_ROWS
    }

    /// The message's text: "What moved on the boards since 14:05.", in local time (`clock`).
    pub fn text(&self) -> String {
        text(self.since)
    }

    /// The message's meta (the contract above): the first `MAX_PROJECTS` projects, and `more` with the keys of the others when
    /// there are any.
    pub fn meta(&self) -> Value {
        let mut v = json!({"kind": KIND, "since": self.since, "projects": self.projects.iter().take(MAX_PROJECTS).collect::<Vec<_>>()});
        if self.projects.len() > MAX_PROJECTS {
            v["more"] = json!(self.projects[MAX_PROJECTS..].iter().map(|p| p.key.clone()).collect::<Vec<_>>());
        }
        v
    }
}

/// The message's text: "What moved on the boards since 14:05." (`clock`).
pub fn text(since: i64) -> String {
    format!("What moved on the boards since {}.", clock(since))
}

/// "14:05": the time of `ms` on this computer's clock (the TZ variable, else the system's time zone), as the chat shows a
/// message's time.
pub fn clock(ms: i64) -> String {
    let local = ms + crate::db::local_offset_secs(ms) * 1000;
    let rem = local.rem_euclid(86_400_000);
    format!("{:02}:{:02}", rem / 3_600_000, rem / 60_000 % 60)
}

/// Whether a message's meta says it is a summary: it isn't part of the conversation the Chief's CLI session hears.
pub fn is_summary(meta: Option<&Value>) -> bool {
    meta.and_then(|m| m.get("kind")).and_then(Value::as_str) == Some(KIND)
}

/// The main chat as the summary sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quiet {
    /// When you last wrote there (a message of yours that went, not deleted); without one, when the chat started.
    pub last_yours: i64,
    /// When the newest summary there came; None without one.
    pub last_summary: Option<i64>,
}

/// The main chat `thread_id` as the summary sees it (`Quiet`).
pub fn quiet(db: &Db, thread_id: &str) -> Result<Quiet> {
    db.read(|c| {
        let yours: Option<i64> = c.query_row(
            "SELECT max(created_at) FROM chat_messages WHERE thread_id=?1 AND role='user' AND deleted_at IS NULL", [thread_id], |r| r.get(0))?;
        let last_yours = match yours {
            Some(at) => at,
            None => c.query_row("SELECT created_at FROM chat_threads WHERE id=?1", [thread_id], |r| r.get(0)).optional()?.unwrap_or(0),
        };
        let last_summary: Option<i64> = c.query_row(
            "SELECT max(created_at) FROM chat_messages WHERE thread_id=?1 AND role='agent' AND deleted_at IS NULL
               AND json_extract(meta_json, '$.kind') = ?2", [thread_id, KIND], |r| r.get(0))?;
        Ok(Quiet { last_yours, last_summary })
    })
}

/// Since when the next summary tells, when the chat lets one come at `now`; None when it doesn't: you wrote less than
/// `QUIET_MS` ago, or a summary came since your last message and fewer than `MOVED_AGAIN` cards changed column since it.
/// Without a summary since your last message it is the time of that message (or of the chat's start), else of that summary.
pub fn since(db: &Db, q: &Quiet, now: i64) -> Result<Option<i64>> {
    if now - q.last_yours < QUIET_MS {
        return Ok(None);
    }
    match q.last_summary {
        Some(at) if at >= q.last_yours => Ok((moved_since(db, at)? >= MOVED_AGAIN).then_some(at)),
        _ => Ok(Some(q.last_yours)),
    }
}

/// What changed to the cards after `since` (`task_changes`): the cards that changed column, and whether a hold was set or
/// taken off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskChanges {
    pub moved: HashSet<String>,
    pub holds: bool,
}

/// How many cards changed column after `since` (Unix ms): reaching Deploy or Done is such a move too.
pub fn moved_since(db: &Db, since: i64) -> Result<usize> {
    Ok(db.read(|c| task_changes(c, since))?.moved.len())
}

/// Whether something changed on the boards after `since` (Unix ms): a card changed column, a run on a card started or ended, or
/// a hold was set or taken off.
pub fn changed_since(db: &Db, since: i64) -> Result<bool> {
    db.read(|c| {
        let runs: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE task_id IS NOT NULL AND deleted_at IS NULL
                             AND (created_at > ?1 OR COALESCE(started_at, 0) > ?1 OR COALESCE(ended_at, 0) > ?1))", [since], |r| r.get(0))?;
        if runs {
            return Ok(true);
        }
        let t = task_changes(c, since)?;
        Ok(!t.moved.is_empty() || t.holds)
    })
}

/// The changes to cards after `since`, newest first until the first that is older (`changes`, whose `hlc` starts with its
/// time): a move is `{"column": [from, to]}` (`tasks::move_in`); a hold set is `{"hold": "<hold>", …}` (`workflow::set_hold_as`),
/// one taken off `{"hold": ""}` (a person's patch) or `{"hold": null, "released": …}`.
fn task_changes(c: &Connection, since: i64) -> Result<TaskChanges> {
    let mut out = TaskChanges::default();
    let mut st = c.prepare("SELECT hlc, table_name, row_id, op, diff_json FROM changes ORDER BY seq DESC")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let hlc: String = r.get(0)?;
        let at: i64 = hlc.split('-').next().and_then(|t| t.parse().ok()).unwrap_or(0);
        if at <= since {
            break;
        }
        let (table, op): (String, String) = (r.get(1)?, r.get(3)?);
        if table != "tasks" || op != "update" {
            continue;
        }
        let Some(diff) = r.get::<_, Option<String>>(4)?.and_then(|d| serde_json::from_str::<Value>(&d).ok()) else { continue };
        if diff.get("column").is_some_and(|c| !c.is_null()) {
            out.moved.insert(r.get(2)?);
        }
        if diff.get("hold").is_some_and(Value::is_string) || diff.get("released").is_some() {
            out.holds = true;
        }
    }
    Ok(out)
}

/// A card with a run working on it, and the name of the agent that runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    pub task_id: String,
    pub agent: String,
}

/// A card as a summary reads it.
struct Card {
    id: String,
    identifier: String,
    title: String,
    project_id: Option<String>,
    column: String,
    held: bool,
}

/// What the summary holds since `since` (Unix ms), per project with something to show, the most rows first (in the projects'
/// order when as many): the cards with a run working (`running`, with their agent), what waits for you (`waiting`, the cards'
/// identifiers, as Waiting for you counts them: a review, a question, an OK), the open cards on hold that are neither, and the
/// cards that reached Deploy or Done after `since` and are there still. Each card once, in that order; in a group, in the
/// board's order. Archived cards and cards in no project are left out.
pub fn projects(db: &Db, running: &[Live], waiting: &[String], since: i64) -> Result<Vec<ProjectRows>> {
    let list = crate::projects::list(db)?;
    let mut finished: HashSet<String> = HashSet::new();
    for p in &list {
        for r in crate::board::reached(db, &p.id, since)? {
            if r.category == "deploy" || r.category == "done" {
                finished.insert(r.task_id);
            }
        }
    }
    let run_ids: Vec<&str> = running.iter().map(|l| l.task_id.as_str()).collect();
    let fin_ids: Vec<&str> = finished.iter().map(String::as_str).collect();
    let cards: Vec<Card> = db.read(|c| {
        let mut st = c.prepare(
            "SELECT t.id, t.identifier, t.title, t.project_id, s.name, t.hold IS NOT NULL AND t.state_category NOT IN ('done','cancelled')
               FROM tasks t JOIN workflow_states s ON s.id = t.state_id
              WHERE t.deleted_at IS NULL AND t.project_id IS NOT NULL
                AND (t.id IN (SELECT value FROM json_each(?1)) OR t.identifier IN (SELECT value FROM json_each(?2))
                     OR t.id IN (SELECT value FROM json_each(?3))
                     OR (t.hold IS NOT NULL AND t.state_category NOT IN ('done','cancelled')))
              ORDER BY s.sort_key, t.sort_key, t.identifier")?;
        let rows = st.query_map(rusqlite::params![serde_json::to_string(&run_ids)?, serde_json::to_string(waiting)?, serde_json::to_string(&fin_ids)?],
                                |r| Ok(Card { id: r.get(0)?, identifier: r.get(1)?, title: r.get(2)?, project_id: r.get(3)?, column: r.get(4)?,
                                              held: r.get(5)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })?;
    let agents: HashMap<&str, &str> = running.iter().map(|l| (l.task_id.as_str(), l.agent.as_str())).collect();
    let waits: HashSet<&str> = waiting.iter().map(String::as_str).collect();
    let mut by_project: HashMap<String, Vec<Row>> = HashMap::new();
    for card in cards {
        let group = if agents.contains_key(card.id.as_str()) { RUNNING }
            else if waits.contains(card.identifier.as_str()) { WAITING }
            else if card.held { HELD }
            else if finished.contains(&card.id) { FINISHED }
            else { continue };
        let Some(project) = card.project_id else { continue };
        by_project.entry(project).or_default().push(Row {
            agent: agents.get(card.id.as_str()).map(|a| a.to_string()), task_id: card.id, identifier: card.identifier, title: card.title,
            group: group.into(), column: card.column,
        });
    }
    let mut out: Vec<ProjectRows> = list.into_iter().filter_map(|p| {
        let mut rows = by_project.remove(&p.id)?;
        // stable: in a group the board's order stays
        rows.sort_by_key(|r| GROUPS.iter().position(|g| *g == r.group).unwrap_or(GROUPS.len()));
        Some(ProjectRows { id: p.id, key: p.key, name: p.name, color: p.color, rows })
    }).collect();
    // stable: as many rows keep the projects' order
    out.sort_by_key(|p| std::cmp::Reverse(p.rows.len()));
    Ok(out)
}
