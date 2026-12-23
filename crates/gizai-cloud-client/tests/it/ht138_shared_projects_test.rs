// HT-138 QA: what app.hersir.dev's read-only board reads from the fake Hersir Cloud (`fake_workspaces.rs`), as the web app
// calls it: `GET /workspaces/{ws}/projects` (the projects shared there now, `[{ project_id, key, shared_by }]`; HC-c's
// contract doesn't name it yet), `GET …/projects/{project_id}/rows` and `GET …/changes?after=<seq>&limit=500` for every
// role, a viewer too; a stopped share leaves the list; an account that isn't a member gets `403 not_member`.
use std::collections::BTreeMap;
use std::time::Duration;

use gizai_cloud_client::Api;
use gizai_cloud_client::workspaces::{ChangeOut, ChangesIn, NewSharedProject};
use gizai_core::sharing::SharingSchema;
use serde_json::{Value, json};

use crate::common::{self, Cloud};

fn version() -> u32 {
    SharingSchema::load().unwrap().version
}

fn project(id: &str, key: &str) -> NewSharedProject {
    let mut rows = BTreeMap::new();
    rows.insert("projects".to_string(), vec![json!({ "id": id, "name": "Kade portal", "key": key })]);
    rows.insert("tasks".to_string(), vec![json!({ "id": format!("{id}-t1"), "project_id": id, "identifier": format!("{key}-1"), "title": "Sign-in page" })]);
    NewSharedProject { project_id: id.into(), key: key.into(), sharing_version: version(), rows }
}

/// A GET as the web app makes it, with a device's token: (status, body).
fn get(server: &str, token: &str, path: &str) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(10))).proxy(None).build().into();
    let mut r = agent.get(&format!("{server}/api/v1{path}")).header("Authorization", &format!("Bearer {token}")).call().expect("the fake answers");
    let status = r.status().as_u16();
    let text = r.body_mut().read_to_string().unwrap_or_default();
    (status, if text.trim().is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::String(text)) })
}

/// Another account's browser-side device: its token.
fn device_of(c: &Cloud, account_id: &str) -> String {
    let id = common::device_id();
    Api::register(c.fake.url(), &c.fake.browser_token(account_id), &common::new_device(&id, "Browser")).unwrap().device_token
}

#[test]
fn every_role_lists_the_shared_projects_and_reads_their_rows_and_feed_a_stopped_share_leaves_the_list() {
    let c = common::cloud();
    let w = c.fake.add_workspace(&c.account_id(), "Yotech");
    c.api.open_workspace(&w.id, &c.device_id).unwrap();

    // a viewer's web app
    let viewer = c.fake.add_account("vera@example.com");
    c.fake.add_member(&w.id, &viewer.id, "viewer");
    let token = device_of(&c, &viewer.id);

    // nothing shared yet: an empty list
    let (s, list) = get(c.fake.url(), &token, &format!("/workspaces/{}/projects", w.id));
    assert_eq!((s, list.clone()), (200, json!([])), "{list}");

    c.api.share_project(&w.id, &project("p1", "KADE")).unwrap();
    c.api.share_project(&w.id, &project("p2", "OPS")).unwrap();
    let (s, list) = get(c.fake.url(), &token, &format!("/workspaces/{}/projects", w.id));
    assert_eq!(s, 200, "{list}");
    let mut seen: Vec<(String, String, String)> = list.as_array().unwrap().iter()
        .map(|p| (p["project_id"].as_str().unwrap().into(), p["key"].as_str().unwrap().into(), p["shared_by"].as_str().unwrap().into())).collect();
    seen.sort();
    assert_eq!(seen, vec![("p1".into(), "KADE".into(), w.member_id.clone()), ("p2".into(), "OPS".into(), w.member_id.clone())]);

    // the viewer reads a project's rows and the feed
    let (s, rows) = get(c.fake.url(), &token, &format!("/workspaces/{}/projects/p1/rows", w.id));
    assert_eq!(s, 200, "{rows}");
    assert_eq!(rows["rows"]["tasks"][0]["title"], "Sign-in page");
    let seq = rows["seq"].as_i64().unwrap();
    c.api.send_changes(&w.id, &ChangesIn { device_id: c.device_id.clone(), sharing_version: version(), changes: vec![ChangeOut {
        id: "00000000-0000-4000-8000-000000000001".into(), tbl: "tasks".into(), row_id: "p1-t1".into(), op: "update".into(), cols: Some(json!({ "title": "Sign-in page, with Google" })), base_version: None,
    }] }).unwrap();
    let (s, feed) = get(c.fake.url(), &token, &format!("/workspaces/{}/changes?after={seq}&limit=500", w.id));
    assert_eq!(s, 200, "{feed}");
    let changes = feed["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{feed}");
    assert_eq!((changes[0]["tbl"].as_str(), changes[0]["row_id"].as_str(), changes[0]["cols"]["title"].as_str()), (Some("tasks"), Some("p1-t1"), Some("Sign-in page, with Google")));
    assert_eq!(feed["last_seq"], changes[0]["seq"]);

    // a stopped share leaves the list
    c.api.unshare_project(&w.id, "p2").unwrap();
    let (_, list) = get(c.fake.url(), &token, &format!("/workspaces/{}/projects", w.id));
    let keys: Vec<&str> = list.as_array().unwrap().iter().filter_map(|p| p["key"].as_str()).collect();
    assert_eq!(keys, vec!["KADE"]);

    // an account that isn't a member: 403 not_member
    let stranger = c.fake.add_account("stranger@example.com");
    let (s, body) = get(c.fake.url(), &device_of(&c, &stranger.id), &format!("/workspaces/{}/projects", w.id));
    assert_eq!((s, body["error"].as_str()), (403, Some("not_member")), "{body}");
}
