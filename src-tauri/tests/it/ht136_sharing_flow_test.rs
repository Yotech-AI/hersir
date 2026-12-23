// HT-136 QA: sharing a project from this computer against the fake Hersir Cloud (src-tauri/src/workspaces.rs and
// gizai-cloud-client's fake_workspaces.rs). Every test reads what the fake got (`workspace_received`, `workspace_rows`).
// - Share: the project's rows go up, only that project's and only the sharing schema's fields: never the folder, the
//   worktree copy (`.env`), install, setup or preview commands.
// - The outbox: every change of the shared project reaches the fake, in the outbox's order; another project's never;
//   after Stop sharing, nothing more.
// - The secret check: a comment with a private key or an `sk-ant-` key never leaves, and the outbox says 3.6's sentence.
// - Refusals: Hersir Cloud's `409 version` and `403 role` stay in `outbox()` with their reason; Try again and Drop.
// - The sender: a write goes soon; after a failed send it waits, goes at once on the ring (`rang`), and without one within
//   30 seconds (`EVERY`).
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_cloud_client::fake::{self, Failure, FakeCloud};
use gizai_core::model::*;
use gizai_core::sharing::SharingSchema;
use gizai_core::{comments, projects, tasks};
use gizai_lib::cloud::{self, Config};
use gizai_lib::{AppState, runs, workspaces};
use serde_json::Value;

/// 3.6's sentence, word for word.
const SENTENCE: &str = "This comment looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.";
/// Put together (`concat!`), so no secret scanner takes this file for a key.
const ANTHROPIC_KEY: &str = concat!("sk-ant", "-api03-Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2Io4");
const PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ\n-----END OPENSSH PRIVATE KEY-----";

type Heard = Arc<Mutex<Vec<String>>>;

struct H {
    st: AppState,
    heard: Heard,
    ws: String,
    kade: String,
    other: String,
    _dir: tempfile::TempDir,
}

impl Drop for H {
    fn drop(&mut self) {
        workspaces::stop(&self.st);
    }
}

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

fn until<T>(what: &str, secs: u64, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "timed out after {secs} s: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A signed-in Hersir with KADE (its folder, worktree copy and commands set) and OTH, and a workspace Yotech it owns.
fn hersir(f: &FakeCloud) -> H {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let heard: Heard = Arc::default();
    let h = heard.clone();
    st.notify = Arc::new(move |n: runs::Note| {
        let (event, _) = n.event();
        h.lock().unwrap().push(event.to_string());
    });
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let kade = projects::create(&st.db, &st.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some(dir.path().join("kade-folder").to_string_lossy().to_string()),
        worktree_copy: Some(vec![".env".into(), ".env.local".into()]), worktree_install: Some(true),
        worktree_setup: Some("cp ../secrets.env .env && npm ci".into()), preview_command: Some("npm run dev -- --port 4400".into()),
        ..Default::default()
    }).unwrap();
    let other = projects::create(&st.db, &st.you_id, ProjectInput { name: "Other".into(), key: "OTH".into(), ..Default::default() }).unwrap();
    let ws = f.add_workspace(&f.account().id, "Yotech").id;
    H { st, heard, ws, kade, other, _dir: dir }
}

impl H {
    fn card(&self, project: &str, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), ..Default::default() }).unwrap()
    }
    fn comment(&self, card: &str, body: &str) -> String {
        comments::add(&self.st.db, &self.st.you_id, card, body, None).unwrap()
    }
    fn share(&self) {
        workspaces::share(&self.st, &self.kade, &self.ws).expect("shared");
    }
}

/// Every change id and row id the fake got in `POST /changes`, in the order they came: (id, tbl, row_id, op, cols).
fn changes_got(f: &FakeCloud, ws: &str) -> Vec<(String, String, String, String, Value)> {
    f.workspace_received(ws).into_iter().filter(|(m, p, _)| m == "POST" && p == "/changes")
        .flat_map(|(_, _, b)| b["changes"].as_array().unwrap().clone())
        .map(|c| (c["id"].as_str().unwrap().into(), c["tbl"].as_str().unwrap().into(), c["row_id"].as_str().unwrap().into(),
                  c["op"].as_str().unwrap().into(), c["cols"].clone()))
        .collect()
}

/// Everything the fake got from this computer, as text.
fn all_got(f: &FakeCloud, ws: &str) -> String {
    serde_json::to_string(&f.workspace_received(ws)).unwrap()
}

fn assert_listed(tbl: &str, cols: &Value) {
    let schema = SharingSchema::load().unwrap();
    let t = schema.table(tbl).unwrap_or_else(|| panic!("{tbl} isn't shared"));
    let allowed = t.columns();
    for k in cols.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
        assert!(allowed.contains(&k.as_str()), "{tbl}.{k} isn't on the schema's list");
    }
}

fn assert_nothing_local(text: &str) {
    for local in ["kade-folder", ".env", "secrets.env", "npm ci", "npm run dev", "4400"] {
        assert!(!text.contains(local), "{local:?} left this computer: {text}");
    }
}

#[test]
fn a_share_sends_only_the_projects_rows_and_listed_fields_and_its_every_change_follows_in_order() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f);
    let card = h.card(&h.kade, "Sign-in page");
    h.comment(&card, "First look");
    let theirs = h.card(&h.other, "Not shared");
    h.comment(&theirs, "Stays here");

    h.share();
    assert_eq!(f.workspace_projects(&h.ws), vec![(h.kade.clone(), "KADE".to_string(), false)]);
    assert_eq!(f.workspace_devices(&h.ws), vec![h.st.db.device_id().to_ascii_lowercase()], "the workspace opened here first");
    let got = f.workspace_received(&h.ws);
    let (_, _, body) = got.iter().find(|(m, p, _)| m == "POST" && p == "/projects").expect("POST /projects");
    assert_eq!(body["key"], "KADE");
    assert_eq!(body["sharing_version"], SharingSchema::load().unwrap().version);
    for (tbl, rows) in body["rows"].as_object().unwrap() {
        for row in rows.as_array().unwrap() {
            // a row's version may go beside its fields (HT-186)
            let mut row = row.clone();
            row.as_object_mut().unwrap().remove("version");
            assert_listed(tbl, &row);
        }
    }
    let text = all_got(&f, &h.ws);
    assert_nothing_local(&text);
    assert!(!text.contains(&h.other) && !text.contains(&theirs) && !text.contains("Not shared") && !text.contains("Stays here"), "{text}");
    assert!(h.heard.lock().unwrap().iter().any(|e| e == "workspaces-changed"));
    assert_eq!(workspaces::shared(&h.st).unwrap().len(), 1);

    // every change after it, and none of the other project's
    let second = h.card(&h.kade, "Profile page");
    tasks::update(&h.st.db, &h.st.you_id, &card, TaskPatch { title: Some("Sign-in page, round 2".into()), ..Default::default() }).unwrap();
    let c2 = h.comment(&second, "Ready for testing");
    h.card(&h.other, "Also not shared");
    h.comment(&theirs, "Still here");
    projects::update(&h.st.db, &h.st.you_id, &h.kade, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), goal_md: Some("Ship the portal".into()),
        repo_path: Some(h._dir.path().join("kade-folder-2").to_string_lossy().to_string()),
        worktree_copy: Some(vec![".env.production".into()]), worktree_setup: Some("npm ci".into()), preview_command: Some("npm run dev".into()),
        ..Default::default()
    }).unwrap();
    let order: Vec<String> = gizai_core::cloud_share::waiting(&h.st.db, &h.ws, 1000).unwrap().into_iter().map(|c| c.id).collect();
    assert!(!order.is_empty());
    let n = workspaces::send_now(&h.st).unwrap();
    assert_eq!(n, order.len());
    assert!(workspaces::outbox_items(&h.st).unwrap().is_empty(), "everything went");

    let got = changes_got(&f, &h.ws);
    assert_eq!(got.iter().map(|c| c.0.clone()).collect::<Vec<_>>(), order, "in the outbox's order");
    for (_, tbl, _, _, cols) in &got {
        assert_listed(tbl, cols);
    }
    let text = all_got(&f, &h.ws);
    assert_nothing_local(&text);
    assert!(!text.contains("Also not shared") && !text.contains("Still here"), "{text}");
    assert!(got.iter().any(|c| c.1 == "tasks" && c.2 == second && c.3 == "insert"));
    assert!(got.iter().any(|c| c.1 == "comments" && c.2 == c2 && c.3 == "insert"));
    assert!(got.iter().any(|c| c.1 == "tasks" && c.2 == card && c.3 == "update" && c.4["title"] == "Sign-in page, round 2"));
    // Hersir Cloud's copy is the project as it is here
    let rows = f.workspace_rows(&h.ws);
    let titles: Vec<&str> = rows["tasks"].iter().filter_map(|t| t["title"].as_str()).collect();
    assert!(titles.contains(&"Sign-in page, round 2") && titles.contains(&"Profile page") && !titles.contains(&"Also not shared"), "{titles:?}");
    assert_eq!(rows["projects"][0]["goal_md"], "Ship the portal");

    // Stop sharing: nothing more goes
    workspaces::unshare(&h.st, &h.kade).unwrap();
    assert_eq!(f.workspace_projects(&h.ws)[0].2, true, "stopped on Hersir Cloud");
    let before = f.workspace_received(&h.ws).len();
    h.card(&h.kade, "After the share");
    assert_eq!(workspaces::send_now(&h.st).unwrap(), 0);
    assert_eq!(f.workspace_received(&h.ws).len(), before);
    assert!(workspaces::shared(&h.st).unwrap().is_empty());
}

#[test]
fn a_comment_with_a_private_key_or_an_sk_ant_key_never_leaves_and_the_outbox_says_why() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f);
    let card = h.card(&h.kade, "Deploy");
    // one before the share: held back from the share's rows
    let before = h.comment(&card, &format!("Here is the key: {ANTHROPIC_KEY}"));
    h.share();
    // and after it: held back from the changes
    let pk = h.comment(&card, PRIVATE_KEY);
    let fine = h.comment(&card, "Deployed to staging");
    workspaces::send_now(&h.st).unwrap();

    let text = all_got(&f, &h.ws);
    assert!(!text.contains("sk-ant-") && !text.contains("PRIVATE KEY") && !text.contains(&before) && !text.contains(&pk), "{text}");
    assert!(text.contains(&fine), "the other comment went");
    let items = workspaces::outbox_items(&h.st).unwrap();
    assert_eq!(items.len(), 2, "{items:?}");
    for i in &items {
        assert_eq!(i.refused.as_deref(), Some(SENTENCE));
    }
    assert!(h.heard.lock().unwrap().iter().any(|e| e == "outbox-changed"));
    // Try again without an edit: still held back, never sent
    for i in &items {
        workspaces::retry(&h.st, &i.id).unwrap();
    }
    workspaces::send_now(&h.st).unwrap();
    assert!(!all_got(&f, &h.ws).contains("sk-ant-"));
    assert!(workspaces::outbox_items(&h.st).unwrap().iter().all(|i| i.refused.as_deref() == Some(SENTENCE)));
    // Drop: gone from the outbox, the comment stays here
    let id = workspaces::outbox_items(&h.st).unwrap()[0].id.clone();
    workspaces::drop_item(&h.st, &id).unwrap();
    assert_eq!(workspaces::outbox_items(&h.st).unwrap().len(), 1);
    assert_eq!(comments::list(&h.st.db, &card).unwrap().len(), 3);
}

#[test]
fn a_change_hersir_cloud_refuses_stays_in_the_outbox_with_its_reason() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f);
    let card = h.card(&h.kade, "Sign-in page");
    h.share();
    // someone else wrote the description meanwhile: 409 version
    tasks::update(&h.st.db, &h.st.you_id, &card, TaskPatch { description_md: Some("First version".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&h.st).unwrap();
    f.touch_row(&h.ws, "tasks", &card);
    tasks::update(&h.st.db, &h.st.you_id, &card, TaskPatch { description_md: Some("Second version".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&h.st).unwrap();
    let items = workspaces::outbox_items(&h.st).unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].refused.as_deref(), Some("This description was changed while you wrote. Yours is kept below."));
    assert_eq!(items[0].what, "Changed KADE-1 Sign-in page");
    // it doesn't go again by itself
    let sent = changes_got(&f, &h.ws).len();
    workspaces::send_now(&h.st).unwrap();
    assert_eq!(changes_got(&f, &h.ws).len(), sent);
    workspaces::drop_item(&h.st, &items[0].id).unwrap();
    assert!(workspaces::outbox_items(&h.st).unwrap().is_empty());

    // a viewer: the whole call is refused, each change keeps the reason
    f.set_role(&h.ws, &f.account().id, "viewer");
    h.card(&h.kade, "Viewer's card");
    workspaces::send_now(&h.st).unwrap();
    let items = workspaces::outbox_items(&h.st).unwrap();
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i.refused.as_deref() == Some("You can only view Yotech's projects now.")), "{items:?}");
    // the role back, Try again: it goes
    f.set_role(&h.ws, &f.account().id, "owner");
    for i in &items {
        workspaces::retry(&h.st, &i.id).unwrap();
    }
    workspaces::send_now(&h.st).unwrap();
    until("the outbox is empty", 5, || workspaces::outbox_items(&h.st).unwrap().is_empty().then_some(()));
    assert!(f.workspace_rows(&h.ws)["tasks"].iter().any(|t| t["title"] == "Viewer's card"));
}

#[test]
fn the_sender_goes_after_a_write_waits_after_a_failure_goes_on_the_ring_and_every_30_seconds() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f);
    h.share();
    workspaces::start(&h.st);
    let in_cloud = |title: &str| f.workspace_rows(&h.ws).get("tasks").is_some_and(|t| t.iter().any(|t| t["title"] == title));

    // a write goes soon, by itself
    h.card(&h.kade, "One");
    until("the card reaches Hersir Cloud", 10, || in_cloud("One").then_some(()));

    // Hersir Cloud out of reach once: it waits, and the ring sends it at once
    let fail = || f.fail_next(Failure::new("POST", &format!("/workspaces/{}/changes", h.ws), 503, "unavailable", "Down for a moment."));
    fail();
    h.card(&h.kade, "Two");
    until("the send was tried and failed", 10, || f.calls().iter().any(|c| c.status == 503).then_some(()));
    std::thread::sleep(Duration::from_secs(3));
    assert!(!in_cloud("Two"), "after a failure it waits for the ring or 30 seconds");
    assert_eq!(workspaces::outbox_items(&h.st).unwrap().len(), 1, "it waits in the outbox");
    workspaces::rang(&h.st, Some(&h.ws));
    until("the ring sends it", 5, || in_cloud("Two").then_some(()));

    // again, without the ring: within 30 seconds. HT-139: the feed is read every 30 seconds on a clock of its own,
    // and that tick sends too, so the retry comes at the next 30-second tick, not exactly 30 seconds after the failure.
    fail();
    h.card(&h.kade, "Three");
    until("the send was tried and failed again", 10, || (f.calls().iter().filter(|c| c.status == 503).count() == 2).then_some(()));
    let failed_at = Instant::now();
    std::thread::sleep(Duration::from_secs(3));
    assert!(!in_cloud("Three"), "after a failure a write doesn't send it at once");
    until("the 30-second fallback sends it", 45, || in_cloud("Three").then_some(()));
    let took = failed_at.elapsed();
    assert!(took <= workspaces::EVERY + Duration::from_secs(5), "within the 30 seconds: {took:?}");
    assert_eq!(workspaces::EVERY, Duration::from_secs(30));
    // the card reaches Hersir Cloud before the sender takes it out of the outbox (HT-161)
    until("the outbox is empty", 5, || workspaces::outbox_items(&h.st).unwrap().is_empty().then_some(()));
}
