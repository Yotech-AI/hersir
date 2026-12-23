//! HT-139: a shared project on a member's computer (research 3.1, 3.3, 3.4, 5.2 and phase 3; the contract with HC-d).
//! No network: the app fetches with `gizai_cloud_client::workspaces` and hands the answers here.
//!
//! - **Open on this computer** (`open_copy`): Hersir Cloud's rows of the project (`GET …/projects/{id}/rows`) become a
//!   copy here (`cloud_projects` mode `copy`), with the member's own folder and which of their agents work its columns.
//!   Refused while a project of this computer has the same key (risk 7: `key_taken`'s sentence; the window offers
//!   **Rename mine**).
//! - **Applying** (`apply_changes`, `reload`): Hersir Cloud's changes after a seq (`GET …/changes`) and its rows (a copy
//!   away too long, `410 too_old`; **Load again** after the daily check) are written with capture off, so they never go
//!   back up. A field with a change of this computer still waiting keeps this computer's value: it goes up next and comes
//!   back. A card's `version` is Hersir Cloud's: what its rows say, and one more with each change of it in the feed (HT-186),
//!   so a change of its texts says what it was based on (`base_version`, `cloud_share::set_bases`). The rows of a project are
//!   as of the seq they were read at (`set_loaded`): the feed's changes before it are in them already, and are passed over.
//!   A row a shared row reaches backwards (a label, a client) waits until a row of an open project points
//!   at it. A reference to an actor this computer doesn't know (another computer's agent) gets a stand-in actor, so the
//!   row holds.
//! - **A project shared or stopped** (HT-186): the feed's own entries, `shared_projects`. `Applied::shares` names the
//!   projects here one was about, for the app: one stopped goes (`drop_copy`; the computer it lives on keeps it, no longer
//!   shared), one shared again is loaded again.
//! - **A card's assignee** (HT-186): Hersir Cloud takes only an active member. An agent of this computer goes up as nobody
//!   (`assignee_up`), and nobody coming down leaves this computer's agent on the card (`keep_agent`).
//! - **Labels** (HT-169): labels are unique by name on a computer (ignoring case), and every Hersir has its own
//!   `backend`, `bug`, `frontend` and `qa`. A shared label with the name of a live label here *is* that label here
//!   (merged, `put_label`): the cards' labels point at it, and its id maps to the shared one per workspace in the settings
//!   (`cloud_label_map`, no table of its own). The workspace's changes never change this computer's label, which its own
//!   projects use too: a colour isn't taken, only kept in the map; a new name moves the copies' cards to the label with
//!   that name (this computer's, or the shared label's own row, with the workspace's colour); a removal takes it from the
//!   copies' cards. Going up (`to_shared`), a
//!   card's label goes by the shared id, and a change of this computer's own merged label stays here. Two workspaces with
//!   the same name each map to the one label here.
//! - **Members are actors** (`set_members`, `members`): each member of a workspace is a person actor with
//!   `id = member_id` on every copy; `is_you` marks your own, and `you_ids` is you here and your member actors. A change
//!   going up names your member actor where this computer named you (`to_members`), here too, so a card's assignee is the
//!   same id on every copy.
//! - **The server's answers** (`took`, `roll_back`): a card made in a shared project, on any computer, is `KEY-?`
//!   (`KEY-?2` … while more wait) until Hersir Cloud gives its number; a server's number a card here had already moves
//!   that card aside, and the project's next number here goes past it (`tasks::make_room_for_number`); a refused change
//!   goes back to the server's row (the refusal's `row`, else the project's rows) and stays in the
//!   outbox with its line (`refusal_line`).
//! - **A removal** (`wipe_copies`): the workspace's copies, its members and its outbox go from this computer.
//! - **The daily check** (`check`): a copy's rows against the server's, row by row (the count, and each row's fields, as
//!   the contract's rows carry no version); rows with a change waiting are left out.
//! - **The audit heads** (`keep_heads`): the signed daily heads of the audit log, kept for owners and admins.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::cloud_share::{in_project, q, without_capture};
use crate::db::{Db, Writer};
use crate::sharing::{ProjectPath, SharedTable, SharingSchema};
use crate::{Error, Result, ids};

/// The order a project's rows are written in, so each row's references are there before it; a shared table not named
/// here comes last.
const ORDER: &[&str] = &[
    "clients", "workflow_states", "projects", "repos", "labels", "tasks", "comments", "task_labels", "task_builds_on", "batches",
    "batch_cards", "run_summaries",
];

/// HT-186: the settings key of the feed's place each shared project's rows were read (or shared) at (`set_loaded`).
const LOADED_KEY: &str = "cloud_loaded_at";

/// The settings key of when each shared project was last checked against Hersir Cloud's copy (`checked_at`).
const CHECKED_KEY: &str = "cloud_copy_checked_at";

/// How often a copy is checked against the server's.
pub const CHECK_EVERY_MS: i64 = 24 * 60 * 60 * 1000;

/// A change of a workspace's feed, as `GET /workspaces/{ws}/changes` gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Incoming {
    pub seq: i64,
    pub id: String,
    pub member_id: String,
    pub agent: Option<String>,
    pub tbl: String,
    pub row_id: String,
    pub op: String,
    pub cols: Option<Value>,
}

/// What applying changed: how many changes were written, skipped (not in a project open here, or they didn't hold), and
/// the tables written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    pub applied: usize,
    pub skipped: usize,
    pub tables: BTreeSet<String>,
    /// HT-186: the projects here that were stopped (false) or shared again (true) since their rows were read.
    pub shares: BTreeMap<String, bool>,
}

/// A member of a workspace open here (`Member` in the window).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub member_id: String,
    pub actor_id: String,
    pub name: String,
    pub role: String,
    pub is_you: bool,
}

/// A member as Hersir Cloud lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemberIn {
    pub member_id: String,
    pub name: String,
    pub email: String,
    pub role: String,
}

/// What opening a shared project here takes besides its rows: the member's folder with their clone of its repository,
/// and which of their agents work which of its columns (column id → agent ids, in order). HT-171: `auto`, the columns
/// whose agents start its cards by themselves here (Starts cards by itself, a column's Auto): this computer's own, as a
/// column's `auto` isn't shared.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenCopy {
    pub folder: String,
    pub columns: BTreeMap<String, Vec<String>>,
    pub auto: Vec<String>,
}

/// The daily check's finding for one project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drift {
    /// Rows here and on the server, those with a change waiting left out.
    pub here: usize,
    pub server: usize,
    /// The rows that differ, as `tbl row_id` (at most 20).
    pub rows: Vec<String>,
}

impl Drift {
    pub fn differs(&self) -> bool {
        self.here != self.server || !self.rows.is_empty()
    }
}

/// What to do after a refusal (`roll_back`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollBack {
    /// Done: the row is as the server has it, or nothing was to be done.
    Done,
    /// The refusal came without the row: the project's rows are needed (`roll_back_from_rows`).
    NeedRows { project_id: String },
}

// ---- small helpers ----

fn schema() -> Result<SharingSchema> {
    SharingSchema::load()
}

/// The shared tables in the order rows are written (`ORDER`, then the others).
fn ordered(schema: &SharingSchema) -> Vec<(&str, &SharedTable)> {
    let mut out: Vec<(&str, &SharedTable)> = ORDER.iter().filter_map(|t| schema.shared.get_key_value(*t).map(|(k, v)| (k.as_str(), v))).collect();
    for (k, v) in &schema.shared {
        if !ORDER.contains(&k.as_str()) {
            out.push((k.as_str(), v));
        }
    }
    out
}

/// A local table's columns: (name, type, not null, has a default).
fn columns_of(c: &Connection, table: &str) -> Result<Vec<(String, String, bool, bool)>> {
    let mut st = c.prepare("SELECT name, upper(type), \"notnull\", dflt_value IS NOT NULL FROM pragma_table_info(?1)")?;
    Ok(st.query_map([table], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, r.get::<_, i64>(3)? != 0)))?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

fn has_column(cols: &[(String, String, bool, bool)], name: &str) -> bool {
    cols.iter().any(|c| c.0 == name)
}

/// The columns of `table` that point at actors.
fn actor_columns(c: &Connection, table: &str) -> Result<Vec<String>> {
    let mut st = c.prepare("SELECT \"from\" FROM pragma_foreign_key_list(?1) WHERE \"table\" = 'actors'")?;
    Ok(st.query_map([table], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn sql_of(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None => Sql::Real(n.as_f64().unwrap_or_default()),
        },
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

fn text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// A row's key values from its row id (`task_id,label_id` → two values).
fn key_values(t: &SharedTable, row_id: &str) -> Vec<String> {
    let keys = t.key_columns();
    if keys.len() == 1 {
        return vec![row_id.to_string()];
    }
    row_id.split(',').map(str::to_string).collect()
}

/// `"a" = ?1 AND "b" = ?2`, for a row's key, its parameters from `first`.
fn key_where(t: &SharedTable, first: usize) -> String {
    t.key_columns().iter().enumerate().map(|(i, k)| format!("{} = ?{}", q(k), i + first)).collect::<Vec<_>>().join(" AND ")
}

fn row_exists(c: &Connection, table: &str, t: &SharedTable, keys: &[String]) -> Result<bool> {
    let sql = format!("SELECT count(*) > 0 FROM {} WHERE {}", q(table), key_where(t, 1));
    Ok(c.query_row(&sql, params_from_iter(keys.iter()), |r| r.get(0))?)
}

/// A row's id from its body, by the table's key.
fn row_id_of(t: &SharedTable, body: &Map<String, Value>) -> Option<String> {
    let parts: Option<Vec<String>> = t.key_columns().iter().map(|k| text(body.get(*k))).collect();
    parts.map(|p| p.join(","))
}

/// The local person who is you on this computer: the seed's, the oldest person that isn't a member actor.
fn local_you(c: &Connection) -> Result<Option<String>> {
    Ok(c.query_row(
        "SELECT id FROM actors WHERE kind = 'person' AND id NOT IN (SELECT actor_id FROM cloud_members) ORDER BY created_at LIMIT 1",
        [], |r| r.get(0)).optional()?)
}

/// A shared project open here: its id, its team, and the feed's place its rows are as of (0: not known).
struct OpenProject {
    id: String,
    team: Option<String>,
    loaded: i64,
}

/// The workspace's open projects here.
fn ws_projects(c: &Connection, ws: &str) -> Result<Vec<OpenProject>> {
    let loaded = loaded_at(c)?;
    let mut st = c.prepare("SELECT cp.project_id, p.team_id FROM cloud_projects cp LEFT JOIN projects p ON p.id = cp.project_id WHERE cp.workspace_id = ?1")?;
    let rows = st.query_map([ws], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(|(id, team)| OpenProject { loaded: loaded.get(&id).copied().unwrap_or(0), id, team }).collect())
}

fn loaded_at(c: &Connection) -> Result<BTreeMap<String, i64>> {
    Ok(crate::settings::get_in(c, LOADED_KEY)?.unwrap_or_default())
}

/// HT-186: the project's rows here are as of `seq` in its workspace's feed: read there, or shared there. `again`: also when
/// a place was kept already. Projects no longer shared leave the list.
pub(crate) fn set_loaded(c: &Connection, project_id: &str, seq: i64, again: bool) -> Result<()> {
    let mut map = loaded_at(c)?;
    if !again && map.contains_key(project_id) {
        return Ok(());
    }
    let shared: BTreeSet<String> = {
        let mut st = c.prepare("SELECT project_id FROM cloud_projects")?;
        st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    map.retain(|k, _| shared.contains(k));
    map.insert(project_id.to_string(), seq);
    crate::settings::set_conn(c, LOADED_KEY, &map)
}

// ---- a card's assignee (HT-186) ----

/// A shared card's assignee as Hersir Cloud takes it: an active member of the workspace. An agent of this computer (or
/// anyone else it knows) goes up as nobody.
pub(crate) fn assignee_up(c: &Connection, ws: &str, card: &mut Map<String, Value>) -> Result<()> {
    if let Some(who) = card.get("assignee_actor_id").and_then(Value::as_str)
        && !is_member(c, ws, who)?
    {
        card.insert("assignee_actor_id".into(), Value::Null);
    }
    Ok(())
}

fn is_member(c: &Connection, ws: &str, actor: &str) -> Result<bool> {
    Ok(c.query_row("SELECT count(*) > 0 FROM cloud_members WHERE workspace_id = ?1 AND member_id = ?2", params![ws, actor], |r| r.get(0))?)
}

/// Hersir Cloud has nobody on the card (`row`), and here one of this computer's agents is: that is the same, so the agent
/// stays.
fn keep_agent(c: &Connection, table: &str, card_id: &str, row: &mut Map<String, Value>) -> Result<()> {
    if table != "tasks" || !row.get("assignee_actor_id").is_some_and(Value::is_null) {
        return Ok(());
    }
    let agent: bool = c.query_row(
        "SELECT count(*) > 0 FROM tasks t JOIN actors a ON a.id = t.assignee_actor_id WHERE t.id = ?1 AND a.kind = 'agent'", [card_id], |r| r.get(0))?;
    if agent {
        row.remove("assignee_actor_id");
    }
    Ok(())
}

/// The fields of the row's changes that still wait here (not sent, not refused), and whether one deletes it.
fn waiting_fields(c: &Connection, ws: &str, tbl: &str, row_id: &str) -> Result<(BTreeSet<String>, bool)> {
    let mut st = c.prepare("SELECT op, cols_json FROM cloud_outbox WHERE workspace_id = ?1 AND tbl = ?2 AND row_id = ?3
                            AND sent_at IS NULL AND refused_json IS NULL")?;
    let rows: Vec<(String, Option<String>)> = st.query_map(params![ws, tbl, row_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut fields = BTreeSet::new();
    let mut deletes = false;
    for (op, cols) in rows {
        deletes |= op == "delete";
        if let Some(Value::Object(m)) = cols.and_then(|j| serde_json::from_str(&j).ok()) {
            fields.extend(m.keys().cloned());
        }
    }
    Ok((fields, deletes))
}

/// Whether the row has a change here that hasn't gone (waiting or refused).
fn has_unsent(c: &Connection, ws: &str, tbl: &str, row_id: &str, ops: &[&str]) -> Result<bool> {
    let list = ops.iter().map(|o| format!("'{o}'")).collect::<Vec<_>>().join(",");
    Ok(c.query_row(&format!("SELECT count(*) > 0 FROM cloud_outbox WHERE workspace_id = ?1 AND tbl = ?2 AND row_id = ?3
                             AND sent_at IS NULL AND op IN ({list})"), params![ws, tbl, row_id], |r| r.get(0))?)
}

/// A new project's number, as `projects::create` gives it.
fn project_number(c: &Connection, org: &str) -> Result<String> {
    crate::projects::next_number(c, org, ids::now_ms())
}

// ---- actors ----

/// A stand-in for an actor this computer doesn't know (a member not listed yet, another computer's agent): a person
/// when it is a member of the change or `kind` says so, else an agent; removed (`deleted_at`), so it is in no list and no
/// run, but the rows that name it hold.
fn ensure_actor(c: &Connection, id: &str, name: Option<&str>, kind: &str) -> Result<()> {
    let known: bool = c.query_row("SELECT count(*) > 0 FROM actors WHERE id = ?1", [id], |r| r.get(0))?;
    if known {
        return Ok(());
    }
    let org = crate::util::org_id(c)?;
    let name = name.map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Someone").to_string();
    let handle = crate::util::unique_handle(c, &handle_of(&name))?;
    let now = ids::now_ms();
    c.execute("INSERT INTO actors(id, created_at, updated_at, deleted_at, org_id, kind, name, handle, status)
               VALUES (?1, ?2, ?2, ?2, ?3, ?4, ?5, ?6, 'archived')", params![id, now, org, kind, name, handle])?;
    Ok(())
}

/// "Ana de Vries" → "ana-de-vries".
fn handle_of(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "member".into() } else { out }
}

/// Stand-ins for the actors `row` names that this computer doesn't know.
fn ensure_actors_of(c: &Connection, table: &str, row: &Map<String, Value>, by: Option<&Incoming>) -> Result<()> {
    for col in actor_columns(c, table)? {
        let Some(id) = row.get(&col).and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
        let (name, kind) = match by {
            Some(ch) if ch.member_id == id => (None, "person"),
            Some(ch) if col == "author_actor_id" && ch.agent.is_some() => (ch.agent.as_deref(), "agent"),
            _ if col == "owner_person_id" || col == "assignee_actor_id" => (None, "person"),
            _ => (None, "agent"),
        };
        ensure_actor(c, id, name, kind)?;
    }
    Ok(())
}

// ---- writing a row ----

/// Writes one of Hersir Cloud's rows here, capture off (the caller's): an update of the fields it has (but `skip`), or
/// an insert with this computer's own columns filled. `version`: the row's version here becomes it (a card's, Hersir
/// Cloud's).
fn put_row(c: &Connection, table: &str, t: &SharedTable, row: &Map<String, Value>, version: Option<i64>, skip: &BTreeSet<String>) -> Result<bool> {
    let Some(row_id) = row_id_of(t, row) else { return Err(Error::Invalid(format!("a row of {table} has no key"))) };
    let keys = key_values(t, &row_id);
    let cols = columns_of(c, table)?;
    let shared: Vec<&str> = t.fields.iter().map(String::as_str).filter(|f| has_column(&cols, f) && row.contains_key(*f) && !skip.contains(*f)).collect();
    let now = ids::now_ms();
    // a card's number is the server's: a card here with it moves aside, and the project's next number goes past it
    if table == "tasks"
        && shared.contains(&"identifier")
        && let Some(ident) = row.get("identifier").and_then(Value::as_str)
    {
        crate::tasks::make_room_for_number(c, &row_id, row.get("project_id").and_then(Value::as_str), ident)?;
    }
    if row_exists(c, table, t, &keys)? {
        let mut sets: Vec<String> = Vec::new();
        let mut vals: Vec<Sql> = keys.iter().map(|k| Sql::Text(k.clone())).collect();
        for f in &shared {
            vals.push(sql_of(&row[*f]));
            sets.push(format!("{} = ?{}", q(f), vals.len()));
        }
        if let Some(v) = version.filter(|_| has_column(&cols, "version")) {
            vals.push(Sql::Integer(v));
            sets.push(format!("\"version\" = ?{}", vals.len()));
        }
        if sets.is_empty() {
            return Ok(false);
        }
        if has_column(&cols, "updated_at") && !shared.contains(&"updated_at") {
            vals.push(Sql::Integer(now));
            sets.push(format!("\"updated_at\" = ?{}", vals.len()));
        }
        // only when something differs, so an echo of this computer's own change writes nothing
        let differs: Vec<String> = shared.iter().enumerate()
            .map(|(i, f)| format!("{} IS NOT ?{}", q(f), keys.len() + i + 1)).collect();
        let cond = if differs.is_empty() || version.is_some() { String::new() } else { format!(" AND ({})", differs.join(" OR ")) };
        let n = c.execute(&format!("UPDATE {} SET {} WHERE {}{cond}", q(table), sets.join(", "), key_where(t, 1)), params_from_iter(vals))?;
        return Ok(n > 0);
    }
    // an insert: the row's columns, then this computer's own that can't be empty
    let org = crate::util::org_id(c)?;
    let mut names: Vec<String> = Vec::new();
    let mut vals: Vec<Sql> = Vec::new();
    for k in t.key_columns() {
        names.push(k.to_string());
        vals.push(sql_of(row.get(k).unwrap_or(&Value::Null)));
    }
    for f in shared.iter().copied() {
        names.push(f.to_string());
        vals.push(sql_of(&row[f]));
    }
    for (name, ty, not_null, default) in &cols {
        if names.contains(name) || (!*not_null && name != "version") || (*default && name != "version") {
            continue;
        }
        let v = match name.as_str() {
            "version" => match version {
                Some(v) => Sql::Integer(v),
                None => continue,
            },
            "created_at" | "updated_at" => Sql::Integer(now),
            "org_id" => Sql::Text(org.clone()),
            "number" if table == "projects" => Sql::Text(project_number(c, &org)?),
            _ if ty.contains("INT") => Sql::Integer(0),
            _ if ty.contains("REAL") => Sql::Real(0.0),
            _ => Sql::Text(String::new()),
        };
        names.push(name.clone());
        vals.push(v);
    }
    let marks: Vec<String> = (1..=vals.len()).map(|i| format!("?{i}")).collect();
    c.execute(&format!("INSERT INTO {} ({}) VALUES ({})", q(table), names.iter().map(|n| q(n)).collect::<Vec<_>>().join(", "),
                       marks.join(", ")), params_from_iter(vals))?;
    Ok(true)
}

/// Deletes the row here, capture off: gone when nothing of this computer points at it, else marked deleted
/// (`deleted_at`) and, with `blank`, its shared texts emptied (HT-186: not a project's status, which can't be empty). A
/// table without `deleted_at` keeps a row that is still pointed at.
fn drop_row(c: &Connection, table: &str, t: &SharedTable, row_id: &str, blank: bool) -> Result<bool> {
    let keys = key_values(t, row_id);
    if !row_exists(c, table, t, &keys)? {
        return Ok(false);
    }
    c.execute_batch("SAVEPOINT cloud_drop")?;
    let gone = c.execute(&format!("DELETE FROM {} WHERE {}", q(table), key_where(t, 1)), params_from_iter(keys.iter()));
    match gone {
        Ok(_) => {
            c.execute_batch("RELEASE cloud_drop")?;
            Ok(true)
        }
        Err(_) => {
            c.execute_batch("ROLLBACK TO cloud_drop; RELEASE cloud_drop")?;
            let cols = columns_of(c, table)?;
            if !has_column(&cols, "deleted_at") {
                return Ok(false);
            }
            let mut sets = vec![format!("\"deleted_at\" = coalesce(\"deleted_at\", {})", ids::now_ms())];
            if blank {
                for f in &t.fields {
                    let Some((_, ty, not_null, _)) = cols.iter().find(|c| &c.0 == f) else { continue };
                    let keep = f.ends_with("_id") || ["identifier", "key", "status", "state_category", "sort_key", "category", "deleted_at"].contains(&f.as_str());
                    if ty.contains("TEXT") && !keep {
                        sets.push(format!("{} = {}", q(f), if *not_null { "''" } else { "NULL" }));
                    }
                }
            }
            c.execute(&format!("UPDATE {} SET {} WHERE {}", q(table), sets.join(", "), key_where(t, 1)), params_from_iter(keys.iter()))?;
            Ok(true)
        }
    }
}

// ---- labels: a shared label and this computer's own (HT-169) ----

/// The settings key of the shared labels that show here as a label of this computer's, by workspace (`WsLabels`).
const LABELS_KEY: &str = "cloud_label_map";

/// The cards of a workspace's copies here, in SQL, the workspace as `?1`.
const COPY_CARDS: &str = "SELECT t.id FROM tasks t JOIN cloud_projects cp ON cp.project_id = t.project_id \
                          WHERE cp.workspace_id = ?1 AND cp.mode = 'copy'";

/// A workspace's labels that have another id here than in Hersir Cloud. Labels are unique by name here (ignoring case),
/// so a shared label with the name of a label of this computer is that label here (merged).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct WsLabels {
    /// Coming down: a shared label's id → the label of this computer it is here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    here: BTreeMap<String, String>,
    /// Going up: a label of this computer → the shared label it goes as. Only for a label the workspace didn't know
    /// when it was merged (no card of the workspace's projects here carried it); one it knew goes as itself.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    up: BTreeMap<String, String>,
    /// The workspace's colour of a shared label merged here (`here`'s keys), as its last change had it: this computer's
    /// label keeps its own, and a rename that makes it a row of its own here again takes this one (`relabel`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    color: BTreeMap<String, Value>,
}

fn label_maps(c: &Connection) -> Result<BTreeMap<String, WsLabels>> {
    Ok(crate::settings::get_in(c, LABELS_KEY)?.unwrap_or_default())
}

fn label_map(c: &Connection, ws: &str) -> Result<WsLabels> {
    Ok(label_maps(c)?.remove(ws).unwrap_or_default())
}

/// Whether a card of the workspace's projects here (shared from here or copies) carries the label: then Hersir Cloud
/// knows it by its own id.
fn known_label(c: &Connection, ws: &str, label: &str) -> Result<bool> {
    Ok(c.query_row("SELECT count(*) > 0 FROM task_labels tl JOIN tasks t ON t.id = tl.task_id
                    JOIN cloud_projects cp ON cp.project_id = t.project_id WHERE cp.workspace_id = ?1 AND tl.label_id = ?2",
                   params![ws, label], |r| r.get(0))?)
}

/// The shared label `shared` of `ws` is this computer's label `local` here, or (None) a row of its own again. Going up,
/// `local` goes as `shared` when the workspace doesn't know `local` yet (call it before a card here takes `local` for it).
fn set_merged(c: &Connection, ws: &str, shared: &str, local: Option<&str>) -> Result<()> {
    let mut maps = label_maps(c)?;
    let m = maps.entry(ws.to_string()).or_default();
    if m.here.get(shared).map(String::as_str) == local {
        return Ok(());
    }
    m.here.remove(shared);
    m.up.retain(|_, s| s != shared);
    if local.is_none() {
        m.color.remove(shared);
    }
    if let Some(local) = local {
        m.here.insert(shared.to_string(), local.to_string());
        if !m.up.contains_key(local) && !known_label(c, ws, local)? {
            m.up.insert(local.to_string(), shared.to_string());
        }
    }
    maps.retain(|_, m| !m.here.is_empty() || !m.up.is_empty());
    crate::settings::set_conn(c, LABELS_KEY, &maps)
}

/// Keeps the workspace's colour of its label `shared`, merged here (`WsLabels::color`).
fn keep_color(c: &Connection, ws: &str, shared: &str, color: &Value) -> Result<()> {
    let mut maps = label_maps(c)?;
    let Some(m) = maps.get_mut(ws).filter(|m| m.here.contains_key(shared)) else { return Ok(()) };
    if m.color.get(shared) == Some(color) {
        return Ok(());
    }
    m.color.insert(shared.to_string(), color.clone());
    crate::settings::set_conn(c, LABELS_KEY, &maps)
}

/// The workspace's colour of its label `shared`, merged here, when a change of it said one.
fn kept_color(c: &Connection, ws: &str, shared: &str) -> Result<Option<Value>> {
    Ok(label_map(c, ws)?.color.remove(shared))
}

/// The live label of this computer the shared label `shared` of `ws` is here, when it is merged with one.
fn merged_live(c: &Connection, ws: &str, shared: &str) -> Result<Option<String>> {
    let Some(local) = label_map(c, ws)?.here.remove(shared) else { return Ok(None) };
    let live: bool = c.query_row("SELECT count(*) > 0 FROM labels WHERE id = ?1 AND deleted_at IS NULL", [&local], |r| r.get(0))?;
    Ok(live.then_some(local))
}

/// The live label with this name here, ignoring case (as `labels::save` keeps names unique), other than `except`.
fn label_named(c: &Connection, name: &str, except: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT id FROM labels WHERE name = ?1 COLLATE NOCASE AND deleted_at IS NULL AND id <> ?2 ORDER BY created_at, id LIMIT 1",
                   params![name.trim(), except], |r| r.get(0)).optional()?)
}

/// A removed label of this computer with this name gives it up ("bug (removed <id>)"), so a shared label can have it: the
/// names' unique index counts removed labels too.
fn free_name(c: &Connection, name: &str, except: &str) -> Result<()> {
    c.execute("UPDATE labels SET name = name || ' (removed ' || id || ')' WHERE name = ?1 AND deleted_at IS NOT NULL AND id <> ?2",
              params![name, except])?;
    Ok(())
}

/// The workspace's copies' cards with the label `from` carry `to` instead, capture off (the caller's).
fn move_cards(c: &Connection, ws: &str, from: &str, to: &str) -> Result<usize> {
    if from == to {
        return Ok(0);
    }
    c.execute(&format!("INSERT OR IGNORE INTO task_labels(task_id, label_id, created_at, deleted_at)
                        SELECT task_id, ?3, created_at, deleted_at FROM task_labels WHERE label_id = ?2 AND task_id IN ({COPY_CARDS})"),
              params![ws, from, to])?;
    Ok(c.execute(&format!("DELETE FROM task_labels WHERE label_id = ?2 AND task_id IN ({COPY_CARDS})"), params![ws, from])?)
}

fn is_deleted(row: &Map<String, Value>) -> bool {
    row.get("deleted_at").is_some_and(|d| !d.is_null())
}

/// Writes one of Hersir Cloud's label rows here, capture off. A shared label is here the live label with its name,
/// ignoring case: this computer's own when it has one (merged: `set_merged`), else a row of its own, as any shared row.
/// The id of the label it is here, and whether anything changed.
fn put_label(c: &Connection, ws: &str, t: &SharedTable, row: &Map<String, Value>, skip: &BTreeSet<String>) -> Result<(String, bool)> {
    let Some(shared) = row_id_of(t, row) else { return Err(Error::Invalid("a row of labels has no key".into())) };
    if let Some(local) = merged_live(c, ws, &shared)? {
        let changed = merged_label(c, ws, t, &shared, &local, row)?;
        return Ok((local, changed));
    }
    if let Some(name) = row.get("name").and_then(Value::as_str).filter(|_| !skip.contains("name")) {
        if let Some(local) = label_named(c, name, &shared)? {
            // this computer has a label with its name: the shared label is that one here, the copies' cards with its
            // own row too, and this computer's label stays as it is
            set_merged(c, ws, &shared, Some(&local))?;
            move_cards(c, ws, &shared, &local)?;
            merged_label(c, ws, t, &shared, &local, row)?;
            return Ok((local, true));
        }
        free_name(c, name, &shared)?;
    }
    set_merged(c, ws, &shared, None)?;
    let wrote = put_row(c, "labels", t, row, None, skip)?;
    Ok((shared, wrote))
}

/// A change of the workspace to its label `shared`, which is this computer's `local` here. This computer's label keeps
/// its name and colour, as the member's own projects have it: a colour is only kept for the shared label (`keep_color`);
/// a new name moves the copies' cards to the label with that name (`relabel`); a removal takes it from the copies' cards,
/// and the labels are apart again. True when the copies' cards changed.
fn merged_label(c: &Connection, ws: &str, t: &SharedTable, shared: &str, local: &str, row: &Map<String, Value>) -> Result<bool> {
    if is_deleted(row) {
        let n = c.execute(&format!("DELETE FROM task_labels WHERE label_id = ?2 AND task_id IN ({COPY_CARDS})"), params![ws, local])?;
        set_merged(c, ws, shared, None)?;
        return Ok(n > 0);
    }
    if let Some(color) = row.get("color") {
        keep_color(c, ws, shared, color)?;
    }
    let name: String = c.query_row("SELECT name FROM labels WHERE id = ?1", [local], |r| r.get(0))?;
    match row.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()) {
        Some(new) if !new.eq_ignore_ascii_case(name.trim()) => {
            relabel(c, ws, t, shared, local, new)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// The workspace renamed its label `shared`, which is `from` here: the copies' cards carry the label with the new name
/// instead, this computer's own when it has one, else the shared label's own row (made here, or renamed) with the
/// workspace's colour (`kept_color`; `from`'s only when no change of it said one). No label of this computer is renamed.
/// The label it is here now.
fn relabel(c: &Connection, ws: &str, t: &SharedTable, shared: &str, from: &str, name: &str) -> Result<String> {
    let to = match label_named(c, name, from)? {
        Some(to) => to,
        None => {
            let color = match kept_color(c, ws, shared)? {
                Some(v) => v,
                None => c.query_row("SELECT color FROM labels WHERE id = ?1", [from], |r| r.get::<_, Option<String>>(0))?
                    .map_or(Value::Null, Value::String),
            };
            let mut row = Map::new();
            row.insert("id".into(), Value::String(shared.to_string()));
            row.insert("name".into(), Value::String(name.to_string()));
            row.insert("color".into(), color);
            row.insert("deleted_at".into(), Value::Null);
            free_name(c, name, shared)?;
            put_row(c, "labels", t, &row, None, &BTreeSet::new())?;
            shared.to_string()
        }
    };
    set_merged(c, ws, shared, Some(to.as_str()).filter(|to| *to != shared))?;
    move_cards(c, ws, from, &to)?;
    Ok(to)
}

/// A card's label of Hersir Cloud's (`task_labels`) with this computer's label id: a shared label merged here is this
/// computer's label. True when it changed.
fn to_local(c: &Connection, ws: &str, tbl: &str, row: &mut Map<String, Value>) -> Result<bool> {
    if tbl != "task_labels" {
        return Ok(false);
    }
    let Some(shared) = row.get("label_id").and_then(Value::as_str).map(str::to_string) else { return Ok(false) };
    let Some(local) = merged_live(c, ws, &shared)? else { return Ok(false) };
    row.insert("label_id".into(), Value::String(local));
    Ok(true)
}

/// `to_local` for a change of the feed: its row id and columns.
fn change_here(c: &Connection, ws: &str, t: &SharedTable, ch: &Incoming) -> Result<Incoming> {
    let mut out = ch.clone();
    if ch.tbl != "task_labels" {
        return Ok(out);
    }
    let mut key: Map<String, Value> = t.key_columns().iter().zip(key_values(t, &ch.row_id))
        .map(|(k, v)| (k.to_string(), Value::String(v))).collect();
    if to_local(c, ws, &ch.tbl, &mut key)? {
        out.row_id = row_id_of(t, &key).unwrap_or(out.row_id);
        if let Some(Value::Object(m)) = out.cols.as_mut()
            && m.contains_key("label_id")
        {
            m.insert("label_id".into(), key["label_id"].clone());
        }
    }
    Ok(out)
}

/// Hersir Cloud's rows of a project with this computer's label ids, for comparing and finding rows (no write): a card's
/// label by `to_local`, and a merged label's row as this computer's label has it (its name and colour are its own).
fn rows_here(c: &Connection, ws: &str, rows: &BTreeMap<String, Vec<Value>>) -> Result<BTreeMap<String, Vec<Value>>> {
    let mut out = rows.clone();
    if label_map(c, ws)?.here.is_empty() {
        return Ok(out);
    }
    let schema = schema()?;
    if let (Some(list), Some(t)) = (out.get_mut("labels"), schema.table("labels")) {
        let sql = format!("SELECT {} FROM labels AS r WHERE r.id = ?1", crate::cloud_share::all_cols_sql(t, "r"));
        for row in list.iter_mut() {
            let Some(shared) = row.get("id").and_then(Value::as_str).map(str::to_string) else { continue };
            let Some(local) = merged_live(c, ws, &shared)? else { continue };
            let mine: Option<String> = c.query_row(&sql, [&local], |r| r.get(0)).optional()?;
            if let Some(v) = mine.and_then(|j| serde_json::from_str(&j).ok()) {
                *row = v;
            }
        }
    }
    if let Some(list) = out.get_mut("task_labels") {
        for row in list.iter_mut() {
            if let Value::Object(m) = row {
                to_local(c, ws, "task_labels", m)?;
            }
        }
    }
    Ok(out)
}

/// The changes going up with the workspace's label ids (HT-169): a card's label that is a shared label here goes as the
/// shared label; a change of this computer's own label that a shared label is merged with (its name, its colour, its
/// removal, or the label sent whole before a card points at it) stays on this computer and leaves the outbox, as the
/// workspace's label is the workspace's. How many left.
pub fn to_shared(db: &Db, changes: &mut Vec<crate::cloud_share::Change>) -> Result<usize> {
    db.write(None, |w| {
        let c = w.conn();
        let maps = label_maps(c)?;
        if maps.values().all(|m| m.up.is_empty()) {
            return Ok(0);
        }
        let mut stay: Vec<String> = Vec::new();
        for ch in changes.iter_mut() {
            let Some(up) = maps.get(&ch.workspace_id).map(|m| &m.up) else { continue };
            match ch.tbl.as_str() {
                "labels" if up.contains_key(&ch.row_id) => stay.push(ch.id.clone()),
                "task_labels" => {
                    let Some((task, label)) = ch.row_id.split_once(',') else { continue };
                    let Some(shared) = up.get(label).cloned() else { continue };
                    ch.row_id = format!("{task},{shared}");
                    if let Some(Value::Object(m)) = ch.cols.as_mut()
                        && m.contains_key("label_id")
                    {
                        m.insert("label_id".into(), Value::String(shared));
                    }
                }
                _ => {}
            }
        }
        for id in &stay {
            c.execute("DELETE FROM cloud_outbox WHERE id = ?1 AND sent_at IS NULL", [id])?;
        }
        changes.retain(|ch| !stay.contains(&ch.id));
        Ok(stay.len())
    })
}

/// `to_shared` for a project's rows as a share sends them (`cloud_share::share_begin`): a card's label as the shared
/// label, and this computer's label a shared label is merged with left out (the workspace has the shared one).
pub(crate) fn to_shared_rows(c: &Connection, ws: &str, rows: &mut BTreeMap<String, Vec<Value>>) -> Result<()> {
    let up = label_map(c, ws)?.up;
    if up.is_empty() {
        return Ok(());
    }
    if let Some(list) = rows.get_mut("labels") {
        list.retain(|r| r.get("id").and_then(Value::as_str).is_none_or(|id| !up.contains_key(id)));
    }
    if let Some(list) = rows.get_mut("task_labels") {
        for row in list.iter_mut() {
            if let Some(shared) = row.get("label_id").and_then(Value::as_str).and_then(|l| up.get(l)).cloned()
                && let Value::Object(m) = row
            {
                m.insert("label_id".into(), Value::String(shared));
            }
        }
    }
    rows.retain(|_, list| !list.is_empty());
    Ok(())
}

/// The tables whose rows `table`'s rows reach backwards: (other, its column, `table`'s column).
fn reached_back<'a>(schema: &'a SharingSchema, table: &str) -> Vec<(&'a str, &'a SharedTable, &'a str, &'a str)> {
    let mut out = Vec::new();
    for (other, t) in &schema.shared {
        if let Some(ProjectPath::Back { column, table: from, target }) = t.project_path()
            && from == table
        {
            out.push((other.as_str(), t, column, target));
        }
    }
    out
}

/// Makes the team a shared project's columns hang on, when this computer doesn't have it (a copy's).
fn ensure_team(c: &Connection, team_id: &str, name: &str) -> Result<()> {
    let known: bool = c.query_row("SELECT count(*) > 0 FROM teams WHERE id = ?1", [team_id], |r| r.get(0))?;
    if !known {
        let now = ids::now_ms();
        c.execute("INSERT INTO teams(id, created_at, updated_at, org_id, name) VALUES (?1, ?2, ?2, ?3, ?4)",
                  params![team_id, now, crate::util::org_id(c)?, name])?;
    }
    Ok(())
}

// ---- applying the feed ----

/// Where a change of the feed goes.
enum Place {
    /// A row of a project open here (or one that is here already).
    Here,
    /// A row a shared row reaches backwards, not here yet: it waits for a row that points at it.
    Held,
    /// Not of a project open here.
    Elsewhere,
}

struct Ctx<'a> {
    ws: &'a str,
    schema: &'a SharingSchema,
    projects: Vec<OpenProject>,
    /// The place of the change being applied: a project whose rows are as of it or later has it already.
    at: i64,
    /// Rows reached backwards that wait for a row pointing at them: (tbl, row id) → the row.
    held: HashMap<(String, String), Map<String, Value>>,
    /// A column's next column that wasn't here yet when the column came: (column, its next), set at the end.
    next_states: Vec<(String, Value)>,
}

impl Ctx<'_> {
    fn ours(&self, pid: &str) -> bool {
        self.projects.iter().any(|p| p.id == pid && p.loaded < self.at)
    }

    fn our_team(&self, team: &str) -> bool {
        self.projects.iter().any(|p| p.team.as_deref() == Some(team))
    }
}

fn place(c: &Connection, ctx: &Ctx, ch: &Incoming, t: &SharedTable) -> Result<Place> {
    let keys = key_values(t, &ch.row_id);
    if row_exists(c, &ch.tbl, t, &keys)? {
        // here already: a row of one of the workspace's projects here, or one a shared row reaches backwards
        if matches!(t.project_path(), Some(ProjectPath::Back { .. })) {
            return Ok(Place::Here);
        }
        for p in ctx.projects.iter().filter(|p| p.loaded < ctx.at) {
            let on_r: Vec<String> = t.key_columns().iter().enumerate().map(|(i, k)| format!("r.{} = ?{}", q(k), i + 2)).collect();
            let sql = format!("SELECT count(*) > 0 FROM {} AS r WHERE {} AND {}", q(&ch.tbl), on_r.join(" AND "),
                              in_project(ctx.schema, &ch.tbl, "r", "?1", 0));
            let mut vals: Vec<String> = vec![p.id.clone()];
            vals.extend(keys.iter().cloned());
            if c.query_row(&sql, params_from_iter(vals.iter()), |r| r.get::<_, bool>(0))? {
                return Ok(Place::Here);
            }
        }
        return Ok(Place::Elsewhere);
    }
    if ch.op != "insert" {
        let held = ctx.held.contains_key(&(ch.tbl.clone(), ch.row_id.clone()));
        return Ok(if held && ch.op == "update" { Place::Held } else { Place::Elsewhere });
    }
    let cols = ch.cols.as_ref().and_then(Value::as_object);
    let col = |k: &str| cols.and_then(|m| text(m.get(k)));
    Ok(match t.project_path() {
        Some(ProjectPath::Column(k)) => if col(k).is_some_and(|p| ctx.ours(&p)) { Place::Here } else { Place::Elsewhere },
        Some(ProjectPath::Via { column, table, target }) => {
            let Some(key) = col(column) else { return Ok(Place::Elsewhere) };
            let to_key = ctx.schema.table(table).map(|o| o.key.clone()).unwrap_or_else(|| "id".into());
            let pid: Option<String> = c.query_row(&format!("SELECT {} FROM {} WHERE {} = ?1", q(target), q(table), q(&to_key)), [&key], |r| r.get(0))
                .optional()?.flatten();
            if pid.is_some_and(|p| ctx.ours(&p)) { Place::Here } else { Place::Elsewhere }
        }
        Some(ProjectPath::Back { column, table: "projects", target: "team_id" }) => {
            if col(column).is_some_and(|team| ctx.our_team(&team)) { Place::Here } else { Place::Held }
        }
        Some(ProjectPath::Back { .. }) => Place::Held,
        None => Place::Elsewhere,
    })
}

/// Writes, before `row` of `table`, the held rows it points at.
fn release_held(c: &Connection, ctx: &mut Ctx, table: &str, row: &Map<String, Value>) -> Result<()> {
    let (schema, ws) = (ctx.schema, ctx.ws);
    for (other, t, column, target) in reached_back(schema, table) {
        let Some(v) = row.get(target).filter(|v| !v.is_null()) else { continue };
        let ids: Vec<(String, String)> = ctx.held.iter()
            .filter(|((tbl, _), held)| tbl == other && held.get(column) == Some(v)).map(|(k, _)| k.clone()).collect();
        for k in ids {
            if let Some(held) = ctx.held.remove(&k) {
                ensure_actors_of(c, other, &held, None)?;
                if other == "labels" {
                    put_label(c, ws, t, &held, &BTreeSet::new())?;
                } else {
                    put_row(c, other, t, &held, None, &BTreeSet::new())?;
                }
            }
        }
    }
    Ok(())
}

/// A change of the feed written here: the row's id here (a shared label merged with this computer's: that label's), and
/// whether it goes in the change log (not when only the copies' cards moved between this computer's labels).
struct Wrote {
    row_id: String,
    log: bool,
}

/// One change of the feed, here, capture off.
fn apply_one(c: &Connection, ctx: &mut Ctx, ch: &Incoming) -> Result<Option<Wrote>> {
    let schema = ctx.schema;
    let Some(t) = schema.table(&ch.tbl) else { return Ok(None) };
    // HT-169: a shared label that is this computer's own label here: its changes move the copies' cards between labels
    if ch.tbl == "labels"
        && let Some(local) = merged_live(c, ctx.ws, &ch.row_id)?
    {
        let mut row = match &ch.cols {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        row.insert("id".into(), Value::String(ch.row_id.clone()));
        if ch.op == "delete" {
            row.insert("deleted_at".into(), Value::from(ids::now_ms()));
        }
        let moved = merged_label(c, ctx.ws, t, &ch.row_id, &local, &row)?;
        return Ok(moved.then_some(Wrote { row_id: local, log: false }));
    }
    // a card's label by this computer's id
    let here = change_here(c, ctx.ws, t, ch)?;
    let ch = &here;
    match place(c, ctx, ch, t)? {
        Place::Elsewhere => return Ok(None),
        Place::Held => {
            let entry = ctx.held.entry((ch.tbl.clone(), ch.row_id.clone())).or_default();
            if let Some(Value::Object(m)) = &ch.cols {
                entry.extend(m.clone());
            }
            if let Some(Value::Object(_)) = &ch.cols {
                for (k, v) in t.key_columns().iter().zip(key_values(t, &ch.row_id)) {
                    entry.entry(k.to_string()).or_insert(Value::String(v));
                }
            }
            return Ok(None);
        }
        Place::Here => {}
    }
    let (mut waiting, deleting) = waiting_fields(c, ctx.ws, &ch.tbl, &ch.row_id)?;
    // the server's delete stands: a change of this computer that waits for the row is refused when it goes
    if ch.op == "delete" {
        let gone = drop_row(c, &ch.tbl, t, &ch.row_id, false)?;
        return Ok(gone.then(|| Wrote { row_id: ch.row_id.clone(), log: true }));
    }
    if deleting {
        return Ok(None);
    }
    let mut row = match &ch.cols {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    for (k, v) in t.key_columns().iter().zip(key_values(t, &ch.row_id)) {
        row.entry(k.to_string()).or_insert(Value::String(v));
    }
    if let Some(team) = row.get("team_id").and_then(Value::as_str).filter(|_| ch.tbl == "workflow_states")
        && !ctx.our_team(team)
        && !c.query_row("SELECT count(*) > 0 FROM teams WHERE id = ?1", [team], |r| r.get::<_, bool>(0))?
    {
        return Ok(None);
    }
    // the columns of a team come in any order: a next column not here yet is set at the end
    if ch.tbl == "workflow_states"
        && let Some(next) = row.get("next_state_id").and_then(Value::as_str).map(str::to_string)
        && !c.query_row("SELECT count(*) > 0 FROM workflow_states WHERE id = ?1", [&next], |r| r.get::<_, bool>(0))?
        && let Some(v) = row.remove("next_state_id")
    {
        ctx.next_states.push((ch.row_id.clone(), v));
    }
    ensure_actors_of(c, &ch.tbl, &row, Some(ch))?;
    release_held(c, ctx, &ch.tbl, &row)?;
    // HT-169: the label a card's label points at may be this computer's own since just now
    let mut row_id = ch.row_id.clone();
    if to_local(c, ctx.ws, &ch.tbl, &mut row)? {
        row_id = row_id_of(t, &row).unwrap_or(row_id);
        let (now_waiting, deleting) = waiting_fields(c, ctx.ws, &ch.tbl, &row_id)?;
        if deleting {
            return Ok(None);
        }
        waiting = now_waiting;
    }
    if ch.tbl == "labels" {
        let (id, wrote) = put_label(c, ctx.ws, t, &row, &waiting)?;
        return Ok(wrote.then(|| Wrote { log: id == row_id, row_id: id }));
    }
    keep_agent(c, &ch.tbl, &ch.row_id, &mut row)?;
    // Hersir Cloud's version of a card: one more with each change, a new card's is 1
    let version = match ch.tbl.as_str() {
        "tasks" => Some(c.query_row("SELECT version FROM tasks WHERE id = ?1", [&ch.row_id], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0) + 1),
        _ => None,
    };
    let wrote = put_row(c, &ch.tbl, t, &row, version, &waiting)?;
    Ok(wrote.then_some(Wrote { row_id, log: true }))
}

/// HT-186: the feed's own entries: a project was shared (`insert`) or stopped (`delete`), its id the row's.
const SHARED_PROJECTS: &str = "shared_projects";

/// Writes Hersir Cloud's changes here, in order, capture off, and moves the workspace's place in its feed to `last_seq`
/// in the same write. A change that doesn't hold here (a reference this computer lacks) is skipped; the daily check
/// finds what that left behind.
pub fn apply_changes(db: &Db, ws: &str, changes: &[Incoming], last_seq: i64) -> Result<Applied> {
    let schema = schema()?;
    db.write(None, |w| {
        without_capture(w, |w| {
            let c = w.conn();
            let mut ctx = Ctx { ws, schema: &schema, projects: ws_projects(c, ws)?, at: 0, held: HashMap::new(), next_states: Vec::new() };
            let mut out = Applied::default();
            for ch in changes {
                ctx.at = ch.seq;
                if ch.tbl == SHARED_PROJECTS {
                    if ctx.ours(&ch.row_id) {
                        out.shares.insert(ch.row_id.clone(), ch.op != "delete");
                    }
                    continue;
                }
                c.execute_batch("SAVEPOINT cloud_change")?;
                match apply_one(c, &mut ctx, ch) {
                    Ok(wrote) => {
                        c.execute_batch("RELEASE cloud_change")?;
                        // this computer's own change back with its number: written, but in the activity once
                        let own: bool = c.query_row("SELECT count(*) > 0 FROM cloud_outbox WHERE id = ?1", [&ch.id], |r| r.get(0))?;
                        let Some(wrote) = wrote else { continue };
                        out.applied += 1;
                        out.tables.insert(ch.tbl.clone());
                        if !wrote.log {
                            // HT-169: a shared label of this computer's own: the copies' cards moved between labels
                            out.tables.insert("task_labels".into());
                        }
                        if wrote.log && !own {
                            // in the change log too, as a write here would be (the activity, the devices' feed), by the
                            // row's id here and by the member who made it (HT-171: "Assigned to you by Ana Ruiz"); a member
                            // not listed here yet is named once the members are read
                            let by = Some(ch.member_id.as_str()).filter(|m| !m.trim().is_empty());
                            if let Some(m) = by {
                                ensure_actor(c, m, None, "person")?;
                            }
                            let op = match ch.op.as_str() {
                                "insert" => "insert",
                                "delete" => "delete",
                                _ => "update",
                            };
                            let diff = (op != "delete").then(|| ch.cols.clone().unwrap_or(Value::Null));
                            w.change_by(by, &ch.tbl, &wrote.row_id, op, diff)?;
                        }
                    }
                    Err(e) => {
                        c.execute_batch("ROLLBACK TO cloud_change; RELEASE cloud_change")?;
                        eprintln!("hersir: a change of a shared project didn't hold here, so it was skipped: {} {} {}: {e}", ch.tbl, ch.op, ch.row_id);
                        out.skipped += 1;
                    }
                }
            }
            for (state, next) in std::mem::take(&mut ctx.next_states) {
                c.execute("UPDATE workflow_states SET next_state_id = ?2 WHERE id = ?1 AND (?2 IS NULL OR ?2 IN (SELECT id FROM workflow_states))",
                          params![state, sql_of(&next)])?;
            }
            c.execute("UPDATE cloud_workspaces SET last_seq = max(last_seq, ?2) WHERE id = ?1", params![ws, last_seq])?;
            Ok(out)
        })
    })
}

// ---- the rows of a project: opening it, loading it again ----

/// "You already have a project HT on this computer. Rename it to open the workspace's HT here." when a project of this
/// computer other than `project_id` has the key `key` (case ignored, archived ones too), else None.
pub fn key_taken(db: &Db, key: &str, project_id: &str) -> Result<Option<String>> {
    db.read(|c| key_taken_in(c, key, project_id))
}

fn key_taken_in(c: &Connection, key: &str, project_id: &str) -> Result<Option<String>> {
    let mine: Option<String> = c.query_row("SELECT key FROM projects WHERE key = ?1 COLLATE NOCASE AND id <> ?2 LIMIT 1", params![key.trim(), project_id], |r| r.get(0))
        .optional()?;
    Ok(mine.map(|_| key_sentence(key.trim())))
}

/// Risk 7's sentence, word for word.
pub fn key_sentence(key: &str) -> String {
    format!("You already have a project {key} on this computer. Rename it to open the workspace's {key} here.")
}

/// The project's key in Hersir Cloud's rows.
pub fn key_in(rows: &BTreeMap<String, Vec<Value>>, project_id: &str) -> Option<String> {
    rows.get("projects")?.iter().find(|p| p.get("id").and_then(Value::as_str) == Some(project_id))
        .and_then(|p| p.get("key")).and_then(Value::as_str).map(str::to_string)
}

/// Opens the workspace's shared project here as a copy: its rows as Hersir Cloud has them at `seq`, capture off, with
/// the member's folder (the project's repository here) and agents on its columns. Refused when a project of this computer
/// has its key (`key_sentence`), when it is open here already, or when the rows lack the project.
pub fn open_copy(db: &Db, ws: &str, project_id: &str, rows: &BTreeMap<String, Vec<Value>>, seq: i64, open: &OpenCopy) -> Result<()> {
    let schema = schema()?;
    let Some(key) = key_in(rows, project_id) else {
        return Err(Error::Invalid("Hersir Cloud has no rows for this project.".into()));
    };
    let folder = open.folder.trim();
    if folder.is_empty() {
        return Err(Error::Invalid("Pick the folder with your clone of its repository.".into()));
    }
    db.write(None, |w| {
        without_capture(w, |w| {
            let c = w.conn();
            if let Some(mode) = c.query_row("SELECT mode FROM cloud_projects WHERE project_id = ?1", [project_id], |r| r.get::<_, String>(0)).optional()? {
                return Err(Error::Invalid(if mode == "host" {
                    format!("{key} is shared from this computer.")
                } else {
                    format!("{key} is open on this computer already.")
                }));
            }
            let open_ws: bool = c.query_row("SELECT count(*) > 0 FROM cloud_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
            if !open_ws {
                return Err(Error::Invalid("Open the workspace on this computer first.".into()));
            }
            if let Some(sentence) = key_taken_in(c, &key, project_id)? {
                return Err(Error::Invalid(sentence));
            }
            write_rows(c, &schema, ws, project_id, rows, true)?;
            c.execute("INSERT INTO cloud_projects(project_id, workspace_id, mode, opened_at) VALUES (?1, ?2, 'copy', ?3)",
                      params![project_id, ws, ids::now_ms()])?;
            set_loaded(c, project_id, seq, true)?;
            // the member's own: the folder with their clone, and their agents on its columns
            let now = ids::now_ms();
            let repo: Option<String> = c.query_row("SELECT id FROM repos WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY created_at LIMIT 1",
                                                   [project_id], |r| r.get(0)).optional()?;
            match repo {
                Some(rid) => {
                    c.execute("UPDATE repos SET local_path = ?2, updated_at = ?3 WHERE id = ?1", params![rid, folder, now])?;
                }
                None => {
                    c.execute("INSERT INTO repos(id, created_at, updated_at, project_id, provider, remote_url, default_branch, local_path)
                               VALUES (?1, ?2, ?2, ?3, 'git', '', 'main', ?4)", params![ids::new_id(), now, project_id, folder])?;
                }
            }
            let team: Option<String> = c.query_row("SELECT team_id FROM projects WHERE id = ?1", [project_id], |r| r.get(0)).optional()?.flatten();
            for (state, agents) in &open.columns {
                let of_team: bool = c.query_row("SELECT count(*) > 0 FROM workflow_states WHERE id = ?1 AND team_id IS ?2", params![state, team], |r| r.get(0))?;
                if !of_team {
                    return Err(Error::Invalid("Pick agents for this project's own columns.".into()));
                }
                let mut list = Vec::new();
                for a in agents {
                    let agent: bool = c.query_row("SELECT count(*) > 0 FROM actors WHERE id = ?1 AND kind = 'agent' AND deleted_at IS NULL", [a], |r| r.get(0))?;
                    if !agent {
                        return Err(Error::Invalid("Pick your own agents for its columns.".into()));
                    }
                    list.push(a.clone());
                    // on the copy's team too, with the role it has on its own
                    if let Some(team) = &team {
                        c.execute("INSERT OR IGNORE INTO team_members(team_id, actor_id, role_key, created_at)
                                   SELECT ?1, ?2, COALESCE((SELECT role_key FROM team_members WHERE actor_id = ?2 AND deleted_at IS NULL
                                                            ORDER BY created_at LIMIT 1), 'member'), ?3", params![team, a, now])?;
                    }
                }
                crate::columns::write_agents(w, state, &list)?;
            }
            // HT-171: the columns that start its cards by themselves here: one that takes agents, has one of yours and a
            // next column (a finished card isn't picked up again), as a column's Auto asks
            for state in &open.auto {
                let col: Option<(String, String, Option<String>)> = c.query_row(
                    "SELECT name, category, next_state_id FROM workflow_states WHERE id = ?1 AND team_id IS ?2 AND deleted_at IS NULL",
                    params![state, team], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
                let Some((name, category, next)) = col else {
                    return Err(Error::Invalid("Pick agents for this project's own columns.".into()));
                };
                if !crate::columns::takes_agents(&category) {
                    return Err(Error::Invalid(format!("{name} can't start cards by itself: Backlog, Review, Done and Cancelled columns take no agents.")));
                }
                if open.columns.get(state).is_none_or(Vec::is_empty) {
                    return Err(Error::Invalid(format!("Pick an agent for {name} before it starts cards by itself.")));
                }
                if next.is_none() {
                    return Err(Error::Invalid(format!("{name} can't start cards by itself: it has no next column for a finished card.")));
                }
                c.execute("UPDATE workflow_states SET auto = 1 WHERE id = ?1", [state])?;
            }
            w.insert("projects", project_id, serde_json::json!({ "key": key, "shared": "copy" }))?;
            Ok(())
        })
    })
}

/// Loads the shared project's rows again from Hersir Cloud's (`410 too_old`, **Load again**): the copy becomes the
/// server's at `seq`, capture off, but for the fields of changes that still wait here, and rows the server lacks are
/// deleted here unless a change of this computer that hasn't gone made them.
pub fn reload(db: &Db, ws: &str, project_id: &str, rows: &BTreeMap<String, Vec<Value>>, seq: i64) -> Result<()> {
    let schema = schema()?;
    db.write(None, |w| {
        without_capture(w, |w| {
            write_rows(w.conn(), &schema, ws, project_id, rows, false)?;
            set_loaded(w.conn(), project_id, seq, true)?;
            w.update("projects", project_id, serde_json::json!({ "reloaded": seq }))?;
            Ok(())
        })
    })
}

/// The rows of a project as Hersir Cloud has them, written here in `ORDER`. `fresh`: a copy opening (no row here yet
/// to keep or delete).
fn write_rows(c: &Connection, schema: &SharingSchema, ws: &str, project_id: &str, rows: &BTreeMap<String, Vec<Value>>, fresh: bool) -> Result<()> {
    // the project's team, and stand-ins for actors this computer doesn't know
    if let Some(p) = rows.get("projects").and_then(|l| l.iter().find(|p| p.get("id").and_then(Value::as_str) == Some(project_id)))
        && let Some(team) = p.get("team_id").and_then(Value::as_str)
    {
        ensure_team(c, team, p.get("name").and_then(Value::as_str).unwrap_or("Shared project"))?;
    }
    for (table, list) in rows {
        if schema.table(table).is_none() {
            continue;
        }
        for row in list {
            if let Value::Object(m) = row {
                ensure_actors_of(c, table, m, None)?;
            }
        }
    }
    let mut seen: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (table, t) in ordered(schema) {
        let Some(list) = rows.get(table) else { continue };
        for row in list {
            let Value::Object(m) = row else { continue };
            // HT-169: a card's label by this computer's id (its labels are written before it); one whose label isn't
            // here is left out, so it can't stop the rest
            let mut m = std::borrow::Cow::Borrowed(m);
            if table == "task_labels" {
                to_local(c, ws, table, m.to_mut())?;
                let label = m.get("label_id").and_then(Value::as_str).unwrap_or_default();
                if !c.query_row("SELECT count(*) > 0 FROM labels WHERE id = ?1", [label], |r| r.get::<_, bool>(0))? {
                    continue;
                }
            }
            let Some(row_id) = row_id_of(t, &m) else { continue };
            seen.entry(table.to_string()).or_default().insert(row_id.clone());
            let (mut skip, deleting) = if fresh { (BTreeSet::new(), false) } else { waiting_fields(c, ws, table, &row_id)? };
            if deleting {
                continue;
            }
            // a column's next column may be one written after it: set on a second pass
            if table == "workflow_states" {
                skip.insert("next_state_id".into());
            }
            // HT-169: a shared label with the name of a label of this computer's is that label here
            if table == "labels" {
                put_label(c, ws, t, &m, &skip)?;
                continue;
            }
            if table == "tasks" {
                keep_agent(c, table, &row_id, m.to_mut())?;
            }
            let version = (table == "tasks").then(|| m.get("version").and_then(Value::as_i64).unwrap_or(1));
            put_row(c, table, t, &m, version, &skip)?;
        }
        if table == "workflow_states" {
            for row in list {
                let Value::Object(m) = row else { continue };
                let Some(row_id) = row_id_of(t, m) else { continue };
                if let Some(next) = m.get("next_state_id") {
                    c.execute("UPDATE workflow_states SET next_state_id = ?2 WHERE id = ?1", params![row_id, sql_of(next)])?;
                }
            }
        }
    }
    if fresh {
        return Ok(());
    }
    // rows here the server doesn't have: deleted, newest tables first, but those a change of this computer made
    for (table, t) in ordered(schema).into_iter().rev() {
        if matches!(t.project_path(), Some(ProjectPath::Back { .. })) {
            continue;
        }
        let ids_here = rows_in_project(c, schema, table, t, project_id)?;
        let on_server = seen.get(table);
        for row_id in ids_here {
            if on_server.is_some_and(|s| s.contains(&row_id)) || has_unsent(c, ws, table, &row_id, &["insert"])? {
                continue;
            }
            drop_row(c, table, t, &row_id, false)?;
        }
    }
    Ok(())
}

/// The ids of `table`'s rows in the project here.
fn rows_in_project(c: &Connection, schema: &SharingSchema, table: &str, t: &SharedTable, project_id: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT {} FROM {} AS r WHERE {}", crate::cloud_share::row_id_sql(t, "r"), q(table), in_project(schema, table, "r", "?1", 0));
    let mut st = c.prepare(&sql)?;
    Ok(st.query_map([project_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
}

// ---- the server's answers ----

/// The outbox's change `id`: (workspace, project, tbl, row id, op, cols).
fn outbox_change(c: &Connection, id: &str) -> Result<Option<(String, Option<String>, String, String, String, Option<Value>)>> {
    Ok(c.query_row("SELECT workspace_id, project_id, tbl, row_id, op, cols_json FROM cloud_outbox WHERE id = ?1", [id], |r| {
        let cols: Option<String> = r.get(5)?;
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, cols.and_then(|j| serde_json::from_str(&j).ok())))
    }).optional()?)
}

/// Hersir Cloud took these changes: (change id, the row's version there, a new card's number). A card made here gets its
/// number. HT-186: the version stays with the sent change (its `base_version` has done its work), so the next change of the
/// same text is based on it (`cloud_share::set_bases`); the card's own version follows with the feed, which has this
/// change, and any before it, still to come.
pub fn took(db: &Db, taken: &[(String, i64, Option<String>)]) -> Result<usize> {
    if taken.is_empty() {
        return Ok(0);
    }
    db.write(None, |w| {
        without_capture(w, |w| {
            let c = w.conn();
            let mut numbered = 0;
            for (id, version, identifier) in taken {
                let Some((_, _, tbl, row_id, _, _)) = outbox_change(c, id)? else { continue };
                c.execute("UPDATE cloud_outbox SET base_version = ?2 WHERE id = ?1", params![id, version])?;
                if let Some(ident) = identifier.as_deref().filter(|i| !i.is_empty() && tbl == "tasks") {
                    crate::tasks::make_room_for_number(c, &row_id, None, ident)?;
                    let n = c.execute("UPDATE tasks SET identifier = ?2 WHERE id = ?1 AND identifier IS NOT ?2", params![row_id, ident])?;
                    if n > 0 {
                        w.update("tasks", &row_id, serde_json::json!({ "identifier": ident }))?;
                    }
                    numbered += n;
                }
            }
            Ok(numbered)
        })
    })
}

/// The outbox's line for a refusal of Hersir Cloud (research 3.3): its own sentence for a conflict of versions, a
/// delete, a role or a removal; else "Not sent: <why>. Your change is kept here."
pub fn refusal_line(error: &str, message: &str) -> String {
    let message = message.trim();
    match error {
        "version" | "deleted" | "role" | "not_member" | crate::cloud_share::LOOKS_SECRET => message.to_string(),
        _ if message.is_empty() => "Not sent. Your change is kept here.".into(),
        _ => {
            let stop = if message.ends_with(['.', '!', '?']) { "" } else { "." };
            format!("Not sent: {message}{stop} Your change is kept here.")
        }
    }
}

/// A refused change goes back to the server's row, capture off: `row` as the refusal gave it, a delete when the server
/// deleted it, and on a copy a row the server never took (a refused insert) goes. The change stays in the outbox. A
/// refusal without the row of an update: `NeedRows`, then `roll_back_from_rows`. A change the secret check held back
/// stays as it is here. HT-186: the refusal's row says its version: the card has that text here now, so **Use mine** is
/// based on it (the refused change keeps it, and the capture reads it there).
pub fn roll_back(db: &Db, change_id: &str, error: &str, row: Option<&Value>) -> Result<RollBack> {
    if error == crate::cloud_share::LOOKS_SECRET {
        return Ok(RollBack::Done);
    }
    let schema = schema()?;
    db.write(None, |w| {
        without_capture(w, |w| {
            let c = w.conn();
            let Some((ws, project, tbl, row_id, op, _)) = outbox_change(c, change_id)? else { return Ok(RollBack::Done) };
            let Some(t) = schema.table(&tbl) else { return Ok(RollBack::Done) };
            let copy = project.as_deref().is_some_and(|p| is_copy(c, p).unwrap_or(false));
            match row {
                Some(Value::Object(m)) => {
                    let mut m = m.clone();
                    for (k, v) in t.key_columns().iter().zip(key_values(t, &row_id)) {
                        m.entry(k.to_string()).or_insert(Value::String(v));
                    }
                    // HT-169: the server's row by this computer's label ids
                    to_local(c, &ws, &tbl, &mut m)?;
                    keep_agent(c, &tbl, &row_id, &mut m)?;
                    if let Some(v) = m.get("version").and_then(Value::as_i64) {
                        c.execute("UPDATE cloud_outbox SET base_version = ?2 WHERE id = ?1", params![change_id, v])?;
                    }
                    let (waiting, _) = waiting_fields(c, &ws, &tbl, &row_id)?;
                    ensure_actors_of(c, &tbl, &m, None)?;
                    if tbl == "labels" {
                        put_label(c, &ws, t, &m, &waiting)?;
                    } else {
                        put_row(c, &tbl, t, &m, None, &waiting)?;
                    }
                    Ok(RollBack::Done)
                }
                _ if error == "deleted" => {
                    drop_row(c, &tbl, t, &row_id, false)?;
                    Ok(RollBack::Done)
                }
                _ if op == "insert" => {
                    if copy {
                        drop_row(c, &tbl, t, &row_id, false)?;
                    }
                    Ok(RollBack::Done)
                }
                _ => Ok(match project {
                    Some(project_id) => RollBack::NeedRows { project_id },
                    None => RollBack::Done,
                }),
            }
        })
    })
}

/// `roll_back` with the project's rows as Hersir Cloud has them: the refused change's row as it is there, or gone here
/// when the server doesn't have it (on a copy).
pub fn roll_back_from_rows(db: &Db, change_id: &str, rows: &BTreeMap<String, Vec<Value>>) -> Result<()> {
    let schema = schema()?;
    let (tbl, row_id, project, rows) = match db.read(|c| {
        let Some((ws, project, tbl, row_id, _, _)) = outbox_change(c, change_id)? else { return Ok(None) };
        // HT-169: the server's rows by this computer's label ids
        Ok(Some((tbl, row_id, project, rows_here(c, &ws, rows)?)))
    })? {
        Some(found) => found,
        None => return Ok(()),
    };
    let Some(t) = schema.table(&tbl) else { return Ok(()) };
    let found = rows.get(&tbl).and_then(|l| l.iter().find(|r| r.as_object().and_then(|m| row_id_of(t, m)).as_deref() == Some(row_id.as_str())));
    match found {
        Some(row) => roll_back(db, change_id, "refused", Some(row)).map(drop),
        None => db.write(None, |w| {
            without_capture(w, |w| {
                if project.as_deref().is_some_and(|p| is_copy(w.conn(), p).unwrap_or(false)) {
                    drop_row(w.conn(), &tbl, t, &row_id, false)?;
                }
                Ok(())
            })
        }),
    }
}

fn is_copy(c: &Connection, project_id: &str) -> Result<bool> {
    Ok(c.query_row("SELECT count(*) > 0 FROM cloud_projects WHERE project_id = ?1 AND mode = 'copy'", [project_id], |r| r.get(0))?)
}

/// Try again of a refused insert whose row went back (a copy's row the server never took): the row is made here again
/// from the change, capture off. False when there is nothing to make.
pub(crate) fn remake(w: &Writer, tbl: &str, row_id: &str, cols: &Value) -> Result<bool> {
    let schema = schema()?;
    let (Some(t), Value::Object(m)) = (schema.table(tbl), cols) else { return Ok(false) };
    without_capture(w, |w| {
        let c = w.conn();
        let mut m = m.clone();
        for (k, v) in t.key_columns().iter().zip(key_values(t, row_id)) {
            m.entry(k.to_string()).or_insert(Value::String(v));
        }
        // a card still without its number: KEY-? may be another card's by now
        if tbl == "tasks"
            && let Some(ident) = m.get("identifier").and_then(Value::as_str).filter(|i| crate::tasks::is_unnumbered(i)).map(str::to_string)
            && let Some((key, _)) = ident.rsplit_once('-')
        {
            let taken: bool = c.query_row("SELECT count(*) > 0 FROM tasks WHERE identifier = ?1 AND id <> ?2", params![ident, row_id], |r| r.get(0))?;
            if taken {
                let free = crate::tasks::unnumbered(c, key)?;
                m.insert("identifier".into(), Value::String(free));
            }
        }
        ensure_actors_of(c, tbl, &m, None)?;
        c.execute_batch("SAVEPOINT cloud_remake")?;
        match put_row(c, tbl, t, &m, None, &BTreeSet::new()) {
            Ok(_) => {
                c.execute_batch("RELEASE cloud_remake")?;
                Ok(true)
            }
            Err(_) => {
                c.execute_batch("ROLLBACK TO cloud_remake; RELEASE cloud_remake")?;
                Ok(false)
            }
        }
    })
}

// ---- you as a member ----

/// You here: `you_id`, and your member actors in the workspaces open here.
pub fn you_ids(db: &Db, you_id: &str) -> Vec<String> {
    let mut out = vec![you_id.to_string()];
    let more: Vec<String> = db.read(|c| {
        let mut st = c.prepare("SELECT actor_id FROM cloud_members WHERE is_you = 1 ORDER BY member_id")?;
        Ok(st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?)
    }).unwrap_or_default();
    for m in more {
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// Your member actor in `ws` (`id = member_id`), made when it isn't here yet, with your name here; your member id there.
fn you_member(c: &Connection, ws: &str) -> Result<Option<String>> {
    let Some((member_id, role)) = c.query_row("SELECT member_id, role FROM cloud_workspaces WHERE id = ?1", [ws], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .optional()? else { return Ok(None) };
    if member_id.is_empty() {
        return Ok(None);
    }
    let known: bool = c.query_row("SELECT count(*) > 0 FROM actors WHERE id = ?1", [&member_id], |r| r.get(0))?;
    if !known {
        let name: String = match local_you(c)? {
            Some(you) => c.query_row("SELECT name FROM actors WHERE id = ?1", [you], |r| r.get(0))?,
            None => "You".into(),
        };
        let now = ids::now_ms();
        let handle = crate::util::unique_handle(c, &format!("{}-member", handle_of(&name)))?;
        c.execute("INSERT INTO actors(id, created_at, updated_at, org_id, kind, name, handle) VALUES (?1, ?2, ?2, ?3, 'person', ?4, ?5)",
                  params![member_id, now, crate::util::org_id(c)?, name, handle])?;
    }
    c.execute("INSERT INTO cloud_members(member_id, workspace_id, actor_id, role, is_you) VALUES (?1, ?2, ?1, ?3, 1)
               ON CONFLICT(member_id) DO UPDATE SET is_you = 1, workspace_id = excluded.workspace_id", params![member_id, ws, role])?;
    Ok(Some(member_id))
}

/// Your member actor where a shared row names you here: in `cols` (a change going up, or a project's rows) and in the
/// row itself, capture off, so a card's assignee, owner or comment's author is the same id on every copy. True when
/// anything changed.
pub(crate) fn to_members_in(w: &Writer, ws: &str, tbl: &str, row_id: &str, cols: &mut Value) -> Result<bool> {
    let c = w.conn();
    let Some(you) = local_you(c)? else { return Ok(false) };
    let Value::Object(m) = cols else { return Ok(false) };
    let named: Vec<String> = actor_columns(c, tbl)?.into_iter().filter(|col| m.get(col).and_then(Value::as_str) == Some(you.as_str())).collect();
    if named.is_empty() {
        return Ok(false);
    }
    let Some(member) = you_member(c, ws)? else { return Ok(false) };
    let schema = schema()?;
    let Some(t) = schema.table(tbl) else { return Ok(false) };
    for col in &named {
        m.insert(col.clone(), Value::String(member.clone()));
        let mut vals: Vec<Sql> = vec![Sql::Text(member.clone()), Sql::Text(you.clone())];
        vals.extend(key_values(t, row_id).into_iter().map(Sql::Text));
        without_capture(w, |w| {
            w.conn().execute(&format!("UPDATE {} SET {} = ?1 WHERE {} = ?2 AND {}", q(tbl), q(col), q(col), key_where(t, 3)), params_from_iter(vals))?;
            Ok(())
        })?;
    }
    Ok(true)
}

/// `to_members_in` for the changes waiting to go: each change's columns, here and in the outbox. HT-186: an assignee that
/// is no member goes as nobody (`assignee_up`), only in what goes: the card here keeps this computer's agent.
pub fn to_members(db: &Db, changes: &mut [crate::cloud_share::Change]) -> Result<()> {
    db.write(None, |w| {
        for ch in changes.iter_mut() {
            let Some(cols) = ch.cols.as_mut() else { continue };
            if to_members_in(w, &ch.workspace_id, &ch.tbl, &ch.row_id, cols)? {
                w.conn().execute("UPDATE cloud_outbox SET cols_json = ?2 WHERE id = ?1", params![ch.id, cols.to_string()])?;
            }
            if ch.tbl == "tasks"
                && let Value::Object(m) = cols
            {
                assignee_up(w.conn(), &ch.workspace_id, m)?;
            }
        }
        Ok(())
    })
}

// ---- members ----

/// The workspace's members as Hersir Cloud lists them, here: each a person actor with `id = member_id` (named, or named
/// again), your own `is_you`; members no longer listed leave `cloud_members` and their actors are archived (the cards
/// they have stay theirs). True when anything changed.
pub fn set_members(db: &Db, ws: &str, list: &[MemberIn]) -> Result<bool> {
    db.write(None, |w| {
        let c = w.conn();
        let me: String = c.query_row("SELECT member_id FROM cloud_workspaces WHERE id = ?1", [ws], |r| r.get(0)).optional()?.unwrap_or_default();
        let org = crate::util::org_id(c)?;
        let now = ids::now_ms();
        let mut changed = false;
        for m in list.iter().filter(|m| !m.member_id.trim().is_empty()) {
            let name = if m.name.trim().is_empty() { m.email.split('@').next().unwrap_or("Member").to_string() } else { m.name.trim().to_string() };
            let email = Some(m.email.trim()).filter(|e| !e.is_empty());
            let had: Option<(String, Option<String>, String, Option<i64>)> = c.query_row(
                "SELECT name, email, kind, deleted_at FROM actors WHERE id = ?1", [&m.member_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
            match had {
                Some((n, e, kind, deleted)) => {
                    if n != name || e.as_deref() != email || kind != "person" || deleted.is_some() {
                        c.execute("UPDATE actors SET name = ?2, email = ?3, kind = 'person', deleted_at = NULL, status = 'active', updated_at = ?4,
                                   version = version + 1 WHERE id = ?1", params![m.member_id, name, email, now])?;
                        changed = true;
                    }
                }
                None => {
                    let handle = crate::util::unique_handle(c, &handle_of(&name))?;
                    c.execute("INSERT INTO actors(id, created_at, updated_at, org_id, kind, name, handle, email) VALUES (?1, ?2, ?2, ?3, 'person', ?4, ?5, ?6)",
                              params![m.member_id, now, org, name, handle, email])?;
                    changed = true;
                }
            }
            let is_you = m.member_id == me;
            let n = c.execute("INSERT INTO cloud_members(member_id, workspace_id, actor_id, role, is_you) VALUES (?1, ?2, ?1, ?3, ?4)
                               ON CONFLICT(member_id) DO UPDATE SET workspace_id = excluded.workspace_id, role = excluded.role, is_you = excluded.is_you
                               WHERE role IS NOT excluded.role OR is_you IS NOT excluded.is_you OR workspace_id IS NOT excluded.workspace_id",
                              params![m.member_id, ws, m.role, is_you])?;
            changed |= n > 0;
        }
        let listed: Vec<&str> = list.iter().map(|m| m.member_id.as_str()).collect();
        let gone: Vec<String> = {
            let mut st = c.prepare("SELECT member_id FROM cloud_members WHERE workspace_id = ?1")?;
            st.query_map([ws], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter().filter(|id| !listed.contains(&id.as_str())).collect()
        };
        for id in gone {
            c.execute("DELETE FROM cloud_members WHERE member_id = ?1", [&id])?;
            c.execute("UPDATE actors SET status = 'archived', updated_at = ?2 WHERE id = ?1 AND kind = 'person'", params![id, now])?;
            changed = true;
        }
        if changed {
            w.update("cloud_members", ws, serde_json::json!({ "members": list.len() }))?;
        }
        Ok(changed)
    })
}

/// The workspace's members here, by name, with whether each is you.
pub fn members(db: &Db, ws: &str) -> Result<Vec<Member>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT m.member_id, m.actor_id, COALESCE(a.name, ''), m.role, m.is_you FROM cloud_members m
                                LEFT JOIN actors a ON a.id = m.actor_id WHERE m.workspace_id = ?1 ORDER BY a.name COLLATE NOCASE, m.member_id")?;
        Ok(st.query_map([ws], |r| Ok(Member {
            member_id: r.get(0)?, actor_id: r.get(1)?, name: r.get(2)?, role: r.get(3)?, is_you: r.get::<_, i64>(4)? != 0,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

// ---- a removal ----

/// One copy's rows go from this computer, capture off (the caller's): a row this computer still points at stays marked
/// deleted with its texts emptied; `own_labels` stay.
fn wipe_project(c: &Connection, schema: &SharingSchema, pid: &str, team: Option<&str>, own_labels: &BTreeSet<String>) -> Result<()> {
    // every row first, then deleted newest tables first
    let mut found: Vec<(&str, &SharedTable, Vec<String>)> = Vec::new();
    for (table, t) in ordered(schema) {
        found.push((table, t, rows_in_project(c, schema, table, t, pid)?));
    }
    for (table, t, ids) in found.into_iter().rev() {
        let back = matches!(t.project_path(), Some(ProjectPath::Back { .. }));
        for id in ids {
            if back && table == "labels" && own_labels.contains(&id) {
                continue;
            }
            if back {
                // a label or a client of this computer's own projects too: only when nothing points at it
                c.execute_batch("SAVEPOINT cloud_back")?;
                let keys = key_values(t, &id);
                if c.execute(&format!("DELETE FROM {} WHERE {}", q(table), key_where(t, 1)), params_from_iter(keys.iter())).is_ok() {
                    c.execute_batch("RELEASE cloud_back")?;
                } else {
                    c.execute_batch("ROLLBACK TO cloud_back; RELEASE cloud_back")?;
                }
                continue;
            }
            if table == "projects" || table == "repos" {
                continue;
            }
            drop_row(c, table, t, &id, true)?;
        }
    }
    if let Some(team) = team {
        c.execute("DELETE FROM column_agents WHERE state_id IN (SELECT id FROM workflow_states WHERE team_id = ?1)", [team])?;
    }
    c.execute("DELETE FROM cloud_projects WHERE project_id = ?1", [pid])?;
    if let Some(repos) = schema.table("repos") {
        for id in rows_in_project(c, schema, "repos", repos, pid)? {
            drop_row(c, "repos", repos, &id, true)?;
        }
    }
    if let Some(projects) = schema.table("projects") {
        drop_row(c, "projects", projects, pid, true)?;
    }
    if let Some(team) = team {
        // the copy's columns and team, when no project of this computer uses them
        let used: bool = c.query_row("SELECT count(*) > 0 FROM projects WHERE team_id = ?1", [team], |r| r.get(0))?;
        if !used {
            c.execute_batch("SAVEPOINT cloud_team")?;
            let gone = c.execute("DELETE FROM workflow_states WHERE team_id = ?1", [team])
                .and_then(|_| c.execute("DELETE FROM team_members WHERE team_id = ?1", [team]))
                .and_then(|_| c.execute("DELETE FROM teams WHERE id = ?1", [team]));
            if gone.is_ok() {
                c.execute_batch("RELEASE cloud_team")?;
            } else {
                c.execute_batch("ROLLBACK TO cloud_team; RELEASE cloud_team")?;
            }
        }
    }
    Ok(())
}

/// HT-186: the project is no longer shared with the workspace, so its copy goes from this computer (the feed's
/// `shared_projects` delete), with what waited for it. The computer it lives on keeps it (`cloud_share::unshare`). Its key,
/// or None when it isn't a copy here.
pub fn drop_copy(db: &Db, project_id: &str) -> Result<Option<String>> {
    let schema = schema()?;
    db.write(None, |w| {
        without_capture(w, |w| {
            let c = w.conn();
            let found: Option<(String, String, Option<String>)> = c.query_row(
                "SELECT cp.workspace_id, COALESCE(p.key, ''), p.team_id FROM cloud_projects cp LEFT JOIN projects p ON p.id = cp.project_id
                 WHERE cp.project_id = ?1 AND cp.mode = 'copy'", [project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            let Some((ws, key, team)) = found else { return Ok(None) };
            let own_labels: BTreeSet<String> = label_map(c, &ws)?.here.into_values().collect();
            c.execute("DELETE FROM cloud_outbox WHERE project_id = ?1 AND sent_at IS NULL", [project_id])?;
            wipe_project(c, &schema, project_id, team.as_deref(), &own_labels)?;
            w.delete("cloud_projects", project_id)?;
            Ok(Some(key))
        })
    })
}

/// You were removed from the workspace, or it closed here: its copies go from this computer (their rows; a row this
/// computer still points at, such as a card with runs here, stays marked deleted with its texts emptied), with its
/// members. The projects this computer shared stay here, no longer shared. The keys of the copies that went.
pub(crate) fn wipe_in(w: &Writer, ws: &str) -> Result<Vec<String>> {
    let schema = schema()?;
    without_capture(w, |w| {
        let c = w.conn();
        let copies: Vec<(String, String, Option<String>)> = {
            let mut st = c.prepare("SELECT cp.project_id, COALESCE(p.key, ''), p.team_id FROM cloud_projects cp LEFT JOIN projects p ON p.id = cp.project_id
                                    WHERE cp.workspace_id = ?1 AND cp.mode = 'copy'")?;
            st.query_map([ws], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut keys = Vec::new();
        // HT-169: this computer's own labels that a shared label of the workspace was merged with stay
        let mut maps = label_maps(c)?;
        let own_labels: BTreeSet<String> = maps.remove(ws).map(|m| m.here.into_values().collect()).unwrap_or_default();
        for (pid, key, team) in copies {
            wipe_project(c, &schema, &pid, team.as_deref(), &own_labels)?;
            keys.push(key);
        }
        // its members
        let members: Vec<String> = {
            let mut st = c.prepare("SELECT actor_id FROM cloud_members WHERE workspace_id = ?1")?;
            st.query_map([ws], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        c.execute("DELETE FROM cloud_members WHERE workspace_id = ?1", [ws])?;
        for a in members {
            c.execute_batch("SAVEPOINT cloud_member")?;
            if c.execute("DELETE FROM actors WHERE id = ?1 AND kind = 'person'", [&a]).is_ok() {
                c.execute_batch("RELEASE cloud_member")?;
            } else {
                c.execute_batch("ROLLBACK TO cloud_member; RELEASE cloud_member")?;
                c.execute("UPDATE actors SET status = 'archived', deleted_at = coalesce(deleted_at, ?2) WHERE id = ?1", params![a, ids::now_ms()])?;
            }
        }
        c.execute("DELETE FROM cloud_audit_heads WHERE workspace_id = ?1", [ws])?;
        // HT-169: its labels' ids here and there
        if label_maps(c)?.contains_key(ws) {
            crate::settings::set_conn(c, LABELS_KEY, &maps)?;
        }
        if !keys.is_empty() {
            w.delete("cloud_projects", ws)?;
        }
        Ok(keys)
    })
}

// ---- the daily check (risk 5) ----

/// When the shared project was last checked against Hersir Cloud's copy (ms), if ever.
pub fn checked_at(db: &Db, project_id: &str) -> Result<Option<i64>> {
    let map: BTreeMap<String, i64> = crate::settings::get(db, CHECKED_KEY)?.unwrap_or_default();
    Ok(map.get(project_id).copied())
}

/// The shared project was checked at `at`.
pub fn set_checked(db: &Db, project_id: &str, at: i64) -> Result<()> {
    let mut map: BTreeMap<String, i64> = crate::settings::get(db, CHECKED_KEY)?.unwrap_or_default();
    let shared: Vec<String> = crate::cloud_share::shared_projects(db)?.into_iter().map(|p| p.project_id).collect();
    map.retain(|k, _| shared.contains(k));
    map.insert(project_id.to_string(), at);
    crate::settings::set(db, CHECKED_KEY, &map)
}

/// A row's fields as they are compared: every column the schema sends, a missing one empty, numbers as numbers.
fn normal(t: &SharedTable, row: &Map<String, Value>) -> Vec<(String, Value)> {
    t.columns().into_iter().map(|c| {
        let v = match row.get(c) {
            None | Some(Value::Null) => Value::Null,
            Some(Value::Number(n)) => n.as_f64().map(Value::from).unwrap_or(Value::Null),
            Some(Value::Bool(b)) => Value::from(f64::from(u8::from(*b))),
            Some(v) => v.clone(),
        };
        (c.to_string(), v)
    }).collect()
}

/// The daily check of a shared project here against `server` (its rows from `GET …/projects/{id}/rows`): the rows each
/// side has and those that differ, leaving out the rows with a change of this computer that hasn't gone.
pub fn check(db: &Db, ws: &str, project_id: &str, server: &BTreeMap<String, Vec<Value>>) -> Result<Drift> {
    let schema = schema()?;
    db.read(|c| {
        let here = crate::cloud_share::project_rows(c, project_id)?;
        let mut drift = Drift::default();
        let unsent: BTreeSet<(String, String)> = {
            let mut st = c.prepare("SELECT tbl, row_id FROM cloud_outbox WHERE workspace_id = ?1 AND sent_at IS NULL")?;
            st.query_map([ws], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let agents: BTreeSet<String> = {
            let mut st = c.prepare("SELECT id FROM actors WHERE kind = 'agent'")?;
            st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let index = |rows: &BTreeMap<String, Vec<Value>>| -> BTreeMap<(String, String), Vec<(String, Value)>> {
            let mut out = BTreeMap::new();
            for (tbl, list) in rows {
                let Some(t) = schema.table(tbl) else { continue };
                for row in list {
                    let Some(m) = row.as_object() else { continue };
                    let Some(id) = row_id_of(t, m) else { continue };
                    if unsent.contains(&(tbl.clone(), id.clone())) {
                        continue;
                    }
                    let mut m = std::borrow::Cow::Borrowed(m);
                    if tbl == "tasks" && m.get("assignee_actor_id").and_then(Value::as_str).is_some_and(|a| agents.contains(a)) {
                        // HT-186: this computer's agent is nobody there
                        m.to_mut().insert("assignee_actor_id".into(), Value::Null);
                    }
                    out.insert((tbl.clone(), id), normal(t, &m));
                }
            }
            out
        };
        let mut mine = index(&here);
        // HT-169: the server's by this computer's label ids, a label merged with one here as this computer has it
        let theirs = index(&rows_here(c, ws, server)?);
        // a row only marked deleted here (something of this computer still points at it) that the server deleted
        mine.retain(|k, row| theirs.contains_key(k) || !row.iter().any(|(c, v)| c == "deleted_at" && !v.is_null()));
        drift.here = mine.len();
        drift.server = theirs.len();
        let all: BTreeSet<&(String, String)> = mine.keys().chain(theirs.keys()).collect();
        for k in all {
            if mine.get(k) != theirs.get(k) && drift.rows.len() < 20 {
                drift.rows.push(format!("{} {}", k.0, k.1));
            }
        }
        Ok(drift)
    })
}

// ---- the audit heads ----

/// The day of the newest audit head kept for `ws`.
pub fn last_head_day(db: &Db, ws: &str) -> Result<Option<String>> {
    db.read(|c| Ok(c.query_row("SELECT max(day) FROM cloud_audit_heads WHERE workspace_id = ?1", [ws], |r| r.get(0))?))
}

/// Keeps the audit log's signed daily heads Hersir Cloud gave: (day, seq, hash, sig). A day kept already stays as it
/// was kept; one that comes back different is counted (the log changed after its head was signed). (new, differing).
pub fn keep_heads(db: &Db, ws: &str, heads: &[(String, i64, String, String)]) -> Result<(usize, usize)> {
    db.write(None, |w| {
        let c = w.conn();
        let (mut new, mut differ) = (0, 0);
        for (day, seq, hash, sig) in heads {
            let had: Option<(i64, String, String)> = c.query_row("SELECT seq, hash, sig FROM cloud_audit_heads WHERE workspace_id = ?1 AND day = ?2",
                params![ws, day], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            match had {
                Some(h) if h != (*seq, hash.clone(), sig.clone()) => differ += 1,
                Some(_) => {}
                None => {
                    c.execute("INSERT INTO cloud_audit_heads(workspace_id, day, seq, hash, sig) VALUES (?1, ?2, ?3, ?4, ?5)", params![ws, day, seq, hash, sig])?;
                    new += 1;
                }
            }
        }
        Ok((new, differ))
    })
}
