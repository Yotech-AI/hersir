//! HT-160: the fake Hersir Cloud's control endpoint, for a script that sets it up and reads it while Hersirs use the fake
//! (`scripts/teams-cage.sh`, through `fake-cloud --control <port>`). It is a port of its own on 127.0.0.1, beside the
//! fake's: nothing a computer calls reaches it. Every answer is JSON; a refusal is `{ "message": … }` with 400 (a
//! value missing or wrong) or 404 (no such workspace). Query values are percent-decoded. An account is named by its
//! email, and made when there is none, as `/oauth/authorize`'s `login_hint` makes one.
//!
//! - `GET /`: the fake's address, entitlement key and Reverb, its accounts (each with its computers) and workspaces.
//! - `GET /accounts`: every account, each with the computers signed in to it (`devices`, as `GET /devices` lists
//!   them): a script sees there that a Hersir signed in.
//! - `GET /calls`: every call the fake answered, `{ method, path, status }`, oldest first.
//! - `POST /account?email=`: an account with that email: `{ id, email }`.
//! - `POST /sign-in-as?email=`: the account a sign-in without `login_hint` gets from now on (a browser's).
//! - `POST /fail?method=&path=&status=[&code=][&message=][&email=][&retry_after=]`: the next matching call answers that
//!   error once (`FakeCloud::fail_next`): `path` is under `/api/v1` unless it starts with `/api/`, `/r2/`, `/oauth/` or
//!   `/.well-known/`, and matches the start of the call's path; with `email`, only a call of that account's computers.
//! - Teams: `GET /teams/workspaces`, and with `?ws=`: `/teams/members`, `/teams/projects`, `/teams/rows` (the true
//!   copy, by table), `/teams/feed`, `/teams/claims` and `/teams/received` (every body computers sent, `{ method, path,
//!   body }`). `POST /teams/workspace?name=&owner=<email>[&owner_name=]` (`{ id, memberId, accountId }`),
//!   `/teams/member?ws=&email=&role=[&name=]` (`{ memberId, accountId }`; a member already keeps their role),
//!   `/teams/role?ws=&email=&role=`, `/teams/name?ws=&email=&name=`, `/teams/remove?ws=&email=`,
//!   `/teams/take?ws=&email=&task=[&device=]` (another computer of that member takes the card), `/teams/lapse?ws=&task=`,
//!   `/teams/touch?ws=&tbl=&row=` (someone else changes the row's long texts) and `/teams/forget?ws=[&seq=]` (the newest
//!   by default).
use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Failure, FakeCloud, Reply, read_request, write_reply};

/// A refusal: the status and its sentence.
type Refusal = (u16, String);

/// The roles a member can have.
const ROLES: [&str; 4] = ["owner", "admin", "member", "viewer"];

/// Starts the control endpoint for `fake` on 127.0.0.1:`port` (0: any free port); its address. It answers until the
/// program ends.
pub fn serve(fake: Arc<FakeCloud>, port: u16) -> io::Result<SocketAddr> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let addr = listener.local_addr()?;
    thread::Builder::new().name("fake-hersir-cloud-control".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let fake = fake.clone();
            let _ = thread::Builder::new().name("fake-hersir-cloud-control-call".into()).spawn(move || one(&fake, stream));
        }
    })?;
    Ok(addr)
}

/// One connection: one request, one answer.
fn one(fake: &FakeCloud, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut raw = Vec::new();
    let Some(r) = read_request(&mut stream, &mut raw) else { return };
    let reply = match answer(fake, &r.method, &r.path, &r.query) {
        Ok(v) => Reply::json(200, &v),
        Err((status, message)) => Reply::json(status, &json!({ "message": message })),
    };
    write_reply(&mut stream, &reply);
}

/// What the control endpoint answers `method` `path` with `query` (decoded): the JSON, or a refusal.
pub fn answer(fake: &FakeCloud, method: &str, path: &str, query: &HashMap<String, String>) -> Result<Value, (u16, String)> {
    let get = |name: &str| query.get(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let need = |name: &str, what: &str| get(name).ok_or_else(|| (400, format!("?{name}=<{what}> is needed")));
    let ws = || -> Result<String, Refusal> {
        let ws = need("ws", "workspace id")?;
        if fake.workspace_list().iter().any(|w| w["id"] == ws.as_str()) { Ok(ws) } else { Err((404, format!("There is no workspace {ws}."))) }
    };
    let role = || -> Result<String, Refusal> {
        let role = need("role", "owner, admin, member or viewer")?;
        if ROLES.contains(&role.as_str()) { Ok(role) } else { Err((400, format!("\"{role}\" isn't a role: owner, admin, member or viewer."))) }
    };
    let account = |name: &str| -> Result<Value, Refusal> {
        let email = need(name, "email")?;
        let a = fake.account_with_email(&email);
        Ok(json!({ "id": a.id, "email": a.email }))
    };
    let id = |v: &Value| v["id"].as_str().unwrap_or_default().to_string();
    match (method, path) {
        ("GET", "/") => Ok(json!({
            "url": fake.url(),
            "entitlementKey": fake.entitlement_key_b64(),
            "reverb": reverb(fake),
            "accounts": accounts(fake),
            "workspaces": fake.workspace_list(),
        })),
        ("GET", "/accounts") => Ok(accounts(fake)),
        ("GET", "/calls") => Ok(Value::Array(fake.calls().into_iter().map(|c| json!({ "method": c.method, "path": c.path, "status": c.status })).collect())),
        ("POST", "/account") => account("email"),
        ("POST", "/sign-in-as") => {
            let a = account("email")?;
            fake.sign_in_as(&id(&a));
            Ok(a)
        }
        ("POST", "/fail") => {
            let method = need("method", "GET, POST, PUT, PATCH or DELETE")?;
            let path = need("path", "the call's path, such as /workspaces/<id>/changes")?;
            let status = need("status", "an HTTP status")?.parse::<u16>().map_err(|_| (400, "?status= is a number, such as 403".to_string()))?;
            let code = get("code").unwrap_or_default();
            let message = get("message").unwrap_or_else(|| "The fake Hersir Cloud refused this once (HT-160's /fail).".into());
            let mut f = Failure::new(&method, &path, status, &code, &message);
            if let Some(s) = get("retry_after") {
                f = f.retry_after(s.parse().map_err(|_| (400, "?retry_after= is a number of seconds".to_string()))?);
            }
            let only = match get("email") {
                Some(_) => {
                    let a = account("email")?;
                    f = f.for_account(&id(&a));
                    Some(a)
                }
                None => None,
            };
            fake.fail_next(f);
            Ok(json!({ "method": method.to_ascii_uppercase(), "path": path, "status": status, "code": code, "message": message, "account": only }))
        }
        ("GET", "/teams/workspaces") => Ok(Value::Array(fake.workspace_list())),
        ("GET", "/teams/members") => Ok(Value::Array(fake.workspace_members(&ws()?))),
        ("GET", "/teams/projects") => Ok(Value::Array(fake.workspace_projects(&ws()?).into_iter()
            .map(|(project_id, key, stopped)| json!({ "project_id": project_id, "key": key, "stopped": stopped })).collect())),
        ("GET", "/teams/rows") => Ok(json!(fake.workspace_rows(&ws()?))),
        ("GET", "/teams/feed") => Ok(Value::Array(fake.workspace_changes(&ws()?))),
        ("GET", "/teams/claims") => Ok(Value::Array(fake.workspace_claims(&ws()?))),
        ("GET", "/teams/received") => Ok(Value::Array(fake.workspace_received(&ws()?).into_iter()
            .map(|(method, path, body)| json!({ "method": method, "path": path, "body": body })).collect())),
        ("POST", "/teams/workspace") => {
            let name = need("name", "workspace name")?;
            let owner = account("owner")?;
            let w = fake.add_workspace(&id(&owner), &name);
            if let Some(shown) = get("owner_name") {
                fake.set_member_name(&w.id, &id(&owner), &shown);
            }
            Ok(json!({ "id": w.id, "memberId": w.member_id, "accountId": id(&owner) }))
        }
        ("POST", "/teams/member") => {
            let (ws, role) = (ws()?, role()?);
            let a = account("email")?;
            let member_id = fake.join(&ws, &id(&a), &role, get("name").as_deref());
            Ok(json!({ "memberId": member_id, "accountId": id(&a) }))
        }
        ("POST", "/teams/role") => {
            let (ws, role) = (ws()?, role()?);
            let a = account("email")?;
            fake.set_role(&ws, &id(&a), &role);
            Ok(json!({ "accountId": id(&a), "role": role }))
        }
        ("POST", "/teams/name") => {
            let (ws, name) = (ws()?, need("name", "the member's name")?);
            let a = account("email")?;
            fake.set_member_name(&ws, &id(&a), &name);
            Ok(json!({ "accountId": id(&a), "name": name }))
        }
        ("POST", "/teams/remove") => {
            let ws = ws()?;
            let a = account("email")?;
            fake.remove_member(&ws, &id(&a));
            Ok(json!({ "accountId": id(&a), "removed": true }))
        }
        ("POST", "/teams/take") => {
            let (ws, task) = (ws()?, need("task", "card id")?);
            let a = account("email")?;
            let device = get("device").unwrap_or_else(|| "Laptop".into());
            fake.take_as(&ws, &id(&a), &device, &task);
            Ok(fake.claim_of(&ws, &task).unwrap_or(Value::Null))
        }
        ("POST", "/teams/lapse") => {
            let (ws, task) = (ws()?, need("task", "card id")?);
            fake.lapse_claim(&ws, &task);
            Ok(fake.claim_of(&ws, &task).unwrap_or(Value::Null))
        }
        ("POST", "/teams/touch") => {
            let (ws, tbl, row) = (ws()?, need("tbl", "table")?, need("row", "row id")?);
            fake.touch_row(&ws, &tbl, &row);
            Ok(fake.workspace_row(&ws, &tbl, &row).unwrap_or(Value::Null))
        }
        ("POST", "/teams/forget") => {
            let ws = ws()?;
            let newest = fake.workspace_changes(&ws).iter().filter_map(|c| c["seq"].as_i64()).max().unwrap_or(0);
            let seq = match get("seq") {
                Some(s) => s.parse::<i64>().map_err(|_| (400, "?seq= is a number".to_string()))?,
                None => newest,
            };
            fake.forget_changes(&ws, seq);
            Ok(json!({ "ws": ws, "forgotten": seq }))
        }
        (_, p) if GETS.contains(&p) => Err((405, format!("{p} takes GET."))),
        (_, p) if POSTS.contains(&p) => Err((405, format!("{p} takes POST."))),
        _ => Err((404, format!("No {path} here."))),
    }
}

/// The routes that take GET…
const GETS: [&str; 10] = ["/", "/accounts", "/calls", "/teams/workspaces", "/teams/members", "/teams/projects", "/teams/rows", "/teams/feed",
    "/teams/claims", "/teams/received"];
/// …and those that take POST.
const POSTS: [&str; 12] = ["/account", "/sign-in-as", "/fail", "/teams/workspace", "/teams/member", "/teams/role", "/teams/name",
    "/teams/remove", "/teams/take", "/teams/lapse", "/teams/touch", "/teams/forget"];

/// Reverb's address on the fake: the Pusher protocol's socket at `/app/<key>`, on the fake's own port.
pub fn reverb(fake: &FakeCloud) -> String {
    format!("{}/app/{}", fake.url().replacen("http://", "ws://", 1), crate::pusher::APP_KEY)
}

/// Every account with its computers.
fn accounts(fake: &FakeCloud) -> Value {
    Value::Array(fake.accounts().into_iter().map(|a| {
        let devices: Vec<Value> = fake.devices(&a.id).into_iter().map(|d| json!({
            "id": d.id, "name": d.name, "platform": d.platform, "kind": d.kind, "revoked": d.revoked_at.is_some(),
        })).collect();
        json!({ "id": a.id, "email": a.email, "devices": devices })
    }).collect())
}
