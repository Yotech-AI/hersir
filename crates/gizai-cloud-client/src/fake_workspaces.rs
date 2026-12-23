//! The fake Hersir Cloud's Teams, part of `fake`. It answers as hersir-cloud's PROTOCOL.md says (*Workspaces*, *Billing*,
//! *Errors*), with the server's own statuses, codes, fields and sentences (HT-186; it was written before the server was, in
//! HT-136 to HT-170, and guessed some of them):
//!
//! - **Workspaces** (phase 1): `GET` and `POST /workspaces`, `PATCH` and `DELETE /workspaces/{ws}` †, `GET …/members`,
//!   `PATCH …/members/{member_id}` † and `DELETE …/members/{member_id}` † (your own: leave, no code), `POST`, `GET` and
//!   `DELETE …/invites`, `POST /invites/accept` (`404 not_found` for every invite that doesn't work). `status` is `active`
//!   (also without a plan: 0 seats), `read_only` or `lapsed`; no free seat, an 11th viewer and a read-only workspace are
//!   `402 plan_required`; the last owner is `422 invalid`. † needs the authenticator's code: `403 code_required`, and
//!   `429 slow_down` after 5 wrong ones in 15 minutes.
//! - **The audit log**: `GET …/audit` (`{ events, head, checkpoint }`), `GET …/audit/heads`, `POST …/audit/export` † (CSV).
//! - **Shared projects** (phase 2): `POST` and `DELETE …/devices`, `GET`, `POST` and `DELETE …/projects`, `GET
//!   …/projects/{project_id}/rows` (every shared table, each row with its `version`), `GET …/changes` (the feed, with the
//!   server's own `shared_projects` entries; `410 too_old`).
//! - **Members' writes** (phase 3): `POST …/changes`, each change checked on its own in the server's order: the table and the
//!   key, the role, the fields, `not_found`, `deleted`, the project, `version` (a long text, field by field, against the
//!   feed), the references, `looks_secret`. A row's version starts at 1 (or as it was shared) and goes up by one per change.
//! - **Claims** (phase 3, with HC-29's take without a run): `GET`, `POST`, `PUT` and `DELETE …/claims`, 30 minutes.
//! - **Billing**: `POST /billing/checkout` and `/billing/portal`, with Stripe's pages played by the fake
//!   (`/billing/fake-checkout`, `/billing/fake-portal`), which come back to `/w/<ws>/plan?checkout=success&session_id=…` and
//!   `/account?checkout=success&session_id=…` (`?checkout=cancelled`) on the page's own address.
//! - **The entitlement** (`plan_of`): a seat in a workspace with a plan makes the account's plan `team`.
//! - **Reverb**: `private-workspace.<ws>` (`ws.changed { seq }`, `members.changed {}`, `claim.changed { task_id }`) and, on
//!   the account's channel, `workspaces.changed {}`, `member.removed { workspace_id }` and `entitlement.changed {}`.
//!
//! What it doesn't play: the 120 calls a minute (`fail_next` answers `429` once), the scheduled commands (`sign_audit_head`,
//! `prune_audit`, `expire_claims` and `forget_changes` are those, when a test asks), the countries a plan is sold in, and an
//! authenticator that changes: `WEB_CODE` is right at any time, and again and again unless `codes_work_once`.
//!
//! The audit chain: each event's `hash` is the lowercase hex SHA-256 of the hash before it (64 zeros for the first, the
//! checkpoint's after a prune) followed by the canonical JSON of `{ at, details, device_id, id, kind, member_id, seq,
//! target_id, target_type, workspace_id }`. A head is `{ day, seq, hash, sig }`: `sig` is the base64 Ed25519 signature of the
//! canonical JSON of `{ workspace, day, seq, hash }`, with the fake's test key (`AUDIT_TEST_SEED`). No answer holds the key:
//! a build has its public half (`VITE_HERSIR_AUDIT_KEY`, `audit_key_b64`).
//!
//! Everything a computer sends to the Teams calls is kept as it came (`workspace_received`), so a test reads what left.
use std::collections::{BTreeMap, HashMap};

use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use gizai_core::sharing::{Op as sharing_op, ProjectPath, SharedTable, SharingSchema};

use super::{DeviceState, FakeCloud, Plan, Reply, Request, Shared, State, esc, invalid, not_found, relay::{RelayState, uuid7 as new_id}, web_page};
use crate::util::{b64, hex, now_ms, random};

/// HT-137: the seed of the fake's audit key, its test stand-in for Hersir Cloud's `HERSIR_AUDIT_KEY` (Ed25519): every head
/// it signs is signed with it.
pub const AUDIT_TEST_SEED: [u8; 32] = [0x41; 32];
const MINUTE_MS: i64 = 60 * 1000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
/// HT-137: an invite works for 7 days; a workspace sends at most 50 a day.
const INVITE_MS: i64 = 7 * DAY_MS;
const INVITES_PER_DAY: usize = 50;
/// HT-137: a workspace's free viewers, at most.
const MAX_VIEWERS: usize = 10;
/// The seats a Team plan can have.
const MIN_SEATS: i64 = 2;
const MAX_SEATS: i64 = 1000;
/// The pool a seat adds to its workspace's Cloud Backup (25 GB).
const SEAT_BYTES: i64 = 25_000_000_000;
/// A plan that ended can be read for 60 days.
const READ_ONLY_MS: i64 = 60 * DAY_MS;
/// HT-137: the hash before a chain's first event.
const CHAIN_START: &str = "0000000000000000000000000000000000000000000000000000000000000000";
/// A wrong code counts for 15 minutes, and 5 of them stop the account's codes; a used code is refused for 5 minutes.
const WRONG_CODES: usize = 5;
const WRONG_CODE_MS: i64 = 15 * MINUTE_MS;
const USED_CODE_MS: i64 = 5 * MINUTE_MS;

/// HT-140: a claim's lease (30 minutes).
pub const LEASE_MS: i64 = 30 * MINUTE_MS;

/// The oldest sharing version Hersir Cloud takes; the newest is the schema's own.
const OLDEST_SHARING: u32 = 1;
/// The most changes a call sends, and the longest text of a field.
const MAX_CHANGES: usize = 500;
const MAX_TEXT: usize = 262_144;
/// The feed's own entries (a project shared, or no longer): never sent by a computer.
const SHARED_PROJECTS: &str = "shared_projects";
const CARDS: &str = "tasks";
const COLUMNS: &str = "workflow_states";
/// The long texts, whose changes are checked against the row's version.
const LONG_TEXTS: &[&str] = &["description_md", "acceptance_md"];

/// A workspace a test made (`FakeCloud::add_workspace`): its id, and the member id of the account it was made for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeWorkspace {
    pub id: String,
    pub member_id: String,
}

#[derive(Default)]
pub(super) struct TeamsState {
    workspaces: Vec<Ws>,
    /// The sharing versions taken: `oldest` to `newest` (None: 1 to this build's schema).
    versions: Option<(u32, u32)>,
    /// HT-137: Stripe's pages as the fake plays them, by session id.
    billing: HashMap<String, Billing>,
    codes: Codes,
    /// When each account's last seat in a workspace with a plan ended (HC-23).
    ended_seats: HashMap<String, i64>,
}

/// The authenticator codes accounts sent with admin calls.
#[derive(Default)]
struct Codes {
    /// `codes_work_once`: a used code is refused, as the server refuses it.
    once: bool,
    /// Account → when each wrong code came.
    wrong: HashMap<String, Vec<i64>>,
    /// (account, code) → when it was used.
    used: HashMap<(String, String), i64>,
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

/// HT-137: an invite: its email and role, the token its link carries, when it was made and ends, who sent it, and whether it
/// was used or withdrawn.
#[derive(Clone)]
struct InviteState {
    id: String,
    email: String,
    role: String,
    token: String,
    created_at: i64,
    expires_at: i64,
    /// The sender's member id.
    invited_by: Option<String>,
    used: bool,
    withdrawn: bool,
}

impl InviteState {
    fn new(email: &str, role: &str, invited_by: Option<String>) -> InviteState {
        let now = now_ms();
        InviteState {
            id: new_id(), email: email.to_string(), role: role.to_string(),
            token: base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random::<32>().unwrap_or([9; 32])),
            created_at: now, expires_at: now + INVITE_MS, invited_by, used: false, withdrawn: false,
        }
    }

    fn pending(&self, now: i64) -> bool {
        !self.used && !self.withdrawn && self.expires_at > now
    }
}

/// Who did something, for the audit log: the member and the computer they did it from (neither: Hersir Cloud itself).
#[derive(Clone, Default)]
struct Actor {
    member: Option<String>,
    device: Option<String>,
}

impl Actor {
    fn member(id: &str) -> Actor {
        Actor { member: Some(id.to_string()), device: None }
    }
}

/// HT-137: one event of the audit log: what is hashed (`at`, `details`, `device_id`, `id`, `kind`, `member_id`, `seq`,
/// `target_id`, `target_type`, `workspace_id`), its hash, and the IP address (not hashed, only in the CSV export).
struct AuditEvent {
    event: Value,
    hash: String,
    ip: String,
}

struct Ws {
    id: String,
    name: String,
    /// `none`, `active`, `past_due`, `read_only` or `lapsed`: `status` says what the API answers of it.
    plan: String,
    /// The seats its plan pays for, while it is on.
    paid_seats: i64,
    /// The account whose Stripe subscription pays for it.
    payer: Option<String>,
    /// Deleted: only the audit log is still there.
    deleted: bool,
    members: Vec<MemberState>,
    /// The computers that opened it, and when.
    devices: Vec<(String, i64)>,
    projects: Vec<ProjectState>,
    /// The true copy: (tbl, row_id) → the row. A stopped project's rows stay.
    rows: BTreeMap<(String, String), RowState>,
    feed: Vec<FeedState>,
    seq: i64,
    /// Changes up to this seq are forgotten: asking after an older one is `410 too_old`.
    forgotten: i64,
    /// Change id → its first answer, so one sent again is answered the same.
    taken: HashMap<String, Value>,
    /// The audit log's signed daily heads: (day, seq, hash, sig).
    heads: Vec<(String, i64, String, String)>,
    /// Where the chain was cut after a year: (seq, hash) of the last event that went.
    checkpoint: Option<(i64, String)>,
    /// Every Teams body computers sent, as it came: (method, path, body).
    received: Vec<(String, String, Value)>,
    /// HT-140: the cards' claims, by task id (a lapsed one stays until it is taken again or `expire_claims`).
    claims: BTreeMap<String, ClaimState>,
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
    /// The name of a computer the fake has no device of (`take_as`).
    device_name: String,
    run_id: Option<String>,
    expires_at: i64,
}

impl ClaimState {
    fn live(&self, now: i64) -> bool {
        self.expires_at > now
    }
}

#[derive(Clone)]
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
    /// The computer that shared it.
    device: String,
    /// The member who shared it.
    member_id: String,
    /// The feed's seq of the share.
    seq: i64,
    created_at: i64,
    stopped: bool,
    /// The number the next card made on any copy gets (card numbers are the server's).
    next_number: i64,
}

#[derive(Clone)]
struct RowState {
    /// The project of a row with one of its own; None for a row projects point at (a column, a label, a client).
    project_id: Option<String>,
    version: i64,
    /// The seq of its last change (of the share that brought it).
    seq: i64,
    body: Map<String, Value>,
    deleted: bool,
    /// The member who made it with a change; None: it came with the share, so it is the sharer's.
    created_by: Option<String>,
    deleted_by: Option<String>,
}

impl RowState {
    /// As every answer gives a row: its fields and its version.
    fn api(&self) -> Value {
        let mut b = self.body.clone();
        b.insert("version".into(), json!(self.version));
        Value::Object(b)
    }
}

struct FeedState {
    seq: i64,
    id: String,
    member_id: Option<String>,
    device: Option<String>,
    agent: Option<String>,
    tbl: String,
    row_id: String,
    op: String,
    cols: Map<String, Value>,
    /// The row's version after it (None: one of the feed's own entries).
    version: Option<i64>,
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() })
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

fn email_of(s: &State, account: &str) -> String {
    s.accounts.iter().find(|a| a.id == account).map(|a| a.email.clone()).unwrap_or_default()
}

/// An owner, an admin or a member takes a seat, and writes; a viewer does neither.
fn takes_seat(role: &str) -> bool {
    role != "viewer"
}

fn manages(role: &str) -> bool {
    matches!(role, "owner" | "admin")
}

fn is_role(role: &str) -> bool {
    matches!(role, "owner" | "admin" | "member" | "viewer")
}

// ---- the refusals, with the server's sentences ----

fn no_workspace() -> Reply {
    not_found("Hersir Cloud has no such workspace.")
}

fn cant(name: &str) -> String {
    format!("Your role in {name} can't do this.")
}

fn role_refused(name: &str) -> Reply {
    Reply::error(403, "role", &cant(name))
}

fn view_only(name: &str) -> Reply {
    Reply::error(403, "role", &format!("You can only view {name}'s projects now."))
}

fn not_member(name: &str) -> Reply {
    Reply::error(403, "not_member", &format!("You are not a member of {name}."))
}

fn plan_required(message: &str) -> Reply {
    Reply::error(402, "plan_required", message)
}

fn plan_ended(name: &str) -> Reply {
    plan_required(&format!("{name}'s plan has ended: its shared projects can be read, but not shared or changed."))
}

fn read_only(name: &str) -> Reply {
    plan_required(&format!("{name} is read-only because its plan has ended. Its owner can renew it."))
}

fn viewers_full(name: &str) -> Reply {
    plan_required(&format!("{name} has {MAX_VIEWERS} viewers, the most a workspace can have."))
}

fn slow_down(message: &str, seconds: i64) -> Reply {
    let mut r = Reply::error(429, "slow_down", message);
    r.headers.push(("Retry-After".into(), seconds.max(1).to_string()));
    r
}

/// A required text of the body, trimmed, of at most `max` characters; else the `422 invalid` the server's validator gives.
fn text_of(body: &Value, field: &str, max: usize) -> Result<String, Reply> {
    let label = field.replace('_', " ");
    match body.get(field) {
        None | Some(Value::Null) => Err(invalid(&format!("The {label} field is required."))),
        Some(Value::String(s)) => match s.trim() {
            "" => Err(invalid(&format!("The {label} field is required."))),
            t if t.chars().count() > max => Err(invalid(&format!("The {label} field must not be greater than {max} characters."))),
            t => Ok(t.to_string()),
        },
        Some(_) => Err(invalid(&format!("The {label} field must be a string."))),
    }
}

/// The first of a body's faults, as the server's validator says it: it checks every field, names the first wrong one and
/// counts the others ("The email field is required. (and 1 more error)").
fn checked(faults: Vec<Option<Reply>>) -> Result<(), Reply> {
    let mut faults = faults.into_iter().flatten();
    let Some(first) = faults.next() else { return Ok(()) };
    let more = faults.count();
    if more == 0 {
        return Err(first);
    }
    let said: Value = serde_json::from_slice(&first.body).unwrap_or_default();
    let message = said["message"].as_str().unwrap_or_default();
    Err(invalid(&format!("{message} (and {more} more error{})", if more == 1 { "" } else { "s" })))
}

/// The fault of a call that names another computer than the one calling, or none.
fn other_computer(body: &Value, device: &str) -> Option<Reply> {
    (body.get("device_id").and_then(Value::as_str) != Some(device)).then(|| invalid("device_id must be this computer's own id."))
}

/// The fault of a body without a whole number as its `sharing_version`, or none.
fn no_version(body: &Value) -> Option<Reply> {
    body.get("sharing_version").and_then(Value::as_i64).is_none().then(|| invalid("The sharing version field is required."))
}

/// A number of the query from `min` to `max`, `default` without it; else `422 invalid`.
fn number_of(query: &HashMap<String, String>, field: &str, default: i64, min: i64, max: i64) -> Result<i64, Reply> {
    let Some(raw) = query.get(field) else { return Ok(default) };
    match raw.trim().parse::<i64>() {
        Err(_) => Err(invalid(&format!("The {field} field must be an integer."))),
        Ok(n) if n < min => Err(invalid(&format!("The {field} field must be at least {min}."))),
        Ok(n) if n > max => Err(invalid(&format!("The {field} field must not be greater than {max}."))),
        Ok(n) => Ok(n),
    }
}

// ---- the audit chain, its heads, dates and the code ----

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

/// The base64 signature of workspace `ws`'s head of `day`.
fn head_sig(ws: &str, day: &str, seq: i64, hash: &str) -> String {
    let message = canonical(&json!({ "workspace": ws, "day": day, "seq": seq, "hash": hash }));
    b64(&audit_key().sign(message.as_bytes()).to_bytes())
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

/// ISO 8601 in UTC, to the millisecond: `2026-12-18T14:02:00.000Z`.
fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000).rem_euclid(86_400);
    format!("{}T{:02}:{:02}:{:02}.{:03}Z", day_text(ms), secs / 3600, secs / 60 % 60, secs % 60, ms.rem_euclid(1000))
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

impl Codes {
    /// † An admin call's authenticator code: the current 6 digits, else `403 code_required`; `429 slow_down` after 5 wrong
    /// ones in 15 minutes. A right one starts the count again.
    fn check(&mut self, account: &str, ws_name: &str, body: &Value) -> Result<(), Reply> {
        let now = now_ms();
        let wrong = self.wrong.entry(account.to_string()).or_default();
        // the server's window starts at the first wrong code
        if wrong.first().is_some_and(|first| first + WRONG_CODE_MS <= now) {
            wrong.clear();
        }
        if wrong.len() >= WRONG_CODES {
            let left = (wrong[0] + WRONG_CODE_MS - now + 999) / 1000;
            return Err(slow_down(&format!("Too many wrong codes from your authenticator app. Try again in {} minutes.", ((left + 59) / 60).max(1)), left));
        }
        let refused = || Err(Reply::error(403, "code_required", &format!("To do this in {ws_name}, enter the current code from your authenticator app.")));
        let code = match body.get("code") {
            Some(Value::String(c)) => c.clone(),
            // a code sent as a number lost its leading zeros
            Some(Value::Number(n)) => n.as_u64().map(|n| format!("{n:06}")).unwrap_or_default(),
            _ => String::new(),
        };
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return refused();
        }
        let used = (account.to_string(), code.clone());
        let again = self.once && self.used.get(&used).is_some_and(|at| at + USED_CODE_MS > now);
        if code != super::WEB_CODE || again {
            wrong.push(now);
            return refused();
        }
        wrong.clear();
        self.used.insert(used, now);
        Ok(())
    }
}

fn valid_email(e: &str) -> bool {
    let Some((local, domain)) = e.split_once('@') else { return false };
    !local.is_empty() && !domain.is_empty() && !domain.starts_with('.') && !domain.ends_with('.') && !domain.contains('@')
        && !e.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A cell of the CSV export: one a spreadsheet would read as a formula gets a `'` first, and it is quoted as PHP's `fputcsv`
/// quotes it (a comma, a quote, a line break, a tab or a space in it).
fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"', '\n', '\r', '\t', ' ']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// The workspace as `GET /workspaces` lists it for member `m`.
fn ws_json(w: &Ws, m: &MemberState) -> Value {
    json!({ "id": w.id, "name": w.name, "role": m.role, "member_id": m.member_id, "seats": w.seats(), "status": w.status() })
}

/// A member as `GET …/members` lists them, with their account's computers and browsers that aren't removed, the one seen
/// last first.
fn member_json(m: &MemberState, devices: &[DeviceState]) -> Value {
    let mut theirs: Vec<&DeviceState> = devices.iter().filter(|d| d.account == m.account && d.revoked_at.is_none()).collect();
    theirs.sort_by_key(|d| std::cmp::Reverse(d.last_seen_at.unwrap_or(0)));
    let theirs: Vec<Value> = theirs.into_iter().map(|d| json!({ "name": d.name, "last_seen_at": d.last_seen_at })).collect();
    json!({ "member_id": m.member_id, "name": m.name, "email": m.email, "role": m.role, "joined_at": m.joined_at, "devices": theirs })
}

/// `POST /broadcasting/auth` for `private-workspace.<ws>`: None for an active member's device, else the refusal.
pub(super) fn channel_refused(s: &State, ws: &str, account: &str) -> Option<Reply> {
    let Some(w) = s.teams.workspaces.iter().find(|w| w.id == ws && !w.deleted) else { return Some(no_workspace()) };
    w.member(account).is_none().then(|| not_member(&w.name))
}

/// The account's plan as its entitlement says it and the API enforces it, whether it is a Team seat's, and its Cloud Backup
/// quota: a seat in a workspace whose plan is on makes it `team`, whatever the account's own plan is; without one its own
/// plan counts while that is on; else a seat that ended lapses as a Personal plan that ends (the later of the two).
pub(super) fn plan_of(s: &State, account: &str) -> (Plan, bool, i64) {
    let own = s.accounts.iter().find(|a| a.id == account).map(|a| a.plan.clone()).unwrap_or(Plan::None);
    let own_on = matches!(own, Plan::Active { .. } | Plan::PastDue);
    let used = |account: &str| s.accounts.iter().find(|a| a.id == account).map_or(0, |a| a.used());
    let seated: Vec<&Ws> = s.teams.workspaces.iter()
        .filter(|w| !w.deleted && w.plan_on() && w.member(account).is_some_and(|m| takes_seat(&m.role))).collect();
    if !seated.is_empty() {
        let room = seated.iter().map(|w| {
            let others: i64 = w.members.iter().filter(|m| !m.removed && takes_seat(&m.role) && m.account != account).map(|m| used(&m.account)).sum();
            (w.paid_seats * SEAT_BYTES - others).max(0)
        }).max().unwrap_or(0);
        let plan = if seated.iter().any(|w| w.plan == "active") { Plan::Active { valid_until: None } } else { Plan::PastDue };
        return (plan, true, if own_on { room.max(s.quota) } else { room });
    }
    let ended = s.teams.ended_seats.get(account).copied();
    match (&own, ended) {
        (_, Some(at)) if !own_on && !matches!(&own, Plan::Lapsed { valid_until, .. } if *valid_until >= at) =>
            (Plan::Lapsed { valid_until: at, read_only_until: at + READ_ONLY_MS }, true, s.quota),
        _ => (own, false, s.quota),
    }
}

// ---- a workspace: its members, its log ----

impl Ws {
    fn new(name: &str, owner: MemberState) -> Ws {
        Ws {
            id: new_id(), name: name.to_string(), plan: "none".into(), paid_seats: 0, payer: None, deleted: false, members: vec![owner],
            devices: vec![], projects: vec![], rows: BTreeMap::new(), feed: vec![], seq: 0, forgotten: 0, taken: HashMap::new(), heads: vec![],
            checkpoint: None, received: vec![], claims: BTreeMap::new(), invites: vec![], audit: vec![],
        }
    }

    /// Its plan is paid (also while Stripe retries).
    fn plan_on(&self) -> bool {
        matches!(self.plan.as_str(), "active" | "past_due")
    }

    /// Its plan ended: its projects can be read, and no invite or role change goes.
    fn ended(&self) -> bool {
        matches!(self.plan.as_str(), "read_only" | "lapsed")
    }

    fn status(&self) -> &str {
        if self.ended() { &self.plan } else { "active" }
    }

    fn seats(&self) -> i64 {
        if self.plan_on() { self.paid_seats } else { 0 }
    }

    fn member(&self, account: &str) -> Option<&MemberState> {
        self.members.iter().find(|m| m.account == account && !m.removed)
    }

    fn member_by_id(&self, member_id: &str) -> Option<&MemberState> {
        self.members.iter().find(|m| m.member_id.eq_ignore_ascii_case(member_id) && !m.removed)
    }

    /// The name of a member, a former one too.
    fn name_of(&self, member_id: Option<&str>) -> Option<String> {
        self.members.iter().find(|m| Some(m.member_id.as_str()) == member_id).map(|m| m.name.clone()).filter(|n| !n.is_empty())
    }

    /// The members with a seat.
    fn seated(&self) -> i64 {
        self.members.iter().filter(|m| !m.removed && takes_seat(&m.role)).count() as i64
    }

    fn viewers(&self) -> usize {
        self.members.iter().filter(|m| !m.removed && m.role == "viewer").count()
    }

    fn owners(&self) -> usize {
        self.members.iter().filter(|m| !m.removed && m.role == "owner").count()
    }

    /// Its first owner, who does what a test's helper does without saying who.
    fn an_owner(&self) -> Actor {
        self.members.iter().find(|m| !m.removed && m.role == "owner").map(|m| Actor::member(&m.member_id)).unwrap_or_default()
    }

    /// Why nobody can join with `role`, or None when there is room: a seat for a member, a place for a viewer.
    fn join_refused(&self, role: &str) -> Option<Reply> {
        if self.ended() {
            return Some(read_only(&self.name));
        }
        if takes_seat(role) {
            return (self.seated() + 1 > self.seats()).then(|| plan_required(&format!("{} has no free seat. Ask its owner to add one.", self.name)));
        }
        (self.viewers() + 1 > MAX_VIEWERS).then(|| viewers_full(&self.name))
    }

    /// Adds an event to the audit log's chain. `details` is an object (`{}` when there is nothing to say).
    fn record(&mut self, by: &Actor, kind: &str, target: Option<(&str, &str)>, details: Value) {
        let (last, before) = match self.audit.last() {
            Some(e) => (e.event["seq"].as_i64().unwrap_or(0), e.hash.clone()),
            None => self.checkpoint.clone().unwrap_or((0, CHAIN_START.to_string())),
        };
        let event = json!({
            "at": now_ms(),
            "details": if details.is_object() { details } else { json!({}) },
            "device_id": by.device,
            "id": new_id(),
            "kind": kind,
            "member_id": by.member,
            "seq": last + 1,
            "target_id": target.map(|t| t.1),
            "target_type": target.map(|t| t.0),
            "workspace_id": self.id,
        });
        let hash = chain_hash(&before, &event);
        self.audit.push(AuditEvent { event, hash, ip: "127.0.0.1".into() });
    }

    /// An event as `GET …/audit` gives it: who and which computer by their names now, and its hash.
    fn event_json(&self, e: &AuditEvent, devices: &[DeviceState]) -> Value {
        let v = &e.event;
        let member = v["member_id"].as_str().map(|id| json!({ "member_id": id, "name": self.name_of(Some(id)) }));
        let device = v["device_id"].as_str()
            .map(|id| json!({ "device_id": id, "name": devices.iter().find(|d| d.id == id).map(|d| d.name.clone()) }));
        json!({
            "seq": v["seq"], "id": v["id"], "at": v["at"], "member": member, "device": device, "kind": v["kind"],
            "target_type": v["target_type"], "target_id": v["target_id"], "details": v["details"], "hash": e.hash,
        })
    }

    /// The latest signed head, or None before the first.
    fn head_json(&self) -> Option<Value> {
        self.heads.last().map(|(day, seq, hash, sig)| json!({ "day": day, "seq": seq, "hash": hash, "sig": sig }))
    }

    fn channel(&self) -> String {
        format!("private-workspace.{}", self.id)
    }

    fn members_changed(&self, relay: &RelayState) {
        relay.broadcast_on(&self.channel(), "members.changed", &json!({}));
    }

    /// `ws.changed`, with the feed's last seq.
    fn changed(&self, relay: &RelayState) {
        relay.broadcast_on(&self.channel(), "ws.changed", &json!({ "seq": self.seq }));
    }

    fn claims_changed(&self, relay: &RelayState, tasks: &[String]) {
        for t in tasks {
            relay.broadcast_on(&self.channel(), "claim.changed", &json!({ "task_id": t }));
        }
    }

    /// Every member's account hears `workspaces.changed`, and with `plan` also `entitlement.changed`.
    fn tell_members(&self, relay: &RelayState, plan: bool) {
        for m in self.members.iter().filter(|m| !m.removed) {
            relay.broadcast(&m.account, "workspaces.changed", &json!({}), None);
            if plan {
                relay.broadcast(&m.account, "entitlement.changed", &json!({}), None);
            }
        }
    }

    /// `account` joins with `role`: a member again gets a new membership, as on the server.
    fn join(&mut self, account: &str, email: &str, name: &str, role: &str) -> String {
        let member_id = new_id();
        self.members.push(MemberState { account: account.to_string(), member_id: member_id.clone(), role: role.to_string(), removed: false,
                                        name: name.to_string(), email: email.to_string(), joined_at: now_ms() });
        member_id
    }
}

/// What a change of a membership needs beside the workspace.
struct Around<'a> {
    relay: &'a mut RelayState,
    devices: &'a [DeviceState],
    ended_seats: &'a mut HashMap<String, i64>,
}

/// The member's role becomes `role`: logged, the claims of one made a viewer released, and everyone told.
fn change_role(w: &mut Ws, member_id: &str, role: &str, by: &Actor, around: &mut Around) {
    let Some(m) = w.members.iter_mut().find(|m| m.member_id == member_id && !m.removed) else { return };
    let from = std::mem::replace(&mut m.role, role.to_string());
    let account = m.account.clone();
    if from == role {
        return;
    }
    let seat_changed = takes_seat(&from) != takes_seat(role) && w.plan_on();
    if seat_changed && takes_seat(&from) {
        around.ended_seats.insert(account.clone(), now_ms());
    }
    if role == "owner" {
        w.record(by, "workspace.ownership_given", Some(("member", member_id)), json!({ "from": from }));
    } else {
        w.record(by, "member.role_changed", Some(("member", member_id)), json!({ "from": from, "to": role }));
    }
    let released = if takes_seat(role) { vec![] } else { w.release_all_of(member_id, by) };
    w.members_changed(around.relay);
    w.claims_changed(around.relay, &released);
    around.relay.broadcast(&account, "workspaces.changed", &json!({}), None);
    if seat_changed {
        around.relay.broadcast(&account, "entitlement.changed", &json!({}), None);
    }
}

/// The membership ends (`member.removed`, or `member.left`): their claims are released, their cards go to `reassign_to`
/// when it is given, and their account's devices leave the workspace's channel.
fn end_membership(w: &mut Ws, member_id: &str, kind: &str, by: &Actor, reassign_to: Option<&str>, around: &mut Around) {
    let Some(m) = w.members.iter_mut().find(|m| m.member_id == member_id && !m.removed) else { return };
    m.removed = true;
    let (account, seat) = (m.account.clone(), takes_seat(&m.role));
    let paid_seat = seat && w.plan_on();
    if paid_seat {
        around.ended_seats.insert(account.clone(), now_ms());
    }
    let details = reassign_to.map(|to| json!({ "reassign_to": to })).unwrap_or_else(|| json!({}));
    w.record(by, kind, Some(("member", member_id)), details);
    let released = w.release_all_of(member_id, by);
    let moved = reassign_to.is_some_and(|to| w.reassign_cards(member_id, to, by));
    let theirs: Vec<String> = around.devices.iter().filter(|d| d.account == account).map(|d| d.id.clone()).collect();
    around.relay.leave_channel(&w.channel(), &theirs);
    w.members_changed(around.relay);
    w.claims_changed(around.relay, &released);
    if moved {
        w.changed(around.relay);
    }
    around.relay.broadcast(&account, "member.removed", &json!({ "workspace_id": w.id }), None);
    around.relay.broadcast(&account, "workspaces.changed", &json!({}), None);
    if paid_seat {
        around.relay.broadcast(&account, "entitlement.changed", &json!({}), None);
    }
}

/// The workspace's plan becomes `plan` (`none`, `active`, `past_due`, `read_only`, `lapsed`) with `seats`: when it ends, its
/// members' seats end (60 days ago and more once it lapsed), and everyone hears it.
fn set_plan(w: &mut Ws, plan: &str, seats: Option<i64>, relay: &RelayState, ended_seats: &mut HashMap<String, i64>) {
    let was_on = w.plan_on();
    w.plan = plan.to_string();
    if let Some(n) = seats {
        w.paid_seats = n;
    }
    if w.plan_on() || w.ended() {
        w.payer = w.payer.take().or_else(|| w.members.iter().find(|m| !m.removed && m.role == "owner").map(|m| m.account.clone()));
    } else {
        w.payer = None;
    }
    if was_on && !w.plan_on() {
        let at = if plan == "lapsed" { now_ms() - READ_ONLY_MS - DAY_MS } else { now_ms() };
        for m in w.members.iter().filter(|m| !m.removed && takes_seat(&m.role)) {
            ended_seats.insert(m.account.clone(), at);
        }
    }
    w.tell_members(relay, true);
}

// ---- the shared copy: whose a row is, what may change it ----

/// How a row finds its project, by the schema's `project` of its table.
enum Rule<'a> {
    /// The project's own row.
    Own,
    /// This column holds the project's id.
    Column(&'a str),
    /// The row this column names has the project.
    Via { column: &'a str, table: &'a str },
    /// The projects whose rows of `table` have `target` equal to this row's `column`.
    Back { column: &'a str, table: &'a str, target: &'a str },
}

fn rule<'a>(t: &'a SharedTable) -> Option<Rule<'a>> {
    Some(match t.project_path()? {
        ProjectPath::Column(c) if c == t.key => Rule::Own,
        ProjectPath::Column(c) => Rule::Column(c),
        ProjectPath::Via { column, table, .. } => Rule::Via { column, table },
        ProjectPath::Back { column, table, target } => Rule::Back { column, table, target },
    })
}

fn owned(t: &SharedTable) -> bool {
    !matches!(rule(t), Some(Rule::Back { .. }) | None)
}

/// An id in a row: a string that says something, or a whole number.
fn id_in(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.is_i64() || n.is_u64() => Some(n.to_string()),
        _ => None,
    }
}

fn is_set(body: &Map<String, Value>, field: &str) -> bool {
    body.get(field).is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
}

/// The key's values that `row_id` names, by column; None when it isn't a key of the table.
fn key_values(t: &SharedTable, row_id: &str) -> Option<Map<String, Value>> {
    let columns = t.key_columns();
    let parts: Vec<&str> = row_id.split(',').collect();
    (parts.len() == columns.len() && parts.iter().all(|p| !p.is_empty() && p.len() <= 64))
        .then(|| columns.iter().zip(parts).map(|(c, p)| (c.to_string(), Value::String(p.to_string()))).collect())
}

/// Why `values` aren't fields of the table, or None: each on the schema, a plain value, not too long; the key equal to `key`
/// (None: an update, which never changes it).
fn shape_problem(tbl: &str, t: &SharedTable, values: &Map<String, Value>, key: Option<&Map<String, Value>>) -> Option<String> {
    let keys = t.key_columns();
    for (field, v) in values {
        if keys.contains(&field.as_str()) {
            match key {
                None => return Some(format!("A row's key ({field} of {tbl}) can't change.")),
                Some(k) if id_in(Some(v)) != id_in(k.get(field)) => return Some(format!("{tbl}.{field} must be the row's key, as in row_id.")),
                Some(_) => continue,
            }
        }
        if !t.fields.iter().any(|f| f == field) {
            return Some(format!("{tbl}.{field} isn't shared: it is not on the sharing schema."));
        }
        if v.is_object() || v.is_array() {
            return Some(format!("{tbl}.{field} must be a string, a number, true, false or null."));
        }
        if v.as_str().is_some_and(|s| s.len() > MAX_TEXT) {
            return Some(format!("{tbl}.{field} is longer than Hersir Cloud takes (262,144 bytes)."));
        }
    }
    None
}

/// The number in a card's identifier of the project `key` (`HT-12` → 12), else 0.
fn card_number(key: &str, identifier: Option<&Value>) -> i64 {
    let Some((k, n)) = identifier.and_then(Value::as_str).and_then(|i| i.rsplit_once('-')) else { return 0 };
    if k.eq_ignore_ascii_case(key) && (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) { n.parse().unwrap_or(0) } else { 0 }
}

/// At most 100 characters of a text or a number, for the audit log's details; else null.
fn short(v: Option<&Value>) -> Value {
    match v {
        Some(Value::String(s)) => Value::String(s.chars().take(100).collect()),
        Some(Value::Number(n)) if n.is_i64() => Value::String(n.to_string()),
        _ => Value::Null,
    }
}

/// The secret shape a text holds, as the server's check names it: a key or token by its prefix, a private key, or a
/// `KEY=value` line whose value is random.
fn secret_kind(text: &str) -> Option<&'static str> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    // `prefix` at a word's start, then at least `min` characters of `class` (`exact`: that many, and the word ends there)
    let shape = |prefix: &str, min: usize, exact: bool, class: &dyn Fn(u8) -> bool| text.match_indices(prefix).any(|(at, _)| {
        let rest = &bytes[at + prefix.len()..];
        (at == 0 || !word(bytes[at - 1])) && rest.len() >= min && rest[..min].iter().all(|b| class(*b))
            && (!exact || rest.get(min).is_none_or(|b| !word(*b)))
    });
    let alnum = |b: u8| b.is_ascii_alphanumeric();
    let dashed = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let any = |prefixes: &[&str], min: usize, exact: bool, class: &dyn Fn(u8) -> bool| prefixes.iter().any(|p| shape(p, min, exact, class));
    let private_key = text.match_indices("-----BEGIN").any(|(at, m)| {
        let rest = &text[at + m.len()..];
        rest.find("PRIVATE KEY").is_some_and(|p| p <= 30 && rest[..p].bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b' ') && {
            let after = &rest[p + "PRIVATE KEY".len()..];
            after.strip_prefix(" BLOCK").unwrap_or(after).starts_with("-----")
        })
    });
    if private_key {
        return Some("a private key");
    }
    if shape("sk-ant-", 20, false, &dashed) {
        return Some("an Anthropic API key");
    }
    let old_openai = text.match_indices("T3BlbkFJ").any(|(at, m)| at >= 23 && text.is_char_boundary(at - 23) && text[at - 23..at].starts_with("sk-")
        && bytes[at - 20..at].iter().all(|b| alnum(*b)) && bytes.get(at + m.len()..at + m.len() + 20).is_some_and(|r| r.iter().all(|b| alnum(*b))));
    if any(&["sk-proj-", "sk-svcacct-", "sk-admin-"], 20, false, &dashed) || old_openai {
        return Some("an OpenAI API key");
    }
    if any(&["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], 36, false, &alnum) || shape("github_pat_", 50, false, &word) {
        return Some("a GitHub token");
    }
    if shape("glpat-", 20, false, &dashed) {
        return Some("a GitLab token");
    }
    if any(&["AKIA", "ASIA", "ABIA", "ACCA"], 16, true, &|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b)) {
        return Some("an AWS access key");
    }
    if shape("AIza", 35, true, &dashed) {
        return Some("a Google API key");
    }
    if any(&["xoxa-", "xoxb-", "xoxp-", "xoxo-", "xoxs-", "xoxr-"], 10, false, &|b| alnum(b) || b == b'-') {
        return Some("a Slack token");
    }
    if any(&["sk_live_", "sk_test_", "rk_live_", "rk_test_"], 20, false, &alnum) {
        return Some("a Stripe key");
    }
    if shape("npm_", 36, true, &alnum) {
        return Some("an npm token");
    }
    text.lines().any(env_secret).then_some("a KEY=value line with a secret")
}

/// A `.env`-style line (`export` and quotes allowed) whose value is 20 characters or more and random: letters and digits,
/// no link, no hex hash, no lower-case slug or path, 3.5 bits of entropy a character or more.
fn env_secret(line: &str) -> bool {
    let line = line.trim().trim_end_matches(';').trim_end();
    let line = line.strip_prefix("export ").map(str::trim_start).unwrap_or(line);
    let Some((key, value)) = line.split_once('=') else { return false };
    let key = key.trim_end();
    let named = key.bytes().next().is_some_and(|b| b.is_ascii_uppercase() || b == b'_')
        && key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
    let quote = ['"', '\''];
    let value = value.trim();
    let value = value.strip_prefix(quote).unwrap_or(value);
    let value = value.strip_suffix(quote).unwrap_or(value);
    let v = value.as_bytes();
    if !named || v.len() < 20 || !v.iter().all(|b| b.is_ascii_alphanumeric() || b"+/=_.:~-".contains(b))
        || value.contains("://") || (!v.iter().any(u8::is_ascii_uppercase) && v.iter().any(|b| b"-/.".contains(b)))
        || !v.iter().any(u8::is_ascii_alphabetic) || !v.iter().any(u8::is_ascii_digit) || v.iter().all(u8::is_ascii_hexdigit)
    {
        return false;
    }
    let mut count = [0usize; 256];
    for b in v {
        count[*b as usize] += 1;
    }
    let len = v.len() as f64;
    let entropy: f64 = count.iter().filter(|c| **c > 0).map(|c| { let p = *c as f64 / len; -p * p.log2() }).sum();
    entropy >= 3.5
}

/// The secret shape in a row's texts, or None.
fn secret_of(values: &Map<String, Value>) -> Option<&'static str> {
    values.values().filter_map(Value::as_str).find_map(secret_kind)
}

fn secret_sentence(kind: &str) -> String {
    format!("This looks like it holds a secret ({kind}), so Hersir Cloud didn't take it. Edit it, or keep it on this computer.")
}

/// A card counts as deleted while its `deleted_at` is set too.
fn is_deleted(tbl: &str, r: &RowState) -> bool {
    r.deleted || (tbl == CARDS && is_set(&r.body, "deleted_at"))
}

/// Why a change is refused: the code, the sentence, and the row as the server has it now (None: it was never there).
struct No {
    error: &'static str,
    message: String,
    row: Option<Value>,
}

impl No {
    fn new(error: &'static str, message: impl Into<String>, row: Option<&RowState>) -> No {
        No { error, message: message.into(), row: row.map(RowState::api) }
    }
}

/// The member who sends changes, and the computer they send them from.
struct Sender {
    member_id: String,
    role: String,
    device: String,
}

impl Sender {
    fn actor(&self) -> Actor {
        Actor { member: Some(self.member_id.clone()), device: Some(self.device.clone()) }
    }

    /// A project's own row and its columns: an owner, an admin or the member who shared it.
    fn may_change(&self, p: &ProjectState) -> bool {
        manages(&self.role) || p.member_id == self.member_id
    }
}

impl Ws {
    /// A project shared now.
    fn project(&self, project_id: &str) -> Option<&ProjectState> {
        self.projects.iter().find(|p| p.project_id == project_id && !p.stopped)
    }

    fn find(&self, tbl: &str, row_id: &str) -> Option<&RowState> {
        self.rows.get(&(tbl.to_string(), row_id.to_string()))
    }

    /// The project of a row with one of its own.
    fn project_of(&self, t: &SharedTable, row_id: &str, body: &Map<String, Value>) -> Option<String> {
        match rule(t)? {
            Rule::Own => Some(row_id.to_string()),
            Rule::Column(c) => id_in(body.get(c)),
            Rule::Via { column, table } => self.find(table, &id_in(body.get(column))?).filter(|r| !r.deleted)?.project_id.clone(),
            Rule::Back { .. } => None,
        }
    }

    /// The projects shared now that point at a row (a team's column, a label), in the order they were shared.
    fn pointing(&self, t: &SharedTable, body: &Map<String, Value>) -> Vec<&ProjectState> {
        let Some(Rule::Back { column, table, target }) = rule(t) else { return vec![] };
        let Some(value) = id_in(body.get(column)) else { return vec![] };
        self.projects.iter().filter(|p| !p.stopped && self.rows.iter().any(|((tbl, _), r)| {
            tbl == table && !r.deleted && r.project_id.as_deref() == Some(p.project_id.as_str()) && id_in(r.body.get(target)).as_ref() == Some(&value)
        })).collect()
    }

    /// Whether a row is in project `pid`: its own, or one its rows point at.
    fn in_project(&self, t: &SharedTable, r: &RowState, pid: &str) -> bool {
        r.project_id.as_deref() == Some(pid) || self.pointing(t, &r.body).iter().any(|p| p.project_id == pid)
    }

    /// `HT-12`, else the table and the key.
    fn row_name(tbl: &str, row_id: &str, body: &Map<String, Value>) -> String {
        body.get("identifier").and_then(Value::as_str).filter(|i| tbl == CARDS && !i.is_empty()).map(str::to_string)
            .unwrap_or_else(|| format!("{tbl} {row_id}"))
    }

    /// "HT-12 was deleted by Ana.", "… by you.", or "HT-12 was deleted."
    fn deleted_sentence(&self, me: &str, tbl: &str, row_id: &str, r: &RowState) -> String {
        let name = Ws::row_name(tbl, row_id, &r.body);
        if r.deleted_by.as_deref() == Some(me) {
            return format!("{name} was deleted by you.");
        }
        match self.name_of(r.deleted_by.as_deref()) {
            Some(by) => format!("{name} was deleted by {by}."),
            None => format!("{name} was deleted."),
        }
    }

    /// Why a card's column or its assignee can't be, or None: the column is one of its project's, the assignee an active
    /// member. An update (`changed`) is checked on what it changes.
    fn reference_problem(&self, schema: &SharingSchema, tbl: &str, row_id: &str, body: &Map<String, Value>, project: Option<&str>,
                         changed: Option<&Map<String, Value>>) -> Option<String> {
        if tbl != CARDS {
            return None;
        }
        let touches = |f: &str| changed.is_none_or(|c| c.contains_key(f));
        let name = Ws::row_name(tbl, row_id, body);
        if touches("state_id") || touches("project_id") {
            let known = id_in(body.get("state_id")).is_none_or(|id| project.zip(schema.table(COLUMNS)).is_some_and(|(pid, t)| {
                self.find(COLUMNS, &id).is_some_and(|c| !c.deleted && self.in_project(t, c, pid))
            }));
            if !known {
                let key = self.projects.iter().find(|p| Some(p.project_id.as_str()) == project).map_or("its project", |p| p.key.as_str());
                return Some(format!("{name}'s column isn't one of {key}'s columns."));
            }
        }
        if touches("assignee_actor_id") && id_in(body.get("assignee_actor_id")).is_some_and(|id| !self.members.iter().any(|m| !m.removed && m.member_id == id)) {
            return Some(format!("The assignee of {name} isn't a member of {}.", self.name));
        }
        None
    }

    fn next_seq(&mut self) -> i64 {
        self.seq += 1;
        self.seq
    }

    /// The feed's own entry: a project shared, or no longer.
    fn project_entry(&mut self, seq: i64, by: &Actor, project_id: &str, op: &str, cols: Map<String, Value>) {
        self.feed.push(FeedState { seq, id: new_id(), member_id: by.member.clone(), device: by.device.clone(), agent: None, tbl: SHARED_PROJECTS.into(),
                                   row_id: project_id.to_string(), op: op.to_string(), cols, version: None });
    }

    /// An update of a row that doesn't come through `POST …/changes`: its fields, the next version, an entry in the feed.
    fn write_row(&mut self, by: &Actor, tbl: &str, row_id: &str, cols: Map<String, Value>) {
        let seq = self.seq + 1;
        let Some(r) = self.rows.get_mut(&(tbl.to_string(), row_id.to_string())) else { return };
        r.body.extend(cols.clone());
        r.version += 1;
        r.seq = seq;
        let version = Some(r.version);
        self.seq = seq;
        self.feed.push(FeedState { seq, id: new_id(), member_id: by.member.clone(), device: by.device.clone(), agent: None, tbl: tbl.to_string(),
                                   row_id: row_id.to_string(), op: "update".into(), cols, version });
    }

    /// `reassign_to`: the cards shared now that are `from`'s go to member `to`; whether there were any.
    fn reassign_cards(&mut self, from: &str, to: &str, by: &Actor) -> bool {
        let cards: Vec<String> = self.rows.iter().filter(|((tbl, _), r)| tbl == CARDS && !is_deleted(CARDS, r)
            && r.project_id.as_deref().is_some_and(|p| self.project(p).is_some())
            && r.body.get("assignee_actor_id").and_then(Value::as_str) == Some(from)).map(|((_, id), _)| id.clone()).collect();
        for id in &cards {
            self.write_row(by, CARDS, id, Map::from_iter([("assignee_actor_id".to_string(), json!(to))]));
        }
        !cards.is_empty()
    }

    // ---- sharing a project ----

    /// `POST …/projects`: the project's rows become the true copy; the answer is the share's seq (`201`, or `200` for the
    /// same computer's retry, which changes nothing).
    fn share(&mut self, schema: &SharingSchema, me: &Sender, project_id: &str, key: &str, rows: &Map<String, Value>) -> Result<(i64, bool), Reply> {
        let prepared = self.prepare(schema, project_id, key, rows)?;
        if let Some(p) = self.project(project_id) {
            if p.device == me.device && p.key.eq_ignore_ascii_case(key) {
                return Ok((p.seq, false));
            }
            return Err(Reply::error(409, "exists", &format!("{} is shared with {} already.", p.key, self.name)));
        }
        if self.projects.iter().any(|p| !p.stopped && p.key.to_lowercase() == key.to_lowercase()) {
            return Err(Reply::error(409, "exists", &format!("{} has a shared project {key} already. Rename one of the two to share this one.", self.name)));
        }
        let before = (self.rows.clone(), self.seq);
        // shared before and stopped: its old rows are replaced
        let stopped: Vec<ProjectState> = self.projects.extract_if(.., |p| p.project_id == project_id).collect();
        self.rows.retain(|_, r| r.project_id.as_deref() != Some(project_id));
        let seq = self.next_seq();
        let created_at = now_ms();
        let highest = prepared.iter().filter(|(tbl, _, _, _)| tbl == CARDS).map(|(_, _, b, _)| card_number(key, b.get("identifier"))).max().unwrap_or(0);
        self.projects.push(ProjectState { project_id: project_id.to_string(), key: key.to_string(), device: me.device.clone(),
                                          member_id: me.member_id.clone(), seq, created_at, stopped: false, next_number: highest + 1 });
        let refused = self.store(schema, me, project_id, &prepared, seq);
        if let Some(why) = refused {
            (self.rows, self.seq) = before;
            self.projects.pop();
            self.projects.extend(stopped);
            return Err(invalid(&why));
        }
        let cols = json!({ "project_id": project_id, "key": key, "shared_by": me.member_id, "created_at": created_at });
        self.project_entry(seq, &me.actor(), project_id, "insert", cols.as_object().cloned().unwrap_or_default());
        self.record(&me.actor(), "project.shared", Some(("project", project_id)), json!({ "key": key }));
        Ok((seq, true))
    }

    /// Writes a share's rows; why it can't, or None. A row its projects point at (a column, a label) that a project of
    /// another computer points at too stays as the server has it.
    fn store(&mut self, schema: &SharingSchema, me: &Sender, project_id: &str, prepared: &[(String, String, Map<String, Value>, i64)], seq: i64) -> Option<String> {
        for (tbl, row_id, body, version) in prepared {
            let t = schema.table(tbl)?;
            if let Some(old) = self.find(tbl, row_id).filter(|r| !r.deleted) {
                if owned(t) && old.project_id.as_deref().is_some_and(|p| p != project_id && self.project(p).is_some()) {
                    return Some(format!("A row of {tbl} ({row_id}) is in another shared project already."));
                }
                if !owned(t) && self.pointing(t, &old.body).iter().any(|p| p.device != me.device) {
                    continue;
                }
            }
            self.rows.insert((tbl.clone(), row_id.clone()), RowState {
                project_id: owned(t).then(|| project_id.to_string()), version: *version, seq, body: body.clone(), deleted: false, created_by: None, deleted_by: None,
            });
        }
        prepared.iter().find_map(|(tbl, row_id, body, _)| self.reference_problem(schema, tbl, row_id, body, Some(project_id), None))
    }

    /// A share's rows checked: shared tables, each row once with its key and only the schema's fields (and `version`), no
    /// secret, the project's own row and only it, every other row in the project. (table, key, fields, version) each.
    fn prepare(&self, schema: &SharingSchema, project_id: &str, key: &str, rows: &Map<String, Value>) -> Result<Vec<(String, String, Map<String, Value>, i64)>, Reply> {
        let mut out: Vec<(String, String, Map<String, Value>, i64)> = Vec::new();
        for (tbl, list) in rows {
            let Some(t) = schema.table(tbl) else { return Err(invalid(&format!("Hersir Cloud doesn't share the table {tbl}."))) };
            let Some(list) = list.as_array() else { return Err(invalid(&format!("rows.{tbl} must be a list of rows."))) };
            for (i, row) in list.iter().enumerate() {
                let Some(row) = row.as_object() else { return Err(invalid(&format!("rows.{tbl}.{i} must be a row (an object)."))) };
                let mut body = row.clone();
                let version = match body.remove("version") {
                    None | Some(Value::Null) => 1,
                    Some(v) => match v.as_i64().filter(|v| *v >= 1) {
                        Some(v) => v,
                        None => return Err(invalid(&format!("rows.{tbl}.{i}.version must be a whole number from 1."))),
                    },
                };
                let mut keys = Map::new();
                for c in t.key_columns() {
                    let Some(v) = id_in(body.get(c)).filter(|v| v.len() <= 64 && !v.contains(',')) else {
                        return Err(invalid(&format!("rows.{tbl}.{i} needs its key, {c}.")));
                    };
                    keys.insert(c.to_string(), Value::String(v));
                }
                let row_id = t.key_columns().iter().filter_map(|c| keys[*c].as_str()).collect::<Vec<_>>().join(",");
                if out.iter().any(|(x, id, _, _)| x == tbl && *id == row_id) {
                    return Err(invalid(&format!("rows.{tbl} has the row {row_id} twice.")));
                }
                if let Some(why) = shape_problem(tbl, t, &body, Some(&keys)) {
                    return Err(invalid(&why));
                }
                if let Some(kind) = secret_of(&body) {
                    return Err(Reply::json(422, &json!({ "error": "looks_secret", "message": secret_sentence(kind), "tbl": tbl, "row_id": row_id })));
                }
                out.push((tbl.clone(), row_id, body, version));
            }
        }
        for (tbl, t) in &schema.shared {
            let mine: Vec<_> = out.iter().filter(|(x, _, _, _)| x == tbl).collect();
            match rule(t) {
                Some(Rule::Own) => {
                    if mine.len() != 1 || mine[0].1 != project_id {
                        return Err(invalid(&format!("rows.{tbl} must hold the project's own row ({project_id}), and only it.")));
                    }
                    if mine[0].2.get("key").is_some_and(|k| k.as_str() != Some(key)) {
                        return Err(invalid(&format!("The project's key in rows.{tbl} isn't {key}.")));
                    }
                }
                Some(r @ (Rule::Column(_) | Rule::Via { .. })) => {
                    for (_, row_id, body, _) in mine {
                        let inside = match &r {
                            Rule::Column(c) => id_in(body.get(*c)).as_deref() == Some(project_id),
                            Rule::Via { column, table } => id_in(body.get(*column)).is_some_and(|v| out.iter().any(|(x, id, _, _)| x == table && *id == v)),
                            _ => true,
                        };
                        if !inside {
                            return Err(invalid(&format!("A row of {tbl} ({row_id}) is not in the project {key}.")));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// `GET …/rows`: the project's rows, by table (every table of the schema, empty or not), without the deleted ones.
    fn rows_of(&self, schema: &SharingSchema, pid: &str) -> BTreeMap<String, Vec<Value>> {
        schema.shared.iter().map(|(tbl, t)| {
            let rows = self.rows.iter().filter(|((x, _), r)| x == tbl && !r.deleted && self.in_project(t, r, pid)).map(|(_, r)| r.api()).collect();
            (tbl.clone(), rows)
        }).collect()
    }
}

// ---- members' writes ----

impl Ws {
    /// One change of `POST …/changes`, checked in the server's order and applied: what `accepted` says of it, or why not.
    fn apply(&mut self, schema: &SharingSchema, me: &Sender, change: &Value) -> Result<Value, No> {
        let text = |k: &str| change.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let (id, tbl, row_id, op) = (text("id"), text("tbl"), text("row_id"), text("op"));
        let Some(t) = schema.table(&tbl) else { return Err(No::new("invalid", format!("Hersir Cloud doesn't share the table {tbl}."), None)) };
        let Some(key) = key_values(t, &row_id) else { return Err(No::new("invalid", format!("row_id {row_id} isn't a key of {tbl}."), None)) };
        let old = self.find(&tbl, &row_id).cloned();
        let old = old.as_ref();
        let role = || No::new("role", cant(&self.name), old);
        let kind = match op.as_str() {
            "insert" => sharing_op::Insert,
            "update" => sharing_op::Update,
            _ => sharing_op::Delete,
        };
        if !serde_json::from_value::<gizai_core::sharing::Role>(json!(me.role)).is_ok_and(|r| t.may(r, kind)) {
            return Err(role());
        }
        let cols = if op == "delete" { Map::new() } else {
            let cols = match change.get("cols") {
                Some(Value::Object(m)) => m.clone(),
                Some(Value::Array(a)) if !a.is_empty() => return Err(No::new("invalid", "cols must be an object of fields.", old)),
                _ => Map::new(),
            };
            if op == "update" && cols.is_empty() {
                return Err(No::new("invalid", "An update needs the fields it changes in cols.", old));
            }
            if let Some(why) = shape_problem(&tbl, t, &cols, (op == "insert").then_some(&key)) {
                return Err(No::new("invalid", why, old));
            }
            cols
        };
        if op != "insert" && old.is_none() {
            return Err(No::new("not_found", format!("Hersir Cloud doesn't have this row of {tbl}."), None));
        }
        // the delete stands: only an insert, or a card's cleared deleted_at, brings a row back (a card: owners and admins)
        let deleted = old.filter(|r| is_deleted(&tbl, r));
        let restores = op == "insert" || (op == "update" && tbl == CARDS && cols.contains_key("deleted_at") && !is_set(&cols, "deleted_at"));
        if let Some(r) = deleted
            && !restores
        {
            return Err(No::new("deleted", self.deleted_sentence(&me.member_id, &tbl, &row_id, r), old));
        }
        let restoring = deleted.is_some();
        if restoring && tbl == CARDS && !manages(&me.role) {
            return Err(role());
        }
        let live = old.filter(|_| deleted.is_none());
        let mut body = match op.as_str() {
            "insert" => key.clone(),
            _ => old.map(|r| r.body.clone()).unwrap_or_default(),
        };
        body.extend(cols.clone());
        let project = self.change_project(me, t, &tbl, &row_id, live, &body, &op)?;
        let deleting = live.is_some() && (op == "delete" || (t.fields.iter().any(|f| f == "deleted_at") && is_set(&cols, "deleted_at")));
        if deleting && tbl == CARDS && !manages(&me.role) {
            let sharer = self.projects.iter().find(|p| Some(&p.project_id) == project.as_ref()).map(|p| p.member_id.clone());
            if live.and_then(|r| r.created_by.clone()).or(sharer).as_deref() != Some(me.member_id.as_str()) {
                return Err(role());
            }
        }
        if op == "update"
            && let Some(r) = live
        {
            self.check_version(me, &tbl, &row_id, &cols, change.get("base_version").and_then(Value::as_i64), r)?;
        }
        if op != "delete" {
            if let Some(why) = self.reference_problem(schema, &tbl, &row_id, &body, project.as_deref(), (op == "update").then_some(&cols)) {
                return Err(No::new("invalid", why, old));
            }
            if let Some(kind) = secret_of(&cols) {
                return Err(No::new("looks_secret", secret_sentence(kind), old));
            }
            if let (Some(Rule::Own), Some(k)) = (rule(t), cols.get("key").and_then(Value::as_str))
                && (k.is_empty() || k.chars().count() > 32
                    || self.projects.iter().any(|p| !p.stopped && p.project_id != row_id && p.key.to_lowercase() == k.to_lowercase()))
            {
                return Err(No::new("invalid", format!("{} has a shared project {k} already, or it isn't a key.", self.name), old));
            }
        }

        // accepted: a new card gets the project's next number, one brought back or replaced keeps its own
        let old = old.cloned();
        let mut identifier = None;
        if op == "insert" && tbl == CARDS && let Some(p) = self.projects.iter_mut().find(|p| Some(&p.project_id) == project.as_ref()) {
            let had = old.as_ref().and_then(|r| r.body.get("identifier")).and_then(Value::as_str)
                .filter(|i| i.rsplit_once('-').is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).map(str::to_string);
            let n = had.unwrap_or_else(|| {
                p.next_number += 1;
                format!("{}-{}", p.key, p.next_number - 1)
            });
            body.insert("identifier".into(), Value::String(n.clone()));
            identifier = Some(n);
        }
        let seq = self.next_seq();
        let version = old.as_ref().map_or(1, |r| r.version + 1);
        let who = Some(me.member_id.clone());
        self.rows.insert((tbl.clone(), row_id.clone()), RowState {
            project_id: project.clone().filter(|_| owned(t)), version, seq, body: body.clone(), deleted: op == "delete",
            created_by: match &old { Some(r) => r.created_by.clone(), None => who.clone() },
            deleted_by: if deleting { who.clone() } else if restoring { None } else { old.as_ref().and_then(|r| r.deleted_by.clone()) },
        });
        // a card moved to another project takes its comments and other rows along
        if op != "delete" && project.is_some() && old.as_ref().is_some_and(|r| r.project_id != project) {
            for (other, x) in &schema.shared {
                if let Some(Rule::Via { column, table }) = rule(x)
                    && table == tbl
                {
                    for (_, r) in self.rows.iter_mut().filter(|((n, _), r)| n == other && r.body.get(column).and_then(Value::as_str) == Some(row_id.as_str())) {
                        r.project_id = project.clone();
                    }
                }
            }
        }
        self.feed.push(FeedState {
            seq, id: id.clone(), member_id: who, device: Some(me.device.clone()), agent: Some(text("agent")).filter(|a| !a.is_empty()), tbl: tbl.clone(),
            row_id: row_id.clone(), op: op.clone(), cols: if op == "insert" { body.clone() } else { cols.clone() }, version: Some(version),
        });
        let mut shared_key = None;
        if let Some(p) = self.projects.iter_mut().find(|p| Some(&p.project_id) == project.as_ref()) {
            if op != "delete" && p.project_id == row_id
                && let Some(k) = cols.get("key").and_then(Value::as_str)
            {
                p.key = k.to_string();
            }
            if op == "update" && tbl == CARDS {
                p.next_number = p.next_number.max(card_number(&p.key, cols.get("identifier")) + 1);
            }
            shared_key = Some(p.key.clone());
        }
        let before = old.as_ref().filter(|r| !is_deleted(&tbl, r)).map(|r| &r.body);
        self.record_change(&me.actor(), &tbl, &op, &row_id, before, &body, shared_key, restoring);
        let mut answer = json!({ "id": id, "seq": seq, "version": version });
        if let Some(n) = identifier {
            answer["identifier"] = Value::String(n);
        }
        self.taken.insert(id, answer.clone());
        Ok(answer)
    }

    /// The change's project, which must be shared now, before and after it; None for a row projects point at. A project's own
    /// row and its columns are changed by an owner, an admin or its sharer.
    #[allow(clippy::too_many_arguments)]
    fn change_project(&self, me: &Sender, t: &SharedTable, tbl: &str, row_id: &str, live: Option<&RowState>,
                      body: &Map<String, Value>, op: &str) -> Result<Option<String>, No> {
        let not_here = || No::new("not_found", format!("This row of {tbl} isn't in a project shared with {}.", self.name), live);
        let role = || No::new("role", cant(&self.name), live);
        if owned(t) {
            let was = live.and_then(|r| r.project_id.clone());
            let project = if op == "delete" { was.clone() } else { self.project_of(t, row_id, body) };
            let project = project.ok_or_else(not_here)?;
            for pid in was.iter().chain(std::iter::once(&project)) {
                let Some(p) = self.project(pid) else {
                    let key = self.projects.iter().find(|p| p.project_id == *pid).map_or("This project", |p| p.key.as_str());
                    return Err(No::new("not_found", format!("{key} isn't shared with {}.", self.name), live));
                };
                if matches!(rule(t), Some(Rule::Own)) && !me.may_change(p) {
                    return Err(role());
                }
            }
            return Ok(Some(project));
        }
        let mut pointing = live.map(|r| self.pointing(t, &r.body)).unwrap_or_default();
        pointing.extend(self.pointing(t, body));
        if pointing.is_empty() && !self.projects.iter().any(|p| !p.stopped) {
            return Err(not_here());
        }
        if tbl == COLUMNS && pointing.iter().any(|p| !me.may_change(p)) {
            return Err(role());
        }
        Ok(None)
    }

    /// A long text's change on an older version is refused only when a change since changed that same text; when the feed
    /// can't tell, any change since counts, and the row's last one is named.
    fn check_version(&self, me: &Sender, tbl: &str, row_id: &str, cols: &Map<String, Value>, base: Option<i64>, live: &RowState) -> Result<(), No> {
        let Some(base) = base.filter(|b| *b != live.version && tbl == CARDS) else { return Ok(()) };
        let since = self.changes_since(tbl, row_id, live, base);
        for field in LONG_TEXTS.iter().filter(|f| cols.contains_key(**f)) {
            let by = match &since {
                Some(list) => match list.iter().find(|f| f.cols.contains_key(*field)) {
                    Some(f) => Some(*f),
                    None => continue,
                },
                None => self.feed.iter().find(|f| f.seq == live.seq),
            };
            let what = field.trim_end_matches("_md");
            let who = by.and_then(|f| f.member_id.as_deref());
            let mine = who == Some(me.member_id.as_str());
            let message = if mine && by.is_some_and(|f| f.device.as_ref().is_some_and(|d| *d != me.device)) {
                format!("This {what} was changed on another of your computers while you wrote. Yours is kept below.")
            } else if let Some(name) = self.name_of(who).filter(|_| !mine) {
                format!("{name} changed this {what} while you wrote. Yours is kept below.")
            } else {
                format!("This {what} was changed while you wrote. Yours is kept below.")
            };
            return Err(No::new("version", message, Some(live)));
        }
        Ok(())
    }

    /// The row's changes after version `base`, newest first, when the feed has every one of them; else None.
    fn changes_since(&self, tbl: &str, row_id: &str, live: &RowState, base: i64) -> Option<Vec<&FeedState>> {
        let count = usize::try_from(live.version - base).ok().filter(|n| (1..=1000).contains(n))?;
        let list: Vec<&FeedState> = self.feed.iter().rev()
            .filter(|f| f.tbl == tbl && f.row_id == row_id && f.seq <= live.seq && f.seq > self.forgotten).take(count).collect();
        let whole = list.len() == count && list[0].seq == live.seq
            && list.iter().enumerate().all(|(i, f)| f.version == Some(live.version - i as i64));
        if !whole {
            return None;
        }
        let first = list[count - 1].seq;
        let shared_again = self.feed.iter().any(|f| f.tbl == SHARED_PROJECTS && f.op == "insert" && (first..=live.seq).contains(&f.seq));
        (!shared_again).then_some(list)
    }

    /// The card's identifier, for the audit log's `task`.
    fn task_name(&self, task_id: Option<&Value>) -> Value {
        id_in(task_id).and_then(|id| self.find(CARDS, &id)).map_or(Value::Null, |r| short(r.body.get("identifier")))
    }

    /// What a change of the shared copy writes in the audit log: projects, columns, cards, comments and runs.
    #[allow(clippy::too_many_arguments)]
    fn record_change(&mut self, by: &Actor, tbl: &str, op: &str, row_id: &str, before: Option<&Map<String, Value>>, after: &Map<String, Value>,
                     key: Option<String>, restored: bool) {
        let gone = op == "delete";
        let now_gone = gone || (is_set(after, "deleted_at") && !before.is_some_and(|b| is_set(b, "deleted_at")));
        let status = |b: &Map<String, Value>| b.get("status").and_then(Value::as_str) == Some("archived");
        match tbl {
            "projects" => {
                let Some(b) = before else { return };
                if now_gone {
                    self.record(by, "project.deleted", Some(("project", row_id)), json!({ "key": key }));
                } else if status(after) && !status(b) {
                    self.record(by, "project.archived", Some(("project", row_id)), json!({ "key": key }));
                }
            }
            COLUMNS => {
                let kind = match before {
                    None if !gone => "column.added",
                    Some(_) if now_gone => "column.removed",
                    Some(b) if after.contains_key("name") && after.get("name") != b.get("name") => "column.renamed",
                    _ => return,
                };
                self.record(by, kind, Some(("column", row_id)), Value::Null);
            }
            CARDS => {
                let task = json!({ "task": short(after.get("identifier")) });
                if restored {
                    self.record(by, "card.restored", Some(("card", row_id)), task);
                } else if before.is_some() && now_gone {
                    self.record(by, "card.deleted", Some(("card", row_id)), task);
                }
            }
            "comments" if before.is_some() && now_gone => {
                let task = json!({ "task": self.task_name(after.get("task_id")) });
                self.record(by, "comment.deleted", Some(("comment", row_id)), task);
            }
            "run_summaries" if !gone => {
                let mut details = json!({ "task": self.task_name(after.get("task_id")), "agent": short(after.get("agent_name")), "cli": short(after.get("cli")) });
                if before.is_none() {
                    self.record(by, "run.started", Some(("run", row_id)), details.clone());
                }
                if is_set(after, "ended_at") && !before.is_some_and(|b| is_set(b, "ended_at")) {
                    details["outcome"] = short(after.get("outcome"));
                    self.record(by, "run.ended", Some(("run", row_id)), details);
                }
            }
            _ => {}
        }
    }

    // ---- claims ----

    /// Ends a claim, logged as `kind` (`claim.released`, `claim.expired`).
    fn end_claim(&mut self, task_id: &str, kind: &str, by: &Actor) {
        if let Some(c) = self.claims.remove(task_id) {
            let details = self.claim_details(task_id, &c);
            self.record(by, kind, Some(("card", task_id)), details);
        }
    }

    fn claim_details(&self, task_id: &str, c: &ClaimState) -> Value {
        json!({ "task": self.task_name(Some(&json!(task_id))), "member_id": c.member_id, "run_id": short(c.run_id.clone().map(Value::String).as_ref()) })
    }

    /// Releases every claim of a member who goes, or can no longer write; their cards.
    fn release_all_of(&mut self, member_id: &str, by: &Actor) -> Vec<String> {
        let tasks: Vec<String> = self.claims.iter().filter(|(_, c)| c.member_id == member_id).map(|(t, _)| t.clone()).collect();
        for t in &tasks {
            self.end_claim(t, "claim.released", by);
        }
        tasks
    }

    /// `POST …/claims`: the card is this computer's for 30 minutes. `(expires_at, true)` when it is taken now (the claim is
    /// logged, and rings), `false` when this computer held it already, for this run or without one.
    fn take(&mut self, me: &Sender, web: bool, task_id: &str, run_id: Option<String>, devices: &[DeviceState]) -> Result<(i64, bool), Reply> {
        if web {
            return Err(invalid("A card is taken by the computer that runs it, not by Hersir web."));
        }
        if !self.devices.iter().any(|(d, _)| *d == me.device) {
            return Err(invalid(&format!("Open {} on this computer before it takes a card.", self.name)));
        }
        let Some(card) = self.find(CARDS, task_id).filter(|r| r.project_id.as_deref().is_some_and(|p| self.project(p).is_some())) else {
            return Err(not_found(&format!("Hersir Cloud has no such card in a project shared with {}.", self.name)));
        };
        if is_deleted(CARDS, card) {
            return Err(Reply::error(409, "deleted", &self.deleted_sentence(&me.member_id, CARDS, task_id, card)));
        }
        let now = now_ms();
        if let Some(c) = self.claims.get_mut(task_id) {
            if c.device == me.device && (c.run_id.is_none() || run_id.is_none() || c.run_id == run_id) {
                c.expires_at = now + LEASE_MS;
                c.run_id = run_id.or(c.run_id.take());
                return Ok((c.expires_at, false));
            }
            if c.live(now) {
                let c = c.clone();
                return Err(self.claimed(&c, me, devices));
            }
            self.end_claim(task_id, "claim.expired", &Actor::default());
        }
        let c = ClaimState { member_id: me.member_id.clone(), device: me.device.clone(), device_name: "a computer".into(), run_id, expires_at: now + LEASE_MS };
        let details = self.claim_details(task_id, &c);
        self.claims.insert(task_id.to_string(), c);
        self.record(&me.actor(), "claim.taken", Some(("card", task_id)), details);
        Ok((now + LEASE_MS, true))
    }

    /// `409 claimed`, with whose the claim is: "Taken by Ana on PC." ("Taken by you on PC." for the same member).
    fn claimed(&self, c: &ClaimState, me: &Sender, devices: &[DeviceState]) -> Reply {
        let who = if c.member_id == me.member_id { "you".to_string() } else {
            self.name_of(Some(&c.member_id)).unwrap_or_else(|| "another member".into())
        };
        let name = claim_device(c, devices);
        Reply::json(409, &json!({
            "error": "claimed", "message": format!("Taken by {who} on {name}."), "member_id": c.member_id, "device_name": name, "expires_at": c.expires_at,
        }))
    }
}

/// The name of a claim's computer.
fn claim_device(c: &ClaimState, devices: &[DeviceState]) -> String {
    devices.iter().find(|d| d.id == c.device).map_or_else(|| c.device_name.clone(), |d| d.name.clone())
}

fn feed_json(f: &FeedState) -> Value {
    json!({ "seq": f.seq, "id": f.id, "member_id": f.member_id, "agent": f.agent, "tbl": f.tbl, "row_id": f.row_id, "op": f.op, "cols": f.cols })
}

/// The body of `POST …/changes` as the server's validator wants it, or its `422 invalid`.
fn changes_of<'a>(body: &'a Value, device: &str) -> Result<&'a Vec<Value>, Reply> {
    let changes = body.get("changes");
    let no_list = match changes {
        None => Some(invalid("The changes field must be present.")),
        Some(l) if !l.is_array() => Some(invalid("The changes field must be an array.")),
        Some(_) => None,
    };
    checked(vec![text_of(body, "device_id", 64).err(), other_computer(body, device), no_version(body), no_list])?;
    let list = changes.and_then(Value::as_array).ok_or_else(|| invalid("The changes field must be an array."))?;
    if list.len() > MAX_CHANGES {
        return Err(invalid(&format!("The changes field must not have more than {MAX_CHANGES} items.")));
    }
    for (i, c) in list.iter().enumerate() {
        let wrong = |field: &str, why: &str| Err(invalid(&format!("The changes.{i}.{field} field {why}")));
        let text = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default();
        if !c.is_object() {
            return Err(invalid(&format!("The changes.{i} field must be an array.")));
        }
        if !is_uuid(text("id")) {
            return wrong("id", "must be a valid UUID.");
        }
        if text("tbl").is_empty() || text("tbl").chars().count() > 64 {
            return wrong("tbl", "is required.");
        }
        if text("row_id").is_empty() || text("row_id").chars().count() > 200 {
            return wrong("row_id", "is required.");
        }
        if !matches!(text("op"), "insert" | "update" | "delete") {
            return Err(invalid(&format!("The selected changes.{i}.op is invalid.")));
        }
        if c.get("cols").is_some_and(|v| !v.is_null() && !v.is_object() && !v.is_array()) {
            return wrong("cols", "must be an array.");
        }
        if c.get("base_version").is_some_and(|v| !v.is_null() && v.as_i64().is_none_or(|n| n < 0)) {
            return wrong("base_version", "must be an integer.");
        }
        if c.get("agent").is_some_and(|v| !v.is_null() && v.as_str().is_none_or(|a| a.chars().count() > 100)) {
            return wrong("agent", "must not be greater than 100 characters.");
        }
    }
    Ok(list)
}

// ---- the calls ----

/// A Teams call, or None for a call that isn't one.
pub(super) fn api(shared: &Shared, method: &str, parts: &[&str], account: &str, device: &str, body: &Value,
                  query: &HashMap<String, String>) -> Option<Reply> {
    if parts.first() != Some(&"workspaces") {
        return None;
    }
    let mut s = shared.state();
    Some(match (method, parts.len()) {
        ("GET", 1) => {
            let mut mine: Vec<(&Ws, &MemberState)> = s.teams.workspaces.iter().filter(|w| !w.deleted).filter_map(|w| Some((w, w.member(account)?))).collect();
            mine.sort_by_key(|(_, m)| m.joined_at);
            Reply::json(200, &Value::Array(mine.into_iter().map(|(w, m)| ws_json(w, m)).collect()))
        }
        ("POST", 1) => make_workspace(&mut s, account, device, body).unwrap_or_else(|r| r),
        (_, 1) => return None,
        _ => match in_workspace(&mut s, method, parts[1], &parts[2..], account, device, body, query) {
            Ok(reply) => reply?,
            Err(refused) => refused,
        },
    })
}

/// `POST /workspaces` `{ name }`: a workspace without a plan (`active`, 0 seats), the caller its owner.
fn make_workspace(s: &mut State, account: &str, device: &str, body: &Value) -> Result<Reply, Reply> {
    let name = text_of(body, "name", 100)?;
    let w = new_workspace(s, account, &name, Some(device.to_string()));
    let answer = ws_json(w, &w.members[0]);
    Ok(Reply::json(201, &answer))
}

/// A workspace of `account`, its owner, in the audit log as made; the account hears `workspaces.changed`.
fn new_workspace<'a>(s: &'a mut State, account: &str, name: &str, device: Option<String>) -> &'a mut Ws {
    let email = email_of(s, account);
    let owner = MemberState { account: account.to_string(), member_id: new_id(), role: "owner".into(), removed: false, name: name_of_email(&email), email,
                              joined_at: now_ms() };
    let by = Actor { member: Some(owner.member_id.clone()), device };
    let mut w = Ws::new(name, owner);
    let id = w.id.clone();
    w.record(&by, "workspace.created", Some(("workspace", &id)), Value::Null);
    s.relay.broadcast(account, "workspaces.changed", &json!({}), None);
    s.teams.workspaces.push(w);
    s.teams.workspaces.last_mut().expect("the workspace just made")
}

/// A call under `/workspaces/{ws}`: the workspace and the membership first, then the role, the body and the rest, as the
/// server orders them. Ok(None): there is no such call.
#[allow(clippy::too_many_arguments)]
fn in_workspace(s: &mut State, method: &str, ws_id: &str, rest: &[&str], account: &str, device: &str, body: &Value,
                query: &HashMap<String, String>) -> Result<Option<Reply>, Reply> {
    let TeamsState { workspaces, versions, codes, ended_seats, .. } = &mut s.teams;
    let devices: &[DeviceState] = &s.devices;
    let relay = &mut s.relay;
    let Some(w) = workspaces.iter_mut().find(|w| w.id.eq_ignore_ascii_case(ws_id) && !w.deleted) else { return Err(no_workspace()) };
    if method != "GET" {
        w.received.push((method.to_string(), format!("/{}", rest.join("/")), body.clone()));
    }
    let Some(me) = w.member(account).cloned() else {
        // a write of someone who was a member says so
        let write = matches!((method, rest), ("POST", ["changes"]) | ("POST" | "PUT" | "DELETE", ["claims", ..]));
        return Err(if write && w.members.iter().any(|m| m.account == account) {
            Reply::error(403, "not_member", &format!("You were removed from {}.", w.name))
        } else {
            not_member(&w.name)
        });
    };
    let sender = Sender { member_id: me.member_id.clone(), role: me.role.clone(), device: device.to_string() };
    let by = sender.actor();
    let schema = schema();
    let (oldest, newest) = versions.unwrap_or((OLDEST_SHARING, schema.version));
    let need_manager = |w: &Ws| if manages(&me.role) { Ok(()) } else { Err(role_refused(&w.name)) };
    // a write of the shared projects: the role, then the plan, then (when the body says one) the sharing version
    let need_writer = |w: &Ws| -> Result<(), Reply> {
        if !takes_seat(&me.role) {
            return Err(view_only(&w.name));
        }
        if w.ended() {
            return Err(plan_ended(&w.name));
        }
        Ok(())
    };
    let need_version = || match body.get("sharing_version").and_then(Value::as_i64) {
        Some(v) if v > i64::from(newest) => Err(Reply::error(426, "update_hersir", "Hersir Cloud doesn't know this version of sharing yet.")),
        Some(v) if v < i64::from(oldest) => Err(Reply::error(426, "update_hersir",
            "This version of Hersir shares projects in a way Hersir Cloud no longer takes. Update Hersir.")),
        _ => Ok(()),
    };
    let web = devices.iter().any(|d| d.id == device && d.kind == "web");
    let reply = match (method, rest) {
        // ---- the workspace ----
        ("PATCH", []) => {
            need_manager(w)?;
            let name = text_of(body, "name", 100)?;
            if name != w.name {
                w.name = name;
                let id = w.id.clone();
                w.record(&by, "workspace.renamed", Some(("workspace", &id)), Value::Null);
                w.tell_members(relay, false);
            }
            Reply::json(200, &ws_json(w, &me))
        }
        ("DELETE", []) => {
            if me.role != "owner" {
                return Err(role_refused(&w.name));
            }
            codes.check(account, &w.name, body)?;
            delete_workspace(w, &by, &mut Around { relay, devices, ended_seats });
            Reply::empty(204)
        }
        // ---- members ----
        ("GET", ["members"]) => {
            let mut list: Vec<&MemberState> = w.members.iter().filter(|m| !m.removed).collect();
            list.sort_by_key(|m| m.joined_at);
            Reply::json(200, &Value::Array(list.into_iter().map(|m| member_json(m, devices)).collect()))
        }
        ("PATCH", ["members", mid]) => {
            need_manager(w)?;
            let role = text_of(body, "role", 20)?;
            if !is_role(&role) {
                return Err(invalid("The selected role is invalid."));
            }
            let Some(target) = w.member_by_id(mid).cloned() else { return Err(not_found(&format!("{} has no such member.", w.name))) };
            if (target.role == "owner" || role == "owner") && me.role != "owner" {
                return Err(role_refused(&w.name));
            }
            if target.role == "owner" && role != "owner" && w.owners() <= 1 {
                return Err(invalid(&format!("{} is the last owner of {}. Make another member an owner first.", target.name, w.name)));
            }
            if target.role != role {
                if w.ended() {
                    return Err(read_only(&w.name));
                }
                if !takes_seat(&target.role) && takes_seat(&role) && w.seated() + 1 > w.seats() {
                    return Err(plan_required(&format!("{} has no free seat. An owner can add one in its plan.", w.name)));
                }
                if takes_seat(&target.role) && !takes_seat(&role) && w.viewers() + 1 > MAX_VIEWERS {
                    return Err(viewers_full(&w.name));
                }
            }
            codes.check(account, &w.name, body)?;
            change_role(w, &target.member_id, &role, &by, &mut Around { relay, devices, ended_seats });
            Reply::json(200, &member_json(w.member_by_id(mid).unwrap_or(&target), devices))
        }
        ("DELETE", ["members", mid]) => {
            let leaving = mid.eq_ignore_ascii_case(&me.member_id);
            if !leaving {
                need_manager(w)?;
            }
            let reassign_to = match body.get("reassign_to") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_str().filter(|v| is_uuid(v)) {
                    Some(v) => Some(v.to_ascii_lowercase()),
                    None => return Err(invalid("The reassign to field must be a valid UUID.")),
                },
            };
            let Some(target) = w.member_by_id(mid).cloned() else { return Err(not_found(&format!("{} has no such member.", w.name))) };
            if !leaving && target.role == "owner" && me.role != "owner" {
                return Err(role_refused(&w.name));
            }
            if reassign_to.as_deref().is_some_and(|to| to == target.member_id || w.member_by_id(to).is_none()) {
                return Err(invalid(&format!("reassign_to must be another active member of {}.", w.name)));
            }
            if !leaving {
                codes.check(account, &w.name, body)?;
            }
            if target.role == "owner" && w.owners() <= 1 {
                return Err(invalid(&if leaving {
                    format!("You are the last owner of {}. Make another member an owner before you leave.", w.name)
                } else {
                    format!("{} is the last owner of {}. Make another member an owner first.", target.name, w.name)
                }));
            }
            let kind = if leaving { "member.left" } else { "member.removed" };
            end_membership(w, &target.member_id, kind, &by, reassign_to.as_deref(), &mut Around { relay, devices, ended_seats });
            Reply::empty(204)
        }
        // ---- invites ----
        ("GET", ["invites"]) => {
            need_manager(w)?;
            let now = now_ms();
            Reply::json(200, &Value::Array(w.invites.iter().filter(|i| i.pending(now)).map(|i| invite_json(w, i)).collect()))
        }
        ("POST", ["invites"]) => {
            need_manager(w)?;
            let (email, role) = (text_of(body, "email", 254), text_of(body, "role", 20));
            checked(vec![
                match &email {
                    Ok(e) => (!valid_email(e)).then(|| invalid("The email field must be a valid email address.")),
                    Err(_) => text_of(body, "email", 254).err(),
                },
                match &role {
                    Ok(r) => (!is_role(r)).then(|| invalid("The selected role is invalid.")),
                    Err(_) => text_of(body, "role", 20).err(),
                },
            ])?;
            let (email, role) = (email?.to_lowercase(), role?);
            if role == "owner" && me.role != "owner" {
                return Err(role_refused(&w.name));
            }
            if w.ended() {
                return Err(read_only(&w.name));
            }
            if w.members.iter().any(|m| !m.removed && m.email.eq_ignore_ascii_case(&email)) {
                return Err(invalid(&format!("{email} is already a member of {}.", w.name)));
            }
            let today: Vec<i64> = w.invites.iter().map(|i| i.created_at).filter(|at| at + DAY_MS > now_ms()).collect();
            if today.len() >= INVITES_PER_DAY {
                let left = (today[0] + DAY_MS - now_ms()) / 1000;
                return Err(slow_down(&format!("{} has sent as many invites as it may today. Try again tomorrow.", w.name), left));
            }
            let i = send_invite(w, &email, &role, &by);
            w.members_changed(relay);
            Reply::json(201, &invite_json(w, &i))
        }
        ("DELETE", ["invites", id]) => {
            need_manager(w)?;
            let now = now_ms();
            let Some(i) = w.invites.iter_mut().find(|i| i.id.eq_ignore_ascii_case(id) && i.pending(now)) else {
                return Err(not_found("There is no such pending invite."));
            };
            i.withdrawn = true;
            let (id, email) = (i.id.clone(), i.email.clone());
            w.record(&by, "invite.withdrawn", Some(("invite", &id)), json!({ "email": email }));
            w.members_changed(relay);
            Reply::empty(204)
        }
        // ---- the audit log ----
        ("GET", ["audit"]) => {
            need_manager(w)?;
            let before = number_of(query, "before", i64::MAX, 1, i64::MAX)?;
            let limit = number_of(query, "limit", 100, 1, 100)? as usize;
            let events: Vec<Value> = w.audit.iter().rev().filter(|e| e.event["seq"].as_i64().is_some_and(|s| s < before)).take(limit)
                .map(|e| w.event_json(e, devices)).collect();
            let checkpoint = w.checkpoint.as_ref().map(|(seq, hash)| json!({ "seq": seq, "hash": hash }));
            Reply::json(200, &json!({ "events": events, "head": w.head_json(), "checkpoint": checkpoint }))
        }
        ("GET", ["audit", "heads"]) => {
            need_manager(w)?;
            let since = query.get("since").cloned().unwrap_or_default();
            if query.contains_key("since") && parse_day(&since).is_none() {
                return Err(invalid("The since field must match the format Y-m-d."));
            }
            Reply::json(200, &Value::Array(w.heads.iter().filter(|h| h.0 >= since)
                .map(|(day, seq, hash, sig)| json!({ "day": day, "seq": seq, "hash": hash, "sig": sig })).collect()))
        }
        ("POST", ["audit", "export"]) => {
            need_manager(w)?;
            let day = |k: &str| -> Result<(String, i64), Reply> {
                let text = text_of(body, k, 20)?;
                let n = parse_day(&text).ok_or_else(|| invalid(&format!("The {k} field must match the format Y-m-d.")))?;
                Ok((text, n))
            };
            checked(vec![day("from").err(), day("to").err()])?;
            let ((from, first), (to, last)) = (day("from")?, day("to")?);
            if last < first {
                return Err(invalid("The to field must be a date after or equal to from."));
            }
            codes.check(account, &w.name, body)?;
            // logged first, so it is in an export that includes today
            w.record(&by, "audit.exported", None, json!({ "from": from, "to": to }));
            Reply {
                status: 200,
                headers: vec![
                    ("Content-Type".into(), "text/csv; charset=UTF-8".into()),
                    ("Content-Disposition".into(), format!("attachment; filename=audit-{}-{from}-{to}.csv", w.id)),
                ],
                body: audit_csv(w, devices, first, last).into_bytes(),
            }
        }
        // ---- computers ----
        ("POST", ["devices"]) => {
            if body.get("device_id").is_some_and(|d| !d.is_null() && d.as_str() != Some(device)) {
                return Err(invalid("device_id must be this computer's own id."));
            }
            let open = w.devices.iter().find(|(d, _)| d == device).map(|(_, at)| *at);
            let at = open.unwrap_or_else(now_ms);
            if open.is_none() {
                w.devices.push((device.to_string(), at));
                let name = devices.iter().find(|d| d.id == device).map(|d| d.name.clone());
                w.record(&by, "device.opened", Some(("device", device)), json!({ "name": name }));
            }
            Reply::json(if open.is_none() { 201 } else { 200 }, &json!({ "device_id": device, "opened_at": at }))
        }
        ("DELETE", ["devices", id]) => {
            let Some(d) = devices.iter().find(|d| d.id.eq_ignore_ascii_case(id) && d.account == account) else {
                return Err(not_found(&format!("{} isn't open on such a computer of yours.", w.name)));
            };
            if w.devices.iter().any(|(x, _)| *x == d.id) {
                w.devices.retain(|(x, _)| *x != d.id);
                w.record(&by, "device.closed", Some(("device", &d.id)), json!({ "name": d.name }));
            }
            Reply::empty(204)
        }
        // ---- shared projects ----
        ("GET", ["projects"]) => Reply::json(200, &Value::Array(w.projects.iter().filter(|p| !p.stopped)
            .map(|p| json!({ "project_id": p.project_id, "key": p.key, "shared_by": p.member_id, "created_at": p.created_at })).collect())),
        ("POST", ["projects"]) => {
            need_writer(w)?;
            need_version()?;
            let rows = body.get("rows").and_then(Value::as_object).filter(|r| !r.is_empty());
            let no_rows = || invalid("The rows field is required.");
            checked(vec![text_of(body, "project_id", 64).err(), text_of(body, "key", 32).err(), no_version(body), rows.is_none().then(no_rows)])?;
            let project_id = text_of(body, "project_id", 64)?;
            if project_id.contains(',') {
                return Err(invalid("The project id field format is invalid."));
            }
            let key = text_of(body, "key", 32)?;
            let rows = rows.ok_or_else(no_rows)?;
            let (seq, made) = w.share(&schema, &sender, &project_id, &key, rows)?;
            if made {
                w.changed(relay);
            }
            Reply::json(if made { 201 } else { 200 }, &json!({ "seq": seq }))
        }
        ("DELETE", ["projects", pid]) => {
            let Some(p) = w.project(pid) else { return Err(not_found(&format!("{} has no such shared project.", w.name))) };
            if !sender.may_change(p) {
                return Err(role_refused(&w.name));
            }
            let key = p.key.clone();
            for p in w.projects.iter_mut().filter(|p| p.project_id == *pid) {
                p.stopped = true;
            }
            let seq = w.next_seq();
            w.project_entry(seq, &by, pid, "delete", Map::new());
            w.record(&by, "project.unshared", Some(("project", pid)), json!({ "key": key }));
            w.changed(relay);
            Reply::empty(204)
        }
        ("GET", ["projects", pid, "rows"]) => {
            if w.project(pid).is_none() {
                return Err(not_found(&format!("{} has no such shared project.", w.name)));
            }
            Reply::json(200, &json!({ "seq": w.seq, "rows": w.rows_of(&schema, pid) }))
        }
        ("GET", ["changes"]) => {
            let after = number_of(query, "after", 0, 0, i64::MAX)?;
            let limit = number_of(query, "limit", 500, 1, 500)? as usize;
            if after > w.seq || after < w.forgotten {
                return Err(Reply::error(410, "too_old",
                    "This computer was away too long to catch up on the changes. Hersir downloads the shared projects again."));
            }
            let list: Vec<Value> = w.feed.iter().filter(|f| f.seq > after).take(limit).map(feed_json).collect();
            Reply::json(200, &json!({ "changes": list, "last_seq": w.seq }))
        }
        ("POST", ["changes"]) => {
            need_writer(w)?;
            need_version()?;
            let (mut accepted, mut refused, mut new) = (Vec::new(), Vec::new(), false);
            for c in changes_of(body, device)? {
                let id = c["id"].as_str().unwrap_or_default();
                if let Some(first) = w.taken.get(id) {
                    accepted.push(first.clone());
                    continue;
                }
                match w.apply(&schema, &sender, c) {
                    Ok(answer) => {
                        accepted.push(answer);
                        new = true;
                    }
                    Err(no) => refused.push(json!({ "id": id, "error": no.error, "message": no.message, "row": no.row })),
                }
            }
            if new {
                w.changed(relay);
            }
            Reply::json(200, &json!({ "accepted": accepted, "refused": refused }))
        }
        // ---- claims ----
        ("GET", ["claims"]) => {
            let now = now_ms();
            Reply::json(200, &Value::Array(w.claims.iter().filter(|(_, c)| c.live(now)).map(|(task, c)| json!({
                "task_id": task, "member_id": c.member_id, "device_name": claim_device(c, devices), "expires_at": c.expires_at,
            })).collect()))
        }
        ("POST", ["claims"]) => {
            need_writer(w)?;
            checked(vec![text_of(body, "task_id", 200).err(), run_of(body).err(), text_of(body, "device_id", 64).err(), other_computer(body, device)])?;
            let (task_id, run_id) = (text_of(body, "task_id", 200)?, run_of(body)?);
            let (expires_at, taken) = w.take(&sender, web, &task_id, run_id, devices)?;
            if taken {
                w.claims_changed(relay, &[task_id]);
            }
            Reply::json(if taken { 201 } else { 200 }, &json!({ "expires_at": expires_at }))
        }
        // renewed, a lapsed one too; one that ended is taken anew
        ("PUT", ["claims", task_id]) => {
            need_writer(w)?;
            let run_id = run_of(body)?;
            if body.get("device_id").is_some_and(|d| !d.is_null() && d.as_str() != Some(device)) {
                return Err(invalid("device_id must be this computer's own id."));
            }
            let expires_at = match w.claims.get_mut(*task_id) {
                Some(c) if c.device == device => {
                    c.expires_at = now_ms() + LEASE_MS;
                    c.run_id = run_id.or(c.run_id.take());
                    c.expires_at
                }
                Some(c) => {
                    let c = c.clone();
                    return Err(w.claimed(&c, &sender, devices));
                }
                None => {
                    let (expires_at, taken) = w.take(&sender, web, task_id, run_id, devices)?;
                    if taken {
                        w.claims_changed(relay, &[task_id.to_string()]);
                    }
                    expires_at
                }
            };
            Reply::json(200, &json!({ "expires_at": expires_at }))
        }
        ("DELETE", ["claims", task_id]) => {
            if let Some(c) = w.claims.get(*task_id).cloned() {
                if c.device != device {
                    return Err(w.claimed(&c, &sender, devices));
                }
                w.end_claim(task_id, "claim.released", &by);
                w.claims_changed(relay, &[task_id.to_string()]);
            }
            Reply::empty(204)
        }
        _ => return Ok(None),
    };
    Ok(Some(reply))
}

/// `run_id` of a claim's body: up to 200 characters, or none.
fn run_of(body: &Value) -> Result<Option<String>, Reply> {
    match body.get("run_id") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(r)) if r.chars().count() <= 200 => Ok(Some(r.trim().to_string()).filter(|r| !r.is_empty())),
        Some(Value::String(_)) => Err(invalid("The run id field must not be greater than 200 characters.")),
        Some(_) => Err(invalid("The run id field must be a string.")),
    }
}

/// Deleting a workspace ends its plan first (`plan.ended`), then every membership; its audit log stays.
fn delete_workspace(w: &mut Ws, by: &Actor, around: &mut Around) {
    let id = w.id.clone();
    let paid = w.plan_on();
    if paid {
        let ends_at = now_ms() + 30 * DAY_MS;
        w.record(by, "plan.ended", Some(("workspace", &id)), json!({ "subscription": format!("sub_fake_{}", &id[..8]), "ends_at": ends_at }));
    }
    w.record(by, "workspace.deleted", Some(("workspace", &id)), Value::Null);
    w.deleted = true;
    let gone: Vec<(String, bool)> = w.members.iter_mut().filter(|m| !m.removed).map(|m| {
        m.removed = true;
        (m.account.clone(), takes_seat(&m.role))
    }).collect();
    let theirs: Vec<String> = around.devices.iter().filter(|d| gone.iter().any(|(a, _)| *a == d.account)).map(|d| d.id.clone()).collect();
    around.relay.leave_channel(&w.channel(), &theirs);
    for (account, seat) in gone {
        around.relay.broadcast(&account, "member.removed", &json!({ "workspace_id": id }), None);
        around.relay.broadcast(&account, "workspaces.changed", &json!({}), None);
        if seat && paid {
            around.ended_seats.insert(account.clone(), now_ms());
            around.relay.broadcast(&account, "entitlement.changed", &json!({}), None);
        }
    }
}

/// The events of days `first` to `last` (counted from 1970-01-01) as the server's CSV.
fn audit_csv(w: &Ws, devices: &[DeviceState], first: i64, last: i64) -> String {
    let mut csv = String::from("seq,id,at,member_id,member,device_id,device,kind,target_type,target_id,details,ip,hash\n");
    for e in w.audit.iter().filter(|e| (first..=last).contains(&e.event["at"].as_i64().unwrap_or(0).div_euclid(DAY_MS))) {
        let v = w.event_json(e, devices);
        let text = |v: &Value| match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        let cells = [
            text(&v["seq"]), text(&v["id"]), iso(v["at"].as_i64().unwrap_or(0)), text(&v["member"]["member_id"]), text(&v["member"]["name"]),
            text(&v["device"]["device_id"]), text(&v["device"]["name"]), text(&v["kind"]), text(&v["target_type"]), text(&v["target_id"]),
            canonical(&v["details"]), e.ip.clone(), e.hash.clone(),
        ];
        csv.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        csv.push('\n');
    }
    csv
}

// ---- invites ----

/// An invite as the server lists it: `invited_by` is the member who sent it.
fn invite_json(w: &Ws, i: &InviteState) -> Value {
    let by = i.invited_by.as_ref().map(|id| json!({ "member_id": id, "name": w.name_of(Some(id)) }));
    json!({ "id": i.id, "email": i.email, "role": i.role, "expires_at": i.expires_at, "invited_by": by, "created_at": i.created_at })
}

/// Sends an invite: one that waits for the same email is withdrawn first (its link stops working).
fn send_invite(w: &mut Ws, email: &str, role: &str, by: &Actor) -> InviteState {
    let now = now_ms();
    let before: Vec<String> = w.invites.iter_mut().filter(|i| i.email == email && i.pending(now)).map(|i| {
        i.withdrawn = true;
        i.id.clone()
    }).collect();
    for id in before {
        w.record(by, "invite.withdrawn", Some(("invite", &id)), json!({ "email": email }));
    }
    let i = InviteState::new(email, role, by.member.clone());
    w.invites.push(i.clone());
    w.record(by, "invite.sent", Some(("invite", &i.id)), json!({ "email": email, "role": role }));
    i
}

/// `POST /invites/accept` `{ token }`: the signed-in account joins with the invite's role, once, within its 7 days, when it is
/// the invite's email's; every token that doesn't work is `404 not_found`, with no hint why. No free seat (or no place for one
/// more viewer, or a plan that ended) is `402 plan_required`, and the invite waits. A member already keeps their membership.
pub(super) fn accept(shared: &Shared, account: &str, device: &str, body: &Value) -> Reply {
    accepted(&mut shared.state(), account, device, body).unwrap_or_else(|r| r)
}

fn accepted(s: &mut State, account: &str, device: &str, body: &Value) -> Result<Reply, Reply> {
    let token = text_of(body, "token", 200)?;
    let email = email_of(s, account);
    let now = now_ms();
    let found = s.teams.workspaces.iter_mut().filter(|w| !w.deleted)
        .find_map(|w| w.invites.iter().position(|i| i.token == token && i.pending(now) && i.email.eq_ignore_ascii_case(&email)).map(|at| (w, at)));
    let Some((w, at)) = found else { return Err(not_found("This invite does not work (any more). Ask for a new one.")) };
    let i = w.invites[at].clone();
    let mut paid_seat = false;
    let member_id = match w.member(account) {
        Some(m) => m.member_id.clone(),
        None => {
            if let Some(refused) = w.join_refused(&i.role) {
                return Err(refused);
            }
            paid_seat = takes_seat(&i.role) && w.plan_on();
            w.join(account, &email, &name_of_email(&email), &i.role)
        }
    };
    w.invites[at].used = true;
    let by = Actor { member: Some(member_id), device: Some(device.to_string()) };
    w.record(&by, "invite.accepted", Some(("invite", &i.id)), json!({ "email": i.email, "role": i.role }));
    w.members_changed(&s.relay);
    s.relay.broadcast(account, "workspaces.changed", &json!({}), None);
    if paid_seat {
        s.relay.broadcast(account, "entitlement.changed", &json!({}), None);
    }
    Ok(Reply::json(200, &w.member(account).map(|m| ws_json(w, m)).unwrap_or(Value::Null)))
}

// ---- billing, and Stripe's pages as the fake plays them ----

/// Where the browser comes back to after Stripe's page: the request's `Origin`, else its `Referer`'s (the server always comes
/// back to `https://app.hersir.dev`).
fn origin_of(r: &Request) -> String {
    if let Some(o) = r.header("origin").filter(|o| o.starts_with("http")) {
        return o.trim_end_matches('/').to_string();
    }
    r.header("referer").and_then(|u| {
        let (scheme, rest) = u.split_once("://")?;
        Some(format!("{scheme}://{}", rest.split('/').next()?))
    }).unwrap_or_default()
}

/// The workspace `body` names for billing (`workspace_id`): the caller must be its owner. Ok(None) without one.
fn billing_workspace<'a>(s: &'a State, account: &str, body: &Value) -> Result<Option<&'a Ws>, Reply> {
    let Some(ws) = body.get("workspace_id") else { return Ok(None) };
    let Some(id) = ws.as_str().filter(|id| is_uuid(id)) else { return Err(invalid("workspace_id must be the id of a workspace.")) };
    let Some(w) = s.teams.workspaces.iter().find(|w| w.id.eq_ignore_ascii_case(id) && !w.deleted) else { return Err(no_workspace()) };
    match w.member(account) {
        None => Err(not_member(&w.name)),
        Some(m) if m.role != "owner" => Err(role_refused(&w.name)),
        Some(_) => Ok(Some(w)),
    }
}

/// Keeps a session of Stripe's and answers its page.
fn session(shared: &Shared, s: &mut State, page: &str, b: Billing) -> Reply {
    let id = format!("cs_test_{}", hex(&random::<16>().unwrap_or([3; 16])));
    s.teams.billing.insert(id.clone(), b);
    Reply::json(200, &json!({ "url": format!("{}/billing/{page}?s={id}", shared.url) }))
}

/// `POST /billing/checkout`: Stripe Checkout for the account's Personal plan, or with `{ workspace_id, seats }` for a
/// workspace's Hersir Team (its owner; 2 to 1000 seats, and at least the members who have one). `409 exists` for a plan that
/// is on. → `{ url }`, the fake's own Checkout page.
pub(super) fn checkout(shared: &Shared, account: &str, body: &Value, r: &Request) -> Reply {
    let mut s = shared.state();
    checkout_for(shared, &mut s, account, body, r).unwrap_or_else(|r| r)
}

fn checkout_for(shared: &Shared, s: &mut State, account: &str, body: &Value, r: &Request) -> Result<Reply, Reply> {
    let interval = body.get("interval").and_then(Value::as_str).filter(|i| matches!(*i, "year" | "month"))
        .ok_or_else(|| invalid("interval must be \"month\" or \"year\"."))?.to_string();
    let team = body.get("workspace_id").is_some();
    let seats = body.get("seats").and_then(Value::as_i64).filter(|n| (MIN_SEATS..=MAX_SEATS).contains(n));
    if seats.is_none() && (team || body.get("seats").is_some()) {
        return Err(invalid(&format!("seats must be a whole number from {MIN_SEATS} to {MAX_SEATS}.")));
    }
    if body.get("country").is_some_and(|c| !c.is_null() && c.as_str().is_none_or(|c| c.chars().count() != 2)) {
        return Err(invalid("country must be the two-letter code of the billing address's country, such as \"ES\"."));
    }
    let seats = seats.unwrap_or(0);
    let workspace = match billing_workspace(s, account, body)? {
        Some(w) => {
            let seated = w.seated();
            if seats < seated {
                return Err(invalid(&format!("{} has {seated} members with a seat: choose at least {seated} seats.", w.name)));
            }
            if w.plan_on() {
                return Err(Reply::error(409, "exists", &format!("{} already has the Team plan. Change its seats in Manage billing.", w.name)));
            }
            Some(w.id.clone())
        }
        None => {
            if s.account(account).is_some_and(|a| matches!(a.plan, Plan::Active { .. } | Plan::PastDue)) {
                return Err(Reply::error(409, "exists", "You already have Hersir Personal. Change it in Manage billing."));
            }
            None
        }
    };
    Ok(session(shared, s, "fake-checkout", Billing { account: account.to_string(), workspace, seats, interval, origin: origin_of(r) }))
}

/// `POST /billing/portal` (`{ workspace_id }` for a workspace's Team subscription, for the owner who pays it): → `{ url }`, the
/// fake's own portal page. `409 no_subscription` when there is nothing to manage.
pub(super) fn portal(shared: &Shared, account: &str, body: &Value, r: &Request) -> Reply {
    let mut s = shared.state();
    portal_for(shared, &mut s, account, body, r).unwrap_or_else(|r| r)
}

fn portal_for(shared: &Shared, s: &mut State, account: &str, body: &Value, r: &Request) -> Result<Reply, Reply> {
    let workspace = match billing_workspace(s, account, body)? {
        Some(w) => match w.payer.as_deref() {
            None => return Err(Reply::error(409, "no_subscription", &format!("{} has no Team subscription yet.", w.name))),
            Some(p) if p != account => return Err(Reply::error(403, "not_yours",
                &format!("{}'s plan is paid from another owner's account: only that owner can manage its billing.", w.name))),
            Some(_) => Some(w.id.clone()),
        },
        None => {
            let customer = s.account(account).is_some_and(|a| a.plan != Plan::None) || s.teams.workspaces.iter().any(|w| w.payer.as_deref() == Some(account));
            if !customer {
                return Err(Reply::error(409, "no_subscription", "This account has nothing to manage in billing yet."));
            }
            None
        }
    };
    Ok(session(shared, s, "fake-portal", Billing { account: account.to_string(), workspace, seats: 0, interval: String::new(), origin: origin_of(r) }))
}

/// Where a session's page goes back to: the workspace's Plan and seats, or the account's page.
fn back_to(b: &Billing) -> String {
    match &b.workspace {
        Some(ws) => format!("{}/w/{ws}/plan", b.origin),
        None => format!("{}/account", b.origin),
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
             <p><a id=\"back\" href=\"{}?checkout=cancelled\">Back</a></p>",
            esc(&what), esc(&id), esc(&back_to(b)),
        )),
        "/billing/fake-portal" => web_page(&format!(
            "<h1>Stripe's portal (fake)</h1><p>Payment method, invoices, VAT number and cancelling.</p><p><a id=\"back\" href=\"{}\">Back</a></p>",
            esc(&back_to(b)),
        )),
        "/billing/fake-checkout/pay" => {
            let b = state.teams.billing.remove(&id).expect("the session was just found");
            match &b.workspace {
                Some(ws) => {
                    if let Some(w) = state.teams.workspaces.iter_mut().find(|w| w.id == *ws && !w.deleted) {
                        w.payer = Some(b.account.clone());
                        set_plan(w, "active", Some(b.seats), &state.relay, &mut state.teams.ended_seats);
                    }
                }
                None => {
                    if let Some(a) = state.account_mut(&b.account) {
                        a.plan = Plan::Active { valid_until: None };
                    }
                    state.relay.broadcast(&b.account, "entitlement.changed", &json!({}), None);
                }
            }
            Reply { status: 303, headers: vec![("Location".into(), format!("{}?checkout=success&session_id={id}", back_to(&b)))], body: vec![] }
        }
        _ => not_found("There is nothing here."),
    }
}

// ---- what a test can do ----

impl FakeCloud {
    /// Workspace `ws` of the state, a deleted one too.
    fn with_ws<T>(&self, ws: &str, what: impl FnOnce(&mut Ws, &mut Around) -> T) -> Option<T> {
        let mut s = self.state();
        let State { teams, devices, relay, .. } = &mut *s;
        let w = teams.workspaces.iter_mut().find(|w| w.id == ws)?;
        Some(what(w, &mut Around { relay, devices, ended_seats: &mut teams.ended_seats }))
    }

    /// A new workspace `name` with `account_id` as its owner (its plan on, 5 seats); the account hears `workspaces.changed`.
    pub fn add_workspace(&self, account_id: &str, name: &str) -> FakeWorkspace {
        self.add_workspace_with(account_id, name, "active", 5)
    }

    /// A new workspace `name` owned by `account_id`, with its plan (`none`, `active`, `past_due`, `read_only`, `lapsed`) and the
    /// `seats` it pays for, as `POST /workspaces` and a payment would leave it. The API's `status` is `active` for the first
    /// three, and its seats are 0 unless the plan is on.
    pub fn add_workspace_with(&self, account_id: &str, name: &str, plan: &str, seats: i64) -> FakeWorkspace {
        let mut s = self.state();
        let State { teams, relay, .. } = {
            new_workspace(&mut s, account_id, name, None);
            &mut *s
        };
        let w = teams.workspaces.last_mut().expect("the workspace just made");
        if plan != "none" {
            set_plan(w, "active", Some(seats), relay, &mut teams.ended_seats);
        }
        if !matches!(plan, "none" | "active") {
            set_plan(w, plan, None, relay, &mut teams.ended_seats);
        }
        FakeWorkspace { id: w.id.clone(), member_id: w.members[0].member_id.clone() }
    }

    /// `account_id` joins workspace `ws` with `role`; its member id. The workspace hears `members.changed`, the account
    /// `workspaces.changed`.
    pub fn add_member(&self, ws: &str, account_id: &str, role: &str) -> String {
        self.join(ws, account_id, role, None)
    }

    /// `account_id` joins `ws` with `role` (called `name` when given), as accepting an invite does, whatever its seats:
    /// `invite.accepted` in the audit log, `members.changed` and `workspaces.changed`. Its member id; an active member's own
    /// when it is one already.
    pub fn join(&self, ws: &str, account_id: &str, role: &str, name: Option<&str>) -> String {
        let email = email_of(&self.state(), account_id);
        let shown = name.map(str::to_string).unwrap_or_else(|| name_of_email(&email));
        self.with_ws(ws, |w, around| {
            if let Some(m) = w.member(account_id) {
                return m.member_id.clone();
            }
            let member_id = w.join(account_id, &email, &shown, role);
            w.record(&Actor::member(&member_id), "invite.accepted", Some(("invite", &new_id())), json!({ "email": email, "role": role }));
            w.members_changed(around.relay);
            around.relay.broadcast(account_id, "workspaces.changed", &json!({}), None);
            if takes_seat(role) && w.plan_on() {
                around.relay.broadcast(account_id, "entitlement.changed", &json!({}), None);
            }
            member_id
        }).unwrap_or_default()
    }

    /// `account_id`'s role in `ws` becomes `role`, as an owner's change makes it (no code, seat or last owner is asked for).
    pub fn set_role(&self, ws: &str, account_id: &str, role: &str) {
        self.with_ws(ws, |w, around| {
            let by = w.an_owner();
            if let Some(id) = w.member(account_id).map(|m| m.member_id.clone()) {
                change_role(w, &id, role, &by, around);
            }
        });
    }

    /// `account_id` is removed from `ws`: its next call there is `403 not_member`, its computers leave the workspace's
    /// channel, its claims are released, and it hears `member.removed { workspace_id }`.
    pub fn remove_member(&self, ws: &str, account_id: &str) {
        self.with_ws(ws, |w, around| {
            let by = w.an_owner();
            if let Some(id) = w.member(account_id).map(|m| m.member_id.clone()) {
                end_membership(w, &id, "member.removed", &by, None, around);
            }
        });
    }

    /// The sharing versions it takes, `oldest` to `newest`: any other is `426 update_hersir`.
    pub fn set_sharing_versions(&self, oldest: u32, newest: u32) {
        self.state().teams.versions = Some((oldest, newest));
    }

    /// A right authenticator code works once in 5 minutes, as on the server, instead of every time (`WEB_CODE` is the only
    /// right one here, so a test's second admin call then gets `403 code_required`).
    pub fn codes_work_once(&self, once: bool) {
        self.state().teams.codes.once = once;
    }

    /// Forgets `ws`'s changes up to `seq`, as after 90 days: asking for changes after an older one is `410 too_old`.
    pub fn forget_changes(&self, ws: &str, seq: i64) {
        self.with_ws(ws, |w, _| w.forgotten = w.forgotten.max(seq));
    }

    /// Plays another writer of the row's long texts, whose name nobody knows: a change in the feed that sets them as they are.
    /// The row's version goes up, and a change of one of them on an older version is refused (`version`).
    pub fn touch_row(&self, ws: &str, tbl: &str, row_id: &str) {
        self.with_ws(ws, |w, _| {
            let Some(r) = w.find(tbl, row_id) else { return };
            let cols: Map<String, Value> = LONG_TEXTS.iter().map(|f| (f.to_string(), r.body.get(*f).cloned().unwrap_or(Value::Null))).collect();
            w.write_row(&Actor::member(&new_id()), tbl, row_id, cols);
        });
    }

    /// The member `account_id` of `ws` is called `name` from now on.
    pub fn set_member_name(&self, ws: &str, account_id: &str, name: &str) {
        self.with_ws(ws, |w, _| {
            if let Some(m) = w.members.iter_mut().find(|m| m.account == account_id && !m.removed) {
                m.name = name.to_string();
            }
        });
    }

    /// The audit log of `ws` has a signed head for `day` (`YYYY-MM-DD`): `GET …/audit/heads` gives it to owners and admins.
    pub fn add_audit_head(&self, ws: &str, day: &str, seq: i64, hash: &str, sig: &str) {
        self.with_ws(ws, |w, _| {
            w.heads.retain(|h| h.0 != day);
            w.heads.push((day.to_string(), seq, hash.to_string(), sig.to_string()));
            w.heads.sort();
        });
    }

    /// Signs the end of `ws`'s chain as it is now, as `audit:sign-heads` does the night after `day` (today without it): the
    /// head, `{ day, seq, hash, sig }`. None while the log is empty.
    pub fn sign_audit_head(&self, ws: &str, day: Option<&str>) -> Option<Value> {
        let day = day.map(str::to_string).unwrap_or_else(|| day_text(now_ms()));
        let (seq, hash) = self.with_ws(ws, |w, _| w.audit.last().map(|e| (e.event["seq"].as_i64().unwrap_or(0), e.hash.clone())))??;
        let sig = head_sig(ws, &day, seq, &hash);
        self.add_audit_head(ws, &day, seq, &hash, &sig);
        Some(json!({ "day": day, "seq": seq, "hash": hash, "sig": sig }))
    }

    /// Cuts `ws`'s audit log after event `seq`, as `audit:prune` does after a year: the events up to it go, its seq and hash
    /// stay as the `checkpoint`, and the heads before it go.
    pub fn prune_audit(&self, ws: &str, seq: i64) {
        self.with_ws(ws, |w, _| {
            let Some(last) = w.audit.iter().rfind(|e| e.event["seq"].as_i64().is_some_and(|s| s <= seq)) else { return };
            let cut = (last.event["seq"].as_i64().unwrap_or(0), last.hash.clone());
            w.audit.retain(|e| e.event["seq"].as_i64().is_some_and(|s| s > cut.0));
            w.heads.retain(|h| h.1 >= cut.0);
            w.checkpoint = Some(cut);
        });
    }

    /// Plays a bug on the server's side for the daily check: the row's field `col` becomes `value` without a change in
    /// the feed, so a copy that read it before drifts from it.
    pub fn set_row_field(&self, ws: &str, tbl: &str, row_id: &str, col: &str, value: Value) {
        self.with_ws(ws, |w, _| {
            if let Some(r) = w.rows.get_mut(&(tbl.to_string(), row_id.to_string())) {
                r.body.insert(col.to_string(), value);
            }
        });
    }

    /// `ws`'s true copy: every row of its projects shared now that isn't deleted, by table, each with its key and fields.
    pub fn workspace_rows(&self, ws: &str) -> BTreeMap<String, Vec<Value>> {
        let schema = schema();
        self.with_ws(ws, |w, _| {
            let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            for ((tbl, _), r) in &w.rows {
                let shared = schema.table(tbl).is_some_and(|t| w.projects.iter().any(|p| !p.stopped && w.in_project(t, r, &p.project_id)));
                if !r.deleted && shared {
                    out.entry(tbl.clone()).or_default().push(Value::Object(r.body.clone()));
                }
            }
            out
        }).unwrap_or_default()
    }

    /// One row of `ws`'s copy (a deleted one too), with `version` and `deleted` beside its body.
    pub fn workspace_row(&self, ws: &str, tbl: &str, row_id: &str) -> Option<Value> {
        self.with_ws(ws, |w, _| w.find(tbl, row_id)
            .map(|r| json!({ "body": r.body, "version": r.version, "deleted": r.deleted, "project_id": r.project_id })))?
    }

    /// `ws`'s feed, oldest first, as `GET /changes` gives it.
    pub fn workspace_changes(&self, ws: &str) -> Vec<Value> {
        self.with_ws(ws, |w, _| w.feed.iter().map(feed_json).collect()).unwrap_or_default()
    }

    /// The projects shared with `ws`, as (project id, key, stopped).
    pub fn workspace_projects(&self, ws: &str) -> Vec<(String, String, bool)> {
        self.with_ws(ws, |w, _| w.projects.iter().map(|p| (p.project_id.clone(), p.key.clone(), p.stopped)).collect()).unwrap_or_default()
    }

    /// The computers that have `ws` open.
    pub fn workspace_devices(&self, ws: &str) -> Vec<String> {
        self.with_ws(ws, |w, _| w.devices.iter().map(|(d, _)| d.clone()).collect()).unwrap_or_default()
    }

    /// HT-140: plays a lease that ran out: the claim on `task_id` in `ws` lapsed (its computer was offline for 30 minutes).
    pub fn lapse_claim(&self, ws: &str, task_id: &str) {
        self.with_ws(ws, |w, _| if let Some(c) = w.claims.get_mut(task_id) { c.expires_at = now_ms() - 1 });
    }

    /// Ends every claim of `ws` that ran out, as `claims:expire` does each minute: `claim.expired` in the audit log, and
    /// `claim.changed` rings. Their cards.
    pub fn expire_claims(&self, ws: &str) -> Vec<String> {
        self.with_ws(ws, |w, around| {
            let now = now_ms();
            let ended: Vec<String> = w.claims.iter().filter(|(_, c)| !c.live(now)).map(|(t, _)| t.clone()).collect();
            for t in &ended {
                w.end_claim(t, "claim.expired", &Actor::default());
            }
            w.claims_changed(around.relay, &ended);
            ended
        }).unwrap_or_default()
    }

    /// HT-140: plays another computer of `account_id`, called `device_name`, taking the card `task_id` of `ws` (its lease
    /// starts now, whoever held it), as a member's Take there does; the workspace hears `claim.changed`.
    pub fn take_as(&self, ws: &str, account_id: &str, device_name: &str, task_id: &str) {
        self.with_ws(ws, |w, around| {
            let Some(m) = w.member(account_id).map(|m| m.member_id.clone()) else { return };
            let had = w.claims.get(task_id).map(|c| if c.live(now_ms()) { ("claim.released", Actor::member(&c.member_id)) } else { ("claim.expired", Actor::default()) });
            if let Some((kind, by)) = had {
                w.end_claim(task_id, kind, &by);
            }
            let c = ClaimState { member_id: m.clone(), device: format!("fake-{device_name}"), device_name: device_name.to_string(), run_id: None,
                                 expires_at: now_ms() + LEASE_MS };
            let details = w.claim_details(task_id, &c);
            w.claims.insert(task_id.to_string(), c);
            w.record(&Actor::member(&m), "claim.taken", Some(("card", task_id)), details);
            w.claims_changed(around.relay, &[task_id.to_string()]);
        });
    }

    /// HT-140: the claim on `task_id` in `ws` as Hersir Cloud holds it, lapsed or not: `{ member_id, device_id, device_name,
    /// run_id, expires_at, live }`.
    pub fn claim_of(&self, ws: &str, task_id: &str) -> Option<Value> {
        self.workspace_claims(ws).into_iter().find(|c| c["task_id"] == task_id).map(|mut c| {
            if let Some(m) = c.as_object_mut() {
                m.remove("task_id");
            }
            c
        })
    }

    /// HT-140: the audit events of `ws`'s claims, oldest first: (`claim.taken`, `claim.released` or `claim.expired`, task id,
    /// the claim's member id).
    pub fn workspace_claim_events(&self, ws: &str) -> Vec<(String, String, String)> {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        self.with_ws(ws, |w, _| w.audit.iter().map(|e| &e.event).filter(|e| e["kind"].as_str().is_some_and(|k| k.starts_with("claim.")))
            .map(|e| (text(&e["kind"]), text(&e["target_id"]), text(&e["details"]["member_id"]))).collect()).unwrap_or_default()
    }

    /// HT-160: every workspace, oldest first: `{ id, name, status, seats }`, as the API answers them.
    pub fn workspace_list(&self) -> Vec<Value> {
        let s = self.state();
        s.teams.workspaces.iter().filter(|w| !w.deleted).map(|w| json!({ "id": w.id, "name": w.name, "status": w.status(), "seats": w.seats() })).collect()
    }

    /// HT-160: `ws`'s members as the fake keeps them, removed ones too: `{ member_id, account_id, email, name, role,
    /// removed }`.
    pub fn workspace_members(&self, ws: &str) -> Vec<Value> {
        self.with_ws(ws, |w, _| w.members.iter().map(|m| json!({
            "member_id": m.member_id, "account_id": m.account, "email": m.email, "name": m.name, "role": m.role, "removed": m.removed,
        })).collect()).unwrap_or_default()
    }

    /// HT-160: every claim of `ws`, lapsed or not, by card: `{ task_id, member_id, device_id, device_name, run_id,
    /// expires_at, live }`.
    pub fn workspace_claims(&self, ws: &str) -> Vec<Value> {
        let now = now_ms();
        self.with_ws(ws, |w, around| w.claims.iter().map(|(task, c)| json!({
            "task_id": task, "member_id": c.member_id, "device_id": c.device, "device_name": claim_device(c, around.devices), "run_id": c.run_id,
            "expires_at": c.expires_at, "live": c.live(now),
        })).collect()).unwrap_or_default()
    }

    /// Every body computers sent to `ws`'s Teams calls, as it came, oldest first: (method, path under the workspace,
    /// body). A test reads what left a computer here.
    pub fn workspace_received(&self, ws: &str) -> Vec<(String, String, Value)> {
        self.with_ws(ws, |w, _| w.received.clone()).unwrap_or_default()
    }

    // ---- HT-137 ----

    /// The audit key's public half in base64: what a build has as `VITE_HERSIR_AUDIT_KEY`, and a head's `sig` checks with.
    pub fn audit_key_b64(&self) -> String {
        b64(&audit_key().verifying_key().to_bytes())
    }

    /// The account with `email`, made when there is none.
    pub fn account_with_email(&self, email: &str) -> super::Account {
        let found = self.state().accounts.iter().find(|a| a.email.eq_ignore_ascii_case(email)).map(|a| super::Account { id: a.id.clone(), email: a.email.clone() });
        found.unwrap_or_else(|| self.add_account(email))
    }

    /// An invite to `email` as `role`, sent by `ws`'s first owner, as `POST …/invites` makes one (no checks): (its id, its
    /// token). The link the email would carry is `https://app.hersir.dev/invite#t=<token>`.
    pub fn invite(&self, ws: &str, email: &str, role: &str) -> Option<(String, String)> {
        self.with_ws(ws, |w, around| {
            let by = w.an_owner();
            by.member.as_ref()?;
            let i = send_invite(w, &email.to_lowercase(), role, &by);
            w.members_changed(around.relay);
            Some((i.id, i.token))
        })?
    }

    /// The invite `id` (in any workspace) ran out a minute ago.
    pub fn expire_invite(&self, id: &str) {
        let mut s = self.state();
        for i in s.teams.workspaces.iter_mut().flat_map(|w| w.invites.iter_mut()).filter(|i| i.id == id) {
            i.expires_at = now_ms() - MINUTE_MS;
        }
    }

    /// `ws`'s plan (`none`, `active`, `past_due`, `read_only`, `lapsed`) and, when given, the seats it pays for. Its members hear
    /// `workspaces.changed` and `entitlement.changed`.
    pub fn set_workspace_plan(&self, ws: &str, plan: &str, seats: Option<i64>) {
        self.with_ws(ws, |w, around| set_plan(w, plan, seats, around.relay, around.ended_seats));
    }

    /// Plays a server that rewrote its history: event `seq` of `ws`'s audit log gets other details (`"tampered": true`),
    /// and no hash changes, so a chain checked again no longer leads to its hashes.
    pub fn tamper_audit_event(&self, ws: &str, seq: i64) {
        self.with_ws(ws, |w, _| {
            if let Some(e) = w.audit.iter_mut().find(|e| e.event["seq"].as_i64() == Some(seq)) {
                e.event["details"]["tampered"] = Value::Bool(true);
            }
        });
    }

    /// `ws`'s invites, every one, oldest first, with its token and state (`waiting`, `used`, `withdrawn`, `expired`).
    pub fn workspace_invites(&self, ws: &str) -> Vec<Value> {
        let now = now_ms();
        self.with_ws(ws, |w, _| w.invites.iter().map(|i| {
            let state = if i.used { "used" } else if i.withdrawn { "withdrawn" } else if i.expires_at <= now { "expired" } else { "waiting" };
            let mut v = invite_json(w, i);
            v["token"] = Value::String(i.token.clone());
            v["state"] = Value::String(state.into());
            v["link"] = Value::String(format!("/invite#t={}", i.token));
            v
        }).collect()).unwrap_or_default()
    }

    /// `ws`'s audit log as stored, oldest first: each event as `GET …/audit` gives it, with its IP address (a deleted
    /// workspace's too).
    pub fn workspace_audit(&self, ws: &str) -> Vec<Value> {
        self.with_ws(ws, |w, around| w.audit.iter().map(|e| {
            let mut v = w.event_json(e, around.devices);
            v["ip"] = Value::String(e.ip.clone());
            v
        }).collect()).unwrap_or_default()
    }
}
