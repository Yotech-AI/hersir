//! HT-140: Take and claims (research 3.3, 3.8, 5.3 and phase 3's "rules that keep five Hersirs from acting on one card"; the
//! contract with HC-d). No network: the app calls Hersir Cloud (`gizai_cloud_client::workspaces`: `POST`, `PUT` and `DELETE
//! /workspaces/{ws}/claims`) and keeps here what it learned.
//!
//! - **What this computer knows of a shared card's claim** (`Held`, by task id) is kept in the settings (`KEY`), never
//!   shared and never sent: taken here (`yours`, with the run its claim names), another computer's (learned from a `409
//!   claimed` or from Hersir Cloud's list of the workspace's claims, until its lease ends), or let go here (`released`).
//! - **Another computer's claims** (HT-170, `keep_listed`): the app reads `GET /workspaces/{ws}/claims` at start, after a
//!   reconnect, after each `claim.changed` and every 5 minutes; each listed claim of a card here that isn't this computer's
//!   is kept with its member, computer name and lease, and one no longer listed is forgotten. What this computer took
//!   stays its own while its lease runs or a run's claim names it; a card let go here that nobody holds stays let go.
//! - **Whose a shared card is here** (`mine`, `mine_sql`): a card of a shared project is this computer's to act on when it
//!   took it, or when it was made here for you (by you, your Chief, your Coordinator or your agents, and not assigned to
//!   another member) and no claim of another computer, or a release here, says otherwise. A card another member made, or
//!   assigned to you from elsewhere, waits for your Take. A card of a project that isn't shared is always yours.
//! - **The rules** this decides: the queue starts only such cards (`workflow::waiting_for`), the board check and the
//!   heartbeat see only them (`board::check`), and the Chief's board check and a Coordinator act only on them (the app's
//!   tools); they read the rest. Each run of a shared card still claims it on Hersir Cloud first (the app's `claims`).
use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::{Result, ids};

/// The settings key of what this computer knows of shared cards' claims (`Held`, by task id).
pub const KEY: &str = "cloud_claims";

/// HC-d's lease: a claim runs out 30 minutes after it was taken or last renewed.
pub const LEASE_MS: i64 = 30 * 60 * 1000;

/// What this computer knows of a shared card's claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub task_id: String,
    pub workspace_id: String,
    /// The member who holds it (yours: your member id there).
    pub member_id: String,
    /// The computer that holds it, by its name.
    pub device_name: String,
    /// When its lease ends, as Hersir Cloud last said (Unix ms).
    pub expires_at: i64,
    /// Taken on this computer: its agents may run the card; each run claims it on Hersir Cloud again.
    pub yours: bool,
    /// Yours: the run this computer's claim names, until its release went through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// Let go here (releaseCard, or the card assigned to another member here): this computer's agents leave it, also
    /// when it was made here, until it is taken again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub released: bool,
}

/// A card of a shared project: its workspace and project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedCard {
    pub task_id: String,
    pub identifier: String,
    pub project_id: String,
    pub workspace_id: String,
}

/// Everything known here, by task id.
pub fn all(db: &Db) -> Result<BTreeMap<String, Held>> {
    Ok(crate::settings::get(db, KEY)?.unwrap_or_default())
}

/// What is known here of the card's claim.
pub fn of(db: &Db, task_id: &str) -> Result<Option<Held>> {
    Ok(all(db)?.remove(task_id))
}

/// Keeps `held` for its card, in place of what was known.
pub fn put(db: &Db, held: Held) -> Result<()> {
    edit(db, |m| {
        m.insert(held.task_id.clone(), held);
    })
}

/// Forgets what was known of the card's claim.
pub fn forget(db: &Db, task_id: &str) -> Result<()> {
    edit(db, |m| {
        m.remove(task_id);
    })
}

/// Changes what is known, in one write.
pub fn edit(db: &Db, f: impl FnOnce(&mut BTreeMap<String, Held>)) -> Result<()> {
    db.write(None, |w| {
        let mut m: BTreeMap<String, Held> = crate::settings::get_in(w.conn(), KEY)?.unwrap_or_default();
        let before = m.clone();
        f(&mut m);
        if m != before {
            crate::settings::set_in(w, KEY, &m)?;
        }
        Ok(())
    })
}

/// Whether this computer took the card.
pub fn taken_here(db: &Db, task_id: &str) -> Result<bool> {
    Ok(of(db, task_id)?.is_some_and(|h| h.yours))
}

/// The card's workspace and project, when it is a card of a shared project here (from this computer or a copy).
pub fn shared_card(db: &Db, task_id: &str) -> Result<Option<SharedCard>> {
    db.read(|c| shared_card_in(c, task_id))
}

pub(crate) fn shared_card_in(c: &Connection, task_id: &str) -> Result<Option<SharedCard>> {
    Ok(c.query_row(
        "SELECT t.id, t.identifier, cp.project_id, cp.workspace_id FROM tasks t JOIN cloud_projects cp ON cp.project_id = t.project_id
         WHERE t.id = ?1 OR t.identifier = ?1 LIMIT 1",
        [task_id], |r| Ok(SharedCard { task_id: r.get(0)?, identifier: r.get(1)?, project_id: r.get(2)?, workspace_id: r.get(3)? }),
    ).optional()?)
}

/// The SQL for "the card `t` is this computer's to act on" at `now` (both SQL expressions; see the module's text): not in a
/// shared project; or taken here; or made here for you, with no other computer's live claim and no release here known.
pub fn mine_sql(t: &str, now: &str) -> String {
    format!(
        "(NOT EXISTS (SELECT 1 FROM cloud_projects cpm WHERE cpm.project_id = {t}.project_id)
          OR EXISTS (SELECT 1 FROM settings csy, json_each(csy.value_json) cjy WHERE csy.key = '{KEY}' AND csy.org_id = ''
                     AND cjy.key = {t}.id AND json_extract(cjy.value, '$.yours') = 1)
          OR ({t}.created_by IS NOT NULL
              AND NOT EXISTS (SELECT 1 FROM cloud_members cmc WHERE cmc.actor_id = {t}.created_by)
              AND NOT EXISTS (SELECT 1 FROM cloud_members cma WHERE cma.actor_id = {t}.assignee_actor_id AND cma.is_you = 0)
              AND NOT EXISTS (SELECT 1 FROM settings cso, json_each(cso.value_json) cjo WHERE cso.key = '{KEY}' AND cso.org_id = ''
                              AND cjo.key = {t}.id AND json_extract(cjo.value, '$.yours') = 0
                              AND (json_extract(cjo.value, '$.released') = 1 OR json_extract(cjo.value, '$.expires_at') > {now}))))"
    )
}

/// Whether the card is this computer's to act on now (`mine_sql`); a card that isn't there is not.
pub fn mine(db: &Db, task_id: &str) -> Result<bool> {
    db.read(|c| mine_in(c, task_id))
}

pub(crate) fn mine_in(c: &Connection, task_id: &str) -> Result<bool> {
    Ok(c.query_row(&format!("SELECT {} FROM tasks t WHERE t.id = ?1", mine_sql("t", "?2")),
                   rusqlite::params![task_id, ids::now_ms()], |r| r.get::<_, bool>(0)).optional()?.unwrap_or(false))
}

/// The cards this computer took, or holds a claim of a run on, with what is known of each.
pub fn yours(db: &Db) -> Result<Vec<Held>> {
    Ok(all(db)?.into_values().filter(|h| h.yours).collect())
}

/// HT-170: a live claim of a workspace as Hersir Cloud lists it (`GET /workspaces/{ws}/claims`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub task_id: String,
    pub member_id: String,
    pub device_name: String,
    pub expires_at: i64,
}

/// The cards of the projects shared with the workspace `ws` here.
pub fn cards_in(db: &Db, ws: &str) -> Result<Vec<String>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT t.id FROM tasks t JOIN cloud_projects cp ON cp.project_id = t.project_id WHERE cp.workspace_id = ?1")?;
        Ok(st.query_map([ws], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// HT-170: keeps Hersir Cloud's list of the workspace `ws`'s live claims (`listed`) for its cards here (`only`: just these
/// cards, as a `claim.changed` names them). A listed claim that isn't this computer's (`you`: your member id there, and
/// `here`: this computer's name) is kept as another computer's, in place of what was known or let go here; another
/// computer's claim that isn't listed is forgotten. A card this computer took stays its own while its lease runs or a run's
/// claim names it (its renewal and its runs decide); once its lease ended here (a run's claim released, or a Take never
/// run), another computer's listed claim replaces it. A card let go here that nobody holds stays let go. The cards whose
/// holder came, went or changed; a lease that only moved is kept without one.
pub fn keep_listed(db: &Db, ws: &str, you: Option<&str>, here: &str, listed: &[Listed], only: Option<&[String]>) -> Result<Vec<String>> {
    let cards = cards_in(db, ws)?;
    let now = ids::now_ms();
    let in_scope = |id: &str| cards.iter().any(|c| c == id) && only.is_none_or(|o| o.iter().any(|x| x == id));
    let theirs: BTreeMap<&str, &Listed> = listed.iter()
        .filter(|c| in_scope(&c.task_id) && c.expires_at > now)
        .filter(|c| !(you == Some(c.member_id.as_str()) && c.device_name.trim().eq_ignore_ascii_case(here.trim())))
        .map(|c| (c.task_id.as_str(), c))
        .collect();
    let mut moved: Vec<String> = Vec::new();
    edit(db, |m| {
        m.retain(|id, h| {
            let keep = h.yours || h.released || h.workspace_id != ws || !in_scope(id) || theirs.contains_key(id.as_str());
            if !keep {
                moved.push(id.clone());
            }
            keep
        });
        for (id, c) in &theirs {
            match m.get_mut(*id) {
                // taken here: its runs and its renewal decide while its lease runs or a run's claim names it
                Some(h) if h.yours && (h.run_id.is_some() || h.expires_at > now) => continue,
                Some(h) if !h.released && h.member_id == c.member_id && h.device_name == c.device_name => {
                    // the same holder: its lease moved; one known here as ended shows again
                    if h.expires_at <= now {
                        moved.push(id.to_string());
                    }
                    h.expires_at = c.expires_at;
                    continue;
                }
                _ => {}
            }
            m.insert(id.to_string(), Held {
                task_id: id.to_string(),
                workspace_id: ws.to_string(),
                member_id: c.member_id.clone(),
                device_name: c.device_name.clone(),
                expires_at: c.expires_at,
                yours: false,
                run_id: None,
                released: false,
            });
            moved.push(id.to_string());
        }
    })?;
    Ok(moved)
}

/// Forgets what is known of cards no longer in a shared project here, or gone (a copy wiped, a project no longer shared),
/// and of other computers' claims whose lease ended. How many went.
pub fn tidy(db: &Db) -> Result<usize> {
    let shared: Vec<String> = db.read(|c| {
        let mut st = c.prepare("SELECT t.id FROM tasks t JOIN cloud_projects cp ON cp.project_id = t.project_id")?;
        Ok(st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })?;
    let now = ids::now_ms();
    let mut gone = 0;
    edit(db, |m| {
        let before = m.len();
        m.retain(|id, h| shared.contains(id) && (h.yours || h.released || h.expires_at > now));
        gone = before - m.len();
    })?;
    Ok(gone)
}
