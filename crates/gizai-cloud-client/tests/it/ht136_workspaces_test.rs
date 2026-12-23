// HT-136 QA: the Teams calls of HC-c's contract (`workspaces.rs`) against the fake Hersir Cloud (`fake_workspaces.rs`):
// `GET /workspaces`, a share and `409 exists`, a row off the sharing schema, `POST` and `GET /changes` with their answers,
// and the contract's errors: `403 role` with its sentence, `403 not_member`, `409 deleted`, `410 too_old`, `426
// update_hersir`, `looks_secret`, and phase 3's rule (HT-139, HC-d) that every member's computer writes.
use std::collections::BTreeMap;

use gizai_cloud_client::Api;
use gizai_cloud_client::workspaces::{self as ws, ChangeOut, ChangesIn, NewSharedProject};
use gizai_core::sharing::SharingSchema;
use serde_json::{Value, json};

use crate::common::{self, Cloud};

fn version() -> u32 {
    SharingSchema::load().unwrap().version
}

/// A second computer: on the same account, or on another one.
fn computer(c: &Cloud, account_id: &str) -> (Api, String) {
    let id = common::device_id();
    let r = Api::register(c.fake.url(), &c.fake.browser_token(account_id), &common::new_device(&id, "Ana's PC")).unwrap();
    (Api::new(c.fake.url(), &r.device_token).unwrap(), id)
}

fn project(id: &str, key: &str) -> NewSharedProject {
    let mut rows = BTreeMap::new();
    rows.insert("projects".to_string(), vec![json!({ "id": id, "name": "Kade portal", "key": key })]);
    rows.insert("tasks".to_string(), vec![json!({ "id": "t1", "project_id": id, "identifier": format!("{key}-1"), "title": "Sign-in page" })]);
    NewSharedProject { project_id: id.into(), key: key.into(), sharing_version: version(), rows }
}

/// A change's id, which Hersir Cloud takes only as a UUID (HT-186).
fn cid(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn change(id: &str, tbl: &str, row_id: &str, op: &str, cols: Value) -> ChangeOut {
    ChangeOut { id: id.into(), tbl: tbl.into(), row_id: row_id.into(), op: op.into(), cols: if cols.is_null() { None } else { Some(cols) }, base_version: None }
}

fn send(api: &Api, device: &str, w: &str, changes: Vec<ChangeOut>) -> gizai_cloud_client::Result<ws::ChangesAnswer> {
    api.send_changes(w, &ChangesIn { device_id: device.into(), sharing_version: version(), changes })
}

#[test]
fn the_account_lists_its_workspaces_with_its_role_and_member_id_and_shares_a_project_once() {
    let c = common::cloud();
    let w = c.fake.add_workspace(&c.account_id(), "Yotech");
    let list = c.api.workspaces().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].id.as_str(), list[0].name.as_str(), list[0].role.as_str(), list[0].member_id.as_str(), list[0].status.as_str()),
               (w.id.as_str(), "Yotech", "owner", w.member_id.as_str(), "active"));
    // another account isn't a member: none listed, and 403 not_member
    let other = c.fake.add_account("ana@example.com");
    let (theirs, _) = computer(&c, &other.id);
    assert!(theirs.workspaces().unwrap().is_empty());
    let e = theirs.share_project(&w.id, &project("p2", "OTH")).unwrap_err();
    assert!(ws::is(&e, "not_member") && e.status() == Some(403), "{e:?}");

    c.api.open_workspace(&w.id, &c.device_id).unwrap();
    let seq = c.api.share_project(&w.id, &project("p1", "KADE")).unwrap();
    assert!(seq > 0);
    assert_eq!(c.api.project_rows(&w.id, "p1").unwrap().rows["tasks"][0]["title"], "Sign-in page");
    // the key taken in the workspace: 409 exists
    let e = c.api.share_project(&w.id, &project("p9", "kade")).unwrap_err();
    assert!(ws::is(&e, "exists") && e.status() == Some(409), "{e:?}");
    // a row with a field off the sharing schema isn't taken
    let mut bad = project("p3", "BAD");
    bad.rows.insert("tasks".into(), vec![json!({ "id": "t3", "project_id": "p3", "title": "x", "worktree_setup": "npm ci" })]);
    let e = c.api.share_project(&w.id, &bad).unwrap_err();
    assert_eq!(e.status(), Some(422), "{e:?}");
    assert!(c.fake.workspace_projects(&w.id).iter().all(|p| p.0 != "p3"));
}

#[test]
fn changes_are_accepted_in_order_or_refused_with_the_contracts_errors() {
    let c = common::cloud();
    let w = c.fake.add_workspace(&c.account_id(), "Yotech");
    c.api.open_workspace(&w.id, &c.device_id).unwrap();
    c.api.share_project(&w.id, &project("p1", "KADE")).unwrap();

    let a = send(&c.api, &c.device_id, &w.id, vec![
        change(&cid(1), "tasks", "t2", "insert", json!({ "project_id": "p1", "identifier": "KADE-2", "title": "Profile" })),
        change(&cid(2), "tasks", "t1", "update", json!({ "title": "Sign-in page, round 2" })),
        change(&cid(3), "comments", "k1", "insert", json!({ "task_id": "t1", "body_md": concat!("sk-ant", "-api03-Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2Io4") })),
        change(&cid(4), "tasks", "t1", "update", json!({ "worktree_setup": "npm ci" })),
    ]).unwrap();
    assert_eq!(a.accepted.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), [cid(1), cid(2)]);
    assert!(a.accepted[0].seq < a.accepted[1].seq, "in order");
    let why: BTreeMap<_, _> = a.refused.iter().map(|r| (r.id.clone(), r.error.as_str())).collect();
    assert_eq!(why, BTreeMap::from([(cid(3), "looks_secret"), (cid(4), "invalid")]));
    // the same change again gets its first answer
    let again = send(&c.api, &c.device_id, &w.id, vec![change(&cid(1), "tasks", "t2", "insert", json!({ "project_id": "p1", "title": "Profile" }))]).unwrap();
    assert_eq!(again.accepted[0].seq, a.accepted[0].seq);

    // the feed, and 410 too_old once it forgot
    let feed = c.api.changes(&w.id, 0, 500).unwrap();
    // the share itself is in it too, as `shared_projects` (HT-186)
    assert_eq!((feed.changes[0].tbl.as_str(), feed.changes[0].row_id.as_str(), feed.changes[0].op.as_str()), ("shared_projects", "p1", "insert"));
    assert_eq!(feed.changes[1..].iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), [cid(1), cid(2)]);
    assert_eq!(feed.last_seq, a.accepted[1].seq);
    c.fake.forget_changes(&w.id, a.accepted[1].seq);
    let e = c.api.changes(&w.id, 0, 500).unwrap_err();
    assert!(ws::is(&e, "too_old") && e.status() == Some(410), "{e:?}");
    assert!(c.api.changes(&w.id, a.accepted[1].seq, 500).is_ok());

    // deleted, then changed: 409 deleted
    send(&c.api, &c.device_id, &w.id, vec![change(&cid(5), "tasks", "t2", "delete", Value::Null)]).unwrap();
    let a = send(&c.api, &c.device_id, &w.id, vec![change(&cid(6), "tasks", "t2", "update", json!({ "title": "x" }))]).unwrap();
    assert_eq!(a.refused[0].error, "deleted");

    // HT-139 (HC-d, phase 3): every member's computer writes, another computer of the same account too
    let (laptop, laptop_id) = computer(&c, &c.account_id());
    let a = send(&laptop, &laptop_id, &w.id, vec![change(&cid(7), "tasks", "t1", "update", json!({ "title": "from the laptop" }))]).unwrap();
    assert_eq!((a.accepted.len(), a.refused.len()), (1, 0), "{:?}", a.refused);

    // a viewer: 403 role, with the contract's sentence
    c.fake.set_role(&w.id, &c.account_id(), "viewer");
    let e = send(&c.api, &c.device_id, &w.id, vec![change(&cid(8), "tasks", "t1", "update", json!({ "title": "y" }))]).unwrap_err();
    assert!(ws::is(&e, "role") && e.status() == Some(403), "{e:?}");
    assert!(e.to_string().contains("You can only view Yotech's projects now."), "{e}");
    c.fake.set_role(&w.id, &c.account_id(), "owner");

    // an older sharing version than Hersir Cloud takes: 426 update_hersir
    c.fake.set_sharing_versions(version() + 1, version() + 1);
    let e = send(&c.api, &c.device_id, &w.id, vec![change(&cid(9), "tasks", "t1", "update", json!({ "title": "z" }))]).unwrap_err();
    assert!(ws::is(&e, "update_hersir") && e.status() == Some(426), "{e:?}");

    // removed from the workspace: 403 not_member
    c.fake.remove_member(&w.id, &c.account_id());
    let e = c.api.changes(&w.id, 0, 500).unwrap_err();
    assert!(ws::is(&e, "not_member"), "{e:?}");
    assert!(c.api.workspaces().unwrap().is_empty());
}
