use crate::db::{Db, Writer};
use crate::model::{BulkResult, ChangeEntry, Label, Skipped, Task, TaskFilter, TaskInput, TaskPatch};
use crate::sortkey::key_after;
use crate::util::org_id;
use crate::{Error, Result, ids};
use rusqlite::{Connection, OptionalExtension, Row};
use std::collections::HashMap;

const COLS: &str = "t.id, t.identifier, t.project_id, p.name, p.color, t.title, {desc}, {acceptance}, t.state_id, s.name,
    s.category, t.priority, t.assignee_actor_id, a.name, a.kind, t.hold, t.hold_reason, t.bounce_count, t.fail_count,
    t.sort_key, t.branch, t.created_at, t.updated_at, t.pr_url, t.pr_state, t.testing, t.deleted_at,
    CASE WHEN t.deleted_at IS NOT NULL THEN (SELECT x.name FROM changes ch JOIN actors x ON x.id = ch.actor_id
      WHERE ch.row_id = t.id AND ch.table_name = 'tasks' AND ch.op = 'delete' ORDER BY ch.seq DESC LIMIT 1) END, t.hold_at,
    CASE WHEN t.hold IS NOT NULL THEN (SELECT json_extract(r.outcome_json, '$.run_for_me') FROM runs r
      WHERE r.task_id = t.id AND r.deleted_at IS NULL ORDER BY r.created_at DESC, r.id DESC LIMIT 1) END,
    {with_lead},
    EXISTS (SELECT 1 FROM actors pa WHERE pa.id = t.pinned_actor_id AND pa.kind = 'person'), t.screenshots, {waits_for}, t.hold_kind,
    {with_coordinator},
    coalesce((SELECT bc.batch_id FROM batch_cards bc WHERE bc.task_id = t.id), (SELECT b.id FROM batches b WHERE b.qa_task_id = t.id))
  FROM tasks t JOIN workflow_states s ON s.id = t.state_id
  LEFT JOIN projects p ON p.id = t.project_id
  LEFT JOIN actors a ON a.id = t.assignee_actor_id";

/// Whether the card's question is with the Chief (GA-70): on hold needs_decision, and the Chief asks or answers
/// on its latest run that went to it. 1, 0 or NULL.
const WITH_LEAD: &str = "CASE WHEN t.hold = 'needs_decision' THEN (SELECT json_extract(r.outcome_json, '$.lead.state') IN ('asking','answering') FROM runs r
      WHERE r.task_id = t.id AND r.deleted_at IS NULL AND json_extract(r.outcome_json, '$.lead') IS NOT NULL
      ORDER BY r.created_at DESC, r.id DESC LIMIT 1) END";

/// HT-56: while the card's question is with its project's Coordinator (`WITH_LEAD`), that Coordinator's name ("HT Coordinator");
/// NULL while it is with the Chief, or with nobody.
const WITH_COORDINATOR: &str = "CASE WHEN t.hold = 'needs_decision' THEN (SELECT x.name FROM agent_configs g JOIN actors x ON x.id = g.actor_id
      WHERE g.coordinator_of IS NOT NULL AND g.actor_id = (SELECT CASE WHEN json_extract(r.outcome_json, '$.lead.state') IN ('asking','answering')
        THEN json_extract(r.outcome_json, '$.lead.lead') END FROM runs r
        WHERE r.task_id = t.id AND r.deleted_at IS NULL AND json_extract(r.outcome_json, '$.lead') IS NOT NULL
        ORDER BY r.created_at DESC, r.id DESC LIMIT 1)) END";

/// The cards' columns: with the description only when `full`, and the acceptance criteria only with `acceptance`
/// (otherwise "" and NULL).
fn select(full: bool, acceptance: bool) -> String {
    format!("SELECT {}", COLS.replace("{desc}", if full { "t.description_md" } else { "''" })
        .replace("{acceptance}", if acceptance { "t.acceptance_md" } else { "NULL" })
        .replace("{with_lead}", WITH_LEAD)
        .replace("{with_coordinator}", WITH_COORDINATOR)
        .replace("{waits_for}", crate::builds_on::WAITS_FOR_JSON))
}

/// GA-228: the cards a card waits for, from their JSON array of identifiers, by number.
fn waits_for(json: Option<String>) -> Vec<String> {
    let mut list: Vec<String> = json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    crate::builds_on::sort_identifiers(&mut list);
    list
}

fn row(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?, identifier: r.get(1)?, project_id: r.get(2)?, project_name: r.get(3)?, project_color: r.get(4)?,
        title: r.get(5)?, description_md: r.get(6)?, acceptance_md: r.get(7)?, state_id: r.get(8)?, state_name: r.get(9)?,
        state_category: r.get(10)?, priority: r.get(11)?, assignee_id: r.get(12)?, assignee_name: r.get(13)?,
        assignee_kind: r.get(14)?, labels: vec![], hold: r.get(15)?, hold_reason: r.get(16)?, hold_at: r.get(28)?, hold_kind: r.get(34)?,
        bounce_count: r.get(17)?,
        fail_count: r.get(18)?, sort_key: r.get(19)?, branch: r.get(20)?, created_at: r.get(21)?, updated_at: r.get(22)?,
        pr_url: r.get(23)?, pr_state: r.get(24)?, testing: r.get::<_, i64>(25)? != 0, archived_at: r.get(26)?, archived_by: r.get(27)?,
        run_for_me: crate::runs::commands_of(r.get(29)?),
        with_lead: r.get::<_, Option<i64>>(30)?.unwrap_or(0) != 0,
        with_coordinator: r.get(35)?,
        by_hand: r.get::<_, i64>(31)? != 0,
        screenshots: r.get::<_, Option<i64>>(32)?.map(|on| on != 0),
        waits_for: waits_for(r.get(33)?),
        batch_id: r.get(36)?,
    })
}

/// The labels of the cards `task_ids`, by card, each card's by name: looked up by card (GA-191), not read for every card
/// and dropped.
fn labels_for(c: &Connection, task_ids: &[String]) -> Result<HashMap<String, Vec<Label>>> {
    let mut out: HashMap<String, Vec<Label>> = HashMap::new();
    if task_ids.is_empty() {
        return Ok(out);
    }
    let ids = serde_json::to_string(task_ids)?;
    let mut st = c.prepare_cached(
        "SELECT tl.task_id, l.id, l.name, l.color FROM json_each(?1) j
         JOIN task_labels tl ON tl.task_id = j.value AND tl.deleted_at IS NULL
         JOIN labels l ON l.id = tl.label_id ORDER BY l.name",
    )?;
    for r in st.query_map([ids], |r| Ok((r.get::<_, String>(0)?, Label { id: r.get(1)?, name: r.get(2)?, color: r.get(3)? })))? {
        let (tid, l) = r?;
        out.entry(tid).or_default().push(l);
    }
    Ok(out)
}

/// Lists omit the description (it can be large); `get` returns it.
pub fn list(db: &Db, filter: &TaskFilter) -> Result<Vec<Task>> {
    db.read(|c| list_in(c, filter, true))
}

/// `list` without each card's acceptance criteria too (`acceptance_md` None), for the window's lists (GA-191): only a
/// card's own page shows them, and it asks `get`. The agents' and the Chief's tools keep `list`'s full rows.
pub fn list_lean(db: &Db, filter: &TaskFilter) -> Result<Vec<Task>> {
    db.read(|c| list_in(c, filter, false))
}

fn list_in(c: &Connection, filter: &TaskFilter, acceptance: bool) -> Result<Vec<Task>> {
    let mut sql = format!("{} WHERE t.deleted_at IS NULL", select(false, acceptance));
    if filter.project_id.is_some() {
        sql.push_str(" AND t.project_id = ?1");
    }
    if filter.open_only {
        sql.push_str(" AND t.state_category NOT IN ('done','cancelled')");
    }
    sql.push_str(" ORDER BY s.sort_key, t.sort_key");
    let mut st = c.prepare(&sql)?;
    let tasks: Vec<Task> = match &filter.project_id {
        Some(p) => st.query_map([p], row)?.collect::<rusqlite::Result<_>>()?,
        None => st.query_map([], row)?.collect::<rusqlite::Result<_>>()?,
    };
    with_labels(c, tasks)
}

fn with_labels(c: &Connection, mut tasks: Vec<Task>) -> Result<Vec<Task>> {
    let ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
    let mut labels = labels_for(c, &ids)?;
    for t in &mut tasks {
        t.labels = labels.remove(&t.id).unwrap_or_default();
    }
    Ok(tasks)
}

/// The archived cards (the bin), of one project or of all: the most recently archived first. `list` leaves them out.
pub fn archived(db: &Db, project_id: Option<&str>) -> Result<Vec<Task>> {
    db.read(|c| {
        let mut st = c.prepare(&format!(
            "{} WHERE t.deleted_at IS NOT NULL AND (?1 IS NULL OR t.project_id = ?1) ORDER BY t.deleted_at DESC, t.identifier", select(false, true)))?;
        let tasks: Vec<Task> = st.query_map([project_id], row)?.collect::<rusqlite::Result<_>>()?;
        with_labels(c, tasks)
    })
}

/// HT-83: whether a card in Review waits for `you`: it is assigned to you, to no one or to an agent (the Chief or a
/// Coordinator that made it reviews it, `workflow::reviewer`). A card in Review assigned to another person stays theirs.
const REVIEW_IS_YOURS: &str = "(t.assignee_actor_id IS NULL OR t.assignee_actor_id = ?1
      OR t.assignee_actor_id IN (SELECT actor_id FROM cloud_members WHERE is_you = 1)
      OR EXISTS (SELECT 1 FROM actors ra WHERE ra.id = t.assignee_actor_id AND ra.kind = 'agent'))";

/// HT-93: whether a card in Review still has its pull request to review: it has none, or the PR check last saw it open
/// (or draft). One merged or closed on GitHub or Bitbucket (`tasks.pr_state`, saved by the PR check) has nothing left to
/// review, even while the card is still in Review.
const PR_TO_REVIEW: &str = "COALESCE(t.pr_state, '') NOT IN ('merged','closed')";

/// What waits for you (the Inbox): open cards on hold (an agent or a gate needs a person), except a card whose question
/// is with the Chief (GA-70: it answers or asks you first); HT-83: cards in Review assigned to `you`, to no one or to an
/// agent (another person's stay theirs). HT-93: a card in Review only while its pull request is open (or it has none), and
/// no card for being in Deploy: deploying is your own later step, on the board.
/// `waits_for_you` says the same of one card in Review.
/// The database picks them (GA-191): the other open cards aren't read.
pub fn needs_you(db: &Db, you_id: &str) -> Result<Vec<Task>> {
    db.read(|c| {
        let mut st = c.prepare(&format!(
            "{} WHERE t.deleted_at IS NULL AND t.state_category NOT IN ('done','cancelled')
               AND ((t.hold IS NOT NULL AND COALESCE({WITH_LEAD}, 0) = 0)
                    OR (s.category = 'review' AND {REVIEW_IS_YOURS} AND {PR_TO_REVIEW}))
             ORDER BY s.sort_key, t.sort_key", select(false, true)))?;
        let tasks: Vec<Task> = st.query_map([you_id], row)?.collect::<rusqlite::Result<_>>()?;
        with_labels(c, tasks)
    })
}

/// HT-83: whether `t`, in Review, waits there for `you` (as `needs_you` picks it): when it is assigned to you, to no one or
/// to an agent, and (HT-93) its pull request isn't merged or closed (`PR_TO_REVIEW`). A card in another column doesn't,
/// Deploy included (HT-93).
pub fn waits_for_you(t: &Task, you_id: &str) -> bool {
    t.state_category == "review"
        && !matches!(t.pr_state.as_deref(), Some("merged" | "closed"))
        && (t.assignee_id.is_none() || t.assignee_id.as_deref() == Some(you_id) || t.assignee_kind.as_deref() == Some("agent"))
}

pub fn get(db: &Db, id: &str) -> Result<Task> {
    db.read(|c| get_in(c, id))
}

/// A card's id from its identifier (GA-12, case ignored), archived cards included.
pub fn id_of(db: &Db, identifier: &str) -> Result<String> {
    db.read(|c| {
        c.query_row("SELECT id FROM tasks WHERE identifier = ?1 COLLATE NOCASE", [identifier.trim()], |r| r.get(0))
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("task {identifier}")))
    })
}

pub(crate) fn get_in(c: &Connection, id: &str) -> Result<Task> {
    let mut t = c
        .query_row(&format!("{} WHERE t.id = ?1", select(true, true)), [id], row)
        .optional()?
        .ok_or_else(|| Error::NotFound(format!("task {id}")))?;
    t.labels = labels_for(c, &[t.id.clone()])?.remove(&t.id).unwrap_or_default();
    Ok(t)
}

/// An archived card is read-only until it's restored: moving, editing, commenting and starting a run are refused.
pub(crate) fn not_archived(c: &Connection, id: &str) -> Result<()> {
    let row: Option<(String, Option<i64>)> = c
        .query_row("SELECT identifier, deleted_at FROM tasks WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match row {
        Some((identifier, Some(_))) => Err(Error::Invalid(format!("{identifier} is archived: restore it first"))),
        _ => Ok(()),
    }
}

/// Archives a card in Done (a soft delete): it leaves the board, the list, the Inbox, the queue and every count. Its
/// column, comments, runs, files, branch and identifier stay. A card outside Done, or one an agent is working on, is
/// refused. The activity says who archived it (a `delete` change, which `archived_by` reads).
pub fn archive(db: &Db, actor: &str, id: &str) -> Result<()> {
    db.write(Some(actor), |w| archive_in(w, actor, id))
}

/// `archive` inside an open write. Every refusal comes before anything is written.
fn archive_in(w: &Writer, actor: &str, id: &str) -> Result<()> {
    let c = w.conn();
    let (identifier, column, category, deleted): (String, String, String, Option<i64>) = c
        .query_row(
            "SELECT t.identifier, s.name, s.category, t.deleted_at FROM tasks t JOIN workflow_states s ON s.id = t.state_id WHERE t.id=?1",
            [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?
        .ok_or_else(|| Error::NotFound(format!("task {id}")))?;
    if deleted.is_some() {
        return Err(Error::Invalid(format!("{identifier} is already archived")));
    }
    if category != "done" {
        return Err(Error::Invalid(format!("Only a card in Done can be archived, and {identifier} is in {column}")));
    }
    let live: i64 = c.query_row(
        "SELECT count(*) FROM runs WHERE task_id=?1 AND status IN ('queued','running','waiting_approval')", [id], |r| r.get(0))?;
    if live > 0 {
        return Err(Error::Invalid(WORKING.into()));
    }
    let now = ids::now_ms();
    c.execute("UPDATE tasks SET deleted_at=?2, updated_at=?2, updated_by=?3, version=version+1 WHERE id=?1",
              rusqlite::params![id, now, actor])?;
    w.delete("tasks", id)
}

/// Restores an archived card: back at the bottom of its Done column, as it was. The activity says who restored it.
pub fn restore(db: &Db, actor: &str, id: &str) -> Result<()> {
    db.write(Some(actor), |w| restore_in(w, actor, id))
}

/// `restore` inside an open write. Every refusal comes before anything is written.
fn restore_in(w: &Writer, actor: &str, id: &str) -> Result<()> {
    let c = w.conn();
    let (identifier, state_id, deleted): (String, String, Option<i64>) = c
        .query_row("SELECT identifier, state_id, deleted_at FROM tasks WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| Error::NotFound(format!("task {id}")))?;
    if deleted.is_none() {
        return Err(Error::Invalid(format!("{identifier} isn't archived")));
    }
    let key = key_after(last_key(c, &state_id)?.as_deref());
    c.execute("UPDATE tasks SET deleted_at=NULL, sort_key=?2, updated_at=?3, updated_by=?4, version=version+1 WHERE id=?1",
              rusqlite::params![id, key, ids::now_ms(), actor])?;
    w.update("tasks", id, serde_json::json!({"archived": false}))
}

/// Why a card an agent is working on can't be archived or moved at once (`archive`, `move_many`, `archive_many`).
pub const WORKING: &str = "An agent is working on this card";

/// GA-306: moves the cards `ids` to the bottom of column `state_id`, one after the other in the order given, each as
/// `move_to` moves one (its activity says the column change; in Done it gets `completed_at`). In one write. A card an
/// agent is working on (`working`: the ids the app knows are running or starting) is skipped, and so is one that can't
/// move (archived, gone, a column of another team), with the reason a single move gives; the others go ahead.
pub fn move_many(db: &Db, actor: &str, ids: &[String], state_id: &str, working: &[String]) -> Result<BulkResult> {
    db.write(Some(actor), |w| each(w, ids, working, |w, id| {
        move_in(w, actor, id, state_id, None)?;
        release_by_hand(w, actor, id)
    }))
}

/// GA-306: archives the cards `ids`, each as `archive` does (the activity says who archived it), in one write. A card
/// an agent is working on (`working`, or a live run in the database) is skipped, and so is one outside Done or already
/// archived, with the reason a single archive gives; the others go ahead.
pub fn archive_many(db: &Db, actor: &str, ids: &[String], working: &[String]) -> Result<BulkResult> {
    db.write(Some(actor), |w| each(w, ids, working, |w, id| archive_in(w, actor, id)))
}

/// GA-306: restores the archived cards `ids`, each as `restore` does (back at the bottom of its Done column, in the
/// order given), in one write: the Undo of `archive_many`. A card that isn't archived is skipped with why.
pub fn restore_many(db: &Db, actor: &str, ids: &[String]) -> Result<BulkResult> {
    db.write(Some(actor), |w| each(w, ids, &[], |w, id| restore_in(w, actor, id)))
}

/// Runs `one` on each card of `ids` (once each, in order) inside the open write `w`. A card in `working`, or one that
/// `one` refuses (`Error::Invalid`, `Error::NotFound`), is skipped with why, and what `one` wrote for it is undone (a
/// savepoint per card); any other error fails the whole write.
fn each(w: &Writer, ids: &[String], working: &[String], mut one: impl FnMut(&Writer, &str) -> Result<()>) -> Result<BulkResult> {
    let mut out = BulkResult::default();
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        if working.iter().any(|x| x == id) {
            out.skipped.push(Skipped { identifier: identifier_in(w.conn(), id)?, reason: WORKING.into() });
            continue;
        }
        w.conn().execute_batch("SAVEPOINT bulk_card")?;
        match one(w, id) {
            Ok(()) => {
                w.conn().execute_batch("RELEASE bulk_card")?;
                out.done.push(id.clone());
            }
            Err(err @ (Error::Invalid(_) | Error::NotFound(_))) => {
                w.conn().execute_batch("ROLLBACK TO bulk_card; RELEASE bulk_card")?;
                let reason = match err {
                    Error::Invalid(m) => m,
                    other => other.to_string(),
                };
                out.skipped.push(Skipped { identifier: identifier_in(w.conn(), id)?, reason });
            }
            Err(err) => return Err(err),
        }
    }
    Ok(out)
}

/// A card's identifier (GA-12), archived cards included; its id when there is no such card.
fn identifier_in(c: &Connection, id: &str) -> Result<String> {
    Ok(c.query_row("SELECT identifier FROM tasks WHERE id=?1", [id], |r| r.get(0)).optional()?.unwrap_or_else(|| id.to_string()))
}

fn team_of_project(c: &Connection, project_id: &str) -> Result<(String, Option<String>, String)> {
    let (key, client, team): (String, Option<String>, Option<String>) = c
        .query_row("SELECT key, client_id, team_id FROM projects WHERE id=?1 AND deleted_at IS NULL", [project_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?
        .ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
    let team = match team {
        Some(t) => t,
        None => c.query_row("SELECT id FROM teams WHERE deleted_at IS NULL ORDER BY created_at LIMIT 1", [], |r| r.get(0))?,
    };
    Ok((key, client, team))
}

/// Whether a card of the org has the identifier `ident`.
fn identifier_taken(c: &Connection, ident: &str) -> Result<bool> {
    Ok(c.query_row("SELECT count(*) > 0 FROM tasks WHERE org_id = ?1 AND identifier = ?2", rusqlite::params![org_id(c)?, ident], |r| r.get(0))?)
}

/// A card's number in a project that isn't shared: the project's next, past a number a card here has already (one
/// Hersir Cloud gave while the project was shared, HT-139).
fn local_number(c: &Connection, project_id: &str, key: &str) -> Result<String> {
    loop {
        let n: i64 = c.query_row(
            "UPDATE projects SET next_task_number = next_task_number + 1 WHERE id=?1 RETURNING next_task_number - 1",
            [project_id], |r| r.get(0))?;
        let ident = format!("{key}-{n}");
        if !identifier_taken(c, &ident)? {
            return Ok(ident);
        }
    }
}

/// HT-139: a card made in a shared project has no number until Hersir Cloud gives it one: `KEY-?`, and `KEY-?2`,
/// `KEY-?3` … while more than one waits here, since a card's identifier is unique. Links hold: they use the card's id.
pub(crate) fn unnumbered(c: &Connection, key: &str) -> Result<String> {
    let mut n = 1;
    loop {
        let ident = if n == 1 { format!("{key}-?") } else { format!("{key}-?{n}") };
        if !identifier_taken(c, &ident)? {
            return Ok(ident);
        }
        n += 1;
    }
}

/// HT-139: whether the identifier is one a card has until Hersir Cloud numbers it (`unnumbered`).
pub fn is_unnumbered(identifier: &str) -> bool {
    identifier.rsplit_once('-').is_some_and(|(_, n)| n.starts_with('?'))
}

/// HT-139: Hersir Cloud gave card `task_id` of `project_id` the number `ident`, written next, capture off (the caller's).
/// Another card here with that number (one this computer numbered itself, before the server did) moves aside to an
/// unnumbered identifier, so the server's row always lands; and the project's next number here goes past it, so a card
/// numbered here once the project isn't shared never takes it.
pub(crate) fn make_room_for_number(c: &Connection, task_id: &str, project_id: Option<&str>, ident: &str) -> Result<()> {
    if is_unnumbered(ident) {
        return Ok(());
    }
    let org = org_id(c)?;
    let other: Option<String> = c.query_row("SELECT id FROM tasks WHERE org_id = ?1 AND identifier = ?2 AND id <> ?3",
                                            rusqlite::params![org, ident, task_id], |r| r.get(0)).optional()?;
    if let Some(other) = other {
        let key = ident.rsplit_once('-').map(|(k, _)| k).unwrap_or(ident);
        let aside = unnumbered(c, key)?;
        c.execute("UPDATE tasks SET identifier = ?2 WHERE id = ?1", rusqlite::params![other, aside])?;
    }
    let project: Option<String> = match project_id {
        Some(p) => Some(p.to_string()),
        None => c.query_row("SELECT project_id FROM tasks WHERE id = ?1", [task_id], |r| r.get(0)).optional()?.flatten(),
    };
    if let (Some(p), Some(n)) = (project, ident.rsplit_once('-').and_then(|(_, n)| n.parse::<i64>().ok())) {
        c.execute("UPDATE projects SET next_task_number = max(next_task_number, ?2) WHERE id = ?1", rusqlite::params![p, n + 1])?;
    }
    Ok(())
}

/// HT-139: the project isn't shared any more: its cards still waiting for Hersir Cloud's number get this computer's next
/// ones, oldest first. How many were numbered.
pub(crate) fn number_unnumbered(w: &Writer, project_id: &str) -> Result<usize> {
    let c = w.conn();
    let Some(key) = c.query_row("SELECT key FROM projects WHERE id = ?1", [project_id], |r| r.get::<_, String>(0)).optional()? else {
        return Ok(0);
    };
    let all: Vec<(String, String)> = {
        let mut st = c.prepare("SELECT id, identifier FROM tasks WHERE project_id = ?1 ORDER BY created_at, id")?;
        st.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut numbered = 0;
    for id in all.into_iter().filter(|(_, i)| is_unnumbered(i)).map(|(id, _)| id) {
        let n = local_number(c, project_id, &key)?;
        c.execute("UPDATE tasks SET identifier = ?2 WHERE id = ?1", rusqlite::params![id, n])?;
        w.update("tasks", &id, serde_json::json!({ "identifier": n }))?;
        numbered += 1;
    }
    Ok(numbered)
}

fn state_in_team(c: &Connection, team_id: &str, state_id: &str) -> Result<(String, String)> {
    c.query_row(
        "SELECT name, category FROM workflow_states WHERE id=?1 AND team_id=?2 AND deleted_at IS NULL",
        [state_id, team_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| Error::Invalid("that column doesn't belong to this project's team".into()))
}

fn last_key(c: &Connection, state_id: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT max(sort_key) FROM tasks WHERE state_id=?1 AND deleted_at IS NULL", [state_id], |r| r.get(0))?)
}

fn actor_kind(c: &Connection, id: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT kind FROM actors WHERE id=?1 AND deleted_at IS NULL", [id], |r| r.get(0)).optional()?)
}

/// GA-319: the longest title a card may have, in characters. Its run prompt's `# Task` line is its title.
pub const TITLE_MAX: usize = 200;

/// GA-319: the line breaks a card's title may not have: those Unicode always breaks a line on (LF, CR, VT, FF, NEL, and
/// the line and paragraph separators), so the title stays the one `# Task` line of its run prompt.
fn breaks_line(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// GA-319: a card's title as it is saved, wherever it is saved (the forms, the chat's tools, the MCP server): trimmed,
/// and refused, with a sentence that says why, when it is empty, has a line break or is longer than `TITLE_MAX`
/// characters.
pub fn check_title(title: &str) -> Result<String> {
    let t = title.trim();
    if t.is_empty() {
        return Err(Error::Invalid("task title is required".into()));
    }
    if t.chars().any(breaks_line) {
        return Err(Error::Invalid("A card's title is one line: take out its line breaks. Nothing was saved.".into()));
    }
    let n = t.chars().count();
    if n > TITLE_MAX {
        return Err(Error::Invalid(format!("A card's title is at most {TITLE_MAX} characters; this one has {n}. Nothing was saved.")));
    }
    Ok(t.to_string())
}

pub fn create(db: &Db, actor: &str, input: TaskInput) -> Result<String> {
    create_held(db, actor, input, None)
}

/// A hold a card gets in the same write as another change (GA-101): which hold, why, and its kind (GA-261,
/// `model::HOLD_WAITING_FOR_OK`; None for any other hold).
#[derive(Debug, Clone, Copy)]
pub struct NewHold<'a> {
    pub hold: &'a str,
    pub reason: &'a str,
    pub kind: Option<&'a str>,
}

impl<'a> From<(&'a str, &'a str)> for NewHold<'a> {
    /// The hold and its reason, of no kind of its own.
    fn from((hold, reason): (&'a str, &'a str)) -> Self {
        NewHold { hold, reason, kind: None }
    }
}

/// `create`, with the card on hold from the start when `hold` (the hold and its reason) is given: in the same write, so no
/// agent picks it up first (GA-101).
pub fn create_held(db: &Db, actor: &str, input: TaskInput, hold: Option<(&str, &str)>) -> Result<String> {
    create_with(db, actor, input, hold.map(NewHold::from), &[])
}

/// `create_held`, building on the cards `builds_on` (their ids, GA-228) from the start: in the same write, so no agent
/// takes it before it waits for them. Refused as `builds_on::set_in` says (more than 20 cards, a card of another
/// organisation), and then no card is made. `hold` may name its kind (GA-261).
pub fn create_with(db: &Db, actor: &str, input: TaskInput, hold: Option<NewHold>, builds_on: &[String]) -> Result<String> {
    create_picked(db, actor, input, hold, builds_on, None)
}

/// HT-23: `create_with`, and the card gets the pick `runs_on` (`runs_on::set_card`) in the same write, so no run starts on it
/// without it: a card made from a request on another model. A pick its CLI or effort can't take refuses the card.
pub fn create_picked(db: &Db, actor: &str, input: TaskInput, hold: Option<NewHold>, builds_on: &[String],
                     runs_on: Option<crate::runs_on::RunsOn>) -> Result<String> {
    let title = check_title(&input.title)?;
    db.write(Some(actor), |w| create_in(w, actor, &title, &input, hold, builds_on, runs_on))
}

/// `create_picked` in an open write (HT-111: the batch's QA card is made in the same write as its branch and its batch's
/// link to it, so no run starts on it before), with `title` checked (`check_title`).
pub(crate) fn create_in(w: &Writer, actor: &str, title: &str, input: &TaskInput, hold: Option<NewHold>, builds_on: &[String],
                        runs_on: Option<crate::runs_on::RunsOn>) -> Result<String> {
    {
        let c = w.conn();
        let (key, client, team) = team_of_project(c, &input.project_id)?;
        let state_id = match &input.state_id {
            Some(s) if !s.is_empty() => s.clone(),
            _ => c.query_row(
                "SELECT id FROM workflow_states WHERE team_id=?1 AND deleted_at IS NULL ORDER BY sort_key LIMIT 1", [&team], |r| r.get(0))?,
        };
        let (_, category) = state_in_team(c, &team, &state_id)?;
        // HT-139: in a shared project, on every computer, the number is Hersir Cloud's, given when the card arrives there:
        // KEY-? until then (`unnumbered`)
        let shared: bool = c.query_row("SELECT count(*) > 0 FROM cloud_projects WHERE project_id=?1", [&input.project_id], |r| r.get(0))?;
        let identifier = if shared { unnumbered(c, &key)? } else { local_number(c, &input.project_id, &key)? };
        let sort_key = key_after(last_key(c, &state_id)?.as_deref());
        let owner = if actor_kind(c, actor)?.as_deref() == Some("person") { Some(actor.to_string()) } else { None };
        let assignee = input.assignee_id.clone().filter(|a| !a.is_empty());
        if let Some(a) = &assignee {
            actor_kind(c, a)?.ok_or_else(|| Error::Invalid("unknown assignee".into()))?;
        }
        let id = ids::new_id();
        let now = ids::now_ms();
        c.execute(
            "INSERT INTO tasks(id, created_at, updated_at, created_by, updated_by, org_id, project_id, client_id, identifier, title,
               description_md, acceptance_md, state_id, state_category, owner_person_id, priority, assignee_actor_id,
               creator_actor_id, sort_key, started_at, testing)
             VALUES (?1, ?2, ?2, ?3, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?3, ?16,
               CASE WHEN ?12 = 'in_progress' THEN ?2 END, ?17)",
            rusqlite::params![id, now, actor, org_id(c)?, input.project_id, client, identifier, title, input.description_md,
                              input.acceptance_md.as_ref().filter(|a| !a.trim().is_empty()), state_id, category, owner,
                              input.priority.clamp(0, 4), assignee, sort_key, input.testing.unwrap_or(true)],
        )?;
        w.insert("tasks", &id, serde_json::json!({"identifier": identifier, "title": title}))?;
        if !input.label_ids.is_empty() {
            set_labels_in(w, &id, &input.label_ids)?;
        }
        if !builds_on.is_empty() {
            crate::builds_on::set_in(w, &id, builds_on)?;
        }
        if let Some(h) = hold {
            crate::workflow::set_hold_as(w, &id, h.hold, h.reason, h.kind)?;
        }
        if let Some(line) = runs_on {
            crate::runs_on::stamp_in(w, &id, &identifier, line)?;
        }
        Ok(id)
    }
}

pub fn update(db: &Db, actor: &str, id: &str, patch: TaskPatch) -> Result<()> {
    update_with_labels(db, actor, id, patch, None)
}

/// `update` and, with `label_ids`, the card's new set of labels, in one write: when anything is refused (a bad label,
/// hold or title), nothing changes.
pub fn update_with_labels(db: &Db, actor: &str, id: &str, patch: TaskPatch, label_ids: Option<Vec<String>>) -> Result<()> {
    update_with(db, actor, id, patch, label_ids, None)
}

/// `update_with_labels` and, with `builds_on`, the full new list of cards it builds on (their ids, GA-228; an empty list
/// clears it), in one write: when anything is refused (a loop, a bad label, hold or title), nothing changes.
pub fn update_with(db: &Db, actor: &str, id: &str, patch: TaskPatch, label_ids: Option<Vec<String>>, builds_on: Option<Vec<String>>)
    -> Result<()> {
    db.write(Some(actor), |w| {
        if let Some(l) = &label_ids {
            check_labels(w.conn(), l)?;
        }
        update_in(w, actor, id, &patch)?;
        if let Some(l) = &label_ids {
            set_labels_in(w, id, l)?;
        }
        if let Some(on) = &builds_on {
            crate::builds_on::set_in(w, id, on)?;
        }
        Ok(())
    })
}

fn check_labels(c: &Connection, label_ids: &[String]) -> Result<()> {
    for l in label_ids {
        if c.query_row("SELECT count(*) FROM labels WHERE id=?1 AND deleted_at IS NULL", [l], |r| r.get::<_, i64>(0))? == 0 {
            return Err(Error::Invalid("unknown label".into()));
        }
    }
    Ok(())
}

fn update_in(w: &Writer, actor: &str, id: &str, patch: &TaskPatch) -> Result<()> {
    {
        let c = w.conn();
        not_archived(c, id)?;
        use rusqlite::types::Value as V;
        let mut cols: Vec<(&str, V)> = vec![];
        let opt = |s: &String| if s.trim().is_empty() { V::Null } else { V::Text(s.clone()) };
        if let Some(t) = &patch.title {
            cols.push(("title", V::Text(check_title(t)?)));
        }
        if let Some(d) = &patch.description_md {
            cols.push(("description_md", V::Text(d.clone())));
        }
        if let Some(a) = &patch.acceptance_md {
            cols.push(("acceptance_md", opt(a)));
        }
        if let Some(p) = patch.priority {
            if !(0..=4).contains(&p) {
                return Err(Error::Invalid("priority must be 0–4".into()));
            }
            cols.push(("priority", V::Integer(p)));
        }
        for (col, v) in [("assignee_actor_id", &patch.assignee_id), ("pinned_actor_id", &patch.pinned_actor_id)] {
            if let Some(a) = v {
                if !a.is_empty() && actor_kind(c, a)?.is_none() {
                    return Err(Error::Invalid("unknown person or agent".into()));
                }
                cols.push((col, opt(a)));
            }
        }
        if let Some(d) = &patch.due_on {
            cols.push(("due_on", opt(d)));
        }
        if let Some(on) = patch.testing {
            cols.push(("testing", V::Integer(on as i64)));
        }
        if let Some(on) = patch.screenshots {
            cols.push(("screenshots", on.map_or(V::Null, |on| V::Integer(on as i64))));
        }
        if let Some(h) = &patch.hold {
            if !h.is_empty() && !["needs_decision", "stalled", "merge_conflict", "waiting_approval", "rate_limited", "blocked"].contains(&h.as_str()) {
                return Err(Error::Invalid("unknown hold".into()));
            }
            cols.push(("hold", opt(h)));
            if h.is_empty() {
                // a person cleared it: the card gets fresh tries before it stalls again
                cols.push(("hold_reason", V::Null));
                cols.push(("fail_count", V::Integer(0)));
                cols.push(("hold_at", V::Null));
                // GA-261: its kind comes off with it
                cols.push(("hold_kind", V::Null));
            } else {
                // a comment after this answers it (the Chief's board check)
                cols.push(("hold_at", V::Integer(ids::now_ms())));
            }
        }
        if let Some(r) = &patch.hold_reason {
            if patch.hold.as_deref() != Some("") {
                cols.push(("hold_reason", opt(r)));
            }
        }
        // GA-261: the kind of the hold it puts on (GA-101's); left out, the card keeps its own
        if let Some(k) = patch.hold_kind.as_ref().filter(|_| patch.hold.as_deref() != Some("")) {
            cols.push(("hold_kind", opt(k)));
        }
        if cols.is_empty() {
            return not_archived(c, id).and_then(|_| {
                let n: i64 = c.query_row("SELECT count(*) FROM tasks WHERE id=?1 AND deleted_at IS NULL", [id], |r| r.get(0))?;
                if n == 0 { Err(Error::NotFound(format!("task {id}"))) } else { Ok(()) }
            });
        }
        cols.push(("updated_at", V::Integer(ids::now_ms())));
        cols.push(("updated_by", V::Text(actor.to_string())));
        let sets: Vec<String> = cols.iter().enumerate().map(|(i, (col, _))| format!("{col} = ?{}", i + 2)).collect();
        let sql = format!("UPDATE tasks SET {}, version = version + 1 WHERE id = ?1 AND deleted_at IS NULL", sets.join(", "));
        let mut params: Vec<V> = vec![V::Text(id.to_string())];
        params.extend(cols.into_iter().map(|(_, v)| v));
        let n = c.execute(&sql, rusqlite::params_from_iter(params))?;
        if n == 0 {
            return Err(Error::NotFound(format!("task {id}")));
        }
        w.update("tasks", id, serde_json::to_value(patch)?)
    }
}

/// HT-64: the holds a refused merge puts on a card: `merge_conflict` for a conflict, `blocked` for any other refusal.
pub const MERGE_REFUSED_HOLDS: [&str; 2] = ["merge_conflict", "blocked"];

/// HT-64: GitHub or Bitbucket refused to merge the card's pull request. The card goes on hold `hold` (`MERGE_REFUSED_HOLDS`)
/// with the forge's words as its reason, of the kind `model::HOLD_MERGE_REFUSED`, so the board check counts it also in Review.
/// A card already on hold keeps its hold. The change is Hersir's (no actor), so it makes the card's finding new for its
/// project's Coordinator, also when the Coordinator's own merge was refused. Returns whether it put the card on hold.
pub fn hold_refused_merge(db: &Db, id: &str, hold: &str, reason: &str) -> Result<bool> {
    if !MERGE_REFUSED_HOLDS.contains(&hold) {
        return Err(Error::Invalid(format!("a refused merge puts a card on hold merge_conflict or blocked, not {hold}")));
    }
    hold_for_merge(db, id, hold, reason, false)
}

/// HT-86: the PR check saw the card's open pull request conflict with its base: the card goes on hold `merge_conflict` with
/// `reason`, as after a refused merge (`hold_refused_merge`: of the kind `model::HOLD_MERGE_REFUSED`, as Hersir, so its project's
/// Coordinator gets it as a finding), but only while it is in a Review column: in the same write, as it may have moved since
/// the PR check read it. A card already on hold keeps its hold. Returns whether it put the card on hold.
pub fn hold_conflicting_pull(db: &Db, id: &str, reason: &str) -> Result<bool> {
    hold_for_merge(db, id, "merge_conflict", reason, true)
}

/// `hold_refused_merge` and `hold_conflicting_pull`: with `in_review`, only a card in a Review column goes on hold.
fn hold_for_merge(db: &Db, id: &str, hold: &str, reason: &str, in_review: bool) -> Result<bool> {
    db.write(None, |w| {
        let c = w.conn();
        let (free, category): (bool, String) = c.query_row("SELECT hold IS NULL, state_category FROM tasks WHERE id=?1 AND deleted_at IS NULL",
                                                           [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        if !free || (in_review && category != "review") {
            return Ok(false);
        }
        crate::workflow::set_hold_as(w, id, hold, reason, Some(crate::model::HOLD_MERGE_REFUSED))?;
        Ok(true)
    })
}

/// HT-86: GitHub says the card's pull request can merge again: the hold a conflict put on the card comes off (`merge_conflict`
/// of the kind `model::HOLD_MERGE_REFUSED`, from the PR check or a refused merge), in any column, as Hersir. Every other hold
/// stays. Returns whether it took a hold off.
pub fn release_conflict(db: &Db, id: &str) -> Result<bool> {
    db.write(None, |w| {
        let n = w.conn().execute(
            "UPDATE tasks SET hold=NULL, hold_reason=NULL, hold_at=NULL, hold_kind=NULL, updated_at=?3, version=version+1
             WHERE id=?1 AND deleted_at IS NULL AND hold='merge_conflict' AND hold_kind=?2",
            rusqlite::params![id, crate::model::HOLD_MERGE_REFUSED, ids::now_ms()])?;
        if n > 0 {
            w.update("tasks", id, serde_json::json!({"hold": null, "released": "can merge"}))?;
        }
        Ok(n > 0)
    })
}

/// A move by hand on the board. A person dragging a card on hold into To do or In progress answers the hold: it comes off
/// (with fresh tries), so the queue or the next board check starts the card. Gates move cards with `move_in` and keep their
/// holds, and so does the move_task tool (`move_to_held`).
pub fn move_to(db: &Db, actor: &str, id: &str, state_id: &str, sort_key: &str) -> Result<()> {
    db.write(Some(actor), |w| {
        move_in(w, actor, id, state_id, Some(sort_key))?;
        release_by_hand(w, actor, id)
    })
}

/// The move_task tool's move: the Chief's, and Claude Desktop's (GA-341), which is made as you. Unlike `move_to` it keeps
/// a hold on the card, also when the actor is a person: a tool takes a hold off only with update_task's clear_hold, which
/// keeps its rules (only the user takes GA-101's hold off, GA-261). Then on hold when `hold` (the hold and its reason, and
/// its kind, GA-261) is given: in the same write, so no agent picks the card up first (GA-101).
pub fn move_to_held(db: &Db, actor: &str, id: &str, state_id: &str, sort_key: &str, hold: Option<NewHold>) -> Result<()> {
    db.write(Some(actor), |w| {
        move_in(w, actor, id, state_id, Some(sort_key))?;
        if let Some(h) = hold {
            crate::workflow::set_hold_as(w, id, h.hold, h.reason, h.kind)?;
        }
        Ok(())
    })
}

/// After a move by hand: a person moving a card on hold into To do or In progress answers the hold (`move_to`).
fn release_by_hand(w: &Writer, actor: &str, id: &str) -> Result<()> {
    let c = w.conn();
    let person = actor_kind(c, actor)?.as_deref() == Some("person");
    let (category, held): (String, bool) = c.query_row(
        "SELECT state_category, hold IS NOT NULL FROM tasks WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if person && held && matches!(category.as_str(), "ready" | "in_progress") {
        c.execute("UPDATE tasks SET hold=NULL, hold_reason=NULL, hold_at=NULL, hold_kind=NULL, fail_count=0, updated_at=?2, version=version+1 WHERE id=?1",
                  rusqlite::params![id, ids::now_ms()])?;
        w.update("tasks", id, serde_json::json!({"hold": null, "released": "moved by hand"}))?;
    }
    Ok(())
}

/// Move inside an open write (used by the workflow gates). `sort_key` None appends to the column.
pub(crate) fn move_in(w: &Writer, actor: &str, id: &str, state_id: &str, sort_key: Option<&str>) -> Result<()> {
    let c = w.conn();
    not_archived(c, id)?;
    let (project, from): (Option<String>, String) = c
        .query_row(
            "SELECT t.project_id, s.name FROM tasks t JOIN workflow_states s ON s.id=t.state_id WHERE t.id=?1 AND t.deleted_at IS NULL",
            [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| Error::NotFound(format!("task {id}")))?;
    let team = match project {
        Some(p) => team_of_project(c, &p)?.2,
        None => c.query_row("SELECT id FROM teams ORDER BY created_at LIMIT 1", [], |r| r.get(0))?,
    };
    let (name, category) = state_in_team(c, &team, state_id)?;
    let key = match sort_key {
        Some(k) if !k.is_empty() => k.to_string(),
        _ => key_after(last_key(c, state_id)?.as_deref()),
    };
    let now = ids::now_ms();
    c.execute(
        "UPDATE tasks SET state_id=?2, state_category=?3, sort_key=?4,
           started_at = coalesce(started_at, CASE WHEN ?3 = 'in_progress' THEN ?5 END),
           completed_at = CASE WHEN ?3 = 'done' THEN ?5 ELSE NULL END,
           updated_at=?5, updated_by=?6, version=version+1
         WHERE id=?1",
        rusqlite::params![id, state_id, category, key, now, actor],
    )?;
    if from != name {
        w.update("tasks", id, serde_json::json!({"column": [from, name]}))?;
    }
    Ok(())
}

pub fn set_labels(db: &Db, actor: &str, id: &str, label_ids: Vec<String>) -> Result<()> {
    db.write(Some(actor), |w| {
        not_archived(w.conn(), id)?;
        set_labels_in(w, id, &label_ids)
    })
}

fn set_labels_in(w: &Writer, id: &str, label_ids: &[String]) -> Result<()> {
    let c = w.conn();
    let now = ids::now_ms();
    check_labels(c, label_ids)?;
    c.execute("DELETE FROM task_labels WHERE task_id=?1", [id])?;
    for l in label_ids {
        c.execute("INSERT OR IGNORE INTO task_labels(task_id, label_id, created_at) VALUES (?1, ?2, ?3)", rusqlite::params![id, l, now])?;
    }
    let names: Vec<String> = label_ids
        .iter()
        .map(|l| c.query_row("SELECT name FROM labels WHERE id=?1", [l], |r| r.get(0)))
        .collect::<rusqlite::Result<_>>()?;
    c.execute("UPDATE tasks SET updated_at=?2 WHERE id=?1", rusqlite::params![id, now])?;
    w.update("tasks", id, serde_json::json!({"labels": names}))
}

pub fn activity(db: &Db, task_id: &str) -> Result<Vec<ChangeEntry>> {
    db.read(|c| {
        let mut st = c.prepare(
            "SELECT ch.hlc, a.name, ch.table_name, ch.op, ch.diff_json FROM changes ch LEFT JOIN actors a ON a.id = ch.actor_id
             WHERE ch.row_id = ?1 OR ch.row_id IN (SELECT id FROM comments WHERE task_id = ?1) ORDER BY ch.seq",
        )?;
        let rows = st.query_map([task_id], |r| {
            let hlc: String = r.get(0)?;
            let diff: Option<String> = r.get(4)?;
            Ok(ChangeEntry {
                at: hlc.split('-').next().and_then(|s| s.parse().ok()).unwrap_or(0),
                actor_name: r.get(1)?,
                table: r.get(2)?,
                op: r.get(3)?,
                diff: diff.and_then(|d| serde_json::from_str(&d).ok()).unwrap_or(serde_json::Value::Null),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}
