//! The fake Hersir Cloud's Teams (HT-136; research 5.3, the contract with HC-c), part of `fake`:
//!
//! - `GET /workspaces` (phase 1): the account's workspaces where it is an active member, with its role and member id;
//! - `POST /workspaces/{ws}/devices` and `DELETE …/devices/{device_id}`: a computer opens or closes the workspace;
//! - `POST /workspaces/{ws}/projects` (member and up; `409 exists` when the key or the project is shared there already;
//!   every row's table and columns on the sharing schema's `shared`, its project the one shared, no text that looks
//!   secret: `422 invalid` and `422 looks_secret`), `DELETE …/projects/{project_id}` (the member who shared it, an owner or
//!   an admin) and `GET …/projects/{project_id}/rows` (every role);
//! - `POST /workspaces/{ws}/changes` (HT-139, phase 3, HC-d's rules: every member's computer writes, a viewer never):
//!   each change accepted, with its place in the feed, the row's version (the seq of its last change) and, for a new
//!   card, its number (`identifier`, the server's: the project's key and its next number; a card made again after its
//!   delete keeps its own), or refused with `invalid`,
//!   `role` (a table, field or kind of change the role may not make, by `sharing-schema.json`'s `write`; a member deletes
//!   only the cards they made), `looks_secret`, `version` (a long text, the description or the acceptance, that another
//!   computer changed after the change's base version; with the row as it is now), `deleted` (a row deleted, or archived,
//!   meanwhile: "HT-12 was deleted by Ana."; with the row) or `not_found`; a change sent again (same id) gets its first
//!   answer;
//! - `GET /workspaces/{ws}/members` (phase 1, every role) and `GET /workspaces/{ws}/audit/heads?since=<day>` (phase 1,
//!   owners and admins: the heads a test gave with `add_audit_head`);
//! - `GET /workspaces/{ws}/changes?after=<seq>&limit=500` (every role; `410 too_old` before `forget_changes`' seq);
//! - HT-138, for app.hersir.dev's read-only board: `GET /workspaces/{ws}/projects` (every role): the projects shared there
//!   now, `[{ project_id, key, shared_by }]`. HC-c's contract doesn't name this call yet: without it a web app can't know
//!   which projects' rows to read;
//! - `403 not_member` for a removed member or an account that never was one, `403 role` ("Your role in Yotech can't do
//!   this."), `426 update_hersir` for a sharing version older than the oldest it takes (`set_sharing_versions`);
//! - Reverb: `private-workspace.<ws>` for its active members' computers (`/broadcasting/auth`), with `ws.changed { seq }`
//!   after every accepted change, share and stop, and `members.changed {}`; on the account's channel,
//!   `workspaces.changed {}` and `member.removed { workspace_id }`.
//!
//! - HT-140 (phase 3, HC-d's claims): `POST /workspaces/{ws}/claims` (member and up; a card of a project shared there, else
//!   `404 not_found`): the card is the calling computer's for 30 minutes (`LEASE_MS`), its run named, unless another
//!   computer's claim on it hasn't lapsed: `409 claimed` with `{ member_id, device_name, expires_at }` and "Taken by Ana on
//!   PC." ("Taken by you on PC." for the same member's other computer). `PUT …/claims/{task_id}` renews it for the claim's
//!   computer (`404 not_found` once it lapsed and nobody holds it, `409 claimed` when another computer does);
//!   `DELETE …/claims/{task_id}` releases it (`409 claimed` for another computer's). `claim.changed { task_id }` on
//!   `private-workspace.<ws>` when a claim is taken, changes hands or is released; the audit events `claim.taken`,
//!   `claim.released` and `claim.lapsed` (`workspace_claim_events`). `lapse_claim`, `take_as` and `claim_of` set a test up
//!   and show what a computer holds.
//! - HT-170 (HC-20): `GET /workspaces/{ws}/claims` (every role): the live claims of the cards shared there now, `[{ task_id,
//!   member_id, device_name, expires_at }]`; a lapsed claim isn't listed.
//!
//! - HT-137 (phase 1, HC-a's and HC-b's calls, for app.hersir.dev): `POST /workspaces` (the caller is its owner; no plan,
//!   no seats), `PATCH /workspaces/{ws}` (owner, admin: Rename), `DELETE /workspaces/{ws}` † (owner); `GET …/members`
//!   with `joined_at` and the computers that opened it; `PATCH …/members/{member_id}` † and `DELETE …/members/{member_id}`
//!   † (owner, admin; an owner's role and making an owner: owners only; yourself: leave, no code; `409 last_owner`);
//!   `POST`, `GET` and `DELETE …/invites` (owner, admin; `409 member`, `409 no_seat`; an invite works once, for 7 days,
//!   for its email's account) and `POST /invites/accept` (`410 invite_used`, `410 invite_expired`, `403 invite_account`,
//!   `409 no_seat`); the audit log, a hash chain with signed heads (`GET …/audit?before=&limit=`, `POST …/audit/export` †
//!   as CSV, the live head in `GET …/audit/heads`); `POST /billing/checkout` and `/billing/portal`, with Stripe's pages
//!   played by the fake (`/billing/fake-checkout`, `/billing/fake-portal`). † needs the authenticator's code (`WEB_CODE`)
//!   in the body: `403 code_required` without it or with a wrong one.
//!
//! The audit chain (HT-137; research 3.5): each event's `hash` is the lowercase hex SHA-256 of the hash before it (64
//! zeros for the first) followed by the event's canonical JSON (`canonical`: keys sorted, no spaces) of exactly `seq`,
//! `at`, `member`, `device`, `kind`, `target_type`, `target_id` and `details`; its `ip` isn't hashed (it is cleared after 30
//! days). A head is `{ day, seq, hash, sig, key }`: `sig` is the base64 Ed25519 signature of the canonical JSON of
//! `{ workspace, day, seq, hash }`, with the fake's test key (`AUDIT_TEST_SEED`; `key` its public half).
//!
//! Everything a computer sends to the Teams calls is kept as it came (`workspace_received`), so a test reads what left.
use std::collections::{BTreeMap, HashMap};

use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use gizai_core::sharing::{Op as sharing_op, ProjectPath, SharingSchema};

use super::{FakeCloud, Plan, Reply, Request, Shared, State, esc, invalid, not_found, web_page};
use crate::util::{b64, hex, now_ms, random};

/// HT-137: the seed of the fake's audit key, its test stand-in for Hersir Cloud's `hersir:audit-key` (Ed25519): every head
/// it gives is signed with it.
pub const AUDIT_TEST_SEED: [u8; 32] = [0x41; 32];
/// HT-137: an invite works for 7 days.
const INVITE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// HT-137: a workspace's free viewers, at most.
const MAX_VIEWERS: usize = 10;
/// HT-137: the hash before a chain's first event.
const CHAIN_START: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// HT-140: a claim's lease (HC-d: 30 minutes).
pub const LEASE_MS: i64 = 30 * 60 * 1000;

/// A workspace a test made (`FakeCloud::add_workspace`): its id, and the member id of the account it was made for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeWorkspace {
    pub id: String,
    pub member_id: String,
}

/// What a member's change of a long text left on a row: the seq it came at, the computer and the member's name.
#[derive(Clone)]
struct LongChange {
    seq: i64,
    device: String,
    name: String,
}

#[derive(Default)]
pub(super) struct TeamsState {
    workspaces: Vec<Ws>,
    /// The sharing versions taken: `oldest` to `newest` (None: the schema this build carries, both).
    versions: Option<(u32, u32)>,
    /// HT-137: Stripe's pages as the fake plays them, by session id.
    billing: HashMap<String, Billing>,
}

/// HT-137: a Checkout or a portal session: whose, for which workspace (None: the account's Personal), and where the browser
/// comes back to.
struct Billing {
    account: String,
    workspace: Option<String>,
    seats: i64,
    interval: String,
    origin: String,
}

/// HT-137: an invite: its email and role, the token its link carries, when it ends, who sent it, and whether it was used
/// or withdrawn.
#[derive(Clone)]
struct InviteState {
    id: String,
    email: String,
    role: String,
    token: String,
    expires_at: i64,
    sent_at: i64,
    invited_by: String,
    used: bool,
    withdrawn: bool,
}

/// HT-137: one event of the audit log: what is hashed (`seq`, `at`, `member`, `device`, `kind`, `target_type`,
/// `target_id`, `details`), its hash, and the IP address (not hashed).
struct AuditEvent {
    event: Value,
    hash: String,
    ip: String,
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
    /// Change id → its first answer (seq, version, a new card's number), so one sent again is answered the same.
    taken: HashMap<String, (i64, i64, Option<String>)>,
    /// The audit log's signed daily heads a test gave: (day, seq, hash, sig).
    heads: Vec<(String, i64, String, String)>,
    /// Every Teams body computers sent, as it came: (method, path, body).
    received: Vec<(String, String, Value)>,
    /// HT-140: the cards' claims, by task id (a lapsed one stays until it is taken again or looked at).
    claims: BTreeMap<String, ClaimState>,
    /// HT-140: the audit events of claims, oldest first: (kind, task id, member id).
    claim_events: Vec<(String, String, String)>,
    /// HT-137: its invites, the waiting ones and the rest.
    invites: Vec<InviteState>,
    /// HT-137: the audit log's chain, oldest first.
    audit: Vec<AuditEvent>,
}

/// HT-140: a card's claim: the member, their computer and its name, the run it names, and when its lease ends.
#[derive(Clone)]
struct ClaimState {
    member_id: String,
    device: String,
    device_name: String,
    run_id: Option<String>,
    expires_at: i64,
}

impl ClaimState {
    fn live(&self, now: i64) -> bool {
        self.expires_at > now
    }
}

struct MemberState {
    account: String,
    member_id: String,
    role: String,
    removed: bool,
    /// Their name, as the members list and the refusals say it (the account's email before the `@`, capitalised).
    name: String,
    email: String,
    /// HT-137: when they joined (Unix ms).
    joined_at: i64,
}

struct ProjectState {
    project_id: String,
    key: String,
    /// The computer that shared it (phase 2's only writer; any member's computer writes since HC-d).
    #[allow(dead_code)]
    device: String,
    member_id: String,
    stopped: bool,
    /// The number the next card made on any copy gets (HC-d: card numbers are the server's).
    next_number: i64,
}

struct RowState {
    project_id: Option<String>,
    /// The seq of the row's last change.
    version: i64,
    /// The last change of its long texts (the description, the acceptance) by a member, or `touch_row`.
    long: Option<LongChange>,
    /// The member who made it (a card a member may delete only if they made it).
    made_by: Option<String>,
    /// Who deleted it, for the refusal's sentence.
    deleted_by: Option<String>,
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

/// "ana@example.com" → "Ana".
fn name_of_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or(email);
    let mut c = local.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => "Someone".into(),
    }
}

/// The long texts: a change to one is checked against the row's version (`409 version`).
const LONG_TEXTS: &[&str] = &["description_md", "acceptance_md"];

/// The number in a card's identifier (`HT-12` → 12).
fn number_in(identifier: &str) -> Option<i64> {
    identifier.rsplit_once('-').and_then(|(_, n)| n.parse().ok())
}

fn role_refused(name: &str) -> Reply {
    Reply::error(403, "role", &format!("Your role in {name} can't do this."))
}

/// HT-140: `409 claimed`, with whose the claim is: "Taken by Ana on PC." ("Taken by you on PC." for `me`, the same member).
fn claimed(w: &Ws, c: &ClaimState, me: &str) -> Reply {
    let who = if c.member_id == me { "you".to_string() } else {
        w.members.iter().find(|m| m.member_id == c.member_id).map(|m| m.name.clone()).unwrap_or_else(|| "someone".into())
    };
    Reply::json(409, &json!({
        "error": "claimed", "message": format!("Taken by {who} on {}.", c.device_name),
        "member_id": c.member_id, "device_name": c.device_name, "expires_at": c.expires_at,
    }))
}

fn not_member(name: &str) -> Reply {
    Reply::error(403, "not_member", &format!("You aren't a member of {name}."))
}

// ---- HT-137: the audit chain, its heads, dates and the code ----

/// The canonical JSON of `v`: every object's keys sorted (byte order), no spaces, strings and numbers as serde_json writes
/// them. The audit chain hashes it and a head's signature signs it; app.hersir.dev checks both the same way.
pub fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys.iter().map(|k| format!("{}:{}", Value::String((*k).clone()), canonical(&m[k.as_str()]))).collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// An event's hash: SHA-256, in lowercase hex, of the hash before it followed by the event's canonical JSON.
pub fn chain_hash(before: &str, event: &Value) -> String {
    let mut h = Sha256::new();
    h.update(before.as_bytes());
    h.update(canonical(event).as_bytes());
    hex(&h.finalize())
}

fn audit_key() -> SigningKey {
    SigningKey::from_bytes(&AUDIT_TEST_SEED)
}

/// A signed head of workspace `ws`'s chain at `seq`: `{ day, seq, hash, sig, key }`.
fn signed_head(ws: &str, day: &str, seq: i64, hash: &str) -> Value {
    let key = audit_key();
    let message = canonical(&json!({ "workspace": ws, "day": day, "seq": seq, "hash": hash }));
    let sig = key.sign(message.as_bytes()).to_bytes();
    json!({ "day": day, "seq": seq, "hash": hash, "sig": b64(&sig), "key": b64(&key.verifying_key().to_bytes()) })
}

/// (year, month, day) of a day counted from 1970-01-01 (Howard Hinnant's civil_from_days).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The day counted from 1970-01-01 of a date (days_from_civil).
fn days_of(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `YYYY-MM-DD` (UTC) of a moment in Unix ms.
fn day_text(ms: i64) -> String {
    let (y, m, d) = civil(ms.div_euclid(DAY_MS));
    format!("{y:04}-{m:02}-{d:02}")
}

/// ISO 8601 in UTC, to the second: `2026-12-18T14:02:00Z`.
fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000).rem_euclid(86_400);
    format!("{}T{:02}:{:02}:{:02}Z", day_text(ms), secs / 3600, secs / 60 % 60, secs % 60)
}

/// "25 December" (UTC).
fn day_month(ms: i64) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
                                "November", "December"];
    let (_, m, d) = civil(ms.div_euclid(DAY_MS));
    format!("{d} {}", MONTHS[(m - 1) as usize])
}

/// The day counted from 1970-01-01 of `YYYY-MM-DD`; None when it isn't one.
fn parse_day(s: &str) -> Option<i64> {
    let mut p = s.split('-');
    let (y, m, d) = (p.next()?.parse::<i64>().ok()?, p.next()?.parse::<u32>().ok()?, p.next()?.parse::<u32>().ok()?);
    if p.next().is_some() || s.len() != 10 || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_of(y, m, d);
    (civil(days) == (y, m, d)).then_some(days)
}

/// † An admin call's authenticator code (research 3.4): `403 code_required` without one, or with a wrong one.
fn code_refused(body: &Value) -> Option<Reply> {
    let code: String = match body.get("code") {
        Some(Value::String(c)) => c.chars().filter(|c| !c.is_whitespace()).collect(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    if code.is_empty() {
        return Some(Reply::error(403, "code_required", "Type your authenticator's code to do this."));
    }
    (code != super::WEB_CODE)
        .then(|| Reply::error(403, "code_required", "That code didn't work. Codes change every 30 seconds: type the one it shows now."))
}

/// "an admin", "a member".
fn a_role(role: &str) -> String {
    if role.starts_with(['a', 'e', 'i', 'o', 'u']) { format!("an {role}") } else { format!("a {role}") }
}

fn valid_email(e: &str) -> bool {
    let Some((local, domain)) = e.split_once('@') else { return false };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !domain.contains('@')
        && !e.chars().any(|c| c.is_whitespace() || c.is_control()) && e.chars().count() <= 254
}

/// A CSV field, quoted when it holds a comma, a quote or a line break.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// The workspace as `GET /workspaces` lists it for member `m`.
fn ws_json(w: &Ws, m: &MemberState) -> Value {
    json!({ "id": w.id, "name": w.name, "role": m.role, "member_id": m.member_id, "seats": w.seats, "status": w.status })
}

fn invite_json(i: &InviteState) -> Value {
    json!({ "id": i.id, "email": i.email, "role": i.role, "expires_at": i.expires_at, "sent_at": i.sent_at, "invited_by": i.invited_by })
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

    /// Whether a row of a table `project` reaches backwards (a label, a client, a column) is in project `pid`: a row of
    /// `pid` points at it.
    fn back_in(&self, schema: &SharingSchema, tbl: &str, body: &Map<String, Value>, pid: &str) -> bool {
        let Some(ProjectPath::Back { column, table, target }) = schema.table(tbl).and_then(|t| t.project_path()) else { return false };
        let Some(mine) = body.get(column).filter(|v| !v.is_null()) else { return false };
        self.rows.iter().any(|((t, _), r)| t == table && !r.deleted && r.body.get(target) == Some(mine)
            && (r.project_id.as_deref() == Some(pid) || (table == "projects" && r.body.get("id").and_then(Value::as_str) == Some(pid))))
    }

    fn changed(&mut self, s_relay: &super::relay::RelayState) {
        s_relay.broadcast_on(&format!("private-workspace.{}", self.id), "ws.changed", &json!({ "seq": self.seq }));
    }

    /// HT-137: the active members who use a seat (owners, admins, members).
    fn seats_used(&self) -> usize {
        self.members.iter().filter(|m| !m.removed && m.role != "viewer").count()
    }

    /// HT-137: the active viewers.
    fn viewers(&self) -> usize {
        self.members.iter().filter(|m| !m.removed && m.role == "viewer").count()
    }

    /// HT-137: the active owners.
    fn owners(&self) -> usize {
        self.members.iter().filter(|m| !m.removed && m.role == "owner").count()
    }

    fn member_by_id(&self, member_id: &str) -> Option<&MemberState> {
        self.members.iter().find(|m| m.member_id == member_id && !m.removed)
    }

    /// HT-137: adds an event to the audit log's chain: `member` (member id, name; None for Hersir Cloud itself), the
    /// calling computer's name, the kind, what it is on (type, id) and its details.
    fn record(&mut self, member: Option<(&str, &str)>, device: Option<&str>, kind: &str, target: Option<(&str, &str)>, details: Value) {
        let seq = self.audit.len() as i64 + 1;
        let event = json!({
            "seq": seq,
            "at": now_ms(),
            "member": member.map(|(id, name)| json!({ "member_id": id, "name": name })),
            "device": device,
            "kind": kind,
            "target_type": target.map(|t| t.0),
            "target_id": target.map(|t| t.1),
            "details": if details.is_null() { Value::Null } else { details },
        });
        let before = self.audit.last().map_or(CHAIN_START, |e| e.hash.as_str()).to_string();
        let hash = chain_hash(&before, &event);
        self.audit.push(AuditEvent { event, hash, ip: "127.0.0.1".into() });
    }

    /// HT-137: the signed head of the chain's end now (today's day), or None while the log is empty.
    fn live_head(&self) -> Option<Value> {
        let last = self.audit.last()?;
        let seq = last.event.get("seq").and_then(Value::as_i64).unwrap_or(0);
        Some(signed_head(&self.id, &day_text(now_ms()), seq, &last.hash))
    }

    /// HT-137: every member's account hears `workspaces.changed`.
    fn tell_members(&self, relay: &super::relay::RelayState) {
        for m in self.members.iter().filter(|m| !m.removed) {
            relay.broadcast(&m.account, "workspaces.changed", &json!({}), None);
        }
    }
}

impl AuditEvent {
    /// As `GET …/audit` gives it: the hashed fields, its hash and its IP address.
    fn json(&self) -> Value {
        let mut v = self.event.clone();
        v["hash"] = Value::String(self.hash.clone());
        v["ip"] = Value::String(self.ip.clone());
        v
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
        let email = s.accounts.iter().find(|a| a.id == account_id).map(|a| a.email.clone()).unwrap_or_default();
        s.teams.workspaces.push(Ws {
            id: id.clone(),
            name: name.to_string(),
            status: "active".into(),
            seats: 5,
            members: vec![MemberState { account: account_id.to_string(), member_id: member_id.clone(), role: "owner".into(), removed: false,
                                        name: name_of_email(&email), email, joined_at: now_ms() }],
            devices: vec![],
            projects: vec![],
            rows: BTreeMap::new(),
            feed: vec![],
            seq: 0,
            forgotten: 0,
            taken: HashMap::new(),
            heads: vec![],
            received: vec![],
            claims: BTreeMap::new(),
            claim_events: vec![],
            invites: vec![],
            audit: vec![],
        });
        s.relay.broadcast(account_id, "workspaces.changed", &json!({}), None);
        FakeWorkspace { id, member_id }
    }

    /// `account_id` joins workspace `ws` with `role`; its member id. The workspace hears `members.changed`, the account
    /// `workspaces.changed`.
    pub fn add_member(&self, ws: &str, account_id: &str, role: &str) -> String {
        let mut s = self.state();
        let member_id = new_id();
        let email = s.accounts.iter().find(|a| a.id == account_id).map(|a| a.email.clone()).unwrap_or_default();
        let Some(w) = s.teams.workspaces.iter_mut().find(|w| w.id == ws) else { return member_id };
        w.members.push(MemberState { account: account_id.to_string(), member_id: member_id.clone(), role: role.to_string(), removed: false,
                                     name: name_of_email(&email), email, joined_at: now_ms() });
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

    /// Plays another writer ("Someone") of the row's long texts: its version goes up, and a change of a long text with an
    /// older base version is `409 version`.
    pub fn touch_row(&self, ws: &str, tbl: &str, row_id: &str) {
        if let Some(w) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws) {
            let seq = w.seq + 1;
            if let Some(r) = w.rows.get_mut(&(tbl.to_string(), row_id.to_string())) {
                w.seq = seq;
                r.version = seq;
                r.long = Some(LongChange { seq, device: "touch".into(), name: "Someone".into() });
            }
        }
    }

    /// The member `account_id` of `ws` is called `name` from now on.
    pub fn set_member_name(&self, ws: &str, account_id: &str, name: &str) {
        if let Some(m) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws)
            .and_then(|w| w.members.iter_mut().find(|m| m.account == account_id && !m.removed))
        {
            m.name = name.to_string();
        }
    }

    /// The audit log of `ws` has a signed head for `day` (`YYYY-MM-DD`): `GET …/audit/heads` gives it to owners and admins.
    pub fn add_audit_head(&self, ws: &str, day: &str, seq: i64, hash: &str, sig: &str) {
        if let Some(w) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws) {
            w.heads.retain(|h| h.0 != day);
            w.heads.push((day.to_string(), seq, hash.to_string(), sig.to_string()));
            w.heads.sort();
        }
    }

    /// Plays a bug on the server's side for the daily check: the row's field `col` becomes `value` without a change in
    /// the feed, so a copy that read it before drifts from it.
    pub fn set_row_field(&self, ws: &str, tbl: &str, row_id: &str, col: &str, value: Value) {
        if let Some(r) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws)
            .and_then(|w| w.rows.get_mut(&(tbl.to_string(), row_id.to_string())))
        {
            r.body.insert(col.to_string(), value);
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

    /// HT-140: plays a lease that ran out: the claim on `task_id` in `ws` lapsed (its computer was offline for 30 minutes).
    pub fn lapse_claim(&self, ws: &str, task_id: &str) {
        if let Some(c) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws).and_then(|w| w.claims.get_mut(task_id)) {
            c.expires_at = now_ms() - 1;
        }
    }

    /// HT-140: plays another computer of `account_id`, called `device_name`, taking the card `task_id` of `ws` (its lease
    /// starts now, whoever held it), as a member's Take there does; the workspace hears `claim.changed`.
    pub fn take_as(&self, ws: &str, account_id: &str, device_name: &str, task_id: &str) {
        let mut s = self.state();
        let state = &mut *s;
        let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == ws) else { return };
        let Some(m) = w.member(account_id).map(|m| m.member_id.clone()) else { return };
        w.claims.insert(task_id.to_string(), ClaimState {
            member_id: m.clone(), device: format!("fake-{device_name}"), device_name: device_name.to_string(), run_id: None,
            expires_at: now_ms() + LEASE_MS,
        });
        w.claim_events.push(("claim.taken".into(), task_id.to_string(), m));
        state.relay.broadcast_on(&format!("private-workspace.{ws}"), "claim.changed", &json!({ "task_id": task_id }));
    }

    /// HT-140: the claim on `task_id` in `ws` as Hersir Cloud holds it, lapsed or not: `{ member_id, device_id, device_name,
    /// run_id, expires_at, live }`.
    pub fn claim_of(&self, ws: &str, task_id: &str) -> Option<Value> {
        let s = self.state();
        let c = s.teams.workspaces.iter().find(|w| w.id == ws)?.claims.get(task_id)?;
        Some(json!({ "member_id": c.member_id, "device_id": c.device, "device_name": c.device_name, "run_id": c.run_id,
                     "expires_at": c.expires_at, "live": c.live(now_ms()) }))
    }

    /// HT-140: the audit events of `ws`'s claims, oldest first: (`claim.taken`, `claim.released` or `claim.lapsed`, task id,
    /// member id).
    pub fn workspace_claim_events(&self, ws: &str) -> Vec<(String, String, String)> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.claim_events.clone()).unwrap_or_default()
    }

    /// HT-160: every workspace, oldest first: `{ id, name, status, seats }`.
    pub fn workspace_list(&self) -> Vec<Value> {
        let s = self.state();
        s.teams.workspaces.iter().map(|w| json!({ "id": w.id, "name": w.name, "status": w.status, "seats": w.seats })).collect()
    }

    /// HT-160: `ws`'s members as the fake keeps them, removed ones too: `{ member_id, account_id, email, name, role,
    /// removed }`.
    pub fn workspace_members(&self, ws: &str) -> Vec<Value> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.members.iter().map(|m| json!({
            "member_id": m.member_id, "account_id": m.account, "email": m.email, "name": m.name, "role": m.role, "removed": m.removed,
        })).collect()).unwrap_or_default()
    }

    /// HT-160: every claim of `ws`, lapsed or not, by card: `{ task_id, member_id, device_id, device_name, run_id,
    /// expires_at, live }`.
    pub fn workspace_claims(&self, ws: &str) -> Vec<Value> {
        let s = self.state();
        let now = now_ms();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.claims.iter().map(|(task, c)| json!({
            "task_id": task, "member_id": c.member_id, "device_id": c.device, "device_name": c.device_name, "run_id": c.run_id,
            "expires_at": c.expires_at, "live": c.live(now),
        })).collect()).unwrap_or_default()
    }

    /// Every body computers sent to `ws`'s Teams calls, as it came, oldest first: (method, path under the workspace,
    /// body). A test reads what left a computer here.
    pub fn workspace_received(&self, ws: &str) -> Vec<(String, String, Value)> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.received.clone()).unwrap_or_default()
    }

    // ---- HT-137 ----

    /// The audit key's public half in base64: what a head's `key` says and its `sig` checks with.
    pub fn audit_key_b64(&self) -> String {
        b64(&audit_key().verifying_key().to_bytes())
    }

    /// A new workspace `name` owned by `account_id`, with its plan's `status` (`none`, `active`, `past_due`, `lapsed`) and
    /// `seats`, as `POST /workspaces` and a payment would leave it: its audit log starts with `workspace.created`.
    pub fn add_workspace_with(&self, account_id: &str, name: &str, status: &str, seats: i64) -> FakeWorkspace {
        let made = self.add_workspace(account_id, name);
        let mut s = self.state();
        if let Some(w) = s.teams.workspaces.iter_mut().find(|w| w.id == made.id) {
            w.status = status.to_string();
            w.seats = seats;
            let owner = w.members[0].name.clone();
            w.record(Some((&made.member_id, &owner)), None, "workspace.created", Some(("workspace", &made.id)), json!({ "name": name }));
        }
        made
    }

    /// The account with `email`, made when there is none.
    pub fn account_with_email(&self, email: &str) -> super::Account {
        let found = self.state().accounts.iter().find(|a| a.email.eq_ignore_ascii_case(email)).map(|a| super::Account { id: a.id.clone(), email: a.email.clone() });
        found.unwrap_or_else(|| self.add_account(email))
    }

    /// `account_id` joins `ws` with `role` (called `name` when given), as accepting an invite does: `invite.accepted` in the
    /// audit log, `members.changed` and `workspaces.changed`. Its member id; an active member's own when it is one already.
    pub fn join(&self, ws: &str, account_id: &str, role: &str, name: Option<&str>) -> String {
        let mut s = self.state();
        let state = &mut *s;
        let email = state.accounts.iter().find(|a| a.id == account_id).map(|a| a.email.clone()).unwrap_or_default();
        let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == ws) else { return String::new() };
        if let Some(m) = w.member(account_id) {
            return m.member_id.clone();
        }
        let member_id = new_id();
        let shown = name.map(str::to_string).unwrap_or_else(|| name_of_email(&email));
        w.members.push(MemberState { account: account_id.to_string(), member_id: member_id.clone(), role: role.to_string(), removed: false,
                                     name: shown.clone(), email: email.clone(), joined_at: now_ms() });
        w.record(Some((&member_id, &shown)), None, "invite.accepted", Some(("member", &member_id)), json!({ "email": email, "role": role }));
        state.relay.broadcast_on(&format!("private-workspace.{ws}"), "members.changed", &json!({}));
        state.relay.broadcast(account_id, "workspaces.changed", &json!({}), None);
        member_id
    }

    /// An invite to `email` as `role`, sent by `ws`'s first owner, as `POST …/invites` makes one (no checks): (its id, its
    /// token). The link the email would carry is `https://app.hersir.dev/invite#t=<token>`.
    pub fn invite(&self, ws: &str, email: &str, role: &str) -> Option<(String, String)> {
        let mut s = self.state();
        let state = &mut *s;
        let w = state.teams.workspaces.iter_mut().find(|w| w.id == ws)?;
        let owner = w.members.iter().find(|m| !m.removed && m.role == "owner").map(|m| (m.member_id.clone(), m.name.clone()))?;
        let now = now_ms();
        let i = InviteState {
            id: new_id(), email: email.to_string(), role: role.to_string(), token: hex(&random::<24>().unwrap_or([9; 24])),
            expires_at: now + INVITE_MS, sent_at: now, invited_by: owner.1.clone(), used: false, withdrawn: false,
        };
        w.invites.retain(|x| x.used || x.withdrawn || !x.email.eq_ignore_ascii_case(email));
        w.invites.push(i.clone());
        w.record(Some((&owner.0, &owner.1)), None, "invite.sent", Some(("invite", &i.id)), json!({ "email": email, "role": role }));
        state.relay.broadcast_on(&format!("private-workspace.{ws}"), "members.changed", &json!({}));
        Some((i.id, i.token))
    }

    /// The invite `id` (in any workspace) ran out a minute ago.
    pub fn expire_invite(&self, id: &str) {
        let mut s = self.state();
        for w in s.teams.workspaces.iter_mut() {
            for i in w.invites.iter_mut().filter(|i| i.id == id) {
                i.expires_at = now_ms() - 60_000;
            }
        }
    }

    /// `ws`'s plan: its `status` (`none`, `active`, `past_due`, `lapsed`) and, when given, its seats. Its members hear
    /// `workspaces.changed`.
    pub fn set_workspace_plan(&self, ws: &str, status: &str, seats: Option<i64>) {
        let mut s = self.state();
        let state = &mut *s;
        if let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == ws) {
            w.status = status.to_string();
            if let Some(n) = seats {
                w.seats = n;
            }
            w.tell_members(&state.relay);
        }
    }

    /// Plays a server that rewrote its history: event `seq` of `ws`'s audit log gets other details (`"tampered": true`),
    /// and no hash changes, so a chain checked again no longer leads to the heads it signed.
    pub fn tamper_audit_event(&self, ws: &str, seq: i64) {
        if let Some(e) = self.state().teams.workspaces.iter_mut().find(|w| w.id == ws)
            .and_then(|w| w.audit.iter_mut().find(|e| e.event.get("seq").and_then(Value::as_i64) == Some(seq)))
        {
            let mut details = e.event.get("details").and_then(Value::as_object).cloned().unwrap_or_default();
            details.insert("tampered".into(), Value::Bool(true));
            e.event["details"] = Value::Object(details);
        }
    }

    /// `ws`'s invites, every one, oldest first, with its token and state (`waiting`, `used`, `withdrawn`, `expired`).
    pub fn workspace_invites(&self, ws: &str) -> Vec<Value> {
        let s = self.state();
        let now = now_ms();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.invites.iter().map(|i| {
            let state = if i.used { "used" } else if i.withdrawn { "withdrawn" } else if i.expires_at <= now { "expired" } else { "waiting" };
            let mut v = invite_json(i);
            v["token"] = Value::String(i.token.clone());
            v["state"] = Value::String(state.into());
            v["link"] = Value::String(format!("/invite#t={}", i.token));
            v
        }).collect()).unwrap_or_default()
    }

    /// `ws`'s audit log as stored, oldest first: each event with its hash and IP address.
    pub fn workspace_audit(&self, ws: &str) -> Vec<Value> {
        let s = self.state();
        s.teams.workspaces.iter().find(|w| w.id == ws).map(|w| w.audit.iter().map(AuditEvent::json).collect()).unwrap_or_default()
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
        let list: Vec<Value> = s.teams.workspaces.iter().filter_map(|w| Some(ws_json(w, w.member(account)?))).collect();
        return Some(Reply::json(200, &Value::Array(list)));
    }
    // HT-137: the calling computer's name, for the audit log
    let device_name = s.devices.iter().find(|d| d.id == device).map(|d| d.name.clone());
    if method == "POST" && parts.len() == 1 {
        return Some(make_workspace(&mut s, account, device_name.as_deref(), body));
    }
    let ws_id = parts.get(1)?.to_string();
    let rest: Vec<&str> = parts[2..].to_vec();
    if method == "DELETE" && rest.is_empty() {
        return Some(delete_workspace(&mut s, &ws_id, account, body));
    }
    let versions = s.teams.versions;
    let state = &mut *s;
    let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == ws_id) else {
        return Some(not_found("There is no such workspace."));
    };
    if !matches!(method, "GET") {
        w.received.push((method.to_string(), format!("/{}", rest.join("/")), body.clone()));
    }
    let Some(me) = w.member(account) else { return Some(not_member(&w.name)) };
    let (role, member_id, my_name) = (me.role.clone(), me.member_id.clone(), me.name.clone());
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
    let relay = &mut state.relay;
    let devices = &state.devices;
    let me_ref = Some((member_id.as_str(), my_name.as_str()));
    let dev = device_name.as_deref();
    let is_admin = matches!(role.as_str(), "owner" | "admin");
    Some(match (method, rest.as_slice()) {
        ("POST", ["devices"]) => {
            if !w.devices.iter().any(|d| d == device) {
                w.devices.push(device.to_string());
                w.record(me_ref, dev, "workspace.opened", Some(("device", device)), json!({ "name": dev }));
            }
            Reply::empty(204)
        }
        ("DELETE", ["devices", id]) => {
            if !id.eq_ignore_ascii_case(device) {
                return Some(Reply::error(403, "not_yours", "Only that computer can close the workspace there."));
            }
            if w.devices.iter().any(|d| d.eq_ignore_ascii_case(id)) {
                w.record(me_ref, dev, "workspace.closed", Some(("device", device)), json!({ "name": dev }));
            }
            w.devices.retain(|d| !d.eq_ignore_ascii_case(id));
            Reply::empty(204)
        }
        // HT-137: Rename
        ("PATCH", []) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            let name = body.get("name").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
            if name.is_empty() || name.chars().count() > 80 {
                return Some(invalid("A workspace's name is 1 to 80 characters."));
            }
            let from = std::mem::replace(&mut w.name, name.clone());
            w.record(me_ref, dev, "workspace.renamed", Some(("workspace", &ws_id)), json!({ "from": from, "to": name }));
            w.tell_members(relay);
            let me = w.member(account).map(|m| ws_json(w, m)).unwrap_or(Value::Null);
            Reply::json(200, &me)
        }
        // HT-137: a member's role, with the code
        ("PATCH", ["members", mid]) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            let Some(target) = w.member_by_id(mid) else { return Some(not_found("There is no such member.")) };
            let (t_role, t_account, t_name) = (target.role.clone(), target.account.clone(), target.name.clone());
            let new_role = body.get("role").and_then(Value::as_str).unwrap_or_default().to_string();
            if !matches!(new_role.as_str(), "owner" | "admin" | "member" | "viewer") {
                return Some(invalid("role is owner, admin, member or viewer."));
            }
            if (t_role == "owner" || new_role == "owner") && role != "owner" {
                return Some(role_refused(&w.name));
            }
            if t_role == "owner" && new_role != "owner" && w.owners() <= 1 {
                return Some(Reply::error(409, "last_owner", &format!("{} needs an owner. Make another member an owner first.", w.name)));
            }
            if t_role == "viewer" && new_role != "viewer" && w.seats_used() as i64 >= w.seats {
                return Some(Reply::error(409, "no_seat", &format!("{} has no free seat for a member. Add a seat in Plan and seats.", w.name)));
            }
            if new_role == "viewer" && t_role != "viewer" && w.viewers() >= MAX_VIEWERS {
                return Some(Reply::error(409, "no_seat", &format!("{} has 10 viewers already: that's the most.", w.name)));
            }
            if let Some(r) = code_refused(body) {
                return Some(r);
            }
            if let Some(m) = w.members.iter_mut().find(|m| m.member_id == *mid && !m.removed) {
                m.role = new_role.clone();
            }
            w.record(me_ref, dev, "member.role_changed", Some(("member", mid)), json!({ "name": t_name, "from": t_role, "to": new_role }));
            relay.broadcast_on(&format!("private-workspace.{}", w.id), "members.changed", &json!({}));
            relay.broadcast(&t_account, "workspaces.changed", &json!({}), None);
            Reply::json(200, &member_json(w.member_by_id(mid).expect("the member just changed"), w, devices))
        }
        // HT-137: remove a member (with the code), or leave (yourself, no code)
        ("DELETE", ["members", mid]) => {
            let Some(target) = w.member_by_id(mid) else { return Some(not_found("There is no such member.")) };
            let (t_role, t_account, t_name) = (target.role.clone(), target.account.clone(), target.name.clone());
            let leaving = t_account == account;
            if leaving {
                if t_role == "owner" && w.owners() <= 1 {
                    let n = w.name.clone();
                    return Some(Reply::error(409, "last_owner",
                        &format!("You're {n}'s only owner. Make another member an owner first, then leave. Or delete {n}, at the end of Plan and seats.")));
                }
            } else {
                if !is_admin || (t_role == "owner" && role != "owner") {
                    return Some(role_refused(&w.name));
                }
                let to = body.get("reassign_to").filter(|v| !v.is_null());
                if let Some(to) = to {
                    let ok = to.as_str().is_some_and(|to| to != *mid && w.member_by_id(to).is_some());
                    if !ok {
                        return Some(invalid("reassign_to is another member's member_id."));
                    }
                }
                if let Some(r) = code_refused(body) {
                    return Some(r);
                }
            }
            if let Some(m) = w.members.iter_mut().find(|m| m.member_id == *mid && !m.removed) {
                m.removed = true;
            }
            if leaving {
                w.record(me_ref, dev, "member.left", Some(("member", mid)), json!({ "name": t_name }));
            } else {
                let to = body.get("reassign_to").cloned().unwrap_or(Value::Null);
                w.record(me_ref, dev, "member.removed", Some(("member", mid)), json!({ "name": t_name, "reassign_to": to }));
            }
            let theirs: Vec<String> = devices.iter().filter(|d| d.account == t_account).map(|d| d.id.clone()).collect();
            w.devices.retain(|d| !theirs.contains(d));
            let channel = format!("private-workspace.{}", w.id);
            relay.leave_channel(&channel, &theirs);
            relay.broadcast_on(&channel, "members.changed", &json!({}));
            relay.broadcast(&t_account, "member.removed", &json!({ "workspace_id": w.id }), None);
            relay.broadcast(&t_account, "workspaces.changed", &json!({}), None);
            Reply::empty(204)
        }
        // HT-137: invites
        ("POST", ["invites"]) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            let email = body.get("email").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
            let new_role = body.get("role").and_then(Value::as_str).unwrap_or_default().to_string();
            if !valid_email(&email) {
                return Some(invalid("That isn't an email address."));
            }
            if !matches!(new_role.as_str(), "admin" | "member" | "viewer") {
                return Some(invalid("role is admin, member or viewer."));
            }
            if w.members.iter().any(|m| !m.removed && m.email.eq_ignore_ascii_case(&email)) {
                return Some(Reply::error(409, "member", &format!("{email} is in {} already.", w.name)));
            }
            if new_role == "viewer" && w.viewers() >= MAX_VIEWERS {
                return Some(Reply::error(409, "no_seat", &format!("{} has 10 viewers already: that's the most.", w.name)));
            }
            if new_role != "viewer" && w.seats_used() as i64 >= w.seats {
                return Some(Reply::error(409, "no_seat",
                    &format!("{} has no free seat for a member. Add a seat in Plan and seats, or invite them as a viewer.", w.name)));
            }
            let now = now_ms();
            let i = InviteState {
                id: new_id(), email: email.clone(), role: new_role.clone(), token: hex(&random::<24>().unwrap_or([9; 24])),
                expires_at: now + INVITE_MS, sent_at: now, invited_by: my_name.clone(), used: false, withdrawn: false,
            };
            // Send again: the new invite replaces the one that waits
            w.invites.retain(|x| x.used || x.withdrawn || !x.email.eq_ignore_ascii_case(&email));
            w.invites.push(i.clone());
            w.record(me_ref, dev, "invite.sent", Some(("invite", &i.id)), json!({ "email": email, "role": new_role }));
            relay.broadcast_on(&format!("private-workspace.{}", w.id), "members.changed", &json!({}));
            Reply::json(201, &invite_json(&i))
        }
        ("GET", ["invites"]) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            Reply::json(200, &Value::Array(w.invites.iter().filter(|i| !i.used && !i.withdrawn).map(invite_json).collect()))
        }
        ("DELETE", ["invites", id]) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            let Some(i) = w.invites.iter_mut().find(|i| i.id == *id && !i.used && !i.withdrawn) else {
                return Some(not_found("There is no such invite."));
            };
            i.withdrawn = true;
            let email = i.email.clone();
            w.record(me_ref, dev, "invite.withdrawn", Some(("invite", id)), json!({ "email": email }));
            relay.broadcast_on(&format!("private-workspace.{}", w.id), "members.changed", &json!({}));
            Reply::empty(204)
        }
        // HT-137: the audit log, newest first, 100 at a time, with the signed head of its end
        ("GET", ["audit"]) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            let before = query.get("before").and_then(|b| b.parse::<i64>().ok()).unwrap_or(i64::MAX);
            let limit = query.get("limit").and_then(|l| l.parse::<usize>().ok()).unwrap_or(100).clamp(1, 100);
            let events: Vec<Value> = w.audit.iter().rev()
                .filter(|e| e.event.get("seq").and_then(Value::as_i64).is_some_and(|s| s < before))
                .take(limit).map(AuditEvent::json).collect();
            Reply::json(200, &json!({ "events": events, "head": w.live_head() }))
        }
        ("POST", ["audit", "export"]) => {
            if !is_admin {
                return Some(role_refused(&w.name));
            }
            let day = |k: &str| body.get(k).and_then(Value::as_str).and_then(parse_day);
            let (Some(from), Some(to)) = (day("from"), day("to")) else {
                return Some(invalid("from and to are dates, YYYY-MM-DD."));
            };
            if from > to {
                return Some(invalid("from comes before to."));
            }
            if let Some(r) = code_refused(body) {
                return Some(r);
            }
            let mut csv = String::from("seq,at,member,device,kind,target_type,target_id,details,ip\r\n");
            for e in w.audit.iter() {
                let at = e.event.get("at").and_then(Value::as_i64).unwrap_or(0);
                if !(from..=to).contains(&at.div_euclid(DAY_MS)) {
                    continue;
                }
                let text = |k: &str| e.event.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                let who = e.event.get("member").and_then(|m| m.get("name")).and_then(Value::as_str).unwrap_or("Hersir Cloud");
                let details = e.event.get("details").filter(|d| !d.is_null()).map(|d| d.to_string()).unwrap_or_default();
                let seq = e.event.get("seq").and_then(Value::as_i64).unwrap_or(0).to_string();
                let row = [seq, iso(at), who.to_string(), text("device"), text("kind"), text("target_type"), text("target_id"), details, e.ip.clone()];
                csv.push_str(&row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
                csv.push_str("\r\n");
            }
            let (from_text, to_text) = (body["from"].as_str().unwrap_or_default().to_string(), body["to"].as_str().unwrap_or_default().to_string());
            w.record(me_ref, dev, "audit.exported", Some(("audit", &ws_id)), json!({ "from": from_text, "to": to_text }));
            Reply {
                status: 200,
                headers: vec![
                    ("Content-Type".into(), "text/csv; charset=utf-8".into()),
                    ("Content-Disposition".into(), format!("attachment; filename=\"audit-{from_text}-to-{to_text}.csv\"")),
                ],
                body: csv.into_bytes(),
            }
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
            let seq = w.seq;
            let mut next_number = 1;
            for (tbl, row_id, b) in new_rows {
                if tbl == "tasks"
                    && let Some(n) = b.get("identifier").and_then(Value::as_str).and_then(number_in)
                {
                    next_number = next_number.max(n + 1);
                }
                w.rows.insert((tbl, row_id), RowState {
                    project_id: Some(project_id.clone()), version: seq, long: None, made_by: Some(member_id.clone()), deleted_by: None,
                    body: b, deleted: false,
                });
            }
            w.record(me_ref, dev, "project.shared", Some(("project", &project_id)), json!({ "key": key }));
            w.projects.push(ProjectState { project_id, key, device: device.to_string(), member_id: member_id.clone(), stopped: false, next_number });
            w.changed(relay);
            Reply::json(200, &json!({ "seq": w.seq }))
        }
        ("DELETE", ["projects", pid]) => {
            let Some(p) = w.project(pid) else { return Some(not_found("This project isn't shared with this workspace.")) };
            if !(matches!(role.as_str(), "owner" | "admin") || p.member_id == member_id) {
                return Some(role_refused(&w.name));
            }
            let pid = pid.to_string();
            let key = p.key.clone();
            for p in w.projects.iter_mut().filter(|p| p.project_id == pid) {
                p.stopped = true;
            }
            w.record(me_ref, dev, "project.unshared", Some(("project", &pid)), json!({ "key": key }));
            w.rows.retain(|_, r| r.project_id.as_deref() != Some(pid.as_str()));
            w.seq += 1;
            w.changed(relay);
            Reply::empty(204)
        }
        // HT-138: the projects shared with the workspace now, for app.hersir.dev's board
        ("GET", ["projects"]) => {
            let list: Vec<Value> = w.projects.iter().filter(|p| !p.stopped)
                .map(|p| json!({ "project_id": p.project_id, "key": p.key, "shared_by": p.member_id })).collect();
            Reply::json(200, &Value::Array(list))
        }
        ("GET", ["projects", pid, "rows"]) => {
            if w.project(pid).is_none() {
                return Some(not_found("This project isn't shared with this workspace."));
            }
            let mut rows: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            for ((tbl, _), r) in &w.rows {
                // a label, a client or a column: in the project while a row of it points at it, as on a copy
                let back = matches!(schema.table(tbl).and_then(|t| t.project_path()), Some(ProjectPath::Back { .. }));
                let inside = if back { w.back_in(&schema, tbl, &r.body, pid) } else { r.project_id.as_deref() == Some(*pid) };
                if !r.deleted && inside {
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
                let mut cols = c.get("cols").cloned().filter(|v| !v.is_null());
                let base = c.get("base_version").and_then(Value::as_i64);
                if let Some((seq, version, identifier)) = w.taken.get(&id) {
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
                let cols_map = cols.as_ref().and_then(Value::as_object).unwrap_or(&empty).clone();
                if let Some(why) = off_schema(&schema, &tbl, &cols_map) {
                    no("invalid", &why, None);
                    continue;
                }
                // HC-d: the role's `write` list of the table, per kind of change
                let kind = match op.as_str() {
                    "insert" => sharing_op::Insert,
                    "update" => sharing_op::Update,
                    _ => sharing_op::Delete,
                };
                let may = schema.table(&tbl).zip(serde_json::from_value::<gizai_core::sharing::Role>(json!(role)).ok())
                    .is_some_and(|(t, r)| t.may(r, kind));
                if !may {
                    no("role", &format!("Your role in {} can't do this.", w.name), None);
                    continue;
                }
                let key = (tbl.clone(), row_id.clone());
                let stored = w.rows.get(&key);
                let project = match (op.as_str(), stored) {
                    ("insert", _) => w.project_of(&schema, &tbl, &cols_map).or_else(|| stored.and_then(|r| r.project_id.clone())),
                    (_, Some(r)) => r.project_id.clone(),
                    (_, None) => None,
                };
                let back = matches!(schema.table(&tbl).and_then(|t| t.project_path()), Some(ProjectPath::Back { .. }));
                if let Some(pid) = &project {
                    if w.project(pid).is_none() {
                        no("invalid", &format!("This row isn't in a project shared with {}.", w.name), None);
                        continue;
                    }
                } else if !(back && w.projects.iter().any(|p| !p.stopped)) && !(op != "insert" && stored.is_none()) {
                    no("invalid", &format!("This row isn't in a project shared with {}.", w.name), None);
                    continue;
                }
                if cols.as_ref().is_some_and(looks_secret) {
                    no("looks_secret", "This looks like it holds a secret, so Hersir Cloud didn't take it.", None);
                    continue;
                }
                if op != "insert" && stored.is_none() {
                    no("not_found", "Hersir Cloud doesn't have this row.", None);
                    continue;
                }
                let row_now = stored.filter(|r| !r.deleted).map(|r| Value::Object(r.body.clone()));
                let ident = |r: &RowState| r.body.get("identifier").and_then(Value::as_str).map(str::to_string)
                    .unwrap_or_else(|| "This".to_string());
                if let Some(r) = stored.filter(|r| op != "insert" && r.deleted) {
                    let by = r.deleted_by.clone().unwrap_or_else(|| "someone".into());
                    no("deleted", &format!("{} was deleted by {by}.", ident(r)), None);
                    continue;
                }
                // a row archived meanwhile (its deleted_at set): a change that doesn't restore it is refused
                if let Some(r) = stored.filter(|r| r.body.get("deleted_at").is_some_and(|d| !d.is_null()) && !cols_map.contains_key("deleted_at")) {
                    let by = r.deleted_by.clone().unwrap_or_else(|| "someone".into());
                    no("deleted", &format!("{} was deleted by {by}.", ident(r)), row_now);
                    continue;
                }
                // a member deletes only the cards they made
                if op == "delete" && tbl == "tasks" && role == "member" && stored.and_then(|r| r.made_by.as_deref()) != Some(member_id.as_str()) {
                    no("role", &format!("Your role in {} can't do this.", w.name), None);
                    continue;
                }
                let long_text = LONG_TEXTS.iter().any(|k| cols_map.contains_key(*k));
                if let (Some(b), Some(r)) = (base, stored)
                    && long_text
                    && let Some(l) = r.long.as_ref().filter(|l| l.device != device && b < l.seq)
                {
                    no("version", &format!("{} changed this while you wrote. Yours is kept.", l.name), row_now);
                    continue;
                }
                // HC-d: a new card's number is the server's
                let mut identifier = None;
                // a card made again after its delete keeps the number it had
                let had = stored.and_then(|r| r.body.get("identifier")).and_then(Value::as_str).filter(|i| number_in(i).is_some()).map(str::to_string);
                if op == "insert" && tbl == "tasks" && (stored.is_none() || had.is_some())
                    && let Some(p) = project.as_ref().and_then(|pid| w.projects.iter_mut().find(|p| &p.project_id == pid && !p.stopped))
                {
                    let n = had.unwrap_or_else(|| {
                        let n = format!("{}-{}", p.key, p.next_number);
                        p.next_number += 1;
                        n
                    });
                    if let Some(Value::Object(m)) = cols.as_mut() {
                        m.insert("identifier".into(), Value::String(n.clone()));
                    }
                    identifier = Some(n);
                }
                let cols_map = cols.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
                w.seq += 1;
                let seq = w.seq;
                let entry = w.rows.entry(key).or_insert_with(|| RowState {
                    project_id: project.clone(), version: 0, long: None, made_by: Some(member_id.clone()), deleted_by: None,
                    body: Map::new(), deleted: false,
                });
                match op.as_str() {
                    "delete" => {
                        entry.deleted = true;
                        entry.deleted_by = Some(my_name.clone());
                    }
                    _ => {
                        if op == "insert" && entry.deleted {
                            entry.body.clear();
                            entry.made_by = Some(member_id.clone());
                        }
                        entry.deleted = false;
                        for (k, v) in &cols_map {
                            entry.body.insert(k.clone(), v.clone());
                        }
                        if cols_map.get("deleted_at").is_some_and(|d| !d.is_null()) {
                            entry.deleted_by = Some(my_name.clone());
                        }
                        if let Some(t) = schema.table(&tbl) {
                            for (k, v) in t.key_columns().iter().zip(row_id.split(',')) {
                                entry.body.entry(k.to_string()).or_insert_with(|| Value::String(v.to_string()));
                            }
                        }
                        if entry.project_id.is_none() {
                            entry.project_id = project.clone();
                        }
                        if long_text {
                            entry.long = Some(LongChange { seq, device: device.to_string(), name: my_name.clone() });
                        }
                    }
                }
                entry.version = seq;
                let version = entry.version;
                w.taken.insert(id.clone(), (seq, version, identifier.clone()));
                w.feed.push(FeedState { seq, id: id.clone(), member_id: member_id.clone(), tbl, row_id, op, cols: cols.clone() });
                accepted.push(json!({ "id": id, "seq": seq, "version": version, "identifier": identifier }));
            }
            if !accepted.is_empty() {
                w.changed(relay);
            }
            Reply::json(200, &json!({ "accepted": accepted, "refused": refused }))
        }
        // HT-140: claims (HC-d)
        ("POST", ["claims"]) => {
            if !writer {
                return Some(role_refused(&w.name));
            }
            let Some(task_id) = body.get("task_id").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string) else {
                return Some(invalid("task_id is needed."));
            };
            let run_id = body.get("run_id").and_then(Value::as_str).map(str::to_string).filter(|r| !r.is_empty());
            let card = w.rows.get(&("tasks".to_string(), task_id.clone()))
                .filter(|r| !r.deleted && r.project_id.as_deref().is_some_and(|p| w.project(p).is_some()));
            if card.is_none() {
                return Some(not_found("Hersir Cloud doesn't have this card."));
            }
            let now = now_ms();
            let device_name = state.devices.iter().find(|d| d.id.eq_ignore_ascii_case(device)).map(|d| d.name.clone())
                .unwrap_or_else(|| "a computer".into());
            if let Some(c) = w.claims.get(&task_id) {
                if c.live(now) && !c.device.eq_ignore_ascii_case(device) {
                    return Some(claimed(w, c, &member_id));
                }
                if !c.live(now) {
                    w.claim_events.push(("claim.lapsed".into(), task_id.clone(), c.member_id.clone()));
                }
            }
            let fresh = w.claims.get(&task_id).is_none_or(|c| !c.live(now) || !c.device.eq_ignore_ascii_case(device));
            let expires_at = now + LEASE_MS;
            w.claims.insert(task_id.clone(), ClaimState { member_id: member_id.clone(), device: device.to_string(), device_name, run_id, expires_at });
            if fresh {
                w.claim_events.push(("claim.taken".into(), task_id.clone(), member_id.clone()));
                relay.broadcast_on(&format!("private-workspace.{}", w.id), "claim.changed", &json!({ "task_id": task_id }));
            }
            Reply::json(200, &json!({ "expires_at": expires_at }))
        }
        // HT-170: the live claims of the cards shared there now, for every role
        ("GET", ["claims"]) => {
            let now = now_ms();
            let list: Vec<Value> = w.claims.iter()
                .filter(|(task_id, c)| c.live(now) && w.rows.get(&("tasks".to_string(), (*task_id).clone()))
                    .is_some_and(|r| !r.deleted && r.project_id.as_deref().is_some_and(|p| w.project(p).is_some())))
                .map(|(task_id, c)| json!({ "task_id": task_id, "member_id": c.member_id, "device_name": c.device_name, "expires_at": c.expires_at }))
                .collect();
            Reply::json(200, &Value::Array(list))
        }
        ("PUT", ["claims", task_id]) => {
            let now = now_ms();
            let Some(c) = w.claims.get(*task_id).cloned() else { return Some(not_found("This card has no claim.")) };
            if !c.live(now) {
                return Some(not_found("This claim ran out."));
            }
            if !c.device.eq_ignore_ascii_case(device) {
                return Some(claimed(w, &c, &member_id));
            }
            let expires_at = now + LEASE_MS;
            if let Some(c) = w.claims.get_mut(*task_id) {
                c.expires_at = expires_at;
            }
            Reply::json(200, &json!({ "expires_at": expires_at }))
        }
        ("DELETE", ["claims", task_id]) => {
            let now = now_ms();
            match w.claims.get(*task_id).cloned() {
                Some(c) if c.live(now) && !c.device.eq_ignore_ascii_case(device) => return Some(claimed(w, &c, &member_id)),
                Some(c) => {
                    w.claims.remove(*task_id);
                    let kind = if c.live(now) { "claim.released" } else { "claim.lapsed" };
                    w.claim_events.push((kind.into(), task_id.to_string(), c.member_id));
                    relay.broadcast_on(&format!("private-workspace.{}", w.id), "claim.changed", &json!({ "task_id": task_id }));
                }
                None => {}
            }
            Reply::empty(204)
        }
        ("GET", ["members"]) => {
            let list: Vec<Value> = w.members.iter().filter(|m| !m.removed).map(|m| member_json(m, w, devices)).collect();
            Reply::json(200, &Value::Array(list))
        }
        ("GET", ["audit", "heads"]) => {
            if !matches!(role.as_str(), "owner" | "admin") {
                return Some(role_refused(&w.name));
            }
            let since = query.get("since").cloned().unwrap_or_default();
            let mut list: Vec<Value> = w.heads.iter().filter(|h| h.0 >= since)
                .map(|(day, seq, hash, sig)| json!({ "day": day, "seq": seq, "hash": hash, "sig": sig })).collect();
            // HT-137: the signed head of the chain's end, unless a test gave the heads itself (`add_audit_head`)
            if w.heads.is_empty()
                && let Some(h) = w.live_head().filter(|h| h["day"].as_str().is_some_and(|d| d >= since.as_str()))
            {
                list.push(h);
            }
            Reply::json(200, &Value::Array(list))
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

// ---- HT-137: the calls outside one workspace's path, and Stripe's pages as the fake plays them ----

/// A member as `GET …/members` lists them: with when they joined and the computers of theirs that opened the workspace.
fn member_json(m: &MemberState, w: &Ws, devices: &[super::DeviceState]) -> Value {
    let theirs: Vec<Value> = w.devices.iter().filter_map(|id| devices.iter().find(|d| d.id == *id && d.account == m.account))
        .map(|d| json!({ "name": d.name, "last_seen_at": d.last_seen_at })).collect();
    json!({ "member_id": m.member_id, "name": m.name, "email": m.email, "role": m.role, "joined_at": m.joined_at, "devices": theirs })
}

/// `POST /workspaces` `{ name }`: a workspace with no plan and no seats yet, the caller its owner.
fn make_workspace(s: &mut State, account: &str, device_name: Option<&str>, body: &Value) -> Reply {
    let name = body.get("name").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return invalid("A workspace's name is 1 to 80 characters.");
    }
    let email = s.accounts.iter().find(|a| a.id == account).map(|a| a.email.clone()).unwrap_or_default();
    let (id, member_id) = (new_id(), new_id());
    let owner = MemberState { account: account.to_string(), member_id: member_id.clone(), role: "owner".into(), removed: false,
                              name: name_of_email(&email), email, joined_at: now_ms() };
    let mut w = Ws {
        id: id.clone(), name: name.clone(), status: "none".into(), seats: 0, members: vec![owner], devices: vec![], projects: vec![],
        rows: BTreeMap::new(), feed: vec![], seq: 0, forgotten: 0, taken: HashMap::new(), heads: vec![], received: vec![],
        claims: BTreeMap::new(), claim_events: vec![], invites: vec![], audit: vec![],
    };
    let owner_name = w.members[0].name.clone();
    w.record(Some((&member_id, &owner_name)), device_name, "workspace.created", Some(("workspace", &id)), json!({ "name": name }));
    let answer = ws_json(&w, &w.members[0]);
    s.teams.workspaces.push(w);
    s.relay.broadcast(account, "workspaces.changed", &json!({}), None);
    Reply::json(201, &answer)
}

/// `DELETE /workspaces/{ws}` † `{ code }`: an owner deletes it; it is gone from every member's list.
fn delete_workspace(s: &mut State, ws: &str, account: &str, body: &Value) -> Reply {
    let Some(at) = s.teams.workspaces.iter().position(|w| w.id == ws) else { return not_found("There is no such workspace.") };
    let w = &s.teams.workspaces[at];
    let Some(me) = w.member(account) else { return not_member(&w.name) };
    if me.role != "owner" {
        return role_refused(&w.name);
    }
    if let Some(r) = code_refused(body) {
        return r;
    }
    let w = s.teams.workspaces.remove(at);
    let channel = format!("private-workspace.{}", w.id);
    let all: Vec<String> = s.devices.iter().filter(|d| w.members.iter().any(|m| m.account == d.account)).map(|d| d.id.clone()).collect();
    w.tell_members(&s.relay);
    s.relay.leave_channel(&channel, &all);
    Reply::empty(204)
}

/// A refusal of `POST /invites/accept`, with whose invite it is, so the page can say it.
fn accept_refused(status: u16, code: &str, message: &str, w: Option<(&Ws, &InviteState)>) -> Reply {
    let (ws, i) = (w.map(|x| x.0.name.clone()), w.map(|x| x.1));
    Reply::json(status, &json!({
        "error": code, "message": message, "workspace_name": ws, "inviter": i.map(|i| i.invited_by.clone()),
        "email": i.map(|i| i.email.clone()), "role": i.map(|i| i.role.clone()), "expires_at": i.map(|i| i.expires_at),
    }))
}

/// `POST /invites/accept` `{ token }`: the signed-in account joins the invite's workspace with its role, once, within its 7
/// days, if it is the invite's email's account and there is a seat; an active member gets the workspace again.
pub(super) fn accept(shared: &Shared, account: &str, device: &str, body: &Value) -> Reply {
    let token = body.get("token").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    if token.is_empty() {
        return invalid("token is needed.");
    }
    let mut s = shared.state();
    let state = &mut *s;
    let my_email = state.accounts.iter().find(|a| a.id == account).map(|a| a.email.clone()).unwrap_or_default();
    let device_name = state.devices.iter().find(|d| d.id == device).map(|d| d.name.clone());
    let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.invites.iter().any(|i| i.token == token)) else {
        return accept_refused(410, "invite_used", "This invite can't be found. Ask for a new one.", None);
    };
    let Some(at) = w.invites.iter().position(|i| i.token == token) else { return not_found("There is no such invite.") };
    let i = w.invites[at].clone();
    if let Some(m) = w.member(account) {
        return Reply::json(200, &ws_json(w, m));
    }
    let (name, inviter) = (w.name.clone(), i.invited_by.clone());
    if i.used || i.withdrawn {
        let why = format!("It was used already, or {inviter} withdrew it. If you joined, {name} is in your switcher.");
        return accept_refused(410, "invite_used", &why, Some((w, &i)));
    }
    if i.expires_at <= now_ms() {
        let why = format!("Invites work for 7 days, and this one ended on {}. Ask {inviter} for a new one.", day_month(i.expires_at));
        return accept_refused(410, "invite_expired", &why, Some((w, &i)));
    }
    if !i.email.eq_ignore_ascii_case(&my_email) {
        let why = format!("It went to {}, and you're signed in as {my_email}. Sign in with the invite's address, or ask {inviter} to invite {my_email}.", i.email);
        return accept_refused(403, "invite_account", &why, Some((w, &i)));
    }
    let full = if i.role == "viewer" { w.viewers() >= MAX_VIEWERS } else { w.seats_used() as i64 >= w.seats };
    if full {
        let why = format!("{inviter} invited you as {}, and every seat is taken. We told {inviter}; once there's a seat, this page lets you in.", a_role(&i.role));
        return accept_refused(409, "no_seat", &why, Some((w, &i)));
    }
    let member_id = new_id();
    let shown = name_of_email(&my_email);
    w.members.push(MemberState { account: account.to_string(), member_id: member_id.clone(), role: i.role.clone(), removed: false,
                                 name: shown.clone(), email: my_email.clone(), joined_at: now_ms() });
    w.invites[at].used = true;
    w.record(Some((&member_id, &shown)), device_name.as_deref(), "invite.accepted", Some(("invite", &i.id)),
             json!({ "email": i.email, "role": i.role }));
    state.relay.broadcast_on(&format!("private-workspace.{}", w.id), "members.changed", &json!({}));
    state.relay.broadcast(account, "workspaces.changed", &json!({}), None);
    let me = w.member(account).map(|m| ws_json(w, m)).unwrap_or(Value::Null);
    Reply::json(200, &me)
}

/// Where the browser comes back to after Stripe's page: the request's `Origin`, else its `Referer`'s.
fn origin_of(r: &Request) -> String {
    if let Some(o) = r.header("origin").filter(|o| o.starts_with("http")) {
        return o.trim_end_matches('/').to_string();
    }
    r.header("referer").and_then(|u| {
        let (scheme, rest) = u.split_once("://")?;
        Some(format!("{scheme}://{}", rest.split('/').next()?))
    }).unwrap_or_default()
}

/// The workspace `body` names for billing (`workspace_id`), checked: the caller must be its owner. Ok(None) without one.
fn billing_workspace(s: &State, account: &str, body: &Value) -> Result<Option<String>, Reply> {
    let Some(ws) = body.get("workspace_id").filter(|v| !v.is_null()) else { return Ok(None) };
    let Some(w) = ws.as_str().and_then(|id| s.teams.workspaces.iter().find(|w| w.id == id)) else {
        return Err(not_found("There is no such workspace."));
    };
    match w.member(account) {
        None => Err(not_member(&w.name)),
        Some(m) if m.role != "owner" => Err(role_refused(&w.name)),
        Some(_) => Ok(Some(w.id.clone())),
    }
}

/// `POST /billing/checkout`: Stripe Checkout for the account's Personal plan, or with `{ workspace_id, seats }` for a
/// workspace's Hersir Team (its owner, at least 2 seats); `interval` is `year` (the default) or `month`. → `{ url }`, the
/// fake's own Checkout page.
pub(super) fn checkout(shared: &Shared, account: &str, body: &Value, r: &Request) -> Reply {
    let mut s = shared.state();
    let ws = match billing_workspace(&s, account, body) {
        Ok(ws) => ws,
        Err(reply) => return reply,
    };
    let interval = body.get("interval").and_then(Value::as_str).unwrap_or("year").to_string();
    if !matches!(interval.as_str(), "year" | "month") {
        return invalid("interval is year or month.");
    }
    let seats = body.get("seats").and_then(Value::as_i64).unwrap_or(0);
    if ws.is_some() && seats < 2 {
        return invalid("At least 2 seats.");
    }
    let id = hex(&random::<16>().unwrap_or([3; 16]));
    s.teams.billing.insert(id.clone(), Billing { account: account.to_string(), workspace: ws, seats, interval, origin: origin_of(r) });
    Reply::json(200, &json!({ "url": format!("{}/billing/fake-checkout?s={id}", shared.url) }))
}

/// `POST /billing/portal` (`{ workspace_id }` for a workspace's, its owner): → `{ url }`, the fake's own portal page.
pub(super) fn portal(shared: &Shared, account: &str, body: &Value, r: &Request) -> Reply {
    let mut s = shared.state();
    let ws = match billing_workspace(&s, account, body) {
        Ok(ws) => ws,
        Err(reply) => return reply,
    };
    let id = hex(&random::<16>().unwrap_or([4; 16]));
    s.teams.billing.insert(id.clone(), Billing { account: account.to_string(), workspace: ws, seats: 0, interval: String::new(), origin: origin_of(r) });
    Reply::json(200, &json!({ "url": format!("{}/billing/fake-portal?s={id}", shared.url) }))
}

/// Where a session's page goes back to: the account's Plan and billing, or the workspace's Plan and seats.
fn back_to(b: &Billing, after_checkout: bool) -> String {
    let back = if after_checkout { "?back=checkout" } else { "" };
    match &b.workspace {
        Some(ws) => format!("{}/#/ws/{ws}/plan{back}", b.origin),
        None => format!("{}/#/account/plan{back}", b.origin),
    }
}

/// Stripe's pages as the fake plays them (no sign-in, as Stripe's own): `GET /billing/fake-checkout?s=…` (Pay, or back),
/// `GET /billing/fake-checkout/pay?s=…` (the plan is on: 303 back to app.hersir.dev) and `GET /billing/fake-portal?s=…`.
pub(super) fn billing_page(shared: &Shared, r: &Request) -> Reply {
    let id = r.query.get("s").cloned().unwrap_or_default();
    let mut s = shared.state();
    let state = &mut *s;
    let Some(b) = state.teams.billing.get(&id) else { return not_found("There is no such Stripe session.") };
    let what = match &b.workspace {
        Some(ws) => {
            let name = state.teams.workspaces.iter().find(|w| w.id == *ws).map(|w| w.name.clone()).unwrap_or_default();
            format!("Hersir Team for {name}, {} seats, billed every {}", b.seats, b.interval)
        }
        None => format!("Hersir Personal, billed every {}", b.interval),
    };
    match r.path.as_str() {
        "/billing/fake-checkout" => web_page(&format!(
            "<h1>Stripe Checkout (fake)</h1><p>{}</p><p><a id=\"pay\" href=\"/billing/fake-checkout/pay?s={}\">Pay</a></p>\
             <p><a id=\"back\" href=\"{}\">Back</a></p>",
            esc(&what), esc(&id), esc(&back_to(b, false)),
        )),
        "/billing/fake-portal" => web_page(&format!(
            "<h1>Stripe's portal (fake)</h1><p>Payment method, invoices, VAT number and cancelling.</p><p><a id=\"back\" href=\"{}\">Back</a></p>",
            esc(&back_to(b, false)),
        )),
        "/billing/fake-checkout/pay" => {
            let b = state.teams.billing.remove(&id).expect("the session was just found");
            match &b.workspace {
                Some(ws) => {
                    if let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == *ws) {
                        w.status = "active".into();
                        w.seats = b.seats;
                        let who = w.member(&b.account).map(|m| (m.member_id.clone(), m.name.clone()));
                        w.record(who.as_ref().map(|(id, n)| (id.as_str(), n.as_str())), None, "plan.changed", Some(("workspace", ws)),
                                 json!({ "seats": b.seats, "interval": b.interval }));
                        w.tell_members(&state.relay);
                    }
                }
                None => {
                    if let Some(a) = state.account_mut(&b.account) {
                        a.plan = Plan::Active { valid_until: None };
                    }
                }
            }
            Reply { status: 303, headers: vec![("Location".into(), back_to(&b, true))], body: vec![] }
        }
        _ => not_found("There is nothing here."),
    }
}
