//! The fake Hersir Cloud's Teams (HT-136; research 5.3, the contract with HC-c), part of `fake`:
//!
//! - `GET /workspaces` (phase 1): the account's workspaces where it is an active member, with its role and member id;
//! - `POST /workspaces/{ws}/devices` and `DELETE …/devices/{device_id}`: a computer opens or closes the workspace;
//! - `POST /workspaces/{ws}/projects` (member and up; `409 exists` when the key or the project is shared there already;
//!   every row's table and columns on the sharing schema's `shared`, its project the one shared, no text that looks
//!   secret: `422 invalid` and `422 looks_secret`), `DELETE …/projects/{project_id}` (the member who shared it, an owner or
//!   an admin) and `GET …/projects/{project_id}/rows` (every role);
//! - `POST /workspaces/{ws}/changes` (phase 2: only the computer that shared a row's project writes it; a viewer never):
//!   each change accepted, with its place in the feed and the row's version, or refused with `invalid`, `role`,
//!   `looks_secret`, `version` (a base version older than one already taken for the row), `deleted` or `not_found`; a
//!   change sent again (same id) gets its first answer;
//! - `GET /workspaces/{ws}/changes?after=<seq>&limit=500` (every role; `410 too_old` before `forget_changes`' seq);
//! - `403 not_member` for a removed member or an account that never was one, `403 role` ("Your role in Yotech can't do
//!   this."), `426 update_hersir` for a sharing version older than the oldest it takes (`set_sharing_versions`);
//! - Reverb: `private-workspace.<ws>` for its active members' computers (`/broadcasting/auth`), with `ws.changed { seq }`
//!   after every accepted change, share and stop, and `members.changed {}`; on the account's channel,
//!   `workspaces.changed {}` and `member.removed { workspace_id }`.
//!
//! Everything a computer sends to the Teams calls is kept as it came (`workspace_received`), so a test reads what left.
use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use gizai_core::sharing::{ProjectPath, SharingSchema};

use super::{FakeCloud, Reply, Shared, State, invalid, not_found};
use crate::util::{hex, random};

/// A workspace a test made (`FakeCloud::add_workspace`): its id, and the member id of the account it was made for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeWorkspace {
    pub id: String,
    pub member_id: String,
}

#[derive(Default)]
pub(super) struct TeamsState {
    workspaces: Vec<Ws>,
    /// The sharing versions taken: `oldest` to `newest` (None: the schema this build carries, both).
    versions: Option<(u32, u32)>,
}

struct Ws {
    id: String,
    name: String,
    status: String,
    seats: i64,
    members: Vec<MemberState>,
    /// The computers that opened it.
    devices: Vec<String>,
    projects: Vec<ProjectState>,
    /// The true copy: (tbl, row_id) → the row.
    rows: BTreeMap<(String, String), RowState>,
    feed: Vec<FeedState>,
    seq: i64,
    /// Changes up to this seq are forgotten: asking after an older one is `410 too_old`.
    forgotten: i64,
    /// Change id → its first answer (seq, version), so one sent again is answered the same.
    taken: HashMap<String, (i64, i64)>,
    /// Every Teams body computers sent, as it came: (method, path, body).
    received: Vec<(String, String, Value)>,
}

struct MemberState {
    account: String,
    member_id: String,
    role: String,
    removed: bool,
}

struct ProjectState {
    project_id: String,
    key: String,
    device: String,
    member_id: String,
    stopped: bool,
}

struct RowState {
    project_id: Option<String>,
    version: i64,
    /// The newest base version a change of this row came with.
    base: Option<i64>,
    body: Map<String, Value>,
    deleted: bool,
}

struct FeedState {
    seq: i64,
    id: String,
    member_id: String,
    tbl: String,
    row_id: String,
    op: String,
    cols: Option<Value>,
}

fn new_id() -> String {
    let b = random::<16>().unwrap_or([7; 16]);
    let h = hex(&b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

fn schema() -> SharingSchema {
    SharingSchema::load().expect("the sharing schema this build carries reads")
}

fn role_refused(name: &str) -> Reply {
    Reply::error(403, "role", &format!("Your role in {name} can't do this."))
}

fn not_member(name: &str) -> Reply {
    Reply::error(403, "not_member", &format!("You aren't a member of {name}."))
}

/// Whether `account` is an active member of workspace `ws` (Reverb's channel rule too).
pub(super) fn member_active(s: &State, ws: &str, account: &str) -> bool {
    s.teams.workspaces.iter().any(|w| w.id == ws && w.members.iter().any(|m| m.account == account && !m.removed))
}

impl Ws {
    fn member(&self, account: &str) -> Option<&MemberState> {
        self.members.iter().find(|m| m.account == account && !m.removed)
    }

    fn project(&self, project_id: &str) -> Option<&ProjectState> {
        self.projects.iter().find(|p| p.project_id == project_id && !p.stopped)
    }

    /// The project a row is in, by the schema's `project` of its table: from the row's own column, or the row it points
    /// at on this copy; None for a path backwards (a label, a client, a column), which can be in several.
    fn project_of(&self, schema: &SharingSchema, tbl: &str, body: &Map<String, Value>) -> Option<String> {
        let t = schema.table(tbl)?;
        match t.project_path()? {
            ProjectPath::Column(c) => body.get(c).and_then(Value::as_str).map(str::to_string),
            ProjectPath::Via { column, table, target } => {
                let key = body.get(column).and_then(Value::as_str)?;
                let row = self.rows.get(&(table.to_string(), key.to_string()))?;
                row.body.get(target).and_then(Value::as_str).map(str::to_string)
            }
            ProjectPath::Back { .. } => None,
        }
    }

    fn changed(&mut self, s_relay: &super::relay::RelayState) {
        s_relay.broadcast_on(&format!("private-workspace.{}", self.id), "ws.changed", &json!({ "seq": self.seq }));
    }
}

/// The columns `body` has that `tbl` doesn't send; a row of a table not on `shared` names the table.
fn off_schema(schema: &SharingSchema, tbl: &str, body: &Map<String, Value>) -> Option<String> {
    let Some(t) = schema.table(tbl) else { return Some(format!("{tbl} isn't shared.")) };
    let cols = t.columns();
    body.keys().find(|k| !cols.contains(&k.as_str())).map(|k| format!("{tbl}.{k} isn't shared."))
}

fn row_id_of(schema: &SharingSchema, tbl: &str, body: &Map<String, Value>) -> Option<String> {
    let t = schema.table(tbl)?;
    let parts: Option<Vec<String>> = t.key_columns().iter().map(|k| body.get(*k).and_then(Value::as_str).map(str::to_string)).collect();
    parts.map(|p| p.join(","))
}

fn looks_secret(v: &Value) -> bool {
    gizai_core::cloud_share::cols_look_secret(v)
}

// ---- what a test can do ----

impl FakeCloud {
    /// A new workspace `name` with `account_id` as its owner (active, 5 seats); the account hears `workspaces.changed`.
    pub fn add_workspace(&self, account_id: &str, name: &str) -> FakeWorkspace {
        let mut s = self.state();
        let id = new_id();
        let member_id = new_id();
        s.teams.workspaces.push(Ws {
            id: id.clone(),
            name: name.to_string(),
            status: "active".into(),
            seats: 5,
            members: vec![MemberState { account: account_id.to_string(), member_id: member_id.clone(), role: "owner".into(), removed: false }],
            devices: vec![],
            projects: vec![],
            rows: BTreeMap::new(),
            feed: vec![],
            seq: 0,
            forgotten: 0,
            taken: HashMap::new(),
            received: vec![],
        });
        s.relay.broadcast(account_id, "workspaces.changed", &json!({}), None);
        FakeWorkspace { id, member_id }
    }

    /// `account_id` joins workspace `ws` with `role`; its member id. The workspace hears `members.changed`, the account
    /// `workspaces.changed`.
    pub fn add_member(&self, ws: &str, account_id: &str, role: &str) -> String {
        let mut s = self.state();
        let member_id = new_id();
        let Some(w) = s.teams.workspaces.iter_mut().find(|w| w.id == ws) else { return member_id };
        w.members.push(MemberState { account: account_id.to_string(), member_id: member_id.clone(), role: role.to_string(), removed: false });
        s.relay.broadcast_on(&format!("private-workspace.{ws}"), "members.changed", &json!({}));
        s.relay.broadcast(account_id, "workspaces.changed", &json!({}), None);
        member_id
    }

    /// `account_id`'s role in `ws` becomes `role`.
    pub fn set_role(&self, ws: &str, account_id: &str, role: &str) {
        let mut s = self.state();
        if let Some(m) = s.teams.workspaces.iter_mut().find(|w| w.id == ws)
            .and_then(|w| w.members.iter_mut().find(|m| m.account == account_id && !m.removed))
        {
            m.role = role.to_string();
        }
        s.relay.broadcast_on(&format!("private-workspace.{ws}"), "members.changed", &json!({}));
        s.relay.broadcast(account_id, "workspaces.changed", &json!({}), None);
    }

    /// `account_id` is removed from `ws`: its next call there is `403 not_member`, its computers leave the workspace's
    /// channel, and it hears `member.removed { workspace_id }`.
    pub fn remove_member(&self, ws: &str, account_id: &str) {
        let mut s = self.state();
        if let Some(m) = s.teams.workspaces.iter_mut().find(|w| w.id == ws)
            .and_then(|w| w.members.iter_mut().find(|m| m.account == account_id && !m.removed))
        {
            m.removed = true;
        }
        let devices: Vec<String> = s.devices.iter().filter(|d| d.account == account_id).map(|d| d.id.clone()).collect();
        s.relay.leave_channel(&format!("private-workspace.{ws}"), &devices);
        s.relay.broadcast_on(&format!("private-workspace.{ws}"), "members.changed", &json!({}));
        s.relay.broadcast(account_id, "member.removed", &json!({ "workspace_id": ws }), None);
    }

    /// The sharing versions it takes, `oldest` to `newest`: an older one is `426 update_hersir`.
    pub fn set_sharing_versions(&self, oldest: u32, newest: u32) {
        self.state().teams.versions = Some((oldest, newest));
    }

    /// Forgets `ws`'s changes up to `seq`: asking for changes after an older one is `410 too_old`.
    pub fn forget_changes(&self, ws: &str, seq: i64) {
        if let Some(w) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws) {
            w.forgotten = w.forgotten.max(seq);
        }
    }

    /// Plays another writer: the row's version goes up, and a change with an older base version is `409 version`.
    pub fn touch_row(&self, ws: &str, tbl: &str, row_id: &str) {
        if let Some(r) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws)
            .and_then(|w| w.rows.get_mut(&(tbl.to_string(), row_id.to_string())))
        {
            r.version += 1;
            r.base = Some(i64::MAX);
        }
    }

    /// `ws`'s true copy: every row that isn't deleted, by table, each with its key and fields.
    pub fn workspace_rows(&self, ws: &str) -> BTreeMap<String, Vec<Value>> {
        let s = self.state();
        let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        if let Some(w) = s.teams.workspaces.iter().find(|w| w.id == ws) {
            for ((tbl, _), r) in &w.rows {
                if !r.deleted {
                    out.entry(tbl.clone()).or_default().push(Value::Object(r.body.clone()));
                }
            }
        }
        out
    }

    /// One row of `ws`'s copy (a deleted one too), with `version` and `deleted` beside its body.
    pub fn workspace_row(&self, ws: &str, tbl: &str, row_id: &str) -> Option<Value> {
        let s = self.state();
        let w = s.teams.workspaces.iter().find(|w| w.id == ws)?;
        let r = w.rows.get(&(tbl.to_string(), row_id.to_string()))?;
        Some(json!({ "body": r.body, "version": r.version, "deleted": r.deleted, "project_id": r.project_id }))
    }

    /// `ws`'s feed, oldest first, as `GET /changes` gives it.
    pub fn workspace_changes(&self, ws: &str) -> Vec<Value> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.feed.iter().map(feed_json).collect()).unwrap_or_default()
    }

    /// The projects shared with `ws`, as (project id, key, stopped).
    pub fn workspace_projects(&self, ws: &str) -> Vec<(String, String, bool)> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws)
            .map(|w| w.projects.iter().map(|p| (p.project_id.clone(), p.key.clone(), p.stopped)).collect()).unwrap_or_default()
    }

    /// The computers that have `ws` open.
    pub fn workspace_devices(&self, ws: &str) -> Vec<String> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.devices.clone()).unwrap_or_default()
    }

    /// Every body computers sent to `ws`'s Teams calls, as it came, oldest first: (method, path under the workspace,
    /// body). A test reads what left a computer here.
    pub fn workspace_received(&self, ws: &str) -> Vec<(String, String, Value)> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.received.clone()).unwrap_or_default()
    }
}

fn feed_json(f: &FeedState) -> Value {
    json!({ "seq": f.seq, "id": f.id, "member_id": f.member_id, "agent": Value::Null, "tbl": f.tbl, "row_id": f.row_id,
            "op": f.op, "cols": f.cols })
}

// ---- the calls ----

/// A Teams call, or None for a call that isn't one.
pub(super) fn api(shared: &Shared, method: &str, parts: &[&str], account: &str, device: &str, body: &Value,
                  query: &HashMap<String, String>) -> Option<Reply> {
    if parts.first() != Some(&"workspaces") {
        return None;
    }
    let mut s = shared.state();
    if method == "GET" && parts.len() == 1 {
        let list: Vec<Value> = s.teams.workspaces.iter().filter_map(|w| {
            let m = w.member(account)?;
            Some(json!({ "id": w.id, "name": w.name, "role": m.role, "member_id": m.member_id, "seats": w.seats, "status": w.status }))
        }).collect();
        return Some(Reply::json(200, &Value::Array(list)));
    }
    let ws_id = parts.get(1)?.to_string();
    let rest: Vec<&str> = parts[2..].to_vec();
    let versions = s.teams.versions;
    let state = &mut *s;
    let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == ws_id) else {
        return Some(not_found("There is no such workspace."));
    };
    if !matches!(method, "GET") {
        w.received.push((method.to_string(), format!("/{}", rest.join("/")), body.clone()));
    }
    let Some(me) = w.member(account) else { return Some(not_member(&w.name)) };
    let (role, member_id) = (me.role.clone(), me.member_id.clone());
    let writer = matches!(role.as_str(), "owner" | "admin" | "member");
    let schema = schema();
    let (oldest, newest) = versions.unwrap_or((schema.version, schema.version));
    let version_refused = |v: Option<u64>| -> Option<Reply> {
        let v = v? as u32;
        if v < oldest {
            return Some(Reply::error(426, "update_hersir", "Update Hersir to share projects with this workspace."));
        }
        if v > newest {
            return Some(invalid("This sharing version is newer than Hersir Cloud's."));
        }
        None
    };
    let relay = &state.relay;
    Some(match (method, rest.as_slice()) {
        ("POST", ["devices"]) => {
            if !w.devices.iter().any(|d| d == device) {
                w.devices.push(device.to_string());
            }
            Reply::empty(204)
        }
        ("DELETE", ["devices", id]) => {
            if !id.eq_ignore_ascii_case(device) {
                return Some(Reply::error(403, "not_yours", "Only that computer can close the workspace there."));
            }
            w.devices.retain(|d| !d.eq_ignore_ascii_case(id));
            Reply::empty(204)
        }
        ("POST", ["projects"]) => {
            if !writer {
                return Some(role_refused(&w.name));
            }
            let text = |k: &str| body.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
            let (Some(project_id), Some(key)) = (text("project_id"), text("key")) else {
                return Some(invalid("project_id and key are needed."));
            };
            if let Some(r) = version_refused(body.get("sharing_version").and_then(Value::as_u64)) {
                return Some(r);
            }
            if body.get("sharing_version").and_then(Value::as_u64).is_none() {
                return Some(invalid("sharing_version is needed."));
            }
            if w.projects.iter().any(|p| !p.stopped && (p.key.eq_ignore_ascii_case(&key) || p.project_id == project_id)) {
                return Some(Reply::error(409, "exists", &format!("{} has a project {key} already.", w.name)));
            }
            let Some(rows) = body.get("rows").and_then(Value::as_object) else { return Some(invalid("rows is needed.")) };
            let mut new_rows = Vec::new();
            for (tbl, list) in rows {
                let Some(list) = list.as_array() else { return Some(invalid(&format!("rows.{tbl} isn't a list."))) };
                for row in list {
                    let Some(b) = row.as_object() else { return Some(invalid(&format!("A row of {tbl} isn't an object."))) };
                    if let Some(why) = off_schema(&schema, tbl, b) {
                        return Some(invalid(&why));
                    }
                    let Some(row_id) = row_id_of(&schema, tbl, b) else { return Some(invalid(&format!("A row of {tbl} has no key."))) };
                    if looks_secret(row) {
                        return Some(Reply::error(422, "looks_secret", "A row looks like it holds a secret, so Hersir Cloud didn't take the project."));
                    }
                    let in_project = w.project_of(&schema, tbl, b);
                    if in_project.as_ref().is_some_and(|p| *p != project_id) {
                        return Some(invalid(&format!("A row of {tbl} is in another project.")));
                    }
                    new_rows.push((tbl.clone(), row_id, b.clone()));
                }
            }
            w.seq += 1;
            for (tbl, row_id, b) in new_rows {
                w.rows.insert((tbl, row_id), RowState { project_id: Some(project_id.clone()), version: 1, base: None, body: b, deleted: false });
            }
            w.projects.push(ProjectState { project_id, key, device: device.to_string(), member_id, stopped: false });
            w.changed(relay);
            Reply::json(200, &json!({ "seq": w.seq }))
        }
        ("DELETE", ["projects", pid]) => {
            let Some(p) = w.project(pid) else { return Some(not_found("This project isn't shared with this workspace.")) };
            if !(matches!(role.as_str(), "owner" | "admin") || p.member_id == member_id) {
                return Some(role_refused(&w.name));
            }
            let pid = pid.to_string();
            for p in w.projects.iter_mut().filter(|p| p.project_id == pid) {
                p.stopped = true;
            }
            w.rows.retain(|_, r| r.project_id.as_deref() != Some(pid.as_str()));
            w.seq += 1;
            w.changed(relay);
            Reply::empty(204)
        }
        ("GET", ["projects", pid, "rows"]) => {
            if w.project(pid).is_none() {
                return Some(not_found("This project isn't shared with this workspace."));
            }
            let mut rows: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            for ((tbl, _), r) in &w.rows {
                if !r.deleted && r.project_id.as_deref() == Some(*pid) {
                    rows.entry(tbl.clone()).or_default().push(Value::Object(r.body.clone()));
                }
            }
            Reply::json(200, &json!({ "seq": w.seq, "rows": rows }))
        }
        ("POST", ["changes"]) => {
            if !writer {
                return Some(role_refused(&w.name));
            }
            if let Some(r) = version_refused(body.get("sharing_version").and_then(Value::as_u64)) {
                return Some(r);
            }
            let Some(changes) = body.get("changes").and_then(Value::as_array) else { return Some(invalid("changes is needed.")) };
            let mut accepted = Vec::new();
            let mut refused = Vec::new();
            for c in changes {
                let text = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                let (id, tbl, row_id, op) = (text("id"), text("tbl"), text("row_id"), text("op"));
                let cols = c.get("cols").cloned().filter(|v| !v.is_null());
                let base = c.get("base_version").and_then(Value::as_i64);
                if let Some((seq, version)) = w.taken.get(&id) {
                    let identifier = cols.as_ref().and_then(|v| v.get("identifier")).cloned();
                    accepted.push(json!({ "id": id, "seq": seq, "version": version, "identifier": identifier }));
                    continue;
                }
                let mut no = |error: &str, message: &str, row: Option<Value>| {
                    refused.push(json!({ "id": id, "error": error, "message": message, "row": row }));
                };
                if id.is_empty() || row_id.is_empty() || !matches!(op.as_str(), "insert" | "update" | "delete") {
                    no("invalid", "A change needs an id, a table, a row id and an op (insert, update or delete).", None);
                    continue;
                }
                let empty = Map::new();
                let cols_map = cols.as_ref().and_then(Value::as_object).unwrap_or(&empty);
                if let Some(why) = off_schema(&schema, &tbl, cols_map) {
                    no("invalid", &why, None);
                    continue;
                }
                let key = (tbl.clone(), row_id.clone());
                let stored = w.rows.get(&key);
                let project = match (op.as_str(), stored) {
                    ("insert", _) => w.project_of(&schema, &tbl, cols_map).or_else(|| stored.and_then(|r| r.project_id.clone())),
                    (_, Some(r)) => r.project_id.clone(),
                    (_, None) => None,
                };
                if let Some(pid) = &project {
                    match w.project(pid) {
                        None => {
                            no("invalid", &format!("This row isn't in a project shared with {}.", w.name), None);
                            continue;
                        }
                        Some(p) if p.device != device => {
                            no("role", &format!("Only the computer that shared {} can change it.", p.key), None);
                            continue;
                        }
                        Some(_) => {}
                    }
                } else if !w.projects.iter().any(|p| !p.stopped && p.device == device) {
                    no("role", &format!("Your role in {} can't do this.", w.name), None);
                    continue;
                }
                if cols.as_ref().is_some_and(looks_secret) {
                    no("looks_secret", "This looks like it holds a secret, so Hersir Cloud didn't take it.", None);
                    continue;
                }
                let row_now = stored.map(|r| Value::Object(r.body.clone()));
                if op != "insert" && stored.is_none() {
                    no("not_found", "Hersir Cloud doesn't have this row.", None);
                    continue;
                }
                if op != "insert" && stored.is_some_and(|r| r.deleted) {
                    no("deleted", "This was deleted.", row_now);
                    continue;
                }
                let long_text = cols_map.contains_key("description_md") || cols_map.contains_key("acceptance_md");
                if let (Some(b), Some(r)) = (base, stored)
                    && long_text
                    && r.base.is_some_and(|seen| b < seen)
                {
                    no("version", "Someone changed this while you wrote. Yours is kept.", row_now);
                    continue;
                }
                w.seq += 1;
                let seq = w.seq;
                let entry = w.rows.entry(key).or_insert_with(|| RowState {
                    project_id: project.clone(), version: 0, base: None, body: Map::new(), deleted: false,
                });
                match op.as_str() {
                    "delete" => entry.deleted = true,
                    _ => {
                        entry.deleted = false;
                        for (k, v) in cols_map {
                            entry.body.insert(k.clone(), v.clone());
                        }
                        if let Some(t) = schema.table(&tbl) {
                            for (k, v) in t.key_columns().iter().zip(row_id.split(',')) {
                                entry.body.entry(k.to_string()).or_insert_with(|| Value::String(v.to_string()));
                            }
                        }
                        if entry.project_id.is_none() {
                            entry.project_id = project.clone();
                        }
                    }
                }
                entry.version += 1;
                if base.is_some() {
                    entry.base = base.max(entry.base);
                }
                let version = entry.version;
                w.taken.insert(id.clone(), (seq, version));
                w.feed.push(FeedState { seq, id: id.clone(), member_id: member_id.clone(), tbl, row_id, op, cols: cols.clone() });
                let identifier = cols.as_ref().and_then(|v| v.get("identifier")).cloned();
                accepted.push(json!({ "id": id, "seq": seq, "version": version, "identifier": identifier }));
            }
            if !accepted.is_empty() {
                w.changed(relay);
            }
            Reply::json(200, &json!({ "accepted": accepted, "refused": refused }))
        }
        ("GET", ["changes"]) => {
            let after = query.get("after").and_then(|a| a.parse::<i64>().ok()).unwrap_or(0);
            let limit = query.get("limit").and_then(|l| l.parse::<usize>().ok()).unwrap_or(500).clamp(1, 500);
            if after < w.forgotten {
                return Some(Reply::error(410, "too_old", "This computer was away too long: Hersir loads the shared projects again."));
            }
            let list: Vec<&FeedState> = w.feed.iter().filter(|f| f.seq > after).take(limit).collect();
            let last = if list.len() == limit { list.last().map(|f| f.seq).unwrap_or(w.seq) } else { w.seq };
            Reply::json(200, &json!({ "changes": list.into_iter().map(feed_json).collect::<Vec<_>>(), "last_seq": last }))
        }
        _ => return None,
    })
}
