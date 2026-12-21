// HT-137 QA: phase 1's Teams calls for app.hersir.dev against the fake Hersir Cloud (`fake_workspaces.rs`), word for word
// as the card's contract with HC-a and HC-b has them: making and renaming a workspace, roles and remove with the
// authenticator's code (`403 code_required`), a viewer refused with `403 role` and its sentence, leave without a code,
// invites accepted once, the audit log as a hash chain whose head is signed with Ed25519 (and a changed event that no
// longer leads to it), the CSV export with the code, and billing's checkout and portal for a workspace's owner only.
use std::time::Duration;

use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use gizai_cloud_client::Api;
use gizai_cloud_client::fake::{AUDIT_TEST_SEED, WEB_CODE};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::common::{self, Cloud};

/// A raw caller of the API with one device's token, as app.hersir.dev calls it: (status, body as text).
struct Caller {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl Caller {
    fn new(server: &str, token: &str) -> Caller {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .max_redirects(0)
            .proxy(None)
            .build()
            .into();
        Caller { base: format!("{server}/api/v1"), token: token.to_string(), agent }
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
        let url = format!("{}{path}", self.base);
        let bearer = format!("Bearer {}", self.token);
        let r = match (method, body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &bearer).call(),
            ("POST", b) => self.agent.post(&url).header("Authorization", &bearer).send_json(b.unwrap_or(json!({}))),
            ("PATCH", b) => self.agent.patch(&url).header("Authorization", &bearer).send_json(b.unwrap_or(json!({}))),
            ("DELETE", Some(b)) => self.agent.delete(&url).header("Authorization", &bearer).force_send_body().send_json(b),
            ("DELETE", None) => self.agent.delete(&url).header("Authorization", &bearer).call(),
            (m, _) => panic!("no {m} here"),
        };
        let mut r = r.expect("the fake answers");
        let status = r.status().as_u16();
        (status, r.body_mut().read_to_string().unwrap_or_default())
    }

    fn json(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let (s, t) = self.call(method, path, body);
        (s, if t.trim().is_empty() { Value::Null } else { serde_json::from_str(&t).unwrap_or(Value::String(t)) })
    }
}

/// The first account's computer as a caller.
fn owner(c: &Cloud) -> Caller {
    Caller::new(c.fake.url(), &c.registered.device_token)
}

/// Another account (`email`), with a computer of its own: (its account id, its caller).
fn someone(c: &Cloud, email: &str) -> (String, Caller) {
    let account = c.fake.account_with_email(email);
    let id = common::device_id();
    let r = Api::register(c.fake.url(), &c.fake.browser_token(&account.id), &common::new_device(&id, "Ana's PC")).unwrap();
    (account.id, Caller::new(c.fake.url(), &r.device_token))
}

fn refusal(v: &Value) -> (&str, &str) {
    (v["error"].as_str().unwrap_or_default(), v["message"].as_str().unwrap_or_default())
}

fn member_id_of(c: &Caller, ws: &str, email: &str) -> String {
    let (s, list) = c.json("GET", &format!("/workspaces/{ws}/members"), None);
    assert_eq!(s, 200, "{list}");
    list.as_array().unwrap().iter().find(|m| m["email"].as_str().is_some_and(|e| e.eq_ignore_ascii_case(email)))
        .and_then(|m| m["member_id"].as_str()).unwrap_or_default().to_string()
}

/// Canonical JSON written here on its own (keys sorted, no spaces), to check the fake's and the browser's chain.
fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            format!("{{{}}}", keys.iter().map(|k| format!("{}:{}", Value::String((*k).clone()), canonical(&m[k.as_str()]))).collect::<Vec<_>>().join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// An event's hash from the one before (research 3.5): SHA-256 hex of `prev` + canonical({ seq, at, member, device, kind,
/// target_type, target_id, details }); `ip` and `hash` aren't part of it.
fn event_hash(prev: &str, e: &Value) -> String {
    let part = json!({
        "seq": e["seq"], "at": e["at"], "member": e["member"], "device": e["device"], "kind": e["kind"],
        "target_type": e["target_type"], "target_id": e["target_id"], "details": e["details"],
    });
    let mut h = Sha256::new();
    h.update(prev.as_bytes());
    h.update(canonical(&part).as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Recomputes the chain of `events` (any order) from 64 zeros: the seq whose own hash doesn't hold, if one, and the hash of
/// the last event.
fn check_chain(events: &[Value]) -> (Option<i64>, String) {
    let mut sorted = events.to_vec();
    sorted.sort_by_key(|e| e["seq"].as_i64().unwrap());
    let mut prev = "0".repeat(64);
    let mut broken = None;
    for e in &sorted {
        let h = event_hash(&prev, e);
        if broken.is_none() && e["hash"].as_str() != Some(h.as_str()) {
            broken = e["seq"].as_i64();
        }
        prev = h;
    }
    (broken, prev)
}

fn unb64(s: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(s).or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s)).expect("base64")
}

/// Whether `head` of workspace `ws` is signed with `key` (canonical JSON of { workspace, day, seq, hash }).
fn head_signed(ws: &str, head: &Value, key: &[u8]) -> bool {
    let key = VerifyingKey::from_bytes(key.try_into().expect("32 bytes")).expect("a public key");
    let sig = Signature::from_slice(&unb64(head["sig"].as_str().unwrap())).expect("64 bytes");
    let msg = canonical(&json!({ "workspace": ws, "day": head["day"], "seq": head["seq"], "hash": head["hash"] }));
    key.verify(msg.as_bytes(), &sig).is_ok()
}

#[test]
fn an_account_makes_a_workspace_it_owns_renames_it_and_lists_it() {
    let c = common::cloud();
    let me = owner(&c);
    let (s, w) = me.json("POST", "/workspaces", Some(json!({ "name": "Yotech" })));
    assert_eq!(s, 201, "{w}");
    assert_eq!((w["name"].as_str(), w["role"].as_str(), w["status"].as_str(), w["seats"].as_i64()), (Some("Yotech"), Some("owner"), Some("none"), Some(0)));
    let id = w["id"].as_str().unwrap().to_string();
    assert!(w["member_id"].as_str().is_some_and(|m| !m.is_empty()));
    // GET /workspaces → [{ id, name, role, member_id, seats, status }]
    let (_, list) = me.json("GET", "/workspaces", None);
    let mine = list.as_array().unwrap().iter().find(|x| x["id"] == id.as_str()).expect("listed").clone();
    let mut keys: Vec<&String> = mine.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["id", "member_id", "name", "role", "seats", "status"]);
    // no name: refused
    let (s, _) = me.json("POST", "/workspaces", Some(json!({ "name": "  " })));
    assert_eq!(s, 422);
    // PATCH { name }
    let (s, r) = me.json("PATCH", &format!("/workspaces/{id}"), Some(json!({ "name": "Yotech BV" })));
    assert_eq!(s, 200, "{r}");
    assert_eq!(r["name"], "Yotech BV");
    // someone else isn't a member: 403 not_member
    let (_, ana) = someone(&c, "ana@example.com");
    let (s, r) = ana.json("GET", &format!("/workspaces/{id}/members"), None);
    assert_eq!((s, refusal(&r).0), (403, "not_member"), "{r}");
    // the audit log has what happened, in order
    let kinds: Vec<String> = c.fake.workspace_audit(&id).iter().map(|e| e["kind"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["workspace.created", "workspace.renamed"]);
}

#[test]
fn a_viewer_is_refused_every_admin_call_with_the_servers_sentence() {
    let c = common::cloud();
    let w = c.fake.add_workspace_with(&c.account_id(), "Yotech", "active", 5);
    let (ana_id, ana) = someone(&c, "ana@example.com");
    c.fake.join(&w.id, &ana_id, "viewer", Some("Ana Jansen"));
    let ws = format!("/workspaces/{}", w.id);
    let role_sentence = ("role", "Your role in Yotech can't do this.");
    // a viewer reads the members
    let (s, list) = ana.json("GET", &format!("{ws}/members"), None);
    assert_eq!(s, 200, "{list}");
    assert_eq!(list.as_array().unwrap().len(), 2);
    let owner_member = w.member_id.clone();
    for (method, path, body) in [
        ("PATCH", ws.clone(), json!({ "name": "Mine now" })),
        ("PATCH", format!("{ws}/members/{owner_member}"), json!({ "role": "viewer", "code": WEB_CODE })),
        ("DELETE", format!("{ws}/members/{owner_member}"), json!({ "code": WEB_CODE })),
        ("POST", format!("{ws}/invites"), json!({ "email": "bob@example.com", "role": "member" })),
        ("GET", format!("{ws}/invites"), Value::Null),
        ("GET", format!("{ws}/audit?limit=100"), Value::Null),
        ("GET", format!("{ws}/audit/heads"), Value::Null),
        ("POST", format!("{ws}/audit/export"), json!({ "from": "2026-01-01", "to": "2026-12-31", "code": WEB_CODE })),
        ("DELETE", ws.clone(), json!({ "code": WEB_CODE })),
    ] {
        let body = (!body.is_null()).then_some(body);
        let (s, r) = ana.json(method, &path, body);
        assert_eq!((s, refusal(&r)), (403, role_sentence), "{method} {path}: {r}");
    }
    // a viewer's billing for the workspace: refused too
    let (s, r) = ana.json("POST", "/billing/checkout", Some(json!({ "workspace_id": w.id, "seats": 3, "interval": "year" })));
    assert_eq!((s, refusal(&r).0), (403, "role"), "{r}");
    // nothing changed
    assert_eq!(c.fake.workspace_audit(&w.id).iter().filter(|e| e["kind"] == "member.role_changed").count(), 0);
}

#[test]
fn a_role_change_remove_export_and_delete_need_the_code_and_a_wrong_one_is_refused_with_its_sentence() {
    let c = common::cloud();
    let me = owner(&c);
    let w = c.fake.add_workspace_with(&c.account_id(), "Yotech", "active", 5);
    let (ana_id, _) = someone(&c, "ana@example.com");
    let ana_member = c.fake.join(&w.id, &ana_id, "member", Some("Ana Jansen"));
    let ws = format!("/workspaces/{}", w.id);
    let missing = ("code_required", "Type your authenticator's code to do this.");
    let wrong = ("code_required", "That code didn't work. Codes change every 30 seconds: type the one it shows now.");

    // a role: no code, a wrong code, the right one
    let path = format!("{ws}/members/{ana_member}");
    let (s, r) = me.json("PATCH", &path, Some(json!({ "role": "admin" })));
    assert_eq!((s, refusal(&r)), (403, missing), "{r}");
    let (s, r) = me.json("PATCH", &path, Some(json!({ "role": "admin", "code": "000000" })));
    assert_eq!((s, refusal(&r)), (403, wrong), "{r}");
    assert_eq!(member_id_of(&me, &w.id, "ana@example.com"), ana_member);
    let (_, list) = me.json("GET", &format!("{ws}/members"), None);
    assert!(list.as_array().unwrap().iter().any(|m| m["member_id"] == ana_member.as_str() && m["role"] == "member"), "unchanged after a wrong code");
    let (s, r) = me.json("PATCH", &path, Some(json!({ "role": "admin", "code": WEB_CODE })));
    assert_eq!(s, 200, "{r}");
    assert_eq!(r["role"], "admin");

    // the export: a wrong code, then CSV with the right one
    let (s, r) = me.json("POST", &format!("{ws}/audit/export"), Some(json!({ "from": "2020-01-01", "to": "2099-12-31", "code": "111111" })));
    assert_eq!((s, refusal(&r)), (403, wrong), "{r}");
    let (s, csv) = me.call("POST", &format!("{ws}/audit/export"), Some(json!({ "from": "2020-01-01", "to": "2099-12-31", "code": WEB_CODE })));
    assert_eq!(s, 200, "{csv}");
    assert!(csv.starts_with("seq,at,member,device,kind,target_type,target_id,details,ip\r\n"), "{csv}");
    assert!(csv.contains("member.role_changed"), "{csv}");

    // remove: a wrong code, then the right one; Ana hears member.removed and is gone from the list
    let (s, r) = me.json("DELETE", &path, Some(json!({ "code": "999999" })));
    assert_eq!((s, refusal(&r)), (403, wrong), "{r}");
    let (s, r) = me.json("DELETE", &path, Some(json!({ "code": WEB_CODE })));
    assert_eq!(s, 204, "{r}");
    assert_eq!(member_id_of(&me, &w.id, "ana@example.com"), "");

    // delete the workspace: owner, with the code
    let (s, r) = me.json("DELETE", &ws, Some(json!({ "code": "123" })));
    assert_eq!((s, refusal(&r)), (403, wrong), "{r}");
    let (s, _) = me.json("DELETE", &ws, Some(json!({ "code": WEB_CODE })));
    assert_eq!(s, 204);
    let (_, list) = me.json("GET", "/workspaces", None);
    assert!(list.as_array().unwrap().iter().all(|x| x["id"] != w.id.as_str()));
}

#[test]
fn a_member_leaves_without_a_code_and_the_only_owner_cant() {
    let c = common::cloud();
    let me = owner(&c);
    let w = c.fake.add_workspace_with(&c.account_id(), "Yotech", "active", 5);
    let (ana_id, ana) = someone(&c, "ana@example.com");
    let ana_member = c.fake.join(&w.id, &ana_id, "member", None);
    let ws = format!("/workspaces/{}", w.id);
    // the only owner: 409 last_owner
    let (s, r) = me.json("DELETE", &format!("{ws}/members/{}", w.member_id), Some(json!({})));
    assert_eq!((s, refusal(&r).0), (409, "last_owner"), "{r}");
    // Ana leaves: her own member id, no code
    let (s, r) = ana.json("DELETE", &format!("{ws}/members/{ana_member}"), Some(json!({})));
    assert_eq!(s, 204, "{r}");
    let (_, list) = ana.json("GET", "/workspaces", None);
    assert!(list.as_array().unwrap().is_empty(), "{list}");
    assert!(c.fake.workspace_audit(&w.id).iter().any(|e| e["kind"] == "member.left"));
}

#[test]
fn an_invite_is_accepted_once_then_opens_the_workspace_and_a_used_withdrawn_expired_or_others_one_is_refused() {
    let c = common::cloud();
    let me = owner(&c);
    let w = c.fake.add_workspace_with(&c.account_id(), "Yotech", "active", 5);
    let ws = format!("/workspaces/{}", w.id);
    // POST …/invites { email, role } → { id, email, role, expires_at }
    let (s, i) = me.json("POST", &format!("{ws}/invites"), Some(json!({ "email": "ana@example.com", "role": "member" })));
    assert_eq!(s, 201, "{i}");
    assert_eq!((i["email"].as_str(), i["role"].as_str()), (Some("ana@example.com"), Some("member")));
    assert!(i["expires_at"].as_i64().is_some() && i["id"].as_str().is_some());
    let (_, waiting) = me.json("GET", &format!("{ws}/invites"), None);
    assert_eq!(waiting.as_array().unwrap().len(), 1);
    let invite = c.fake.workspace_invites(&w.id).into_iter().find(|x| x["email"] == "ana@example.com").unwrap();
    let token = invite["token"].as_str().unwrap().to_string();
    assert_eq!(invite["link"].as_str().unwrap(), format!("/invite#t={token}"));

    // someone signed in as another address: refused, and the invite still waits
    let (_, bob) = someone(&c, "bob@example.com");
    let (s, r) = bob.json("POST", "/invites/accept", Some(json!({ "token": token })));
    assert_eq!((s, refusal(&r).0), (403, "invite_account"), "{r}");
    // Ana accepts: the workspace, with her role
    let (_, ana) = someone(&c, "ana@example.com");
    let (s, joined) = ana.json("POST", "/invites/accept", Some(json!({ "token": token })));
    assert_eq!(s, 200, "{joined}");
    assert_eq!((joined["id"].as_str(), joined["role"].as_str(), joined["name"].as_str()), (Some(w.id.as_str()), Some("member"), Some("Yotech")));
    // once: the link again opens the workspace for her, and joins nobody twice
    let (s, again) = ana.json("POST", "/invites/accept", Some(json!({ "token": token })));
    assert_eq!((s, again["id"].as_str()), (200, Some(w.id.as_str())), "{again}");
    let (_, members) = me.json("GET", &format!("{ws}/members"), None);
    assert_eq!(members.as_array().unwrap().iter().filter(|m| m["email"] == "ana@example.com").count(), 1);
    assert_eq!(c.fake.workspace_audit(&w.id).iter().filter(|e| e["kind"] == "invite.accepted").count(), 1);
    // and it is used for anyone else
    let (s, r) = bob.json("POST", "/invites/accept", Some(json!({ "token": token })));
    assert_eq!((s, refusal(&r).0), (410, "invite_used"), "{r}");
    let (_, waiting) = me.json("GET", &format!("{ws}/invites"), None);
    assert!(waiting.as_array().unwrap().is_empty(), "{waiting}");

    // a withdrawn invite, and one that ran out
    let (_, i2) = me.json("POST", &format!("{ws}/invites"), Some(json!({ "email": "bob@example.com", "role": "viewer" })));
    let (s, _) = me.json("DELETE", &format!("{ws}/invites/{}", i2["id"].as_str().unwrap()), None);
    assert_eq!(s, 204);
    let t2 = c.fake.workspace_invites(&w.id).into_iter().find(|x| x["id"] == i2["id"]).unwrap()["token"].as_str().unwrap().to_string();
    let (s, r) = bob.json("POST", "/invites/accept", Some(json!({ "token": t2 })));
    assert_eq!((s, refusal(&r).0), (410, "invite_used"), "{r}");
    let (id3, t3) = c.fake.invite(&w.id, "bob@example.com", "viewer").unwrap();
    c.fake.expire_invite(&id3);
    let (s, r) = bob.json("POST", "/invites/accept", Some(json!({ "token": t3 })));
    assert_eq!((s, refusal(&r).0), (410, "invite_expired"), "{r}");
    // a token nobody made
    let (s, r) = bob.json("POST", "/invites/accept", Some(json!({ "token": "nope" })));
    assert_eq!((s, refusal(&r).0), (410, "invite_used"), "{r}");
}

#[test]
fn the_audit_log_is_a_hash_chain_its_head_is_signed_and_a_changed_event_no_longer_leads_to_it() {
    let c = common::cloud();
    let me = owner(&c);
    let w = c.fake.add_workspace_with(&c.account_id(), "Yotech", "active", 5);
    let ws = format!("/workspaces/{}", w.id);
    for email in ["ana@example.com", "bob@example.com", "cem@example.com"] {
        let (s, _) = me.json("POST", &format!("{ws}/invites"), Some(json!({ "email": email, "role": "viewer" })));
        assert_eq!(s, 201);
    }
    let (s, page) = me.json("GET", &format!("{ws}/audit?limit=100"), None);
    assert_eq!(s, 200, "{page}");
    let events = page["events"].as_array().unwrap().clone();
    assert!(events.len() >= 4, "{page}");
    // newest first, each with the contract's keys
    let seqs: Vec<i64> = events.iter().map(|e| e["seq"].as_i64().unwrap()).collect();
    assert!(seqs.windows(2).all(|p| p[0] > p[1]), "{seqs:?}");
    for e in &events {
        for k in ["seq", "at", "member", "device", "kind", "target_type", "target_id", "details", "hash"] {
            assert!(e.get(k).is_some(), "{k} in {e}");
        }
    }
    // the chain holds, and leads to the head; the head is signed with the audit key the fake names
    let (broken, last) = check_chain(&events);
    assert_eq!(broken, None);
    let head = page["head"].clone();
    assert_eq!(head["seq"].as_i64(), Some(seqs[0]));
    assert_eq!(head["hash"].as_str(), Some(last.as_str()));
    let key = unb64(head["key"].as_str().expect("the head comes with its public key"));
    assert_eq!(key, ed25519_dalek::SigningKey::from_bytes(&AUDIT_TEST_SEED).verifying_key().to_bytes());
    assert_eq!(head["key"].as_str().unwrap(), c.fake.audit_key_b64());
    assert!(head_signed(&w.id, &head, &key));
    // a head isn't valid for another workspace, nor with another hash
    assert!(!head_signed("another", &head, &key));
    let mut forged = head.clone();
    forged["hash"] = Value::String("0".repeat(64));
    assert!(!head_signed(&w.id, &forged, &key));
    // GET …/audit/heads: the signed head of the end
    let (s, heads) = me.json("GET", &format!("{ws}/audit/heads?since=2000-01-01"), None);
    assert_eq!(s, 200);
    assert!(heads.as_array().unwrap().iter().any(|h| h["hash"] == head["hash"] && head_signed(&w.id, h, &key)), "{heads}");
    // paging: before=<seq>
    let (_, older) = me.json("GET", &format!("{ws}/audit?before={}&limit=100", seqs[0]), None);
    assert!(older["events"].as_array().unwrap().iter().all(|e| e["seq"].as_i64().unwrap() < seqs[0]));

    // Hersir Cloud rewrites event 2: its hash no longer holds, and the chain no longer leads to the signed head
    c.fake.tamper_audit_event(&w.id, 2);
    let (_, page) = me.json("GET", &format!("{ws}/audit?limit=100"), None);
    let events = page["events"].as_array().unwrap().clone();
    let (broken, last) = check_chain(&events);
    assert_eq!(broken, Some(2));
    assert_ne!(last, head["hash"].as_str().unwrap());
}

#[test]
fn billing_checkout_and_portal_give_stripes_page_for_the_account_and_for_a_workspaces_owner_only() {
    let c = common::cloud();
    let me = owner(&c);
    let w = c.fake.add_workspace_with(&c.account_id(), "Yotech", "none", 0);
    // the account's own plan
    let (s, r) = me.json("POST", "/billing/checkout", Some(json!({ "interval": "year" })));
    assert_eq!(s, 200, "{r}");
    assert!(r["url"].as_str().is_some_and(|u| u.starts_with("http")), "{r}");
    let (s, r) = me.json("POST", "/billing/portal", Some(json!({})));
    assert_eq!(s, 200, "{r}");
    assert!(r["url"].as_str().is_some_and(|u| u.starts_with("http")), "{r}");
    // a workspace's seats: its owner
    let (s, r) = me.json("POST", "/billing/checkout", Some(json!({ "workspace_id": w.id, "seats": 3, "interval": "year" })));
    assert_eq!(s, 200, "{r}");
    assert!(r["url"].as_str().is_some_and(|u| u.starts_with("http")), "{r}");
    // an admin isn't its owner: 403 role; someone outside: 403 not_member
    let (ana_id, ana) = someone(&c, "ana@example.com");
    c.fake.join(&w.id, &ana_id, "admin", None);
    let (s, r) = ana.json("POST", "/billing/checkout", Some(json!({ "workspace_id": w.id, "seats": 3, "interval": "year" })));
    assert_eq!((s, refusal(&r)), (403, ("role", "Your role in Yotech can't do this.")), "{r}");
    let (s, r) = ana.json("POST", "/billing/portal", Some(json!({ "workspace_id": w.id })));
    assert_eq!((s, refusal(&r).0), (403, "role"), "{r}");
    let (_, bob) = someone(&c, "bob@example.com");
    let (s, r) = bob.json("POST", "/billing/portal", Some(json!({ "workspace_id": w.id })));
    assert_eq!((s, refusal(&r).0), (403, "not_member"), "{r}");
}
