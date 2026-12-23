// HT-139 QA: a shared project on a member's computer (src-tauri/src/workspaces.rs, gizai-core's cloud_copy.rs), against
// one fake Hersir Cloud with two Hersirs: A owns the workspace Yotech and shares KADE from its computer; B is a member,
// signed in as another account, with KADE open as a copy (`open_shared`). Each has its own data folder; the fake
// keychains and fake server are the test state's; no CLI runs.
// - Open on this computer: the rows arrive, the folder is B's, the project is a copy; a project here with the same key is
//   refused with risk 7's sentence and nothing is written.
// - Members as actors: each member is a person actor whose id is the member id on both computers; `is_you` marks your own;
//   a card one side assigns to a member names the same actor id on the other.
// - Card numbers: a card made on the copy is KADE-? until Hersir Cloud numbers it, and then has the same number on A.
// - Refusals: a `409 version` and a `403 role` put the card back to Hersir Cloud's row; the change stays in `outbox()`
//   with its line.
// - A removal: B's copy is wiped on its next contact (the feed, or a send).
// - The daily check: a copy that differs from Hersir Cloud's is found and loaded again.
// - The property test: random edits on both, some while one side is offline or the server fails, end equal on A, B and
//   Hersir Cloud.
use std::collections::BTreeMap;
use std::time::Duration;

use gizai_cloud_client::fake::{self, Failure, FakeCloud};
use gizai_core::model::*;
use gizai_core::sharing::SharingSchema;
use gizai_core::{builds_on, cloud_share, comments, projects, tasks};
use gizai_lib::cloud::{self, Config};
use gizai_lib::{AppState, workspaces};
use serde_json::Value;

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

/// One Hersir: its own data folder, signed in to the fake as `account_id`.
struct Side {
    st: AppState,
    dir: tempfile::TempDir,
}

impl Drop for Side {
    fn drop(&mut self) {
        workspaces::stop(&self.st);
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

impl Side {
    fn card(&self, project: &str, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), ..Default::default() }).unwrap()
    }
    fn task(&self, id: &str) -> Task {
        tasks::get(&self.st.db, id).unwrap()
    }
    fn has_task(&self, id: &str) -> bool {
        tasks::get(&self.st.db, id).is_ok_and(|t| t.archived_at.is_none())
    }
    fn patch(&self, id: &str, patch: TaskPatch) -> gizai_core::Result<()> {
        tasks::update(&self.st.db, &self.st.you_id, id, patch)
    }
    fn states(&self, project: &str) -> Vec<String> {
        self.st.db.read(|c| {
            let mut s = c.prepare("SELECT id FROM workflow_states WHERE team_id = (SELECT team_id FROM projects WHERE id = ?1) AND deleted_at IS NULL ORDER BY sort_key")?;
            Ok(s.query_map([project], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap()
    }
    fn project_cards(&self, project: &str) -> Vec<(String, String)> {
        self.st.db.read(|c| {
            let mut s = c.prepare("SELECT id, identifier FROM tasks WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY id")?;
            Ok(s.query_map([project], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap()
    }
    fn waiting(&self) -> Vec<OutboxItemView> {
        workspaces::outbox_items(&self.st).unwrap().into_iter().map(|o| OutboxItemView { what: o.what, refused: o.refused }).collect()
    }
}

#[derive(Debug)]
struct OutboxItemView {
    what: String,
    refused: Option<String>,
}

/// The two Hersirs, with KADE shared by A and open as a copy on B; two cards made on A before.
struct Two {
    f: FakeCloud,
    a: Side,
    b: Side,
    ws: String,
    kade: String,
    b_account: String,
    first: String,
    second: String,
}

fn two() -> Two {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner);
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some(a.dir.path().join("kade-folder").to_string_lossy().to_string()),
        ..Default::default()
    }).unwrap();
    let first = a.card(&kade, "Sign-in page");
    let second = a.card(&kade, "Password reset");
    comments::add(&a.st.db, &a.st.you_id, &first, "First look", None).unwrap();
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).expect("shared");
    let b_account = f.add_account("bo@example.com").id;
    f.add_member(&ws, &b_account, "member");
    let b = side(&f, &b_account);
    let folder = b.dir.path().join("kade-clone");
    std::fs::create_dir_all(&folder).unwrap();
    workspaces::open_shared(&b.st, &ws, &kade, &folder.to_string_lossy(), BTreeMap::new()).expect("opened on B");
    Two { f, a, b, ws, kade, b_account, first, second }
}

impl Two {
    /// Both send and read the feed until nothing moves (at most 8 rounds).
    fn settle(&self) {
        for _ in 0..8 {
            let sa = workspaces::send_now(&self.a.st).unwrap();
            let sb = workspaces::send_now(&self.b.st).unwrap();
            workspaces::pull(&self.a.st, &self.ws).unwrap();
            workspaces::pull(&self.b.st, &self.ws).unwrap();
            if sa == 0 && sb == 0 {
                return;
            }
        }
    }
}

// ---- open on this computer ----

#[test]
fn open_on_this_computer_brings_the_projects_rows_as_a_copy_in_bs_folder() {
    let t = two();
    let shared = workspaces::shared(&t.b.st).unwrap();
    assert_eq!(shared.len(), 1);
    assert_eq!((shared[0].project_id.as_str(), shared[0].workspace_id.as_str(), shared[0].mode.as_str()), (t.kade.as_str(), t.ws.as_str(), "copy"));
    let p = projects::get(&t.b.st.db, &t.kade).unwrap();
    assert_eq!(p.key, "KADE");
    assert_eq!(p.repo_path.as_deref(), Some(t.b.dir.path().join("kade-clone").to_string_lossy().as_ref()), "the folder is B's own clone");
    assert_eq!(t.b.task(&t.first).identifier, t.a.task(&t.first).identifier);
    assert_eq!(t.b.task(&t.first).title, "Sign-in page");
    assert_eq!(t.b.task(&t.second).title, "Password reset");
    let said: Vec<String> = comments::list(&t.b.st.db, &t.first).unwrap().into_iter().map(|c| c.body_md).collect();
    assert_eq!(said, vec!["First look".to_string()]);
    assert!(t.b.waiting().is_empty(), "opening sends nothing back: {:?}", t.b.waiting());
}

#[test]
fn open_is_refused_while_a_project_here_has_the_key_and_nothing_is_written() {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner);
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    a.card(&kade, "Sign-in page");
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).unwrap();
    let bo = f.add_account("bo@example.com").id;
    f.add_member(&ws, &bo, "member");
    let b = side(&f, &bo);
    let mine = projects::create(&b.st.db, &b.st.you_id, ProjectInput { name: "Kade at home".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let folder = b.dir.path().join("kade-clone");
    std::fs::create_dir_all(&folder).unwrap();
    let err = workspaces::open_shared(&b.st, &ws, &kade, &folder.to_string_lossy(), BTreeMap::new()).unwrap_err();
    assert!(err.contains("You already have a project KADE on this computer. Rename it to open the workspace's KADE here."), "{err}");
    assert!(workspaces::shared(&b.st).unwrap().is_empty());
    assert!(projects::get(&b.st.db, &kade).is_err(), "the workspace's KADE isn't here");
    assert_eq!(projects::get(&b.st.db, &mine).unwrap().name, "Kade at home", "B's own KADE stays as it was");

    // a folder that isn't there: Pick the folder
    let err = workspaces::open_shared(&b.st, &ws, &kade, &b.dir.path().join("nowhere").to_string_lossy(), BTreeMap::new()).unwrap_err();
    assert_eq!(err, workspaces::PICK_FOLDER);
}

// ---- members as actors ----

#[test]
fn each_member_is_the_same_actor_on_both_computers_and_is_you_marks_your_own() {
    let t = two();
    let on_a = workspaces::members_of(&t.a.st, &t.ws).unwrap();
    let on_b = workspaces::members_of(&t.b.st, &t.ws).unwrap();
    assert_eq!(on_a.len(), 2, "{on_a:?}");
    assert_eq!(on_b.len(), 2, "{on_b:?}");
    for m in on_a.iter().chain(&on_b) {
        assert_eq!(m.actor_id, m.member_id, "a member's actor id is the member id");
    }
    let ids = |l: &[gizai_core::cloud_copy::Member]| { let mut v: Vec<String> = l.iter().map(|m| m.member_id.clone()).collect(); v.sort(); v };
    assert_eq!(ids(&on_a), ids(&on_b), "the same members on both");
    let a_you: Vec<&str> = on_a.iter().filter(|m| m.is_you).map(|m| m.role.as_str()).collect();
    let b_you: Vec<&str> = on_b.iter().filter(|m| m.is_you).map(|m| m.role.as_str()).collect();
    assert_eq!(a_you, vec!["owner"]);
    assert_eq!(b_you, vec!["member"]);
    let b_member = on_b.iter().find(|m| m.is_you).unwrap().member_id.clone();
    let a_member = on_a.iter().find(|m| m.is_you).unwrap().member_id.clone();
    assert_ne!(a_member, b_member);

    // B takes a card (assigned to B's own person here): A sees B's member actor, and so does B
    t.b.patch(&t.first, TaskPatch { assignee_id: Some(t.b.st.you_id.clone()), ..Default::default() }).unwrap();
    t.settle();
    assert_eq!(t.a.task(&t.first).assignee_id.as_deref(), Some(b_member.as_str()), "A sees B's member actor");
    assert_eq!(t.b.task(&t.first).assignee_id.as_deref(), Some(b_member.as_str()), "B's row names B's member actor too");

    // A assigns the other card to B's member: B gets its own member actor, marked as you
    t.a.patch(&t.second, TaskPatch { assignee_id: Some(b_member.clone()), ..Default::default() }).unwrap();
    t.settle();
    assert_eq!(t.b.task(&t.second).assignee_id.as_deref(), Some(b_member.as_str()));
    assert!(workspaces::members_of(&t.b.st, &t.ws).unwrap().iter().any(|m| m.actor_id == b_member && m.is_you));
    // A assigns itself: B sees A's member actor
    t.a.patch(&t.first, TaskPatch { assignee_id: Some(t.a.st.you_id.clone()), ..Default::default() }).unwrap();
    t.settle();
    assert_eq!(t.b.task(&t.first).assignee_id.as_deref(), Some(a_member.as_str()));
    assert_eq!(t.a.task(&t.first).assignee_id.as_deref(), Some(a_member.as_str()));
}

// ---- card numbers ----

#[test]
fn a_card_made_on_the_copy_gets_its_number_from_hersir_cloud() {
    let t = two();
    let made = t.b.card(&t.kade, "Two-factor");
    assert_eq!(t.b.task(&made).identifier, "KADE-?", "no number until Hersir Cloud gives one");
    workspaces::send_now(&t.b.st).unwrap();
    let n = t.b.task(&made).identifier;
    assert_eq!(n, "KADE-3", "the server's next number after A's KADE-1 and KADE-2");
    assert_eq!(t.f.workspace_row(&t.ws, "tasks", &made).unwrap()["body"]["identifier"], Value::String(n.clone()));
    workspaces::pull(&t.a.st, &t.ws).unwrap();
    assert_eq!(t.a.task(&made).identifier, n, "the same number on A");
    assert_eq!(t.a.task(&made).title, "Two-factor");
}

#[test]
fn the_owners_computer_makes_a_card_after_a_members_numbered_card_arrived() {
    let t = two();
    let made = t.b.card(&t.kade, "Two-factor");
    t.settle();
    assert_eq!(t.a.task(&made).identifier, "KADE-3");
    // A's own next card: KADE-3 is taken here now
    let on_a = tasks::create(&t.a.st.db, &t.a.st.you_id, TaskInput { project_id: t.kade.clone(), title: "Audit log".into(), ..Default::default() });
    let on_a = on_a.unwrap_or_else(|e| panic!("A can't make a card after B's KADE-3 arrived: {e}"));
    assert_eq!(t.a.task(&on_a).identifier, "KADE-?", "on the sharing computer too, no number before Hersir Cloud's");
    t.settle();
    let na = t.a.task(&on_a).identifier;
    assert_eq!(na, "KADE-4", "Hersir Cloud's next number");
    assert_eq!(t.a.task(&made).identifier, "KADE-3", "B's card keeps its number on A");
    assert_eq!(t.b.task(&on_a).identifier, na);
}

#[test]
fn a_copy_makes_two_cards_before_either_is_sent() {
    let t = two();
    let one = t.b.card(&t.kade, "Rate limits");
    let two_ = tasks::create(&t.b.st.db, &t.b.st.you_id, TaskInput { project_id: t.kade.clone(), title: "Audit log".into(), ..Default::default() });
    let two_ = two_.unwrap_or_else(|e| panic!("B can't make a second card while the first waits for its number: {e}"));
    assert_eq!((t.b.task(&one).identifier, t.b.task(&two_).identifier), ("KADE-?".to_string(), "KADE-?2".to_string()));
    t.settle();
    let (n1, n2) = (t.b.task(&one).identifier, t.b.task(&two_).identifier);
    assert_eq!((n1.as_str(), n2.as_str()), ("KADE-3", "KADE-4"), "numbered in the order they were made");
    assert_eq!(t.f.workspace_row(&t.ws, "tasks", &two_).unwrap()["body"]["identifier"], Value::String(n2.clone()));
    assert_eq!(t.a.task(&one).identifier, n1);
    assert_eq!(t.a.task(&two_).identifier, n2);
}

#[test]
fn cards_made_on_both_while_apart_get_two_numbers_the_same_on_both() {
    let t = two();
    let on_a = t.a.card(&t.kade, "Audit log");
    let on_b = t.b.card(&t.kade, "Rate limits");
    t.settle();
    let (na, nb) = (t.a.task(&on_a).identifier, t.b.task(&on_b).identifier);
    assert_ne!(na, nb);
    assert_eq!(t.b.task(&on_a).identifier, na);
    assert_eq!(t.a.task(&on_b).identifier, nb);
    assert!(!tasks::is_unnumbered(&na) && !tasks::is_unnumbered(&nb), "{na} {nb}");
}

#[test]
fn a_card_waiting_for_its_number_gets_one_here_when_the_project_stops_being_shared() {
    let t = two();
    let on_b = t.b.card(&t.kade, "Two-factor");
    t.settle();
    assert_eq!(t.a.task(&on_b).identifier, "KADE-3");
    // made on A and not sent yet
    let waiting = t.a.card(&t.kade, "Audit log");
    let also = t.a.card(&t.kade, "Rate limits");
    assert_eq!((t.a.task(&waiting).identifier, t.a.task(&also).identifier), ("KADE-?".to_string(), "KADE-?2".to_string()));
    workspaces::unshare(&t.a.st, &t.kade).unwrap();
    assert_eq!(t.a.task(&waiting).identifier, "KADE-4", "past the number Hersir Cloud gave B's card, oldest first");
    assert_eq!(t.a.task(&also).identifier, "KADE-5");
    assert_eq!(t.a.task(&t.a.card(&t.kade, "After")).identifier, "KADE-6", "a card made after it is numbered here at once");
    assert!(t.a.waiting().is_empty(), "nothing waits for a project that isn't shared");
}

#[test]
fn no_run_starts_on_a_shared_card_before_it_has_its_number() {
    let t = two();
    let (db, you) = (&t.a.st.db, &t.a.st.you_id);
    let team: String = db.read(|c| Ok(c.query_row("SELECT team_id FROM projects WHERE id = ?1", [&t.kade], |r| r.get(0))?)).unwrap();
    let agent = gizai_core::team::add_agent(db, you, &team, AgentInput { name: "QA dispatch agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let (label, todo): (String, String) = db.read(|c| Ok((
        c.query_row("SELECT id FROM labels WHERE name = 'backend'", [], |r| r.get(0))?,
        c.query_row("SELECT id FROM workflow_states WHERE team_id = ?1 AND name = 'To do' AND deleted_at IS NULL", [&team], |r| r.get(0))?,
    ))).unwrap();
    let made = t.a.card(&t.kade, "Audit log");
    tasks::set_labels(db, you, &made, vec![label]).unwrap();
    tasks::move_to(db, you, &made, &todo, "a0").unwrap();
    assert_eq!(t.a.task(&made).identifier, "KADE-?");
    assert!(!gizai_core::workflow::waiting_for(db, &agent).unwrap().contains(&made), "KADE-? isn't started: its branch is named after it");
    workspaces::send_now(&t.a.st).unwrap();
    assert_eq!(t.a.task(&made).identifier, "KADE-3");
    assert!(gizai_core::workflow::waiting_for(db, &agent).unwrap().contains(&made), "once numbered, it is");
}

// ---- refusals ----

#[test]
fn a_version_refusal_puts_the_card_back_to_hersir_clouds_row_and_stays_in_the_outbox_with_its_line() {
    let t = two();
    t.a.patch(&t.first, TaskPatch { description_md: Some("A's description".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    // B hasn't read the feed: its change is based on the older version
    t.b.patch(&t.first, TaskPatch { description_md: Some("B's description".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    assert_eq!(t.b.task(&t.first).description_md, "A's description", "back to Hersir Cloud's row");
    let out = t.b.waiting();
    assert_eq!(out.len(), 1, "{out:?}");
    let line = out[0].refused.as_deref().expect("refused, with its line");
    assert!(line.contains("changed this description while you wrote. Yours is kept below."), "{line}");
    workspaces::pull(&t.a.st, &t.ws).unwrap();
    assert_eq!(t.a.task(&t.first).description_md, "A's description", "A's text stays");
}

#[test]
fn a_role_refusal_of_the_whole_call_puts_the_card_back_and_stays_in_the_outbox() {
    let t = two();
    t.f.set_role(&t.ws, &t.b_account, "viewer");
    t.b.patch(&t.second, TaskPatch { title: Some("Renamed by a viewer".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    assert_eq!(t.b.task(&t.second).title, "Password reset", "back to Hersir Cloud's row");
    let out = t.b.waiting();
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].refused.as_deref(), Some("You can only view Yotech's projects now."));
    assert!(out[0].what.contains("KADE-2"), "{}", out[0].what);
    assert_eq!(t.f.workspace_row(&t.ws, "tasks", &t.second).unwrap()["body"]["title"], "Password reset");

    // a viewer's new card never got a number: it goes from the copy, and stays refused in the outbox
    let made = t.b.card(&t.kade, "Viewer's card");
    workspaces::send_now(&t.b.st).unwrap();
    assert!(!t.b.has_task(&made), "a card Hersir Cloud never took goes from the copy");
    assert!(t.f.workspace_row(&t.ws, "tasks", &made).is_none());
    assert_eq!(t.b.waiting().iter().filter(|o| o.refused.is_some()).count(), 2);
}

// ---- a removal ----

#[test]
fn a_removed_members_copy_is_wiped_on_the_next_read_of_the_feed() {
    let t = two();
    let made = t.b.card(&t.kade, "Not sent yet");
    t.f.remove_member(&t.ws, &t.b_account);
    workspaces::pull(&t.b.st, &t.ws).unwrap();
    assert!(workspaces::shared(&t.b.st).unwrap().is_empty());
    assert!(projects::get(&t.b.st.db, &t.kade).is_err(), "KADE is gone from B");
    assert!(t.b.project_cards(&t.kade).is_empty(), "its cards too: {:?}", t.b.project_cards(&t.kade));
    assert!(!t.b.has_task(&made) && !t.b.has_task(&t.first));
    assert!(t.b.waiting().is_empty(), "and what waited: {:?}", t.b.waiting());
    assert!(workspaces::members_of(&t.b.st, &t.ws).is_err(), "B is no member any more");
    // A keeps its project
    assert!(t.a.has_task(&t.first));
    assert_eq!(workspaces::shared(&t.a.st).unwrap().len(), 1);
}

#[test]
fn a_removed_members_copy_is_wiped_on_the_next_send() {
    let t = two();
    t.b.patch(&t.first, TaskPatch { title: Some("Changed after removal".into()), ..Default::default() }).unwrap();
    t.f.remove_member(&t.ws, &t.b_account);
    let _ = workspaces::send_now(&t.b.st);
    assert!(workspaces::shared(&t.b.st).unwrap().is_empty());
    assert!(t.b.project_cards(&t.kade).is_empty());
    assert!(t.b.waiting().is_empty());
    assert_eq!(t.f.workspace_row(&t.ws, "tasks", &t.first).unwrap()["body"]["title"], "Sign-in page", "nothing of B's went");
}

// ---- the daily check ----

#[test]
fn the_daily_check_finds_a_copy_that_drifted_and_loads_it_again() {
    let t = two();
    let clean = workspaces::check_copy(&t.b.st, &t.kade).unwrap();
    assert!(!clean.differs(), "a fresh copy is equal: {clean:?}");
    // Hersir Cloud's row moved without a change in the feed: the copy drifted
    t.f.set_row_field(&t.ws, "tasks", &t.first, "title", Value::String("Changed where no feed said so".into()));
    let drift = workspaces::check_copy(&t.b.st, &t.kade).unwrap();
    assert!(drift.differs(), "{drift:?}");
    assert!(drift.rows.iter().any(|r| r == &format!("tasks {}", t.first)), "{drift:?}");
    assert_eq!(t.b.task(&t.first).title, "Changed where no feed said so", "loaded again from Hersir Cloud");
    assert!(!workspaces::check_copy(&t.b.st, &t.kade).unwrap().differs(), "equal after it was loaded again");
}

#[test]
fn a_change_a_copy_made_waits_out_of_the_check() {
    let t = two();
    t.b.patch(&t.first, TaskPatch { title: Some("Not sent yet".into()), ..Default::default() }).unwrap();
    t.f.fail_next(Failure::new("POST", &format!("/workspaces/{}/changes", t.ws), 503, "unavailable", "Down for a moment."));
    let _ = workspaces::send_now(&t.b.st);
    let drift = cloud_check(&t);
    assert!(!drift, "a row with a change waiting isn't counted as drift");
    assert_eq!(t.b.task(&t.first).title, "Not sent yet", "and stays as B wrote it");
}

fn cloud_check(t: &Two) -> bool {
    workspaces::check_copy(&t.b.st, &t.kade).unwrap().differs()
}

// ---- away too long, the audit heads, Review ----

#[test]
fn away_too_long_loads_the_copy_again_and_reads_the_feed_on_from_there() {
    let t = two();
    t.a.patch(&t.first, TaskPatch { title: Some("Renamed while B was away".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    let last = t.f.workspace_changes(&t.ws).iter().filter_map(|c| c["seq"].as_i64()).max().unwrap();
    t.f.forget_changes(&t.ws, last);
    workspaces::pull(&t.b.st, &t.ws).unwrap();
    assert_eq!(t.b.task(&t.first).title, "Renamed while B was away", "410 too_old: the rows came again");
    t.a.patch(&t.second, TaskPatch { title: Some("After the reload".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    workspaces::pull(&t.b.st, &t.ws).unwrap();
    assert_eq!(t.b.task(&t.second).title, "After the reload", "and the feed goes on from there");
}

#[test]
fn the_audit_heads_are_kept_for_an_owner_and_a_member_cant_read_them() {
    let t = two();
    t.f.add_audit_head(&t.ws, "2026-12-16", 4, "hash-16", "sig-16");
    t.f.add_audit_head(&t.ws, "2026-12-17", 9, "hash-17", "sig-17");
    assert_eq!(workspaces::keep_audit_heads(&t.a.st, &t.ws).unwrap(), 2);
    assert_eq!(workspaces::keep_audit_heads(&t.a.st, &t.ws).unwrap(), 0, "a day kept already isn't kept twice");
    assert_eq!(gizai_core::cloud_copy::last_head_day(&t.a.st.db, &t.ws).unwrap().as_deref(), Some("2026-12-17"));
    let err = workspaces::keep_audit_heads(&t.b.st, &t.ws).unwrap_err();
    assert!(err.contains("Your role in Yotech can't do this."), "{err}");
}

#[test]
fn a_review_card_assigned_to_your_member_actor_needs_you() {
    let t = two();
    let b_member = workspaces::members_of(&t.b.st, &t.ws).unwrap().into_iter().find(|m| m.is_you).unwrap().member_id;
    let review = t.a.st.db.read(|c| Ok(c.query_row(
        "SELECT id FROM workflow_states WHERE team_id = (SELECT team_id FROM projects WHERE id = ?1) AND category = 'review' AND deleted_at IS NULL",
        [&t.kade], |r| r.get::<_, String>(0))?)).unwrap();
    // A reads the members again (the members.changed ring does it in the app): B is an actor there now
    workspaces::sync_members(&t.a.st, &t.ws).unwrap();
    t.a.patch(&t.second, TaskPatch { assignee_id: Some(b_member.clone()), ..Default::default() }).unwrap();
    tasks::move_to(&t.a.st.db, &t.a.st.you_id, &t.second, &review, "a0").unwrap();
    t.settle();
    assert_eq!(t.b.task(&t.second).assignee_id.as_deref(), Some(b_member.as_str()));
    let b_needs: Vec<String> = tasks::needs_you(&t.b.st.db, &t.b.st.you_id).unwrap().into_iter().map(|c| c.id).collect();
    assert!(b_needs.contains(&t.second), "B's Review card needs B: {b_needs:?}");
    let a_needs: Vec<String> = tasks::needs_you(&t.a.st.db, &t.a.st.you_id).unwrap().into_iter().map(|c| c.id).collect();
    assert!(!a_needs.contains(&t.second), "and not A: {a_needs:?}");
}

// ---- the property test ----

/// A small xorshift, so each seed plays the same edits.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.next() % 100 < pct
    }
}

/// A project's rows as the schema shares them, each field as the schema lists it (numbers as numbers): (tbl, row) sorted.
fn shared_rows(rows: &BTreeMap<String, Vec<Value>>) -> BTreeMap<String, Vec<String>> {
    let schema = SharingSchema::load().unwrap();
    let mut out = BTreeMap::new();
    for (tbl, list) in rows {
        let Some(t) = schema.table(tbl) else { continue };
        let mut norm: Vec<String> = list.iter().filter_map(Value::as_object).map(|m| {
            let fields: Vec<(String, Value)> = t.columns().into_iter().map(|c| {
                let v = match m.get(c) {
                    None | Some(Value::Null) => Value::Null,
                    Some(Value::Number(n)) => n.as_f64().map(Value::from).unwrap_or(Value::Null),
                    Some(Value::Bool(b)) => Value::from(f64::from(u8::from(*b))),
                    Some(v) => v.clone(),
                };
                (c.to_string(), v)
            }).collect();
            serde_json::to_string(&fields).unwrap()
        }).collect();
        norm.sort();
        if !norm.is_empty() {
            out.insert(tbl.clone(), norm);
        }
    }
    out
}

fn rows_here(s: &Side, project: &str) -> BTreeMap<String, Vec<String>> {
    shared_rows(&s.st.db.read(|c| cloud_share::project_rows(c, project)).unwrap())
}

fn play(seed: u64, steps: usize) {
    let t = two();
    let mut rng = Rng(seed);
    let mut offline = [false, false];
    let mut cards: Vec<String> = vec![t.first.clone(), t.second.clone()];
    let states = t.a.states(&t.kade);
    assert_eq!(states, t.b.states(&t.kade), "the same columns on both");
    let label_a = gizai_core::labels::save(&t.a.st.db, &t.a.st.you_id, None, "qa-random", None).unwrap();
    let mut log = Vec::new();
    for step in 0..steps {
        let who = rng.below(2);
        let s = if who == 0 { &t.a } else { &t.b };
        let name = if who == 0 { "A" } else { "B" };
        // cards this side has now (a card made on the other side arrives after a read)
        let here: Vec<String> = cards.iter().filter(|c| s.has_task(c)).cloned().collect();
        let pick = |rng: &mut Rng| here[rng.below(here.len())].clone();
        match rng.below(10) {
            0 | 1 => {
                let made = tasks::create(&s.st.db, &s.st.you_id, TaskInput { project_id: t.kade.clone(), title: format!("{name} card {step}"), ..Default::default() });
                let id = made.unwrap_or_else(|e| panic!("seed {seed}: {name} can't make a card at step {step}: {e}\n{}", log.join("\n")));
                cards.push(id.clone());
                log.push(format!("{step}: {name} makes {id}"));
            }
            2 | 3 if !here.is_empty() => {
                let id = pick(&mut rng);
                let _ = s.patch(&id, TaskPatch { title: Some(format!("{name} title {step}")), ..Default::default() });
                log.push(format!("{step}: {name} renames {id}"));
            }
            4 if !here.is_empty() => {
                let id = pick(&mut rng);
                let _ = s.patch(&id, TaskPatch { description_md: Some(format!("{name} description {step}")), ..Default::default() });
                log.push(format!("{step}: {name} describes {id}"));
            }
            5 if !here.is_empty() => {
                let id = pick(&mut rng);
                let to = &states[rng.below(states.len())];
                let _ = tasks::move_to(&s.st.db, &s.st.you_id, &id, to, &format!("a{step:04}"));
                log.push(format!("{step}: {name} moves {id}"));
            }
            6 if !here.is_empty() => {
                let id = pick(&mut rng);
                let _ = comments::add(&s.st.db, &s.st.you_id, &id, &format!("{name} says {step}"), None);
                log.push(format!("{step}: {name} comments on {id}"));
            }
            7 if !here.is_empty() && who == 0 => {
                let id = pick(&mut rng);
                let _ = tasks::set_labels(&s.st.db, &s.st.you_id, &id, vec![label_a.clone()]);
                log.push(format!("{step}: {name} labels {id}"));
            }
            7 if here.len() >= 2 => {
                let (x, y) = (pick(&mut rng), pick(&mut rng));
                if x != y {
                    let _ = builds_on::add(&s.st.db, &s.st.you_id, &x, &y);
                    log.push(format!("{step}: {name} {x} builds on {y}"));
                }
            }
            8 if !here.is_empty() => {
                let id = pick(&mut rng);
                let _ = s.patch(&id, TaskPatch { assignee_id: Some(s.st.you_id.clone()), ..Default::default() });
                log.push(format!("{step}: {name} takes {id}"));
            }
            _ => {
                offline[who] = !offline[who];
                log.push(format!("{step}: {name} {}", if offline[who] { "goes offline" } else { "is back online" }));
            }
        }
        if !offline[who] && rng.chance(40) {
            if rng.chance(20) {
                t.f.fail_next(Failure::new("POST", &format!("/workspaces/{}/changes", t.ws), 503, "unavailable", "Down for a moment."));
                log.push(format!("{step}: the server fails {name}'s next send"));
            }
            let _ = workspaces::send_now(&s.st);
            let _ = workspaces::pull(&s.st, &t.ws);
        }
    }
    t.settle();
    let log = log.join("\n");
    let (ra, rb) = (rows_here(&t.a, &t.kade), rows_here(&t.b, &t.kade));
    if ra != rb {
        let tables: Vec<&String> = ra.keys().chain(rb.keys()).collect();
        for tbl in tables {
            if ra.get(tbl) != rb.get(tbl) {
                let (la, lb) = (ra.get(tbl).cloned().unwrap_or_default(), rb.get(tbl).cloned().unwrap_or_default());
                let only_a: Vec<&String> = la.iter().filter(|r| !lb.contains(r)).collect();
                let only_b: Vec<&String> = lb.iter().filter(|r| !la.contains(r)).collect();
                eprintln!("{tbl}: only on A {only_a:#?}\n only on B {only_b:#?}");
            }
        }
        panic!("seed {seed}: A and B differ after settling\n{log}");
    }
    let server: BTreeMap<String, Vec<Value>> = t.f.workspace_rows(&t.ws);
    let rs = shared_rows(&server);
    for (tbl, list) in &ra {
        assert_eq!(rs.get(tbl), Some(list), "seed {seed}: {tbl} differs from Hersir Cloud's\n{log}");
    }
    let numbers: Vec<String> = t.a.project_cards(&t.kade).into_iter().map(|(_, n)| n).collect();
    let mut unique = numbers.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), numbers.len(), "seed {seed}: two cards with one number: {numbers:?}\n{log}");
    assert!(numbers.iter().all(|n| !tasks::is_unnumbered(n)), "seed {seed}: a card without its number: {numbers:?}\n{log}");
    for s in [&t.a, &t.b] {
        let left: Vec<OutboxItemView> = s.waiting().into_iter().filter(|o| o.refused.is_none()).collect();
        assert!(left.is_empty(), "seed {seed}: changes still waiting: {left:?}\n{log}");
    }
    assert!(!workspaces::check_copy(&t.b.st, &t.kade).unwrap().differs(), "seed {seed}: the daily check finds no drift\n{log}");
}

#[test]
fn two_hersirs_end_equal_after_random_edits_offline_and_online() {
    for seed in [0x9E37_79B9_7F4A_7C15, 0xD1B5_4A32_D192_ED03, 0x2545_F491_4F6C_DD1D, 0x1234_5678_9ABC_DEF1] {
        play(seed, 60);
    }
}

// ---- HT-186: as hersir-cloud's PROTOCOL.md has it ----

#[test]
fn a_second_edit_of_your_own_before_reading_the_feed_isnt_refused_and_a_stale_one_of_someone_else_is() {
    let t = two();
    let text = |s: &str| TaskPatch { description_md: Some(s.into()), ..Default::default() };
    // two of B in a row, each sent, the feed not read in between
    t.b.patch(&t.first, text("B's first words")).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    t.b.patch(&t.first, text("B's second words")).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    assert!(t.b.waiting().is_empty(), "{:?}", t.b.waiting());
    // and two that wait together
    t.b.patch(&t.first, text("B's third words")).unwrap();
    t.b.patch(&t.first, text("B's fourth words")).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    assert!(t.b.waiting().is_empty(), "{:?}", t.b.waiting());
    assert_eq!(t.f.workspace_row(&t.ws, "tasks", &t.first).unwrap()["body"]["description_md"], "B's fourth words");
    // A never read them: its text is refused, B's stays
    t.a.patch(&t.first, text("A's words")).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    assert_eq!(t.a.waiting().len(), 1, "{:?}", t.a.waiting());
    assert_eq!(t.a.task(&t.first).description_md, "B's fourth words");
    // once A has read the feed, its next one goes
    workspaces::pull(&t.a.st, &t.ws).unwrap();
    t.a.patch(&t.first, text("A's words, after reading")).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    assert_eq!(t.f.workspace_row(&t.ws, "tasks", &t.first).unwrap()["body"]["description_md"], "A's words, after reading");
}

#[test]
fn changes_wait_while_the_workspaces_plan_is_over_and_go_once_it_is_on_again() {
    let t = two();
    for ended in ["read_only", "lapsed"] {
        t.f.set_workspace_plan(&t.ws, ended, None);
        let title = format!("Written while {ended}");
        t.b.patch(&t.first, TaskPatch { title: Some(title.clone()), ..Default::default() }).unwrap();
        assert_eq!(workspaces::send_now(&t.b.st), Ok(0), "nothing taken, nothing refused, no error");
        let out = t.b.waiting();
        assert!(!out.is_empty() && out.iter().all(|o| o.refused.is_none()), "{ended}: {out:?}");
        assert_eq!(t.b.task(&t.first).title, title, "it stays as written here");
        t.f.set_workspace_plan(&t.ws, "active", Some(5));
        t.settle();
        assert!(t.b.waiting().is_empty(), "{:?}", t.b.waiting());
        assert_eq!(t.a.task(&t.first).title, title);
    }
}

#[test]
fn a_project_no_longer_shared_goes_from_the_copy_and_stays_on_the_computer_it_lives_on() {
    let t = two();
    let own = projects::create(&t.b.st.db, &t.b.st.you_id, ProjectInput {
        name: "Bo's own".into(), key: "BO".into(), repo_path: Some(t.b.dir.path().join("own").to_string_lossy().to_string()), ..Default::default()
    }).unwrap();
    let mine = t.b.card(&own, "Not shared");
    workspaces::unshare(&t.a.st, &t.kade).unwrap();
    workspaces::pull(&t.b.st, &t.ws).unwrap();
    assert!(workspaces::shared(&t.b.st).unwrap().is_empty());
    assert!(!t.b.has_task(&t.first) && !t.b.has_task(&t.second), "B's copy went");
    assert!(t.b.has_task(&mine), "B's own project stays");
    assert!(t.b.dir.path().join("kade-clone").is_dir(), "B's folder stays");
    assert!(t.a.has_task(&t.first) && t.a.has_task(&t.second), "A keeps its project");
    assert!(workspaces::shared(&t.a.st).unwrap().is_empty());
}

#[test]
fn an_agent_as_assignee_stays_on_its_computer_and_a_members_edit_doesnt_take_it_away() {
    let t = two();
    let team = projects::get(&t.a.st.db, &t.kade).unwrap().team_id.unwrap();
    let agent = gizai_core::team::add_agent(&t.a.st.db, &t.a.st.you_id, &team, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    t.a.patch(&t.first, TaskPatch { assignee_id: Some(agent.clone()), ..Default::default() }).unwrap();
    t.settle();
    assert!(t.a.waiting().is_empty(), "{:?}", t.a.waiting());
    let got = serde_json::to_string(&t.f.workspace_received(&t.ws)).unwrap();
    assert!(!got.contains(&agent), "Hersir Cloud knows only members");
    t.b.patch(&t.first, TaskPatch { title: Some("Renamed on B".into()), ..Default::default() }).unwrap();
    t.settle();
    assert_eq!(t.a.task(&t.first).title, "Renamed on B");
    assert_eq!(t.a.task(&t.first).assignee_id.as_deref(), Some(agent.as_str()));
}

#[test]
fn a_comment_on_a_card_held_back_for_a_secret_waits_with_it_and_both_go_once_the_secret_is_out() {
    let t = two();
    let card = tasks::create(&t.b.st.db, &t.b.st.you_id, TaskInput { project_id: t.kade.clone(), title: "Sign-in keys".into(),
        description_md: concat!("Use sk-ant", "-api03-Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2Io4").into(), ..Default::default() }).unwrap();
    comments::add(&t.b.st.db, &t.b.st.you_id, &card, "Please check", None).unwrap();
    t.settle();
    assert!(!serde_json::to_string(&t.f.workspace_received(&t.ws)).unwrap().contains("sk-ant-"), "the secret never leaves");
    assert!(t.f.workspace_row(&t.ws, "tasks", &card).is_none());
    let out = t.b.waiting();
    assert!(!out.is_empty() && out.iter().all(|o| o.refused.is_some()), "the comment waits with its card, with the reason: {out:?}");
    // the text without the secret: both go by themselves
    t.b.patch(&card, TaskPatch { description_md: Some("The key is in the vault.".into()), ..Default::default() }).unwrap();
    t.settle();
    assert!(t.b.waiting().is_empty(), "{:?}", t.b.waiting());
    assert_eq!(t.a.task(&card).description_md, "The key is in the vault.");
    assert_eq!(comments::list(&t.a.st.db, &card).unwrap().iter().map(|c| c.body_md.as_str()).collect::<Vec<_>>(), ["Please check"]);
}
