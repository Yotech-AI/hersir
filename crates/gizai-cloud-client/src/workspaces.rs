//! Hersir Cloud Teams (HT-136): a computer's calls for workspaces and the projects shared with them, with this computer's
//! token. The contract is hersir-cloud's PROTOCOL.md (*Workspaces*, *Shared projects*, *Members' writes and claims*), with
//! its error form `{ error, message }`; HT-186 went through it call by call.
//!
//! - `GET /workspaces` (phase 1): the account's workspaces, with its role and member id in each;
//! - `POST /workspaces/{ws}/devices` and `DELETE /workspaces/{ws}/devices/{device_id}`: open or close a workspace on
//!   this computer;
//! - `POST /workspaces/{ws}/projects` (a project's rows, a card's with its `version`; `409 exists` when its key is taken in
//!   the workspace),
//!   `DELETE /workspaces/{ws}/projects/{project_id}` (stop sharing) and `GET …/projects/{project_id}/rows`;
//! - `POST /workspaces/{ws}/changes` (the outbox's changes, each accepted or refused) and
//!   `GET /workspaces/{ws}/changes?after=<seq>&limit=500` (the feed; `410 too_old`).
//! - HT-139 (phase 3, the contract with HC-d): `GET /workspaces/{ws}/members` (phase 1: the members, each a person actor
//!   with `id = member_id` on every copy) and `GET /workspaces/{ws}/audit/heads?since=<day>` (phase 1, owners and admins:
//!   the audit log's signed daily heads, which this computer keeps).
//!
//! - HT-140 (phase 3, the contract with HC-d): `POST /workspaces/{ws}/claims` (`{ task_id, run_id, device_id }` → `{ expires_at }`;
//!   `409 claimed` with `{ member_id, device_name, expires_at }`), and the claim's computer's `PUT …/claims/{task_id}`
//!   (`{ run_id, device_id }`: renew, 30 minutes) and `DELETE …/claims/{task_id}` (release). A claim without a run (Take)
//!   needs a Hersir Cloud with HC-29; an older one answers it `422 invalid`.
//! - HT-170 (HC-20): `GET /workspaces/{ws}/claims` (every role): the workspace's live claims, `[{ task_id, member_id,
//!   device_name, expires_at }]`, so a computer sees another computer's Take without taking the card itself.
//!
//! The errors the contract adds (`402 plan_required`, `403 role`, `403 not_member`, `409 deleted`, `410 too_old`, `422
//! looks_secret`) come back as `Error::Server` with their code (`is`); `409 exists` and `426 update_hersir` have their
//! own variants. `rows` and `cols` hold only the sharing schema's `shared` fields.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{Api, parse};
use crate::util::pct;
use crate::{Error, Result};

/// The most changes one `POST /changes` sends, and one `GET /changes` asks for.
pub const PAGE: usize = 500;

/// A workspace of the account, as `GET /workspaces` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// `owner`, `admin`, `member` or `viewer`.
    pub role: String,
    /// Your member id in it: the actor id of you on every copy.
    pub member_id: String,
    pub seats: i64,
    /// `active` (also without a plan: 0 seats), `read_only` for 60 days once its plan ended, then `lapsed`.
    pub status: String,
}

/// `POST /workspaces/{ws}/projects`' body: the project's rows, by shared table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewSharedProject {
    pub project_id: String,
    pub key: String,
    /// `version` of `sharing-schema.json`.
    pub sharing_version: u32,
    pub rows: BTreeMap<String, Vec<Value>>,
}

/// `GET …/projects/{project_id}/rows`' answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rows {
    pub seq: i64,
    pub rows: BTreeMap<String, Vec<Value>>,
}

/// One change as `POST /changes` sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeOut {
    pub id: String,
    pub tbl: String,
    pub row_id: String,
    /// `insert`, `update` or `delete`.
    pub op: String,
    pub cols: Option<Value>,
    pub base_version: Option<i64>,
}

/// `POST /changes`' body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangesIn {
    pub device_id: String,
    pub sharing_version: u32,
    pub changes: Vec<ChangeOut>,
}

/// A change Hersir Cloud took: its place in the workspace's feed and the row's version there; a new card's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accepted {
    pub id: String,
    pub seq: i64,
    pub version: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
}

/// A change Hersir Cloud refused, with why and the row as it has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Refused {
    pub id: String,
    pub error: String,
    pub message: String,
    #[serde(default)]
    pub row: Option<Value>,
}

/// `POST /changes`' answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangesAnswer {
    pub accepted: Vec<Accepted>,
    pub refused: Vec<Refused>,
}

/// A change of the workspace's feed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedChange {
    pub seq: i64,
    pub id: String,
    pub member_id: String,
    #[serde(default)]
    pub agent: Option<String>,
    pub tbl: String,
    pub row_id: String,
    pub op: String,
    #[serde(default)]
    pub cols: Option<Value>,
}

/// `GET /changes`' answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feed {
    pub changes: Vec<FeedChange>,
    pub last_seq: i64,
}

/// A member of a workspace, as `GET /workspaces/{ws}/members` lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WsMember {
    /// The actor id of this member on every copy.
    pub member_id: String,
    pub name: String,
    pub email: String,
    /// `owner`, `admin`, `member` or `viewer`.
    pub role: String,
    pub joined_at: Option<Value>,
}

/// HT-142: a project the workspace shares, as `GET /workspaces/{ws}/projects` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListedProject {
    pub project_id: String,
    pub key: String,
    /// The member who shares it (their member id).
    pub shared_by: Option<String>,
    /// When it was shared (Unix ms).
    pub created_at: i64,
}

/// One signed daily head of a workspace's audit log (`GET /workspaces/{ws}/audit/heads`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditHead {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub seq: i64,
    pub hash: String,
    pub sig: String,
}

/// HT-140: whose a card's claim is, as `409 claimed` says it: the member, their computer's name and when its lease ends (Unix ms).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaimHolder {
    pub member_id: String,
    pub device_name: String,
    pub expires_at: i64,
}

/// HT-170: a live claim of the workspace, as `GET /workspaces/{ws}/claims` lists it: the card, the member who holds it, their
/// computer's name and when its lease ends (Unix ms).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListedClaim {
    pub task_id: String,
    pub member_id: String,
    pub device_name: String,
    pub expires_at: i64,
}

/// HT-140: what a claim call got: the claim is this computer's until `expires_at` (Unix ms), or another computer holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    Yours { expires_at: i64 },
    Claimed(ClaimHolder),
}

/// The holder a `409 claimed` names: in the error's answer beside `error` and `message`, or under `claim`.
fn holder_of(doc: Option<&Value>) -> ClaimHolder {
    let Some(d) = doc else { return ClaimHolder::default() };
    let src = d.get("claim").filter(|c| c.is_object()).unwrap_or(d);
    serde_json::from_value(src.clone()).unwrap_or_default()
}

/// The end of a claim's lease in an answer `{ expires_at }`.
fn expires_of(v: &Value) -> Result<i64> {
    v.get("expires_at").and_then(Value::as_i64)
        .ok_or_else(|| Error::Network("Hersir Cloud's answer to a claim had no expires_at".into()))
}

/// Whether `e` is Hersir Cloud's error `code` (`role`, `not_member`, `too_old`, `looks_secret`, `exists`, …).
pub fn is(e: &Error, code: &str) -> bool {
    e.code() == Some(code)
}

fn ws_path(ws: &str) -> String {
    format!("/workspaces/{}", pct(ws.trim()))
}

impl Api {
    /// `GET /workspaces`: the account's workspaces, with its role and member id in each.
    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        self.send("GET", "/workspaces", None).and_then(parse)
    }

    /// `POST /workspaces/{ws}/devices`: the workspace opens on this computer.
    pub fn open_workspace(&self, ws: &str, device_id: &str) -> Result<()> {
        self.send("POST", &format!("{}/devices", ws_path(ws)), Some(&json!({ "device_id": device_id }))).map(drop)
    }

    /// `DELETE /workspaces/{ws}/devices/{device_id}`: the workspace closes on this computer.
    pub fn close_workspace(&self, ws: &str, device_id: &str) -> Result<()> {
        self.send("DELETE", &format!("{}/devices/{}", ws_path(ws), pct(device_id.trim())), None).map(drop)
    }

    /// `POST /workspaces/{ws}/projects`: shares a project with its rows; the workspace's feed is at the answer's `seq`
    /// then. `Error::Exists` when the key is taken in the workspace.
    pub fn share_project(&self, ws: &str, project: &NewSharedProject) -> Result<i64> {
        #[derive(Deserialize)]
        struct Seq {
            seq: i64,
        }
        let s: Seq = self.send("POST", &format!("{}/projects", ws_path(ws)), Some(&json!(project))).and_then(parse)?;
        Ok(s.seq)
    }

    /// `DELETE /workspaces/{ws}/projects/{project_id}`: stops sharing it.
    pub fn unshare_project(&self, ws: &str, project_id: &str) -> Result<()> {
        self.send("DELETE", &format!("{}/projects/{}", ws_path(ws), pct(project_id.trim())), None).map(drop)
    }

    /// HT-142: `GET /workspaces/{ws}/projects`: the projects the workspace shares now (HT-138's call, which app.hersir.dev's
    /// board reads too): each one's id and key.
    pub fn listed_projects(&self, ws: &str) -> Result<Vec<ListedProject>> {
        self.send("GET", &format!("{}/projects", ws_path(ws)), None).and_then(parse)
    }

    /// `GET /workspaces/{ws}/projects/{project_id}/rows`: a shared project's rows as Hersir Cloud has them.
    pub fn project_rows(&self, ws: &str, project_id: &str) -> Result<Rows> {
        self.send("GET", &format!("{}/projects/{}/rows", ws_path(ws), pct(project_id.trim())), None).and_then(parse)
    }

    /// `POST /workspaces/{ws}/changes`: changes from the outbox, in order; each is accepted or refused.
    pub fn send_changes(&self, ws: &str, changes: &ChangesIn) -> Result<ChangesAnswer> {
        self.send("POST", &format!("{}/changes", ws_path(ws)), Some(&json!(changes))).and_then(parse)
    }

    /// `GET /workspaces/{ws}/changes?after=<seq>&limit=<limit>`: the workspace's changes after `after`, in order.
    /// `Error::Server` `too_old` (410) when this computer was away longer than Hersir Cloud keeps them.
    pub fn changes(&self, ws: &str, after: i64, limit: usize) -> Result<Feed> {
        self.send("GET", &format!("{}/changes?after={after}&limit={}", ws_path(ws), limit.clamp(1, PAGE)), None).and_then(parse)
    }

    /// `GET /workspaces/{ws}/members`: the workspace's members, each with their role.
    pub fn members(&self, ws: &str) -> Result<Vec<WsMember>> {
        self.send("GET", &format!("{}/members", ws_path(ws)), None).and_then(parse)
    }

    /// HT-140: `POST /workspaces/{ws}/claims`: this computer claims the card for a run (`run_id`; None for a Take with no run
    /// yet). Its own claim is renewed and names the run; another computer's live claim is `Claim::Claimed` (`409 claimed`).
    pub fn claim(&self, ws: &str, task_id: &str, run_id: Option<&str>, device_id: &str) -> Result<Claim> {
        let body = json!({ "task_id": task_id, "run_id": run_id, "device_id": device_id });
        match self.send_keeping_error("POST", &format!("{}/claims", ws_path(ws)), Some(&body)) {
            Ok(v) => Ok(Claim::Yours { expires_at: expires_of(&v)? }),
            Err((e, doc)) if e.code() == Some("claimed") => Ok(Claim::Claimed(holder_of(doc.as_ref()))),
            Err((e, _)) => Err(e),
        }
    }

    /// HT-140: `PUT /workspaces/{ws}/claims/{task_id}`: the claim's computer renews it (30 minutes). One that lapsed is
    /// renewed too while nobody took the card since; Hersir Cloud takes it anew for `run_id` when it had ended it (HT-186).
    /// `Claim::Claimed` when another computer holds it now (`409 claimed`); `Error::NotFound` when the card isn't shared now.
    pub fn renew_claim(&self, ws: &str, task_id: &str, run_id: &str, device_id: &str) -> Result<Claim> {
        let body = json!({ "run_id": run_id, "device_id": device_id });
        match self.send_keeping_error("PUT", &format!("{}/claims/{}", ws_path(ws), pct(task_id.trim())), Some(&body)) {
            Ok(v) => Ok(Claim::Yours { expires_at: expires_of(&v)? }),
            Err((e, doc)) if e.code() == Some("claimed") => Ok(Claim::Claimed(holder_of(doc.as_ref()))),
            Err((e, _)) => Err(e),
        }
    }

    /// HT-140: `DELETE /workspaces/{ws}/claims/{task_id}`: the claim's computer releases it. `Some` holder when another
    /// computer holds it now (`409 claimed`), so this one's had lapsed.
    pub fn release_claim(&self, ws: &str, task_id: &str) -> Result<Option<ClaimHolder>> {
        match self.send_keeping_error("DELETE", &format!("{}/claims/{}", ws_path(ws), pct(task_id.trim())), None) {
            Ok(_) => Ok(None),
            Err((e, doc)) if e.code() == Some("claimed") => Ok(Some(holder_of(doc.as_ref()))),
            Err((e, _)) => Err(e),
        }
    }

    /// HT-170: `GET /workspaces/{ws}/claims`: the workspace's live claims, each with the member and computer that hold it.
    pub fn claims(&self, ws: &str) -> Result<Vec<ListedClaim>> {
        self.send("GET", &format!("{}/claims", ws_path(ws)), None).and_then(parse)
    }

    /// `GET /workspaces/{ws}/audit/heads?since=<day>`: the audit log's signed daily heads from `since` (`YYYY-MM-DD`) on,
    /// or all of them. Owners and admins only (`403 role`).
    pub fn audit_heads(&self, ws: &str, since: Option<&str>) -> Result<Vec<AuditHead>> {
        let q = since.map(|d| format!("?since={}", pct(d.trim()))).unwrap_or_default();
        self.send("GET", &format!("{}/audit/heads{q}", ws_path(ws)), None).and_then(parse)
    }
}
