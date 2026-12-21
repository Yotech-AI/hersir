// HT-169 QA: a shared project's labels on a member's computer that has labels with the same names (gizai-core's
// cloud_copy.rs, src-tauri/src/workspaces.rs), against one fake Hersir Cloud with Hersirs of their own data folders, as
// HT-139's and HT-142's tests; no CLI runs. Every new Hersir has its own `backend`, `bug`, `frontend` and `qa`.
// - Open on this computer: no `UNIQUE constraint failed: labels.org_id, labels.name`; the copy's cards carry the member's
//   own label with the shared label's name; a label the member doesn't have comes as the shared label; a removed label of
//   the member's with the name gives it up; the daily check finds no drift.
// - The feed: the workspace's rename, colour change and removal of a merged label, and a card's label added or taken,
//   reach the copy; the member's own label keeps its name and colour, and their own projects keep their labels.
// - Going up: a label the member adds to a shared card reaches the sharing computer as the same label; the member's
//   rename of their own merged label stays on their computer.
// - Two workspaces that both bring `bug` map to the member's one `bug`; leaving a workspace keeps the member's labels.
use std::collections::BTreeMap;
use std::time::Duration;

use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_core::model::*;
use gizai_core::{labels, projects, tasks};
use gizai_lib::cloud::{self, Config};
use gizai_lib::{AppState, workspaces};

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
    /// The live label with this name here.
    fn label(&self, name: &str) -> String {
        labels::find(&self.st.db, name).unwrap().unwrap_or_else(|| panic!("no label {name}")).id
    }
    /// A label's row here, removed ones too: (name, colour, removed).
    fn label_row(&self, id: &str) -> (String, Option<String>, bool) {
        self.st.db.read(|c| Ok(c.query_row("SELECT name, color, deleted_at IS NOT NULL FROM labels WHERE id = ?1", [id],
                                           |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)).unwrap()
    }
    /// A card's labels here, as (id, name), by name.
    fn card_labels(&self, card: &str) -> Vec<(String, String)> {
        self.st.db.read(|c| {
            let mut s = c.prepare("SELECT l.id, l.name FROM task_labels tl JOIN labels l ON l.id = tl.label_id \
                                   WHERE tl.task_id = ?1 AND tl.deleted_at IS NULL ORDER BY l.name")?;
            Ok(s.query_map([card], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap()
    }
    fn card_label_names(&self, card: &str) -> Vec<String> {
        self.card_labels(card).into_iter().map(|(_, n)| n).collect()
    }
    /// Every live label here: (id, name, colour), by name.
    fn all_labels(&self) -> Vec<(String, String, Option<String>)> {
        labels::list(&self.st.db).unwrap().into_iter().map(|l| (l.id, l.name, l.color)).collect()
    }
    fn waiting(&self) -> Vec<(String, Option<String>)> {
        workspaces::outbox_items(&self.st).unwrap().into_iter().map(|o| (o.what, o.refused)).collect()
    }
    fn set(&self, card: &str, ids: &[&str]) {
        tasks::set_labels(&self.st.db, &self.st.you_id, card, ids.iter().map(|s| s.to_string()).collect()).unwrap();
    }
}

/// A owns Yotech and shares KADE: `first` carries A's `bug`, `second` A's `backend`, `third` A's own `design` (a label B
/// doesn't have). B, a member, has its own project MINE with a card carrying B's `bug`, and opens KADE as a copy.
struct Two {
    f: FakeCloud,
    a: Side,
    b: Side,
    ws: String,
    b_account: String,
    first: String,
    second: String,
    third: String,
    mine_card: String,
    /// B's own labels before it opened KADE: (id, name, colour).
    b_before: Vec<(String, String, Option<String>)>,
}

fn two_with(before_open: impl FnOnce(&Side)) -> Two {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner);
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some(a.dir.path().join("kade").to_string_lossy().to_string()),
        ..Default::default()
    }).unwrap();
    let first = a.card(&kade, "Sign-in page");
    let second = a.card(&kade, "Password reset");
    let third = a.card(&kade, "Logo");
    let design = labels::save(&a.st.db, &a.st.you_id, None, "design", Some("#22c55e")).unwrap();
    a.set(&first, &[&a.label("bug")]);
    a.set(&second, &[&a.label("backend")]);
    a.set(&third, &[&design]);
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).expect("shared");
    let b_account = f.add_account("bo@example.com").id;
    f.add_member(&ws, &b_account, "member");
    let b = side(&f, &b_account);
    let mine = projects::create(&b.st.db, &b.st.you_id, ProjectInput { name: "Mine".into(), key: "MINE".into(), ..Default::default() }).unwrap();
    let mine_card = b.card(&mine, "My own card");
    b.set(&mine_card, &[&b.label("bug"), &b.label("backend")]);
    before_open(&b);
    let b_before = b.all_labels();
    let folder = b.dir.path().join("kade-clone");
    std::fs::create_dir_all(&folder).unwrap();
    workspaces::open_shared(&b.st, &ws, &kade, &folder.to_string_lossy(), BTreeMap::new())
        .expect("B, with its own backend, bug, frontend and qa, opens KADE");
    Two { f, a, b, ws, b_account, first, second, third, mine_card, b_before }
}

fn two() -> Two {
    two_with(|_| {})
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
    /// B's own labels and its own project's card are as they were before B opened KADE.
    fn bs_own_unchanged(&self) {
        let now: Vec<_> = self.b.all_labels().into_iter().filter(|l| self.b_before.iter().any(|b| b.0 == l.0)).collect();
        assert_eq!(now, self.b_before, "B's own labels keep their names and colours");
        assert_eq!(self.b.card_label_names(&self.mine_card), ["backend", "bug"], "B's own project keeps its labels");
        let ids: Vec<String> = self.b.card_labels(&self.mine_card).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [self.b.label("backend"), self.b.label("bug")]);
    }
    fn nothing_left(&self) {
        for (name, s) in [("A", &self.a), ("B", &self.b)] {
            assert!(s.waiting().is_empty(), "{name}'s outbox: {:?}", s.waiting());
        }
    }
}

// ---- open on this computer ----

#[test]
fn a_second_hersir_with_its_own_default_labels_opens_the_shared_project_and_its_cards_carry_their_labels() {
    let t = two();
    // the copy's cards: B's own bug and backend, A's design as the shared label
    assert_eq!(t.b.card_labels(&t.first), [(t.b.label("bug"), "bug".to_string())]);
    assert_eq!(t.b.card_labels(&t.second), [(t.b.label("backend"), "backend".to_string())]);
    assert_eq!(t.b.card_labels(&t.third), [(t.a.label("design"), "design".to_string())], "a label B didn't have comes with its shared id");
    assert_ne!(t.a.label("bug"), t.b.label("bug"), "each Hersir seeded its own bug");
    // one label per name on B
    let names: Vec<String> = t.b.all_labels().into_iter().map(|l| l.1).collect();
    assert_eq!(names, ["backend", "bug", "design", "frontend", "qa"]);
    assert_eq!(t.b.label_row(&t.a.label("design")).1.as_deref(), Some("#22c55e"));
    t.bs_own_unchanged();
    // nothing goes up for the merge, and the daily check finds the copy equal
    workspaces::send_now(&t.b.st).unwrap();
    t.nothing_left();
    let drift = workspaces::check_copy(&t.b.st, &t.first_project()).unwrap();
    assert!(!drift.differs(), "a merged label isn't drift: {drift:?}");
}

#[test]
fn a_removed_label_of_the_members_with_the_shared_name_gives_the_name_up() {
    let t = two_with(|b| {
        let old = labels::save(&b.st.db, &b.st.you_id, None, "design", Some("#000000")).unwrap();
        labels::remove(&b.st.db, &b.st.you_id, &old).unwrap();
    });
    assert_eq!(t.b.card_labels(&t.third), [(t.a.label("design"), "design".to_string())]);
    assert_eq!(t.b.label_row(&t.a.label("design")).1.as_deref(), Some("#22c55e"), "the shared design, not the removed one");
}

impl Two {
    fn first_project(&self) -> String {
        tasks::get(&self.a.st.db, &self.first).unwrap().project_id.expect("KADE")
    }
}

// ---- the feed: the workspace's changes to a merged label ----

#[test]
fn the_workspaces_label_changes_reach_the_copy_and_never_change_the_members_own_label() {
    let t = two();
    let (a_bug, a_backend, b_bug, b_backend) = (t.a.label("bug"), t.a.label("backend"), t.b.label("bug"), t.b.label("backend"));

    // a card's label added and taken on A
    t.a.set(&t.second, &[&a_backend, &a_bug]);
    t.settle();
    assert_eq!(t.b.card_labels(&t.second), [(b_backend.clone(), "backend".into()), (b_bug.clone(), "bug".into())]);
    t.a.set(&t.second, &[&a_bug]);
    t.settle();
    assert_eq!(t.b.card_labels(&t.second), [(b_bug.clone(), "bug".into())]);

    // a label the workspace didn't know yet (A's qa) arrives merged with B's qa
    t.a.set(&t.third, &[&t.a.label("design"), &t.a.label("qa")]);
    t.settle();
    assert_eq!(t.b.card_labels(&t.third), [(t.a.label("design"), "design".into()), (t.b.label("qa"), "qa".into())]);

    // A's colour change of a merged label isn't taken by B's own label
    labels::save(&t.a.st.db, &t.a.st.you_id, Some(&a_bug), "bug", Some("#123456")).unwrap();
    t.settle();
    assert_eq!(t.b.card_labels(&t.first), [(b_bug.clone(), "bug".into())]);

    // A renames its bug: B's copy cards carry a label with the new name, B's own bug keeps its name
    labels::save(&t.a.st.db, &t.a.st.you_id, Some(&a_bug), "defect", None).unwrap();
    t.settle();
    assert_eq!(t.b.card_label_names(&t.first), ["defect"]);
    assert_eq!(t.b.card_label_names(&t.second), ["defect"]);
    let defect = t.b.label("defect");
    assert_ne!(defect, b_bug);
    assert_eq!(t.b.label_row(&b_bug).0, "bug");
    // the renamed label here has the workspace's colour (#123456 since the change above), as A and Hersir Cloud have it
    assert_eq!(t.a.label_row(&a_bug).1.as_deref(), Some("#123456"));
    assert_eq!(t.b.label_row(&defect).1.as_deref(), Some("#123456"), "B's defect has the workspace's colour, not B's bug's");

    // A removes its backend (on no card now) and its design (on third): the copy's card loses design
    labels::remove(&t.a.st.db, &t.a.st.you_id, &t.a.label("design")).unwrap();
    t.settle();
    assert_eq!(t.b.card_label_names(&t.third), ["qa"]);

    // A removes its qa, merged with B's: the copy's card loses it, B's qa stays
    labels::remove(&t.a.st.db, &t.a.st.you_id, &t.a.label("qa")).unwrap();
    t.settle();
    assert!(t.b.card_labels(&t.third).is_empty(), "{:?}", t.b.card_labels(&t.third));
    assert!(!t.b.label_row(&t.b.label("qa")).2, "B's qa stays");

    t.bs_own_unchanged();
    t.nothing_left();
    let drift = workspaces::check_copy(&t.b.st, &t.first_project()).unwrap();
    assert!(!drift.differs(), "no drift after the feed: {drift:?}");
}

// ---- going up: labels the member puts on a shared card ----

#[test]
fn a_label_the_member_adds_to_a_shared_card_reaches_the_sharing_computer_as_the_same_label() {
    let t = two();
    let (a_bug, b_bug) = (t.a.label("bug"), t.b.label("bug"));
    // B's own bug (merged with the workspace's) goes up as A's bug
    t.b.set(&t.second, &[&t.b.label("backend"), &b_bug]);
    t.settle();
    assert_eq!(t.a.card_labels(&t.second), [(t.a.label("backend"), "backend".into()), (a_bug.clone(), "bug".into())]);
    let on_server = t.f.workspace_row(&t.ws, "task_labels", &format!("{},{}", t.second, a_bug)).expect("Hersir Cloud has it by A's bug");
    assert_eq!(on_server["deleted"], false);
    assert!(t.f.workspace_row(&t.ws, "task_labels", &format!("{},{}", t.second, b_bug)).is_none(), "never B's own id");

    // B's frontend, which the workspace didn't know: on A it is A's frontend
    t.b.set(&t.first, &[&b_bug, &t.b.label("frontend")]);
    t.settle();
    assert_eq!(t.a.card_label_names(&t.first), ["bug", "frontend"]);
    assert_eq!(t.a.card_labels(&t.first)[1].0, t.a.label("frontend"));
    let a_names: Vec<String> = t.a.all_labels().into_iter().map(|l| l.1).collect();
    assert_eq!(a_names, ["backend", "bug", "design", "frontend", "qa"], "no second frontend on A");

    // B takes bug off: gone on A too
    t.b.set(&t.second, &[&t.b.label("backend")]);
    t.settle();
    assert_eq!(t.a.card_label_names(&t.second), ["backend"]);
    t.nothing_left();
    t.bs_own_unchanged();
}

#[test]
fn the_members_rename_of_their_own_merged_label_stays_on_their_computer() {
    let t = two();
    let (a_bug, b_bug) = (t.a.label("bug"), t.b.label("bug"));
    labels::save(&t.b.st.db, &t.b.st.you_id, Some(&b_bug), "my bug", Some("#abcdef")).unwrap();
    t.settle();
    assert_eq!(t.a.label_row(&a_bug), ("bug".to_string(), Some("#f2706b".to_string()), false), "A's bug as it was");
    assert_eq!(t.f.workspace_row(&t.ws, "labels", &a_bug).unwrap()["body"]["name"], "bug", "and Hersir Cloud's");
    assert!(t.b.waiting().is_empty(), "nothing waits or is refused: {:?}", t.b.waiting());
    // B's own label is B's: the copy's card shows it as B named it
    assert_eq!(t.b.card_labels(&t.first), [(b_bug.clone(), "my bug".into())]);
    // and a card's label B adds still goes as A's bug
    t.b.set(&t.second, &[&b_bug]);
    t.settle();
    assert_eq!(t.a.card_labels(&t.second), [(a_bug, "bug".into())]);
}

// ---- two workspaces, and leaving one ----

#[test]
fn two_workspaces_that_bring_bug_both_map_to_the_members_one_bug_and_leaving_keeps_it() {
    let t = two();
    // C owns Acme and shares ACME, whose card carries C's bug
    let c_account = t.f.add_account("cy@example.com").id;
    let c = side(&t.f, &c_account);
    let acme = projects::create(&c.st.db, &c.st.you_id, ProjectInput { name: "Acme site".into(), key: "ACME".into(), ..Default::default() }).unwrap();
    let acme_card = c.card(&acme, "Home page");
    c.set(&acme_card, &[&c.label("bug")]);
    let ws2 = t.f.add_workspace(&c_account, "Acme").id;
    workspaces::share(&c.st, &acme, &ws2).expect("C shares ACME");
    t.f.add_member(&ws2, &t.b_account, "member");
    let folder = t.b.dir.path().join("acme-clone");
    std::fs::create_dir_all(&folder).unwrap();
    workspaces::open_shared(&t.b.st, &ws2, &acme, &folder.to_string_lossy(), BTreeMap::new()).expect("B opens ACME too");
    let b_bug = t.b.label("bug");
    assert_eq!(t.b.card_labels(&acme_card), [(b_bug.clone(), "bug".into())]);
    assert_eq!(t.b.card_labels(&t.first), [(b_bug.clone(), "bug".into())]);

    // B's bug on a card of each goes up as each workspace's own bug
    let acme_second = c.card(&acme, "About page");
    workspaces::send_now(&c.st).unwrap();
    workspaces::pull(&t.b.st, &ws2).unwrap();
    t.b.set(&acme_second, &[&b_bug]);
    t.b.set(&t.third, &[&t.a.label("design"), &b_bug]);
    workspaces::send_now(&t.b.st).unwrap();
    workspaces::pull(&c.st, &ws2).unwrap();
    t.settle();
    assert_eq!(c.card_labels(&acme_second), [(c.label("bug"), "bug".into())]);
    assert_eq!(t.a.card_label_names(&t.third), ["bug", "design"]);
    assert_eq!(t.a.card_labels(&t.third)[0].0, t.a.label("bug"));

    // B leaves Yotech: KADE's copy goes, B's bug stays for ACME and B's own project
    t.f.remove_member(&t.ws, &t.b_account);
    let _ = workspaces::pull(&t.b.st, &t.ws);
    assert!(workspaces::shared(&t.b.st).unwrap().iter().all(|p| p.workspace_id != t.ws), "KADE's copy is gone");
    assert_eq!(t.b.label("bug"), b_bug);
    assert_eq!(t.b.card_labels(&acme_card), [(b_bug.clone(), "bug".into())]);
    t.bs_own_unchanged();
}

// ---- the workspace's colour of a merged label (second round) ----

impl Two {
    /// B's map of the workspace's merged labels (the `cloud_label_map` setting), for this workspace.
    fn b_label_map(&self) -> serde_json::Value {
        let all: Option<serde_json::Value> = gizai_core::settings::get(&self.b.st.db, "cloud_label_map").unwrap();
        all.and_then(|m| m.get(&self.ws).cloned()).unwrap_or(serde_json::Value::Null)
    }
    fn no_drift(&self, when: &str) {
        let drift = workspaces::check_copy(&self.b.st, &self.first_project()).unwrap();
        assert!(!drift.differs(), "no drift {when}: {drift:?}");
    }
}

#[test]
fn a_rename_with_a_colour_in_one_change_gives_the_copys_label_that_colour_and_later_colours_follow() {
    let t = two();
    let (a_bug, b_bug) = (t.a.label("bug"), t.b.label("bug"));
    let b_bug_row = t.b.label_row(&b_bug);
    labels::save(&t.a.st.db, &t.a.st.you_id, Some(&a_bug), "defect", Some("#00ff00")).unwrap();
    t.settle();
    let defect = t.b.label("defect");
    assert_ne!(defect, b_bug);
    assert_eq!(t.b.card_labels(&t.first), [(defect.clone(), "defect".into())]);
    assert_eq!(t.b.label_row(&defect).1.as_deref(), Some("#00ff00"), "the rename's own colour");
    assert_eq!(t.b.label_row(&b_bug), b_bug_row, "B's bug keeps its name and colour");
    t.no_drift("after a rename with a colour");

    // the label is the shared one's own row now: a later colour change of it is taken
    labels::save(&t.a.st.db, &t.a.st.you_id, Some(&a_bug), "defect", Some("#0000ff")).unwrap();
    t.settle();
    assert_eq!(t.b.label_row(&t.b.label("defect")).1.as_deref(), Some("#0000ff"));
    assert_eq!(t.b.label_row(&b_bug), b_bug_row);
    t.bs_own_unchanged();
    t.nothing_left();
    t.no_drift("after a later colour change");
}

#[test]
fn a_rename_of_a_merged_label_to_a_name_the_member_has_moves_the_copys_cards_to_the_members_label() {
    // B has a label of its own, urgent, that A doesn't have
    let t = two_with(|b| {
        labels::save(&b.st.db, &b.st.you_id, None, "urgent", Some("#ff8800")).unwrap();
    });
    let (a_bug, b_bug, b_urgent) = (t.a.label("bug"), t.b.label("bug"), t.b.label("urgent"));
    let b_urgent_row = t.b.label_row(&b_urgent);
    labels::save(&t.a.st.db, &t.a.st.you_id, Some(&a_bug), "urgent", None).unwrap();
    t.settle();
    assert_eq!(t.b.card_labels(&t.first), [(b_urgent.clone(), "urgent".into())], "B's own urgent");
    assert_eq!(t.b.label_row(&b_urgent), b_urgent_row, "B's urgent keeps its colour");
    assert_eq!(t.b.label_row(&b_bug).0, "bug", "B's bug isn't renamed");
    let names: Vec<String> = t.b.all_labels().into_iter().map(|l| l.1).collect();
    assert_eq!(names, ["backend", "bug", "design", "frontend", "qa", "urgent"], "no second urgent on B");
    t.bs_own_unchanged();
    t.no_drift("after a rename to a name B has");

    // B's urgent on another copy card goes up as A's renamed label
    t.b.set(&t.second, &[&t.b.label("backend"), &b_urgent]);
    t.settle();
    assert_eq!(t.a.card_labels(&t.second), [(t.a.label("backend"), "backend".into()), (a_bug.clone(), "urgent".into())]);
    assert!(t.f.workspace_row(&t.ws, "task_labels", &format!("{},{}", t.second, b_urgent)).is_none(), "never B's own id");
    t.nothing_left();
}

#[test]
fn a_colour_change_then_a_removal_of_a_merged_label_leaves_the_members_label_and_no_kept_colour() {
    let t = two();
    let (a_bug, b_bug) = (t.a.label("bug"), t.b.label("bug"));
    let b_bug_row = t.b.label_row(&b_bug);
    labels::save(&t.a.st.db, &t.a.st.you_id, Some(&a_bug), "bug", Some("#123456")).unwrap();
    t.settle();
    assert_eq!(t.b.label_row(&b_bug), b_bug_row, "a colour alone isn't taken by B's bug");
    assert_eq!(t.b.card_labels(&t.first), [(b_bug.clone(), "bug".into())], "the copy's card keeps B's bug");
    assert_eq!(t.b_label_map()["color"][&a_bug], "#123456", "the workspace's colour is kept: {}", t.b_label_map());
    t.no_drift("after a colour change");

    labels::remove(&t.a.st.db, &t.a.st.you_id, &a_bug).unwrap();
    t.settle();
    assert!(t.b.card_labels(&t.first).is_empty(), "the copy's card loses it: {:?}", t.b.card_labels(&t.first));
    assert_eq!(t.b.label_row(&b_bug), b_bug_row, "B's bug stays as it was");
    let map = t.b_label_map();
    assert!(map.get("color").and_then(|c| c.get(&a_bug)).is_none(), "no kept colour left: {map}");
    assert!(map.get("here").and_then(|c| c.get(&a_bug)).is_none(), "the merge ended: {map}");
    t.bs_own_unchanged();
    t.nothing_left();
    t.no_drift("after the removal");
}
