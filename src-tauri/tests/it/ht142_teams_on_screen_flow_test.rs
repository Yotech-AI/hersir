// HT-142 QA: what the Teams screens read from this computer, against one fake Hersir Cloud with Hersirs of their own data
// folders (as HT-139's tests); no CLI runs.
// - Open on this computer's list (`workspaces::projects_of`, the `workspace_projects` command, through the client's
//   `listed_projects`, `GET /workspaces/{ws}/projects`): each shared project with its name, key, colour, repository and
//   its columns in their order; `here` once it is on this computer; risk 7's sentence when a project here has its key; a
//   project that stopped being shared is left out; a viewer reads it too; someone who isn't a member is refused.
// - Criterion 3: app.hersir.dev's writes show on the desktop within two seconds. A member on the web (a `web` device of
//   their own account) sends the changes src/web/teams/cloud.ts sends (`POST /workspaces/{ws}/changes`: a title, a move,
//   a comment and a new card, each with the columns cloud.ts gives it); Hersir Cloud rings `ws.changed`, the member's
//   computer's doorbell hears it and its sender reads the feed: each shows in its database within two seconds, on the
//   copy and on the computer that shares the project.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gizai_cloud_client::Api;
use gizai_cloud_client::api::NewDevice;
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::workspaces::{ChangeOut, ChangesIn};
use gizai_core::model::*;
use gizai_core::sharing::SharingSchema;
use gizai_core::{comments, projects, tasks};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, RemoteChange};
use gizai_lib::{AppState, workspaces};
use serde_json::{Value, json};

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

struct Side {
    st: AppState,
    dir: tempfile::TempDir,
}

impl Drop for Side {
    fn drop(&mut self) {
        workspaces::stop(&self.st);
        remote::stop(&self.st);
    }
}

fn side(f: &FakeCloud, account_id: &str) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    f.sign_in_as(account_id);
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    Side { st, dir }
}

fn until<T>(what: &str, within: Duration, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + within;
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "not within {within:?}: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A owns Yotech and shares KADE (with its repository and a colour) from its computer; B is a member, signed in.
struct Two {
    f: FakeCloud,
    a: Side,
    b: Side,
    ws: String,
    kade: String,
    b_account: String,
    card: String,
}

fn two(b_role: &str) -> Two {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner);
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), color: Some("#f97316".into()),
        repo_path: Some(a.dir.path().join("kade").to_string_lossy().to_string()),
        repo_url: Some("https://github.com/yotech/kade.git".into()), default_branch: Some("main".into()),
        ..Default::default()
    }).unwrap();
    let card = tasks::create(&a.st.db, &a.st.you_id, TaskInput { project_id: kade.clone(), title: "Sign-in page".into(), ..Default::default() }).unwrap();
    comments::add(&a.st.db, &a.st.you_id, &card, "First look", None).unwrap();
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).expect("shared");
    let b_account = f.add_account("ben@example.com").id;
    f.add_member(&ws, &b_account, b_role);
    let b = side(&f, &b_account);
    Two { f, a, b, ws, kade, b_account, card }
}

impl Two {
    fn open_on_b(&self) {
        let folder = self.b.dir.path().join("kade-clone");
        std::fs::create_dir_all(&folder).unwrap();
        workspaces::open_shared(&self.b.st, &self.ws, &self.kade, &folder.to_string_lossy(), BTreeMap::new()).expect("opened on B");
    }
    /// A's columns of KADE, in order: (id, name, category).
    fn a_columns(&self) -> Vec<(String, String, String)> {
        self.a.st.db.read(|c| {
            let mut s = c.prepare("SELECT id, name, category FROM workflow_states WHERE team_id = (SELECT team_id FROM projects WHERE id = ?1) \
                                   AND deleted_at IS NULL ORDER BY sort_key")?;
            Ok(s.query_map([&self.kade], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap()
    }
}

// ---- Open on this computer's list ----

#[test]
fn open_on_this_computer_lists_the_shared_project_with_its_columns_and_repository_and_then_says_it_is_here() {
    let t = two("member");
    let list = workspaces::projects_of(&t.b.st, &t.ws).expect("B reads the workspace's projects");
    assert_eq!(list.len(), 1, "{list:?}");
    let p = &list[0];
    assert_eq!((p.workspace_id.as_str(), p.project_id.as_str(), p.key.as_str(), p.name.as_str()), (t.ws.as_str(), t.kade.as_str(), "KADE", "Kade portal"));
    assert_eq!(p.color.as_deref(), Some("#f97316"));
    // kept as the project form keeps it, without .git
    assert_eq!(p.repo_url.as_deref(), Some("https://github.com/yotech/kade"));
    assert_eq!(p.default_branch.as_deref(), Some("main"));
    let cols: Vec<(String, String, String)> = p.columns.iter().map(|c| (c.id.clone(), c.name.clone(), c.category.clone())).collect();
    assert_eq!(cols, t.a_columns(), "A's columns of KADE, in their order");
    assert!(!p.here);
    assert_eq!(p.key_taken, None);
    // the window gets it in camelCase, as src/types.ts's WorkspaceProject
    let json = serde_json::to_value(p).unwrap();
    for k in ["workspaceId", "projectId", "key", "name", "color", "repoUrl", "defaultBranch", "columns", "here", "keyTaken"] {
        assert!(json.get(k).is_some(), "{k} missing in {json}");
    }
    // opened on B: here, and its rows aren't read again
    t.open_on_b();
    let list = workspaces::projects_of(&t.b.st, &t.ws).unwrap();
    assert_eq!(list.iter().map(|p| (p.key.as_str(), p.here)).collect::<Vec<_>>(), [("KADE", true)]);
    // on A, which shares it: here too
    let on_a = workspaces::projects_of(&t.a.st, &t.ws).unwrap();
    assert_eq!(on_a.iter().map(|p| (p.key.as_str(), p.here)).collect::<Vec<_>>(), [("KADE", true)]);
}

#[test]
fn a_project_here_with_its_key_gets_risk_7s_sentence_and_one_no_longer_shared_is_left_out() {
    let t = two("member");
    projects::create(&t.b.st.db, &t.b.st.you_id, ProjectInput { name: "Mine".into(), key: "kade".into(), ..Default::default() }).unwrap();
    let list = workspaces::projects_of(&t.b.st, &t.ws).unwrap();
    assert_eq!(list[0].key_taken.as_deref(),
        Some("You already have a project KADE on this computer. Rename it to open the workspace's KADE here."));
    workspaces::unshare(&t.a.st, &t.kade).expect("A stops sharing KADE");
    assert!(workspaces::projects_of(&t.b.st, &t.ws).unwrap().is_empty());
}

#[test]
fn a_viewer_reads_the_list_too_and_someone_who_isnt_a_member_is_refused() {
    let t = two("viewer");
    let list = workspaces::projects_of(&t.b.st, &t.ws).expect("a viewer reads the workspace's projects");
    assert_eq!(list.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["KADE"]);
    t.f.remove_member(&t.ws, &t.b_account);
    assert_eq!(workspaces::projects_of(&t.b.st, &t.ws).unwrap_err(), workspaces::NOT_A_MEMBER);
}

// ---- criterion 3: the web board's writes on the desktop within two seconds ----

fn uuid() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    format!("7a1e5c00-48a1-4c3e-9b2d-{:012x}", n + 0x142000)
}

/// A member on app.hersir.dev: their account's `web` device, as the tab is.
struct Web {
    api: Api,
    device: String,
    member_id: String,
}

fn web_member(f: &FakeCloud, ws: &str, email: &str) -> Web {
    let account = f.add_account(email).id;
    let member_id = f.add_member(ws, &account, "member");
    let keys = DeviceKeys::generate().unwrap();
    let device = uuid();
    let new = NewDevice {
        device_id: device.clone(), name: "Chrome".into(), platform: "web".into(), app_version: "0.30.0".into(), sign_pub: keys.sign_pub_b64(),
        box_pub: keys.box_pub_b64(), kind: "web".into(),
    };
    let reg = Api::register(f.url(), &f.browser_token(&account), &new).expect("POST /devices for the tab");
    Web { api: Api::new(f.url(), &reg.device_token).unwrap(), device, member_id }
}

impl Web {
    /// One change, as cloud.ts's `send` makes it.
    fn send(&self, ws: &str, tbl: &str, row_id: &str, op: &str, cols: Value) {
        let body = ChangesIn {
            device_id: self.device.clone(), sharing_version: SharingSchema::load().unwrap().version,
            changes: vec![ChangeOut { id: uuid(), tbl: tbl.into(), row_id: row_id.into(), op: op.into(), cols: Some(cols), base_version: None }],
        };
        let r = self.api.send_changes(ws, &body).expect("POST /workspaces/{ws}/changes");
        assert!(r.refused.is_empty(), "refused: {:?}", r.refused);
    }
}

/// Both computers as the app runs them: the doorbell up (it hears `ws.changed`) and the sender running.
fn listening(t: &Two) {
    for (name, s) in [("A", &t.a), ("B", &t.b)] {
        remote::set(&s.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
        remote::start(&s.st);
        let id = s.st.db.device_id().to_ascii_lowercase();
        until(&format!("{name}'s doorbell connects"), Duration::from_secs(30), || (s.st.remote.connected() && t.f.online(&id)).then_some(()));
        workspaces::start(&s.st);
    }
}

fn title(st: &AppState, id: &str) -> Option<String> {
    tasks::get(&st.db, id).ok().map(|t| t.title)
}

#[test]
fn the_web_boards_writes_show_on_the_desktop_within_two_seconds() {
    let t = two("member");
    t.open_on_b();
    listening(&t);
    let web = web_member(&t.f, &t.ws, "cas@example.com");
    // the doorbell joins the workspace's channel once it is up: the first change may wait for that (or the 30 s round)
    web.send(&t.ws, "tasks", &t.card, "update", json!({ "title": "Sign-in page (web)" }));
    for s in [&t.a, &t.b] {
        until("the first web change reaches A and B", Duration::from_secs(40), || (title(&s.st, &t.card).as_deref() == Some("Sign-in page (web)")).then_some(()));
    }

    let two_s = Duration::from_secs(2);
    // a title (update_task)
    web.send(&t.ws, "tasks", &t.card, "update", json!({ "title": "Sign-in page, from the web" }));
    until("the title on B", two_s, || (title(&t.b.st, &t.card).as_deref() == Some("Sign-in page, from the web")).then_some(()));
    until("the title on A", two_s, || (title(&t.a.st, &t.card).as_deref() == Some("Sign-in page, from the web")).then_some(()));

    // a move (move_task: state_id, sort_key, state_category)
    let (review, _, category) = t.a_columns().into_iter().find(|c| c.1 == "Review").expect("a Review column");
    web.send(&t.ws, "tasks", &t.card, "update", json!({ "state_id": review, "sort_key": "a5", "state_category": category }));
    until("the move on B", two_s, || (tasks::get(&t.b.st.db, &t.card).ok()?.state_id == review).then_some(()));
    until("the move on A", two_s, || (tasks::get(&t.a.st.db, &t.card).ok()?.state_id == review).then_some(()));

    // a comment (add_comment), by the member
    let comment = uuid();
    web.send(&t.ws, "comments", &comment, "insert", json!({ "id": comment, "task_id": t.card, "author_actor_id": web.member_id,
        "body_md": "Looks good from the web.", "created_at": 1_766_000_000_000_i64, "deleted_at": null }));
    let has_comment = |st: &AppState| comments::list(&st.db, &t.card).ok()?.iter()
        .find(|c| c.body_md == "Looks good from the web.").map(|c| c.author_id.clone());
    let by = until("the comment on B", two_s, || has_comment(&t.b.st));
    assert_eq!(by, web.member_id, "the comment is the member's");
    until("the comment on A", two_s, || has_comment(&t.a.st));

    // a new card (Add a card), numbered by Hersir Cloud
    let (todo, _, todo_cat) = t.a_columns().into_iter().find(|c| c.1 == "To do").expect("a To do column");
    let new = uuid();
    web.send(&t.ws, "tasks", &new, "insert", json!({ "id": new, "project_id": t.kade, "title": "Made on the web", "description_md": "",
        "acceptance_md": "", "state_id": todo, "state_category": todo_cat, "sort_key": "a9", "priority": 0, "assignee_actor_id": null,
        "deleted_at": null }));
    let on_b = until("the new card on B", two_s, || tasks::get(&t.b.st.db, &new).ok());
    assert_eq!(on_b.title, "Made on the web");
    assert!(on_b.identifier.starts_with("KADE-") && !on_b.identifier.contains('?'), "numbered by Hersir Cloud: {}", on_b.identifier);
    let on_a = until("the new card on A", two_s, || tasks::get(&t.a.st.db, &new).ok());
    assert_eq!(on_a.identifier, on_b.identifier);
}
