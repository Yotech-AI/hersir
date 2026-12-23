// HT-140 QA: Take and claims (src-tauri/src/claims.rs, gizai-core's cloud_claims.rs, the fake Hersir Cloud's claims), with
// two Hersirs on one fake Hersir Cloud: A owns the workspace Yotech and shares KADE from its computer ("Ana's PC"); B is a
// member with KADE open as a copy ("Bo's laptop"). Each has its own data folder; no real CLI runs (both point claude_bin at
// the fake Claude Code, also for a run the queue starts after a Take).
// - Two takes of one card at once: exactly one wins; the other gets "Taken by <name> on <computer>" and leaves the card.
// - Only the computer that took a card runs it: the other's dispatcher refuses to start it, its queue and board check leave
//   it, and its Chief's board check is refused when it acts on it.
// - A card assigned to you by someone else waits for your Take; one you assign to yourself is taken once Hersir Cloud took
//   the change; one you made here is yours without a Take; one assigned here to another member is let go.
// - Offline: no Take and no start; a run going on goes on; a run whose claim lapsed while offline and another member took
//   the card stops, keeps its worktree and branch, and says so (3.3).
// - The fake server's lease: renew, release, 409 claimed for another computer, the audit events and claim.changed.
use std::collections::BTreeMap;
use std::time::Duration;

use gizai_cloud_client::fake::{self, Failure, FakeCloud};
use gizai_core::model::*;
use gizai_core::{cloud_claims, projects, settings, tasks, team};
use gizai_lib::cloud::{self, Config};
use gizai_lib::{AppState, claims, tools, workspaces};
use serde_json::json;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = gizai_agents::os::command("git").args(args).current_dir(dir).status().unwrap().success();
    assert!(ok, "git {args:?}");
}

/// A folder with one commit on main.
fn git_repo(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "Kade\n").unwrap();
    git(dir, &["add", "README.md"]);
    git(dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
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

fn side(f: &FakeCloud, account_id: &str, computer: &str) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    // never a real CLI: a run the queue starts after a Take gets the fake Claude Code
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    gizai_core::devices::rename(&st.db, computer).unwrap();
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    f.sign_in_as(account_id);
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    Side { st, dir }
}

impl Side {
    fn task(&self, id: &str) -> Task {
        tasks::get(&self.st.db, id).unwrap()
    }
    fn ident(&self, id: &str) -> String {
        self.task(id).identifier
    }
    fn mine(&self, id: &str) -> bool {
        cloud_claims::mine(&self.st.db, id).unwrap()
    }
    /// Hersir Cloud can't be reached from this computer (nothing answers there).
    fn offline(&self, f: &FakeCloud) {
        let _ = f;
        self.st.cloud.set_config(Config { server: "http://127.0.0.1:9".into(), client_id: cloud::CLIENT_ID.into(), entitlement_key: None });
    }
    fn online(&self, f: &FakeCloud) {
        self.st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    }
    fn team_of(&self, project: &str) -> String {
        self.st.db.read(|c| Ok(c.query_row("SELECT team_id FROM projects WHERE id = ?1", [project], |r| r.get(0))?)).unwrap()
    }
    /// The member's name in the workspace, as this computer has it.
    fn member_name(&self, ws: &str, you: bool) -> String {
        workspaces::members_of(&self.st, ws).unwrap().into_iter().find(|m| m.is_you == you).unwrap().name
    }
    /// A (Backlog) card's hold, as a run puts one: the board check makes it a finding.
    fn hold(&self, id: &str) {
        self.st.db.write(None, |w| {
            w.conn().execute("UPDATE tasks SET hold = 'needs_decision', hold_reason = 'Which export format?', hold_at = ?2 WHERE id = ?1",
                             rusqlite::params![id, gizai_core::ids::now_ms()])?;
            Ok(())
        }).unwrap();
    }
    fn findings_on(&self, id: &str) -> usize {
        let cx = gizai_lib::board::context(&self.st, gizai_core::ids::now_ms());
        gizai_core::board::check(&self.st.db, &cx).unwrap().into_iter().filter(|f| f.task_id == id).count()
    }
}

struct Two {
    f: FakeCloud,
    a: Side,
    b: Side,
    ws: String,
    kade: String,
    owner: String,
    /// Three cards made on A before KADE was shared (Backlog): KADE-1, KADE-2 and KADE-3 (its description makes the fake
    /// Claude Code hang until stopped).
    cards: Vec<String>,
}

fn two() -> Two {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner, "Ana's PC");
    let a_repo = a.dir.path().join("kade-folder");
    git_repo(&a_repo);
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some(a_repo.to_string_lossy().to_string()), ..Default::default()
    }).unwrap();
    let mut cards = vec![];
    for (title, desc) in [("Sign-in page", ""), ("Password reset", ""), ("Export invoices", "FAKE_HANG")] {
        cards.push(tasks::create(&a.st.db, &a.st.you_id, TaskInput { project_id: kade.clone(), title: title.into(), description_md: desc.into(),
            ..Default::default() }).unwrap());
    }
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).expect("shared");
    let bo = f.add_account("bo@example.com").id;
    f.add_member(&ws, &bo, "member");
    let b = side(&f, &bo, "Bo's laptop");
    let folder = b.dir.path().join("kade-clone");
    git_repo(&folder);
    workspaces::open_shared(&b.st, &ws, &kade, &folder.to_string_lossy(), BTreeMap::new()).expect("opened on B");
    // both know both members (members as actors)
    workspaces::members_of(&a.st, &ws).unwrap();
    workspaces::members_of(&b.st, &ws).unwrap();
    Two { f, a, b, ws, kade, owner, cards }
}

impl Two {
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
    fn claim(&self, task: &str) -> Option<serde_json::Value> {
        self.f.claim_of(&self.ws, task)
    }
    fn events(&self) -> Vec<(String, String)> {
        self.f.workspace_claim_events(&self.ws).into_iter().map(|(k, t, _)| (k, t)).collect()
    }
}

// ---- two takes at once ----

#[test]
fn two_takes_of_one_card_at_once_exactly_one_wins_and_the_other_hears_taken_by_name_on_computer() {
    let t = two();
    for card in &t.cards[..2] {
        let (ra, rb) = std::thread::scope(|s| {
            let a = s.spawn(|| claims::take(&t.a.st, card));
            let b = s.spawn(|| claims::take(&t.b.st, card));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!(ra.is_ok() != rb.is_ok(), "exactly one take wins: A {ra:?}, B {rb:?}");
        let (winner, loser, err, won, device) = match (&ra, &rb) {
            (Ok(c), Err(e)) => (&t.a, &t.b, e.clone(), c.clone(), "Ana's PC"),
            (Err(e), Ok(c)) => (&t.b, &t.a, e.clone(), c.clone(), "Bo's laptop"),
            _ => unreachable!(),
        };
        let name = loser.member_name(&t.ws, false);
        assert_eq!(err, format!("Taken by {name} on {device}"), "the other hears whose it is");
        assert_eq!(err, claims::taken_by(&name, device));
        assert!(won.is_yours && won.device_name == device && won.task_id == *card, "{won:?}");
        assert!(won.expires_at > gizai_core::ids::now_ms() + 29 * 60 * 1000, "a 30-minute lease: {won:?}");

        // the winner's card; the loser's agents leave it
        assert!(winner.mine(card));
        assert!(!loser.mine(card), "the loser's queue, board check and Coordinator leave it");
        let seen = claims::card_claim(&loser.st, card).unwrap().expect("the loser knows whose it is");
        assert!(!seen.is_yours && seen.device_name == device, "{seen:?}");
        assert_eq!(claims::before_run(&winner.st, card).unwrap().map(|c| c.task_id), Some(card.clone()));
        assert_eq!(claims::before_run(&loser.st, card).unwrap_err(), err, "the loser's dispatcher doesn't start it");

        // Hersir Cloud holds the winner's claim, and logged one take
        let c = t.claim(card).unwrap();
        assert_eq!((c["device_name"].as_str(), c["live"].as_bool()), (Some(device), Some(true)));
        assert_eq!(t.events().iter().filter(|(k, id)| k == "claim.taken" && id == card).count(), 1, "{:?}", t.events());
    }
}

// ---- only the computer that took a card runs it ----

// Unix only: the dispatcher is given the fake Claude Code, a shell script Windows can't start
#[cfg(unix)]
#[tokio::test]
async fn only_the_computer_that_took_a_card_runs_it_and_the_others_dispatcher_queue_board_check_and_chief_leave_it() {
    let t = two();
    let card = t.cards[0].clone();
    let ident = t.a.ident(&card);
    // made on A for A: A's to act on without a Take; on B (made by another member) not until B's Take
    assert!(t.a.mine(&card));
    assert!(!t.b.mine(&card));
    assert_eq!(claims::before_run(&t.b.st, &card).unwrap_err(), claims::take_first(&ident));

    // B takes it: A doesn't know yet, and its dispatcher learns it from Hersir Cloud's 409 claimed
    claims::take(&t.b.st, &card).expect("B takes it");
    let b_name = t.a.member_name(&t.ws, false);
    let agent = team::add_agent(&t.a.st.db, &t.a.st.you_id, &t.a.team_of(&t.kade), AgentInput { name: "Backend Agent".into(),
        role_key: "backend".into(), ..Default::default() }).unwrap();
    let err = gizai_lib::runs::start(&t.a.st, &card, Some(agent.clone()), Some(FAKE.into()), "manual").await.err().expect("A doesn't start it");
    assert!(err.contains(&format!("Taken by {b_name} on Bo's laptop")), "{err}");
    let runs: i64 = t.a.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM runs WHERE task_id = ?1", [&card], |r| r.get(0))?)).unwrap();
    assert_eq!(runs, 0, "no run of it on A");
    assert!(!t.a.st.data_dir.join("worktrees").join("KADE").join(&ident).exists(), "no worktree made on A");
    assert!(!t.a.mine(&card), "from then on A's agents leave it");
    assert_eq!(t.claim(&card).unwrap()["device_name"], "Bo's laptop", "B's claim stands");

    // A's queue leaves it in an Auto column, while it starts A's other card there
    let (label, todo): (String, String) = t.a.st.db.read(|c| Ok((
        c.query_row("SELECT id FROM labels WHERE name = 'backend'", [], |r| r.get(0))?,
        c.query_row("SELECT id FROM workflow_states WHERE team_id = ?1 AND name = 'To do' AND deleted_at IS NULL", [t.a.team_of(&t.kade)], |r| r.get(0))?,
    ))).unwrap();
    // the queue isn't woken by these core writes (and claude_bin is the fake one), so nothing starts here
    for c in [&card, &t.cards[1]] {
        tasks::set_labels(&t.a.st.db, &t.a.st.you_id, c, vec![label.clone()]).unwrap();
        tasks::move_to(&t.a.st.db, &t.a.st.you_id, c, &todo, "a0").unwrap();
    }
    let waiting = gizai_core::workflow::waiting_for(&t.a.st.db, &agent).unwrap();
    assert!(!waiting.contains(&card), "B's card isn't in A's queue: {waiting:?}");
    assert!(waiting.contains(&t.cards[1]), "A's own card is: {waiting:?}");
    // A's board check (and heartbeat) see no finding on B's card, and see one on A's own (a held card the queue leaves)
    t.a.hold(&card);
    t.a.hold(&t.cards[1]);
    assert!(gizai_core::workflow::waiting_for(&t.a.st.db, &agent).unwrap().is_empty(), "held cards wait");
    assert_eq!(t.a.findings_on(&card), 0, "B's card is no finding on A");
    assert_eq!(t.a.findings_on(&t.cards[1]), 1, "A's own card is");

    // A's Chief's board check may read B's card but not act on it; on A's own card it may
    let lead = team::add_agent(&t.a.st.db, &t.a.st.you_id, &t.a.team_of(&t.kade), AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let e = tools::call_check(&t.a.st, &lead, "check-run", "comment_on_task", json!({"task": ident, "body_md": "Picking this up"})).await.unwrap_err();
    assert_eq!(e, tools::not_taken_here(&ident));
    assert!(gizai_core::comments::list(&t.a.st.db, &card).unwrap().is_empty(), "nothing changed");
    tools::call_check(&t.a.st, &lead, "check-run", "get_task", json!({"task": ident})).await.expect("it may read it");
    tools::call_check(&t.a.st, &lead, "check-run", "comment_on_task", json!({"task": t.a.ident(&t.cards[1]), "body_md": "Looked at"})).await
        .expect("on A's own card it acts");
}

// ---- assigned by someone else, by yourself, made here ----

#[test]
fn a_card_assigned_to_you_by_someone_else_waits_for_your_take_and_one_you_assign_yourself_is_taken_at_once() {
    let t = two();
    let b_member = workspaces::members_of(&t.b.st, &t.ws).unwrap().into_iter().find(|m| m.is_you).unwrap().member_id;
    let (by_a, by_b) = (t.cards[0].clone(), t.cards[1].clone());

    // A assigns KADE-1 to B's member: on B it waits for B's Take
    tasks::update(&t.a.st.db, &t.a.st.you_id, &by_a, TaskPatch { assignee_id: Some(b_member.clone()), ..Default::default() }).unwrap();
    t.settle();
    assert_eq!(t.b.task(&by_a).assignee_id.as_deref(), Some(b_member.as_str()));
    assert!(!t.b.mine(&by_a), "assigned to B by A: not B's before B's Take");
    assert_eq!(claims::before_run(&t.b.st, &by_a).unwrap_err(), claims::take_first(&t.b.ident(&by_a)));
    assert!(t.claim(&by_a).is_none(), "nothing was claimed");
    assert!(claims::card_claim(&t.b.st, &by_a).unwrap().is_none());
    // B's Take: it is B's
    let c = claims::take(&t.b.st, &by_a).expect("B takes it");
    assert!(c.is_yours && c.device_name == "Bo's laptop", "{c:?}");
    assert!(t.b.mine(&by_a));
    assert!(claims::before_run(&t.b.st, &by_a).unwrap().is_some(), "and it starts as usual");

    // B assigns KADE-2 to itself in Hersir: taken once Hersir Cloud took the change, with no Take
    assert!(!t.b.mine(&by_b));
    tasks::update(&t.b.st.db, &t.b.st.you_id, &by_b, TaskPatch { assignee_id: Some(t.b.st.you_id.clone()), ..Default::default() }).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    assert!(t.b.mine(&by_b), "assigned to yourself: taken at once");
    let held = claims::card_claim(&t.b.st, &by_b).unwrap().expect("a claim");
    assert!(held.is_yours, "{held:?}");
    assert_eq!(t.claim(&by_b).unwrap()["device_name"], "Bo's laptop", "Hersir Cloud gave B the claim");
    assert!(claims::before_run(&t.b.st, &by_b).unwrap().is_some(), "it starts as usual");

    // a card B makes on its copy is B's without a Take (made here for you)
    let made = tasks::create(&t.b.st.db, &t.b.st.you_id, TaskInput { project_id: t.kade.clone(), title: "Two-factor".into(), ..Default::default() }).unwrap();
    t.settle();
    assert!(t.b.mine(&made), "made here for you");
    assert!(!t.a.mine(&made), "on A it was made by another member: not A's");

    // B assigns its KADE-2 to A's member here: it is let go, and Hersir Cloud's claim released
    let a_member = workspaces::members_of(&t.b.st, &t.ws).unwrap().into_iter().find(|m| !m.is_you).unwrap().member_id;
    tasks::update(&t.b.st.db, &t.b.st.you_id, &by_b, TaskPatch { assignee_id: Some(a_member), ..Default::default() }).unwrap();
    workspaces::send_now(&t.b.st).unwrap();
    assert!(!t.b.mine(&by_b), "assigned to another member: B's agents leave it");
    assert!(t.claim(&by_b).is_none(), "released on Hersir Cloud");
    assert!(t.events().contains(&("claim.released".to_string(), by_b.clone())), "{:?}", t.events());
}

#[test]
fn release_lets_the_card_go_and_a_take_after_it_gets_it_back() {
    let t = two();
    let card = t.cards[0].clone();
    claims::take(&t.b.st, &card).unwrap();
    claims::release(&t.b.st, &card).expect("released");
    assert!(!t.b.mine(&card));
    assert!(t.claim(&card).is_none());
    assert!(claims::card_claim(&t.b.st, &card).unwrap().is_none(), "nothing is held now");
    // A, which made it, may take it now
    assert!(claims::take(&t.a.st, &card).unwrap().is_yours);
    assert_eq!(t.events(), vec![("claim.taken".to_string(), card.clone()), ("claim.released".to_string(), card.clone()), ("claim.taken".to_string(), card.clone())]);
    // a card of a project that isn't shared: refused, and nobody's claim
    let mine = projects::create(&t.a.st.db, &t.a.st.you_id, ProjectInput { name: "Home".into(), key: "HOME".into(), ..Default::default() }).unwrap();
    let home = tasks::create(&t.a.st.db, &t.a.st.you_id, TaskInput { project_id: mine, title: "Mine only".into(), ..Default::default() }).unwrap();
    assert_eq!(claims::take(&t.a.st, &home).unwrap_err(), claims::NOT_SHARED_CARD);
    assert!(claims::card_claim(&t.a.st, &home).unwrap().is_none());
    assert!(t.a.mine(&home), "a card of a project that isn't shared is always yours");
    assert!(claims::before_run(&t.a.st, &home).unwrap().is_none(), "and starts with no claim");
}

// ---- offline ----

#[test]
fn offline_no_shared_card_is_taken_or_started() {
    let t = two();
    let card = t.cards[0].clone();
    let ident = t.a.ident(&card);
    t.b.offline(&t.f);
    assert_eq!(claims::take(&t.b.st, &card).unwrap_err(), claims::take_offline(&ident));
    assert!(!t.b.mine(&card));
    t.b.online(&t.f);
    claims::take(&t.b.st, &card).unwrap();
    t.b.offline(&t.f);
    assert_eq!(claims::before_run(&t.b.st, &card).unwrap_err(), claims::start_offline(&ident), "taken, but no claim offline: it doesn't start");
    // Hersir Cloud down (a 503) counts the same
    t.b.online(&t.f);
    t.f.fail_next(Failure::new("POST", &format!("/workspaces/{}/claims", t.ws), 503, "unavailable", "Down for a moment."));
    assert_eq!(claims::before_run(&t.b.st, &card).unwrap_err(), claims::start_offline(&ident));
    assert!(claims::before_run(&t.b.st, &card).unwrap().is_some(), "online again, it starts");
}

// ---- a run, its claim, and a claim that lapsed while offline (3.3) ----

#[cfg(unix)]
#[tokio::test]
async fn a_run_claims_its_card_goes_on_offline_and_when_its_claim_lapsed_and_another_member_took_it_stops_keeps_its_branch_and_says_so() {
    let t = two();
    let card = t.cards[2].clone(); // FAKE_HANG: the run goes until it is stopped
    let ident = t.b.ident(&card);
    claims::take(&t.b.st, &card).unwrap();
    let agent = team::add_agent(&t.b.st.db, &t.b.st.you_id, &t.b.team_of(&t.kade), AgentInput { name: "Backend Agent".into(),
        role_key: "backend".into(), ..Default::default() }).unwrap();
    let (run_id, done) = gizai_lib::runs::start(&t.b.st, &card, Some(agent), Some(FAKE.into()), "manual").await.expect("B's run starts");

    // the claim names the run, on Hersir Cloud and here
    let c = t.claim(&card).unwrap();
    assert_eq!((c["run_id"].as_str(), c["device_name"].as_str(), c["live"].as_bool()), (Some(run_id.as_str()), Some("Bo's laptop"), Some(true)));
    assert_eq!(cloud_claims::of(&t.b.st.db, &card).unwrap().unwrap().run_id.as_deref(), Some(run_id.as_str()));

    // offline: the renewal can't go, and the run goes on
    t.b.offline(&t.f);
    claims::renew_due(&t.b.st, None);
    assert!(!done.is_finished(), "offline, the run goes on");

    // while B was offline the lease ran out, and A took the card
    t.f.lapse_claim(&t.ws, &card);
    t.f.take_as(&t.ws, &t.owner, "Ana's PC", &card);
    t.b.online(&t.f);
    claims::renew_due(&t.b.st, None);
    let summary = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the run stops").unwrap();
    assert_ne!(summary.status, "succeeded", "{summary:?}");

    // it says so, and its worktree and branch stay
    let a_name = t.b.member_name(&t.ws, false);
    let line = claims::lapsed(&ident, &a_name);
    assert_eq!(line, format!("Your run on {ident} went on while you were offline, but {a_name} took the card. Its branch is kept."));
    let run = gizai_core::runs::get(&t.b.st.db, &run_id).unwrap();
    let log = std::fs::read_to_string(&run.log_path).unwrap_or_default();
    assert!(log.contains(&line), "the run's log says so: {log}");
    let (wt, branch) = (run.worktree_path.clone().expect("a worktree"), run.branch.clone().expect("a branch"));
    assert!(std::path::Path::new(&wt).exists(), "its worktree stays: {wt}");
    let folder = t.b.dir.path().join("kade-clone");
    let branches = String::from_utf8(gizai_agents::os::command("git").args(["branch", "--list", &branch]).current_dir(&folder).output().unwrap().stdout).unwrap();
    assert!(branches.contains(&branch), "its branch stays: {branch} in {branches:?}");

    // the card is A's computer's now: B's agents leave it, and A's claim stands
    assert!(!t.b.mine(&card));
    let seen = claims::card_claim(&t.b.st, &card).unwrap().unwrap();
    assert!(!seen.is_yours && seen.device_name == "Ana's PC", "{seen:?}");
    assert_eq!(t.claim(&card).unwrap()["device_name"], "Ana's PC");
    assert!(t.events().contains(&("claim.expired".to_string(), card.clone())) || t.events().iter().filter(|(k, _)| k == "claim.taken").count() >= 2,
            "{:?}", t.events());
}

#[cfg(unix)]
#[tokio::test]
async fn a_run_that_ends_releases_its_claim_and_the_card_stays_taken_here() {
    let t = two();
    let card = t.cards[0].clone();
    claims::take(&t.b.st, &card).unwrap();
    let agent = team::add_agent(&t.b.st.db, &t.b.st.you_id, &t.b.team_of(&t.kade), AgentInput { name: "Backend Agent".into(),
        role_key: "backend".into(), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&t.b.st, &card, Some(agent), Some(FAKE.into())).await.expect("B's run");
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(t.claim(&card).is_none(), "released on Hersir Cloud as the run ended: {:?}", t.claim(&card));
    assert!(t.events().contains(&("claim.released".to_string(), card.clone())), "{:?}", t.events());
    let held = cloud_claims::of(&t.b.st.db, &card).unwrap().unwrap();
    assert!(held.yours && held.run_id.is_none(), "still taken here for its next run: {held:?}");
    assert!(t.b.mine(&card));
}

// ---- the fake server's lease ----

#[test]
fn hersir_clouds_claim_is_renewed_by_its_computer_and_refused_to_another() {
    let t = two();
    let card = t.cards[0].clone();
    claims::take(&t.b.st, &card).unwrap();
    let first = t.claim(&card).unwrap()["expires_at"].as_i64().unwrap();
    std::thread::sleep(Duration::from_millis(5));
    // a run of B claims it again: renewed, the same computer, no second take logged
    claims::before_run(&t.b.st, &card).unwrap();
    let again = t.claim(&card).unwrap()["expires_at"].as_i64().unwrap();
    assert!(again > first, "renewed: {first} → {again}");
    assert_eq!(t.events().len(), 1, "{:?}", t.events());
    // A's release can't let go of B's claim
    claims::release(&t.a.st, &card).unwrap();
    assert_eq!(t.claim(&card).unwrap()["device_name"], "Bo's laptop", "B's claim stands");
    assert!(!t.a.mine(&card));
    // a lapsed claim is anyone's: A takes it, the lapse is logged
    t.f.lapse_claim(&t.ws, &card);
    assert!(claims::take(&t.a.st, &card).unwrap().is_yours);
    assert!(t.events().contains(&("claim.expired".to_string(), card.clone())), "{:?}", t.events());
    assert_eq!(t.claim(&card).unwrap()["device_name"], "Ana's PC");
}
