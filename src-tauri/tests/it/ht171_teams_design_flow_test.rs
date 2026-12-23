// HT-171 QA: what this computer gives the screens of HT-134's design that HT-142 left (src-tauri/src/workspaces.rs,
// gizai-core's cloud_copy.rs and cloud_share.rs), against one fake Hersir Cloud with two Hersirs of their own data folders
// (as HT-139's tests): A owns Yotech and shares KADE; B is a member. No CLI runs.
// - Starts cards by itself (TD15): Open on this computer's columns send their next column (`next_state_id`), and
//   `open_shared_auto` sets a column's Auto here for the columns in `auto`, only on this computer (nothing goes up, A's
//   column stays as it was); a column that takes no agents (Backlog, Review), one without an agent picked and one without a
//   next column are refused with their sentence, and nothing of the project is written; `open_shared` (no `auto`) starts
//   none.
// - The outbox's entries (TC02, TC05, TC07's waiting changes): each says its refusal's code, its workspace, its card, its
//   table and row, and what you wrote: a card deleted while you wrote (`deleted`, "KADE-1 was deleted by …", your title), a
//   role refusal (`role`), a comment the secret check held back (`looks_secret`, on `comments` and the comment's id).
// - A teammate's run (TD22): `cloud_share::run_summaries` gives a card's run summaries newest first, with the fields the
//   card page reads.
// - You were removed (TC06): the window hears `workspace-removed` with the workspace's name, once.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_core::model::*;
use gizai_core::columns::{self, ColumnInput};
use gizai_core::{cloud_share, comments, projects, team, tasks};
use gizai_lib::cloud::{self, Config};
use gizai_lib::{AppState, runs, workspaces};

/// 3.6's private key shape, put together so no secret scanner takes this file for a key.
const ANTHROPIC_KEY: &str = concat!("sk-ant", "-api03-Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2Io4");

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
    heard: Arc<Mutex<Vec<String>>>,
}

impl Drop for Side {
    fn drop(&mut self) {
        workspaces::stop(&self.st);
    }
}

fn side(f: &FakeCloud, account_id: &str) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let h = heard.clone();
    st.notify = Arc::new(move |n| {
        if let runs::Note::WorkspaceRemoved(name) = n {
            h.lock().unwrap().push(name);
        }
    });
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    f.sign_in_as(account_id);
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    Side { st, dir, heard }
}

impl Side {
    fn card(&self, project: &str, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), ..Default::default() }).unwrap()
    }
    /// A column's Auto here, by its id.
    fn auto(&self, state: &str) -> bool {
        self.st.db.read(|c| Ok(c.query_row("SELECT auto FROM workflow_states WHERE id = ?1", [state], |r| r.get::<_, i64>(0))?)).unwrap() == 1
    }
    fn agent(&self, name: &str) -> String {
        let team_id = team::list(&self.st.db).unwrap()[0].id.clone();
        team::add_agent(&self.st.db, &self.st.you_id, &team_id, AgentInput { name: name.into(), role_key: "frontend".into(), ..Default::default() }).unwrap()
    }
}

/// A shares KADE with Yotech (one card, with a comment); B is a member who hasn't opened it yet, with a clone folder and an
/// agent of their own.
struct Two {
    f: FakeCloud,
    a: Side,
    b: Side,
    ws: String,
    kade: String,
    b_account: String,
    first: String,
    folder: String,
    agent: String,
}

fn two() -> Two {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner);
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let first = a.card(&kade, "Sign-in page");
    comments::add(&a.st.db, &a.st.you_id, &first, "First look", None).unwrap();
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).expect("shared");
    let b_account = f.add_account("bo@example.com").id;
    f.add_member(&ws, &b_account, "member");
    let b = side(&f, &b_account);
    let folder = b.dir.path().join("kade-clone");
    std::fs::create_dir_all(&folder).unwrap();
    let agent = b.agent("Frontend Agent");
    Two { f, a, b, ws, kade, b_account, first, folder: folder.to_string_lossy().to_string(), agent }
}

impl Two {
    /// KADE's columns as Open on this computer lists them on B: (id, name, category, next column).
    fn columns(&self) -> Vec<(String, String, String, Option<String>)> {
        let list = workspaces::projects_of(&self.b.st, &self.ws).expect("listed");
        let p = list.into_iter().find(|p| p.project_id == self.kade).expect("KADE listed");
        p.columns.into_iter().map(|c| (c.id, c.name, c.category, c.next_state_id)).collect()
    }
    fn column(&self, name: &str) -> (String, Option<String>) {
        let c = self.columns().into_iter().find(|c| c.1 == name).unwrap_or_else(|| panic!("no column {name}: {:?}", self.columns()));
        (c.0, c.3)
    }
    fn open(&self, columns: BTreeMap<String, Vec<String>>, auto: Vec<String>) -> Result<(), String> {
        workspaces::open_shared_auto(&self.b.st, &self.ws, &self.kade, &self.folder, columns, auto)
    }
}

// ---- Starts cards by itself (TD15) ----

#[test]
fn open_on_this_computer_lists_each_columns_next_column() {
    let t = two();
    let cols = t.columns();
    let names: Vec<&str> = cols.iter().map(|c| c.1.as_str()).collect();
    assert!(names.contains(&"To do") && names.contains(&"Backlog") && names.contains(&"Done"), "{names:?}");
    let (todo, next) = t.column("To do");
    let next = next.expect("To do has a next column");
    assert_ne!(next, todo);
    assert!(cols.iter().any(|c| c.0 == next), "its next column is one of the project's own: {cols:?}");
}

#[test]
fn a_column_ticked_starts_cards_by_itself_here_only_and_nothing_goes_up() {
    let t = two();
    let (todo, _) = t.column("To do");
    let (doing, _) = t.column("In progress");
    let columns = BTreeMap::from([(todo.clone(), vec![t.agent.clone()]), (doing.clone(), vec![t.agent.clone()])]);
    t.open(columns, vec![todo.clone()]).expect("opened with To do starting cards by itself");
    assert!(t.b.auto(&todo), "To do starts cards by itself on B");
    assert!(!t.b.auto(&doing), "In progress wasn't ticked");
    assert!(workspaces::outbox_items(&t.b.st).unwrap().is_empty(), "a column's Auto isn't shared: {:?}", workspaces::outbox_items(&t.b.st));
    // A's own column stays as A has it: Hersir Cloud's row has no auto, and A's isn't changed by B
    let a_auto = t.a.auto(&todo);
    workspaces::pull(&t.a.st, &t.ws).unwrap();
    assert_eq!(t.a.auto(&todo), a_auto);
    let row = t.f.workspace_row(&t.ws, "workflow_states", &todo).expect("To do on Hersir Cloud");
    assert!(row["body"].get("auto").is_none(), "{row}");
}

#[test]
fn open_without_auto_starts_no_column_by_itself() {
    let t = two();
    let (todo, _) = t.column("To do");
    workspaces::open_shared(&t.b.st, &t.ws, &t.kade, &t.folder, BTreeMap::from([(todo.clone(), vec![t.agent.clone()])])).expect("opened");
    for (id, name, _, _) in t.columns() {
        assert!(!t.b.auto(&id), "{name} doesn't start cards by itself");
    }
}

#[test]
fn a_column_that_cant_start_cards_by_itself_is_refused_with_its_sentence_and_nothing_is_written() {
    let t = two();
    let (todo, _) = t.column("To do");
    for name in ["Backlog", "Review"] {
        let (col, _) = t.column(name);
        let err = t.open(BTreeMap::from([(col.clone(), vec![t.agent.clone()])]), vec![col]).unwrap_err();
        assert!(err.contains(&format!("{name} can't start cards by itself: Backlog, Review, Done and Cancelled columns take no agents.")), "{err}");
    }
    // ticked without an agent picked
    let err = t.open(BTreeMap::new(), vec![todo.clone()]).unwrap_err();
    assert!(err.contains("Pick an agent for To do before it starts cards by itself."), "{err}");
    let err = t.open(BTreeMap::from([(todo.clone(), vec![])]), vec![todo.clone()]).unwrap_err();
    assert!(err.contains("Pick an agent for To do before it starts cards by itself."), "{err}");
    // a column that isn't the project's
    let err = t.open(BTreeMap::new(), vec!["not-a-column".into()]).unwrap_err();
    assert!(err.contains("Pick agents for this project's own columns."), "{err}");
    // nothing of KADE was written on B by any of them
    assert!(workspaces::shared(&t.b.st).unwrap().is_empty());
    assert!(projects::get(&t.b.st.db, &t.kade).is_err(), "KADE isn't on B");
    // and with a right one, it opens
    t.open(BTreeMap::from([(todo.clone(), vec![t.agent.clone()])]), vec![todo.clone()]).expect("opened");
    assert!(t.b.auto(&todo));
}

#[test]
fn a_column_without_a_next_column_is_refused() {
    let t = two();
    let (testing, _) = t.column("Testing");
    // A takes Testing's next column away, and B lists it so
    columns::set_column(&t.a.st.db, &t.a.st.you_id, &testing, ColumnInput { auto: Some(false), next_state_id: Some(String::new()), ..Default::default() })
        .unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    assert_eq!(t.column("Testing").1, None, "Testing has no next column now");
    let err = t.open(BTreeMap::from([(testing.clone(), vec![t.agent.clone()])]), vec![testing]).unwrap_err();
    assert!(err.contains("Testing can't start cards by itself: it has no next column for a finished card."), "{err}");
    assert!(workspaces::shared(&t.b.st).unwrap().is_empty());
}

// ---- the outbox's entries ----

#[test]
fn a_card_deleted_while_you_wrote_is_refused_as_deleted_with_its_card_and_your_text() {
    let t = two();
    let done = t.column("Done").0;
    t.open(BTreeMap::new(), vec![]).expect("opened");
    // A moves the card to Done and archives it; B, not having read the feed, renames it
    tasks::move_many(&t.a.st.db, &t.a.st.you_id, std::slice::from_ref(&t.first), &done, &[]).unwrap();
    tasks::archive(&t.a.st.db, &t.a.st.you_id, &t.first).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    tasks::update(&t.b.st.db, &t.b.st.you_id, &t.first, TaskPatch { title: Some("Sign-in page, with Google".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    let out = workspaces::outbox_items(&t.b.st).unwrap();
    let gone = out.iter().find(|o| o.error.as_deref() == Some("deleted")).unwrap_or_else(|| panic!("a deleted refusal: {out:?}"));
    let said = gone.refused.as_deref().unwrap();
    assert!(said.starts_with("KADE-1 was deleted by "), "{said}");
    assert_eq!(gone.task_id.as_deref(), Some(t.first.as_str()));
    assert_eq!(gone.workspace_id, t.ws);
    assert_eq!((gone.tbl.as_str(), gone.row_id.as_str()), ("tasks", t.first.as_str()));
    assert_eq!(gone.text.as_deref(), Some("Sign-in page, with Google"), "what you wrote, to copy");
}

#[test]
fn a_role_refusal_says_role_and_the_card_it_is_of() {
    let t = two();
    t.open(BTreeMap::new(), vec![]).expect("opened");
    t.f.set_role(&t.ws, &t.b_account, "viewer");
    tasks::update(&t.b.st.db, &t.b.st.you_id, &t.first, TaskPatch { description_md: Some("B's words".into()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    let out = workspaces::outbox_items(&t.b.st).unwrap();
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].error.as_deref(), Some("role"));
    assert_eq!(out[0].refused.as_deref(), Some("You can only view Yotech's projects now."));
    assert_eq!(out[0].task_id.as_deref(), Some(t.first.as_str()));
    assert_eq!(out[0].workspace_id, t.ws);
    assert_eq!(out[0].text.as_deref(), Some("B's words"));
}

#[test]
fn a_comment_the_secret_check_held_back_names_its_comment_and_card() {
    let t = two();
    t.open(BTreeMap::new(), vec![]).expect("opened");
    let comment = comments::add(&t.b.st.db, &t.b.st.you_id, &t.first, &format!("The key is {ANTHROPIC_KEY}"), None).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    let out = workspaces::outbox_items(&t.b.st).unwrap();
    let held = out.iter().find(|o| o.error.as_deref() == Some(cloud_share::LOOKS_SECRET)).unwrap_or_else(|| panic!("held back: {out:?}"));
    assert_eq!((held.tbl.as_str(), held.row_id.as_str()), ("comments", comment.as_str()));
    assert_eq!(held.task_id.as_deref(), Some(t.first.as_str()));
    assert_eq!(held.workspace_id, t.ws);
    // Keep it here drops its change; the comment stays on this computer
    workspaces::drop_item(&t.b.st, &held.id).unwrap();
    assert!(workspaces::outbox_items(&t.b.st).unwrap().iter().all(|o| o.id != held.id));
    assert!(comments::list(&t.b.st.db, &t.first).unwrap().iter().any(|c| c.id == comment));
}

#[test]
fn a_waiting_change_has_no_error_yet() {
    let t = two();
    t.open(BTreeMap::new(), vec![]).expect("opened");
    tasks::update(&t.b.st.db, &t.b.st.you_id, &t.first, TaskPatch { title: Some("Waits".into()), ..Default::default() }).unwrap();
    let out = workspaces::outbox_items(&t.b.st).unwrap();
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!((out[0].refused.as_deref(), out[0].error.as_deref()), (None, None));
    assert_eq!(out[0].task_id.as_deref(), Some(t.first.as_str()));
}

// ---- a teammate's run ----

#[test]
fn a_cards_run_summaries_come_newest_first_with_what_the_card_page_reads() {
    let t = two();
    t.open(BTreeMap::new(), vec![]).expect("opened");
    t.b.st.db.write(None, |w| {
        let c = w.conn();
        c.execute("INSERT INTO run_summaries(run_id, task_id, agent_name, agent_role, member_id, computer_name, cli, model, started_at, ended_at, status,
                                             outcome, summary, branch)
                   VALUES ('r-old', ?1, 'QA Agent', 'qa', 'm-ana', 'PC', 'claude_code', 'claude-opus-5-5', 1000, 2000, 'done', 'qa_failed', 'Two fail', NULL),
                          ('r-new', ?1, 'Frontend Agent', 'frontend', 'm-ben', 'MacBook', 'claude_code', 'claude-opus-5-5', 5000, NULL, 'running', NULL, NULL,
                           'hersir/kade-1-sign-in')", [&t.first])?;
        c.execute("INSERT INTO run_summaries(run_id, task_id, agent_name, computer_name, status) VALUES ('r-other', 'another-card', 'X', 'PC', 'done')", [])?;
        Ok(())
    }).unwrap();
    let list = cloud_share::run_summaries(&t.b.st.db, &t.first).unwrap();
    assert_eq!(list.iter().map(|r| r.run_id.as_str()).collect::<Vec<_>>(), vec!["r-new", "r-old"]);
    let r = &list[0];
    assert_eq!((r.agent_name.as_str(), r.member_id.as_deref(), r.computer_name.as_str()), ("Frontend Agent", Some("m-ben"), "MacBook"));
    assert_eq!((r.cli.as_deref(), r.model.as_deref(), r.started_at, r.ended_at, r.status.as_str()),
               (Some("claude_code"), Some("claude-opus-5-5"), Some(5000), None, "running"));
    assert_eq!(r.branch.as_deref(), Some("hersir/kade-1-sign-in"));
    // camelCased for the window (types.ts' RunSummary)
    let v = serde_json::to_value(r).unwrap();
    for k in ["runId", "taskId", "agentName", "agentRole", "memberId", "computerName", "cli", "model", "startedAt", "endedAt", "status", "outcome",
              "summary", "branch"] {
        assert!(v.get(k).is_some(), "{k} in {v}");
    }
    assert!(cloud_share::run_summaries(&t.b.st.db, "no-such-card").unwrap().is_empty());
}

// ---- Assigned to you by (TD21) ----

/// TD21's "Assigned to you by Ana Ruiz" comes from the card's activity on your computer (SharedRun's `assigner`): the last
/// change of the card that set `assigneeId` to you, with the name of who made it. The card is assigned on the teammate's
/// computer (A) and arrives on yours (B) from Hersir Cloud's feed: its activity there has to say both.
#[test]
fn an_assignment_from_a_teammates_computer_says_in_your_activity_who_made_it() {
    let t = two();
    t.open(BTreeMap::new(), vec![]).expect("opened");
    let b_members = workspaces::members_of(&t.b.st, &t.ws).unwrap();
    let b_you = b_members.iter().find(|m| m.is_you).expect("B's member").actor_id.clone();
    let a_name = b_members.iter().find(|m| !m.is_you).expect("A's member, on B").name.clone();
    workspaces::members_of(&t.a.st, &t.ws).unwrap();
    tasks::update(&t.a.st.db, &t.a.st.you_id, &t.first, TaskPatch { assignee_id: Some(b_you.clone()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.a.st).unwrap();
    workspaces::pull(&t.b.st, &t.ws).unwrap();
    assert_eq!(tasks::get(&t.b.st.db, &t.first).unwrap().assignee_id.as_deref(), Some(b_you.as_str()), "assigned to B on B");
    let activity = tasks::activity(&t.b.st.db, &t.first).unwrap();
    let last = activity.iter().rev().find(|a| a.table == "tasks" && a.diff.to_string().contains(&b_you))
        .unwrap_or_else(|| panic!("the assignment in B's activity: {activity:?}"));
    // the assignee, under the key the desktop's activity uses (`assigneeId`, as a change made here has it) or the column's
    let to = last.diff.get("assigneeId").or_else(|| last.diff.get("assignee_actor_id")).and_then(|v| v.as_str());
    assert_eq!(to, Some(b_you.as_str()), "{last:?}");
    assert_eq!(last.actor_name.as_deref(), Some(a_name.as_str()), "who assigned it: {last:?}");
}

// ---- you were removed (TC06) ----

#[test]
fn a_removed_member_hears_workspace_removed_with_its_name_once() {
    let t = two();
    t.open(BTreeMap::new(), vec![]).expect("opened");
    assert!(t.b.heard.lock().unwrap().is_empty());
    t.f.remove_member(&t.ws, &t.b_account);
    workspaces::pull(&t.b.st, &t.ws).unwrap();
    assert!(workspaces::shared(&t.b.st).unwrap().is_empty(), "KADE is gone from B");
    assert_eq!(*t.b.heard.lock().unwrap(), vec!["Yotech".to_string()]);
    // A, who stays, hears nothing
    assert!(t.a.heard.lock().unwrap().is_empty());
}

#[test]
fn the_workspace_removed_event_carries_the_name() {
    let (event, payload) = runs::Note::WorkspaceRemoved("Yotech".into()).event();
    assert_eq!(event, "workspace-removed");
    assert_eq!(payload, serde_json::json!({ "name": "Yotech" }));
}
