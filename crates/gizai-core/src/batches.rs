//! HT-111: feature batches. Related cards of one project (3 or more, like a website redesign) merge into one feature branch
//! (`hersir/batch-<slug>`, made from the project's main branch) without a QA round each, and QA then tests the whole feature
//! once and opens one pull request into main.
//!
//! - A Coordinator makes a batch with its name and its cards in order (`plan`, then `create` once the app pushed the feature
//!   branch); each card builds on the one before it (GA-228's builds_on), so the next card starts once the one before it is
//!   merged into the feature branch, from the feature branch as it is then.
//! - A card in a batch starts its worktree from the feature branch, and its pull request goes there (`pulls::card`). Its
//!   builder's `ready_for_testing` skips Testing: the card waits in Review while Hersir merges its pull request into the
//!   feature branch (`workflow::apply_outcome`, the app's `batches`), and `merged` marks it merged there. It moves on to Deploy
//!   only with the whole batch.
//! - Once every card is merged there, Hersir makes one QA card for the batch in Testing ("Batch: <name>", `make_qa_card`),
//!   with every card's acceptance criteria, on the feature branch, building on every card of the batch. QA's pass opens one
//!   pull request from the feature branch into main (`pulls::card`: the QA card's own branch is the feature branch); QA's fail
//!   names the cards it comes from, and those go back to their builders (`qa_failed`), and the QA card waits in Testing until
//!   they are merged into the feature branch again.
//! - Once the batch's pull request into main is merged, every card of the batch moves to Deploy with its QA card
//!   (`pulls::merged`, `moved_with_batch`).
//!
//! Never in a batch (Memory: Standards/When a card may skip QA): payments, sign-in, migrations, security or deploy work. Hersir
//! refuses a card with the label devops, and a card whose title or description names a migration (`card_refusal`). A card
//! that isn't in a batch works exactly as before.
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::db::{Db, Writer};
use crate::model::TaskInput;
use crate::{Error, Result, builds_on, columns, comments, ids, projects, repo_url, tasks};

/// The fewest cards a batch is made with.
pub const MIN_CARDS: usize = 2;
/// The most cards in a batch: its QA card builds on every one of them (`builds_on::MAX`).
pub const MAX_CARDS: usize = builds_on::MAX;
/// The longest name a batch takes.
pub const NAME_MAX: usize = 80;
/// What a batch's feature branch starts with; its name's slug follows.
pub const BRANCH_PREFIX: &str = "hersir/batch-";
/// The label of deploy work, which never goes in a batch.
pub const DEVOPS_LABEL: &str = "devops";
/// What the title of a batch's QA card starts with; the batch's name follows.
pub const QA_TITLE: &str = "Batch: ";

/// SQL: the batch of the card `{t}` (an alias of `tasks`): the one it is in, or the one whose QA card it is; NULL for none.
/// `builds_on::WAITS` and `WAITS_FOR_JSON` write it out, as they are constants.
const BATCH_OF: &str = "coalesce((SELECT bc.batch_id FROM batch_cards bc WHERE bc.task_id = {t}.id),
      (SELECT b.id FROM batches b WHERE b.qa_task_id = {t}.id))";

/// SQL: the card `{other}` is merged into the feature branch of the batch of the card `{me}` (`BATCH_OF`): for builds_on, a
/// card of the same batch counts as merged then (`builds_on::WAITS`).
pub(crate) fn merged_in_batch(me: &str, other: &str) -> String {
    format!("EXISTS (SELECT 1 FROM batch_cards bm WHERE bm.task_id = {other}.id AND bm.merged_at IS NOT NULL AND bm.batch_id = {})",
            BATCH_OF.replace("{t}", me))
}

/// A card of a batch, in the batch's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchCard {
    pub id: String,
    /// Like HT-102.
    pub identifier: String,
    pub title: String,
    /// Its column's name and kind.
    pub column: String,
    pub category: String,
    /// Its place in the batch, from 1.
    pub pos: i64,
    /// Its pull request is merged into the batch's feature branch.
    pub merged: bool,
    pub hold: Option<String>,
}

/// A batch: its name, its feature branch, its cards in order and its QA card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub id: String,
    pub project_id: String,
    pub name: String,
    /// Its feature branch, like hersir/batch-website-redesign.
    pub branch: String,
    /// The QA card Hersir made once every card was merged into the feature branch, and its identifier.
    pub qa_task_id: Option<String>,
    pub qa_task: Option<String>,
    /// When its pull request into main was merged (every card moved to Deploy then); None before.
    pub merged_at: Option<i64>,
    pub created_at: i64,
    pub cards: Vec<BatchCard>,
}

impl Batch {
    /// Every card of the batch is merged into its feature branch (and it has a card).
    pub fn all_merged(&self) -> bool {
        !self.cards.is_empty() && self.cards.iter().all(|c| c.merged)
    }

    /// Its cards' identifiers, in order.
    pub fn identifiers(&self) -> Vec<String> {
        self.cards.iter().map(|c| c.identifier.clone()).collect()
    }
}

/// What a card is to its batch: one of its cards, or its QA card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Card,
    Qa,
}

/// A batch that is to be made (`plan`): checked, with its feature branch. The app pushes the branch, then `create` writes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub project_id: String,
    pub name: String,
    pub branch: String,
    /// The cards' ids, in the batch's order.
    pub cards: Vec<String>,
}

/// "website-redesign" for "Website redesign!": lower-case letters and digits, with a dash for anything else, at most 40.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

/// The feature branch of a batch named `name`: `hersir/batch-<slug>`; None when the name has no letter or digit.
pub fn branch_for(name: &str) -> Option<String> {
    let s = slug(name);
    (!s.is_empty()).then(|| format!("{BRANCH_PREFIX}{s}"))
}

/// Whether `text` names a migration: a word that starts with "migrat" (migration, migrations, migrate, migrated, the Dutch
/// migratie), in any case.
pub fn names_migration(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.match_indices("migrat").any(|(i, _)| lower[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))
}

/// Why the card `task_id` can't join a batch of the project `project_id`, in a sentence; None when it can. A card in another
/// project, an archived one, one in a batch already or a batch's QA card, one built already (Testing, Review, Deploy, Done or
/// Cancelled), one an agent works on now, one labelled devops, and one whose title or description names a migration
/// (`names_migration`).
fn card_refusal(c: &Connection, project_id: &str, task_id: &str) -> Result<Option<String>> {
    let row: Option<(String, Option<String>, String, String, String, String, bool)> = c.query_row(
        "SELECT t.identifier, t.project_id, t.title, t.description_md, s.name, s.category, t.deleted_at IS NOT NULL
         FROM tasks t JOIN workflow_states s ON s.id = t.state_id WHERE t.id = ?1",
        [task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).optional()?;
    let Some((id, project, title, description, column, category, archived)) = row else {
        return Err(Error::NotFound(format!("task {task_id}")));
    };
    if archived {
        return Ok(Some(format!("{id} is archived: restore it first")));
    }
    if project.as_deref() != Some(project_id) {
        return Ok(Some(format!("{id} is in another project: a batch's cards are all of its own project")));
    }
    let in_batch: Option<String> = c.query_row(
        "SELECT b.name FROM batch_cards bc JOIN batches b ON b.id = bc.batch_id WHERE bc.task_id = ?1", [task_id], |r| r.get(0)).optional()?;
    if let Some(name) = in_batch {
        return Ok(Some(format!("{id} is in the batch {name} already")));
    }
    let qa_of: Option<String> = c.query_row("SELECT name FROM batches WHERE qa_task_id = ?1", [task_id], |r| r.get(0)).optional()?;
    if let Some(name) = qa_of {
        return Ok(Some(format!("{id} is the QA card of the batch {name}")));
    }
    if !matches!(category.as_str(), "backlog" | "ready" | "in_progress") {
        return Ok(Some(format!("{id} is in {column}: only a card that isn't built yet (in Backlog, To do or In progress) joins a batch")));
    }
    let working: i64 = c.query_row("SELECT count(*) FROM runs WHERE task_id = ?1 AND status IN ('queued','running','waiting_approval')",
                                   [task_id], |r| r.get(0))?;
    if working > 0 {
        return Ok(Some(format!("an agent is working on {id}: add it once its run has ended")));
    }
    let devops: i64 = c.query_row(
        "SELECT count(*) FROM task_labels tl JOIN labels l ON l.id = tl.label_id
         WHERE tl.task_id = ?1 AND tl.deleted_at IS NULL AND lower(trim(l.name)) = ?2", rusqlite::params![task_id, DEVOPS_LABEL], |r| r.get(0))?;
    if devops > 0 {
        return Ok(Some(format!("{id} has the label {DEVOPS_LABEL}: deploy work never goes in a batch, it keeps its own QA round")));
    }
    if names_migration(&title) || names_migration(&description) {
        return Ok(Some(format!("{id} names a migration in its title or description: a migration never goes in a batch, it keeps its own \
                                QA round")));
    }
    Ok(None)
}

/// Why the card `task_id` can't join a batch of the project `project_id` now, in a sentence (`card_refusal`); None when it can.
/// Reads only: a pending add_to_batch's preview says it.
pub fn refusal(db: &Db, project_id: &str, task_id: &str) -> Result<Option<String>> {
    db.read(|c| card_refusal(c, project_id, task_id))
}

/// Checks a batch of the project `project_id` named `name` with the cards `cards` (their ids, in order), without changing
/// anything: the name (1 to 80 characters, with a letter or digit), a project linked to GitHub with a local repository
/// (Hersir merges each card's pull request into the feature branch there), 2 to 20 cards, each named once and each allowed
/// (`card_refusal`, every refusal said), and a feature branch no other batch of the project has. Returns the plan.
pub fn plan(db: &Db, project_id: &str, name: &str, cards: &[String]) -> Result<Plan> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("A batch needs a name. Nothing changed.".into()));
    }
    if name.chars().count() > NAME_MAX {
        return Err(Error::Invalid(format!("A batch's name is at most {NAME_MAX} characters. Nothing changed.")));
    }
    let branch = branch_for(name).ok_or_else(|| Error::Invalid("A batch's name needs a letter or a digit. Nothing changed.".into()))?;
    let p = projects::get(db, project_id)?;
    let github = match p.repo_url.as_deref() {
        Some(u) => repo_url::normalize(u)?.is_some_and(|l| l.provider == "github"),
        None => false,
    };
    if !github || p.repo_path.as_deref().is_none_or(|r| r.trim().is_empty()) {
        return Err(Error::Invalid(format!("{} isn't linked to a GitHub repository with a local folder: Hersir merges each card of a batch into \
                                           its feature branch on GitHub. Nothing changed.", p.key)));
    }
    if cards.len() < MIN_CARDS || cards.len() > MAX_CARDS {
        return Err(Error::Invalid(format!("A batch has {MIN_CARDS} to {MAX_CARDS} cards; this one has {}. Nothing changed.", cards.len())));
    }
    db.read(|c| {
        let mut seen: Vec<&str> = vec![];
        let mut why: Vec<String> = vec![];
        for id in cards {
            if seen.contains(&id.as_str()) {
                let identifier: String = c.query_row("SELECT identifier FROM tasks WHERE id = ?1", [id], |r| r.get(0)).unwrap_or_else(|_| id.clone());
                return Err(Error::Invalid(format!("{identifier} is named twice. Nothing changed.")));
            }
            seen.push(id);
            if let Some(w) = card_refusal(c, project_id, id)? {
                why.push(w);
            }
        }
        if !why.is_empty() {
            return Err(Error::Invalid(format!("{}. Nothing changed.", why.join("; "))));
        }
        let taken: i64 = c.query_row("SELECT count(*) FROM batches WHERE project_id = ?1 AND branch = ?2", [project_id, &branch], |r| r.get(0))?;
        if taken > 0 {
            return Err(Error::Invalid(format!("{} has a batch on {branch} already: pick another name. Nothing changed.", p.key)));
        }
        Ok(())
    })?;
    Ok(Plan { project_id: project_id.to_string(), name: name.to_string(), branch, cards: cards.to_vec() })
}

/// The ids of the cards `task_id` builds on now.
fn builds_on_ids(c: &Connection, task_id: &str) -> Result<Vec<String>> {
    let mut st = c.prepare_cached("SELECT builds_on_id FROM task_builds_on WHERE task_id = ?1")?;
    Ok(st.query_map([task_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}

/// In an open write: `task_id` builds on `on` too (builds_on as `builds_on::set_in` checks it).
fn build_on(w: &Writer, task_id: &str, on: &str) -> Result<()> {
    let mut list = builds_on_ids(w.conn(), task_id)?;
    if !list.iter().any(|x| x == on) {
        list.push(on.to_string());
        builds_on::set_in(w, task_id, &list)?;
    }
    Ok(())
}

/// In an open write: `task_id` no longer builds on `on`.
fn unbuild_on(w: &Writer, task_id: &str, on: &str) -> Result<()> {
    let list = builds_on_ids(w.conn(), task_id)?;
    if list.iter().any(|x| x == on) {
        let rest: Vec<String> = list.into_iter().filter(|x| x != on).collect();
        builds_on::set_in(w, task_id, &rest)?;
    }
    Ok(())
}

/// A line in the card's activity, as the write's actor (the UI shows it as a sentence after their name).
fn note_in(w: &Writer, task_id: &str, sentence: &str) -> Result<()> {
    w.update("tasks", task_id, json!({"cleanup": sentence}))
}

/// Makes the batch `plan` (`plan` checked it; the app pushed its feature branch first), as `actor`: the batch, its cards in
/// order, and each card after the first builds on the one before it. Checked again in the same write. Returns its id.
pub fn create(db: &Db, actor: &str, plan: &Plan) -> Result<String> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        for id in &plan.cards {
            if let Some(why) = card_refusal(c, &plan.project_id, id)? {
                return Err(Error::Invalid(format!("{why}. Nothing changed.")));
            }
        }
        let id = ids::new_id();
        let now = ids::now_ms();
        c.execute("INSERT INTO batches(id, created_at, updated_at, created_by, project_id, name, branch) VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6)",
                  rusqlite::params![id, now, actor, plan.project_id, plan.name, plan.branch])?;
        w.insert("batches", &id, json!({"name": plan.name, "branch": plan.branch, "cards": plan.cards}))?;
        let n = plan.cards.len();
        for (i, card) in plan.cards.iter().enumerate() {
            c.execute("INSERT INTO batch_cards(task_id, batch_id, pos, created_at) VALUES (?1, ?2, ?3, ?4)",
                      rusqlite::params![card, id, i as i64 + 1, now])?;
            if i > 0 {
                build_on(w, card, &plan.cards[i - 1])?;
            }
            note_in(w, card, &format!("put it in the batch {} as card {} of {n}, on {}", plan.name, i + 1, plan.branch))?;
        }
        Ok(id)
    })
}

/// The batch `batch_id` with its cards in order.
pub fn get(db: &Db, batch_id: &str) -> Result<Batch> {
    db.read(|c| get_in(c, batch_id))
}

pub(crate) fn get_in(c: &Connection, batch_id: &str) -> Result<Batch> {
    let mut b: Batch = c.query_row(
        "SELECT b.id, b.project_id, b.name, b.branch, b.qa_task_id, q.identifier, b.merged_at, b.created_at
         FROM batches b LEFT JOIN tasks q ON q.id = b.qa_task_id WHERE b.id = ?1",
        [batch_id], |r| Ok(Batch {
            id: r.get(0)?, project_id: r.get(1)?, name: r.get(2)?, branch: r.get(3)?, qa_task_id: r.get(4)?, qa_task: r.get(5)?,
            merged_at: r.get(6)?, created_at: r.get(7)?, cards: vec![],
        })).optional()?.ok_or_else(|| Error::NotFound(format!("batch {batch_id}")))?;
    let mut st = c.prepare_cached(
        "SELECT t.id, t.identifier, t.title, s.name, s.category, bc.pos, bc.merged_at IS NOT NULL, t.hold
         FROM batch_cards bc JOIN tasks t ON t.id = bc.task_id JOIN workflow_states s ON s.id = t.state_id
         WHERE bc.batch_id = ?1 ORDER BY bc.pos")?;
    b.cards = st.query_map([batch_id], |r| Ok(BatchCard {
        id: r.get(0)?, identifier: r.get(1)?, title: r.get(2)?, column: r.get(3)?, category: r.get(4)?, pos: r.get(5)?,
        merged: r.get::<_, i64>(6)? != 0, hold: r.get(7)?,
    }))?.collect::<rusqlite::Result<_>>()?;
    Ok(b)
}

/// The batches, of the project `project_id` or of every project, the newest first.
pub fn list(db: &Db, project_id: Option<&str>) -> Result<Vec<Batch>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT id FROM batches WHERE ?1 IS NULL OR project_id = ?1 ORDER BY created_at DESC, id")?;
        let ids: Vec<String> = st.query_map([project_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        ids.iter().map(|id| get_in(c, id)).collect()
    })
}

/// The batch a name or id refers to, in the project `project_id` when given: its id, its name (any case) or its feature branch.
pub fn find(db: &Db, project_id: Option<&str>, r: &str) -> Result<Batch> {
    let r = r.trim();
    let id: Option<String> = db.read(|c| Ok(c.query_row(
        "SELECT id FROM batches WHERE (?1 IS NULL OR project_id = ?1) AND (id = ?2 OR lower(name) = lower(?2) OR branch = ?2)
         ORDER BY created_at DESC LIMIT 1", rusqlite::params![project_id, r], |r| r.get(0)).optional()?))?;
    get(db, &id.ok_or_else(|| Error::NotFound(format!("batch {r}")))?)
}

/// The card's batch and what the card is to it; None for a card in no batch (the usual case).
pub fn of_task(db: &Db, task_id: &str) -> Result<Option<(Batch, Role)>> {
    db.read(|c| of_task_in(c, task_id))
}

pub(crate) fn of_task_in(c: &Connection, task_id: &str) -> Result<Option<(Batch, Role)>> {
    let found: Option<(String, Role)> = c.query_row(
        "SELECT batch_id, 'card' FROM batch_cards WHERE task_id = ?1
         UNION ALL SELECT id, 'qa' FROM batches WHERE qa_task_id = ?1 LIMIT 1",
        [task_id], |r| Ok((r.get(0)?, if r.get::<_, String>(1)? == "qa" { Role::Qa } else { Role::Card }))).optional()?;
    match found {
        Some((id, role)) => Ok(Some((get_in(c, &id)?, role))),
        None => Ok(None),
    }
}

/// The card is one of a batch's cards (not its QA card).
pub(crate) fn is_card_in(c: &Connection, task_id: &str) -> Result<bool> {
    Ok(c.query_row("SELECT count(*) FROM batch_cards WHERE task_id = ?1", [task_id], |r| r.get::<_, i64>(0))? > 0)
}

/// The batch whose QA card the card is: its id and name.
pub(crate) fn qa_of_in(c: &Connection, task_id: &str) -> Result<Option<(String, String)>> {
    Ok(c.query_row("SELECT id, name FROM batches WHERE qa_task_id = ?1", [task_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

/// Adds the card `task_id` to the batch `batch_id`, as `actor`, at its end: it builds on the batch's last card, and the batch's
/// QA card, once there is one, builds on it too (so QA waits for it). Refused, and nothing changes, for a batch merged into
/// main already, a batch of `MAX_CARDS`, and a card `card_refusal` refuses.
pub fn add(db: &Db, actor: &str, batch_id: &str, task_id: &str) -> Result<()> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let b = get_in(c, batch_id)?;
        if b.merged_at.is_some() {
            return Err(Error::Invalid(format!("The batch {} is merged into main already: make a new batch. Nothing changed.", b.name)));
        }
        if let Some(why) = card_refusal(c, &b.project_id, task_id)? {
            return Err(Error::Invalid(format!("{why}. Nothing changed.")));
        }
        if b.cards.len() >= MAX_CARDS {
            return Err(Error::Invalid(format!("The batch {} has {MAX_CARDS} cards, the most a batch has. Nothing changed.", b.name)));
        }
        let pos = b.cards.last().map_or(1, |l| l.pos + 1);
        c.execute("INSERT INTO batch_cards(task_id, batch_id, pos, created_at) VALUES (?1, ?2, ?3, ?4)",
                  rusqlite::params![task_id, batch_id, pos, ids::now_ms()])?;
        if let Some(last) = b.cards.last() {
            build_on(w, task_id, &last.id)?;
        }
        if let Some(qa) = &b.qa_task_id {
            build_on(w, qa, task_id)?;
        }
        note_in(w, task_id, &format!("put it in the batch {} as card {} of {}, on {}", b.name, b.cards.len() + 1, b.cards.len() + 1, b.branch))
    })
}

/// Takes the card `task_id` out of its batch, as `actor`: the card after it builds on the card before it instead, and the
/// batch's QA card no longer waits for it. Refused, and nothing changes, for a card in no batch, a card merged into the
/// feature branch already (its code is in the batch) and a batch merged into main.
pub fn remove(db: &Db, actor: &str, task_id: &str) -> Result<()> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let identifier: String = c.query_row("SELECT identifier FROM tasks WHERE id = ?1", [task_id], |r| r.get(0)).optional()?
            .ok_or_else(|| Error::NotFound(format!("task {task_id}")))?;
        let Some((b, Role::Card)) = of_task_in(c, task_id)? else {
            return Err(Error::Invalid(format!("{identifier} is in no batch. Nothing changed.")));
        };
        if b.merged_at.is_some() {
            return Err(Error::Invalid(format!("The batch {} is merged into main already. Nothing changed.", b.name)));
        }
        let Some(i) = b.cards.iter().position(|x| x.id == task_id) else { return Err(Error::NotFound(format!("task {task_id}"))) };
        if b.cards[i].merged {
            return Err(Error::Invalid(format!("{identifier} is merged into {} already: its code is in the batch, so it stays in it. Nothing \
                                               changed.", b.branch)));
        }
        let before = i.checked_sub(1).map(|j| b.cards[j].id.clone());
        let after = b.cards.get(i + 1).map(|x| x.id.clone());
        if let Some(prev) = &before {
            unbuild_on(w, task_id, prev)?;
        }
        if let Some(next) = &after {
            unbuild_on(w, next, task_id)?;
            if let Some(prev) = &before {
                build_on(w, next, prev)?;
            }
        }
        if let Some(qa) = &b.qa_task_id {
            unbuild_on(w, qa, task_id)?;
        }
        c.execute("DELETE FROM batch_cards WHERE task_id = ?1", [task_id])?;
        note_in(w, task_id, &format!("took it out of the batch {}", b.name))
    })
}

/// In an open write: the card `task_id` of a batch is merged into its feature branch (its pull request there was merged).
/// Returns whether that is new.
pub(crate) fn merged_in(w: &Writer, task_id: &str) -> Result<bool> {
    Ok(w.conn().execute("UPDATE batch_cards SET merged_at = ?2 WHERE task_id = ?1 AND merged_at IS NULL", rusqlite::params![task_id, ids::now_ms()])? > 0)
}

/// The card `task_id` of a batch is merged into its feature branch: Hersir merged its pull request there (the app's
/// `batches::merge_card`), or the PR check saw it merged (`pulls::merged`). Returns whether that is new.
pub fn mark_merged(db: &Db, task_id: &str) -> Result<bool> {
    db.write(None, |w| merged_in(w, task_id))
}

/// Whether the card `task_id` of a batch is merged into the batch's feature branch now.
pub fn is_merged(db: &Db, task_id: &str) -> Result<bool> {
    db.read(|c| Ok(c.query_row("SELECT count(*) FROM batch_cards WHERE task_id = ?1 AND merged_at IS NOT NULL", [task_id], |r| r.get::<_, i64>(0))? > 0))
}

/// Serializes `make_qa_card`, beside the write's own lock: its checks and its card are one write anyway.
static MAKING_QA: Mutex<()> = Mutex::new(());

/// Once every card of the batch `batch_id` is merged into its feature branch, makes its QA card, once: "Batch: <name>" in the
/// first Testing column of the project's board, on the feature branch, with every card's acceptance criteria under its own
/// heading, building on every card (so it waits while QA sent some back), as `actor` (the batch's maker), owned by `owner`
/// (the person who reviews its pull request into main). In one write with its branch and the batch's link to it, so no run
/// starts on it before. Returns its id when it made it; None when it isn't due (a card not merged yet, a QA card there
/// already, the batch merged into main) or the board has no Testing column.
pub fn make_qa_card(db: &Db, batch_id: &str, actor: &str, owner: Option<&str>) -> Result<Option<String>> {
    let _one = MAKING_QA.lock().unwrap_or_else(|e| e.into_inner());
    db.write(Some(actor), |w| {
        let c = w.conn();
        let b = get_in(c, batch_id)?;
        if b.qa_task_id.is_some() || b.merged_at.is_some() || !b.all_merged() {
            return Ok(None);
        }
        let team: Option<String> = c.query_row("SELECT coalesce(p.team_id, (SELECT id FROM teams ORDER BY created_at LIMIT 1)) FROM projects p WHERE p.id = ?1",
                                               [&b.project_id], |r| r.get(0)).optional()?.flatten();
        let Some(team) = team else { return Ok(None) };
        let Some((testing, _)) = columns::first_of(c, &team, "testing")? else { return Ok(None) };
        let mut acceptance = String::new();
        let mut st = c.prepare("SELECT t.identifier, t.title, coalesce(t.acceptance_md, '') FROM batch_cards bc JOIN tasks t ON t.id = bc.task_id
                                WHERE bc.batch_id = ?1 ORDER BY bc.pos")?;
        let rows: Vec<(String, String, String)> = st.query_map([batch_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, title, criteria) in &rows {
            let criteria = criteria.trim();
            acceptance.push_str(&format!("### {id}: {}\n\n{}\n\n", title.trim(),
                                         if criteria.is_empty() { "No acceptance criteria were written; use the card's description." } else { criteria }));
        }
        acceptance.push_str("### The batch\n\n- [ ] Main is merged into the feature branch, and the tests of everything the batch touched and the build pass.\n\
                             - [ ] One pull request goes from the feature branch into main.\n");
        let cards = crate::util::and_list(&b.identifiers());
        let description = format!(
            "QA for the batch {name}: {cards}, merged in this order into its feature branch `{branch}`, each without a QA round of its own. \
             This card works on that branch.\n\n\
             Merge the project's main branch into the feature branch, run the tests of everything the batch touched and the build, and check \
             every card's acceptance criteria below. When it passes, Hersir opens one pull request from `{branch}` into main. When something \
             fails, name the card each issue comes from: Hersir sends those cards back to their builders, and this card waits here until they \
             are merged into `{branch}` again.",
            name = b.name, branch = b.branch);
        let input = TaskInput {
            project_id: b.project_id.clone(), title: format!("{QA_TITLE}{}", b.name), description_md: description,
            acceptance_md: Some(acceptance.trim_end().to_string()), state_id: Some(testing), testing: Some(true), ..Default::default()
        };
        let title = tasks::check_title(&input.title).or_else(|_| tasks::check_title(&format!("{QA_TITLE}{}", b.branch)))?;
        let on: Vec<String> = b.cards.iter().map(|x| x.id.clone()).collect();
        let id = tasks::create_in(w, actor, &title, &input, None, &on, None)?;
        c.execute("UPDATE tasks SET branch = ?2, owner_person_id = coalesce(?3, owner_person_id) WHERE id = ?1", rusqlite::params![id, b.branch, owner])?;
        c.execute("UPDATE batches SET qa_task_id = ?2, updated_at = ?3 WHERE id = ?1", rusqlite::params![batch_id, id, ids::now_ms()])?;
        note_in(w, &id, &format!("made it to test the batch {} ({cards}) on {}", b.name, b.branch))?;
        Ok(Some(id))
    })
}

/// What `qa_failed` did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QaFailed {
    /// The batch's name.
    pub batch: String,
    /// The cards QA named, sent back to their builders: identifiers, in the batch's order.
    pub sent_back: Vec<String>,
}

/// Whether `text` names the card `identifier` (like HT-12, any case, not HT-120).
fn names_card(text: &str, identifier: &str) -> bool {
    let (t, id) = (text.to_uppercase(), identifier.to_uppercase());
    t.match_indices(&id).any(|(i, _)| {
        let before = t[..i].chars().next_back();
        let after = t[i + id.len()..].chars().next();
        before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_ascii_digit())
    })
}

/// The batch's QA card `qa_task_id` failed (QA's run `run_id`, as the QA agent `actor`, with its `issues` and `summary`): each
/// card of the batch that an issue names (else the summary) goes back to its builder: it is no longer merged into the feature
/// branch, it moves to the board's first In progress column, assigned to the agent that built it, with QA's issues about it as
/// QA's comment, and counts a QA bounce (three hold it, as for any card). The QA card stays in Testing and waits for them
/// (it builds on every card). When QA named none of the batch's cards, the QA card goes on hold needs_decision to say so.
/// Returns what it did; None when the card is no batch's QA card.
pub fn qa_failed(db: &Db, actor: &str, qa_task_id: &str, run_id: Option<&str>, issues: &[String], summary: &str) -> Result<Option<QaFailed>> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let Some((batch_id, name)) = qa_of_in(c, qa_task_id)? else { return Ok(None) };
        let b = get_in(c, &batch_id)?;
        let mut named: Vec<(&BatchCard, Vec<&String>)> = b.cards.iter()
            .map(|card| (card, issues.iter().filter(|i| names_card(i, &card.identifier)).collect::<Vec<_>>()))
            .filter(|(_, about)| !about.is_empty()).collect();
        let summary_list = vec![summary.to_string()];
        if named.is_empty() {
            named = b.cards.iter().filter(|card| names_card(summary, &card.identifier)).map(|card| (card, summary_list.iter().collect())).collect();
        }
        let mut out = QaFailed { batch: name.clone(), sent_back: vec![] };
        if named.is_empty() {
            crate::workflow::set_hold(w, qa_task_id, "needs_decision",
                                      &format!("QA failed the batch {name} without naming which of its cards ({}) each issue comes from: say \
                                                which, so Hersir can send them back to their builders", crate::util::and_list(&b.identifiers())))?;
            return Ok(Some(out));
        }
        let team: Option<String> = c.query_row("SELECT s.team_id FROM tasks t JOIN workflow_states s ON s.id = t.state_id WHERE t.id = ?1",
                                               [qa_task_id], |r| r.get(0)).optional()?;
        let back = match team {
            Some(team) => columns::first_of(c, &team, "in_progress")?,
            None => None,
        };
        let qa_card: String = c.query_row("SELECT identifier FROM tasks WHERE id = ?1", [qa_task_id], |r| r.get(0))?;
        for (card, about) in named {
            c.execute("UPDATE batch_cards SET merged_at = NULL WHERE task_id = ?1", [&card.id])?;
            if let Some((sid, _)) = &back {
                tasks::move_in(w, actor, &card.id, sid, None)?;
            }
            let bounces: i64 = c.query_row("SELECT bounce_count + 1 FROM tasks WHERE id = ?1", [&card.id], |r| r.get(0))?;
            c.execute("UPDATE tasks SET bounce_count = ?2, assignee_actor_id = coalesce(implementer_actor_id, assignee_actor_id), version = version + 1,
                       updated_at = ?3 WHERE id = ?1", rusqlite::params![card.id, bounces, ids::now_ms()])?;
            w.update("tasks", &card.id, json!({"bounceCount": bounces}))?;
            if bounces >= crate::workflow::MAX_BOUNCES {
                crate::workflow::set_hold(w, &card.id, "needs_decision", &format!("{} QA bounces", crate::workflow::MAX_BOUNCES))?;
            }
            let mut body = format!("QA failed the batch {name} ({qa_card}) on this card. Fix it on your branch, from the feature branch `{}` as \
                                    it is now, and Hersir merges it there again:\n\n", b.branch);
            for (i, issue) in about.iter().enumerate() {
                body.push_str(&format!("{}. {}\n", i + 1, issue.trim()));
            }
            comments::add_in(w, actor, &card.id, body.trim_end(), run_id)?;
            out.sent_back.push(card.identifier.clone());
        }
        Ok(Some(out))
    })
}

/// In an open write: the batch's pull request into main was merged, and its QA card `qa_task_id` moved on: every card of the
/// batch that isn't in Deploy, Done or Cancelled moves on with it (as after its own merge: `workflow::merge_target`), as `by`,
/// and the batch is merged. Nothing for a card that is no batch's QA card. Returns the cards it moved.
pub(crate) fn moved_with_batch(w: &Writer, by: &str, qa_task_id: &str) -> Result<Vec<String>> {
    let c = w.conn();
    let Some((batch_id, name)) = qa_of_in(c, qa_task_id)? else { return Ok(vec![]) };
    let b = get_in(c, &batch_id)?;
    let mut moved = vec![];
    for card in &b.cards {
        if let Some((to, _)) = crate::workflow::merge_target(c, &card.id)? {
            tasks::move_in(w, by, &card.id, &to, None)?;
            note_in(w, &card.id, &format!("moved it on with the batch {name}: its pull request into main was merged"))?;
            moved.push(card.identifier.clone());
        }
    }
    c.execute("UPDATE batches SET merged_at = coalesce(merged_at, ?2), updated_at = ?2 WHERE id = ?1", rusqlite::params![batch_id, ids::now_ms()])?;
    Ok(moved)
}
