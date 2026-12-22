// HT-170 QA: a computer sees another computer's Take without pressing Take (src-tauri/src/claims.rs `read`, `read_due`,
// `claim_changed`; gizai-core's `cloud_claims::keep_listed`; the fake Hersir Cloud's `GET /workspaces/{ws}/claims`), with
// two Hersirs on one fake Hersir Cloud: A owns the workspace Yotech and shares KADE from its computer ("Ana's PC"); B is a
// member with KADE open as a copy ("Bo's laptop"). Each has its own data folder; no CLI runs.
// - B takes a card: A's `cardClaim` names B's member and computer within a few seconds (the doorbell hears `claim.changed`,
//   the sender reads the list), A's agents leave the card, and `claims-changed` names the card on A; no Take on A.
// - B releases it: A forgets it. The claim lapses on the fake (`lapse`, no `claim.changed`): the next read forgets it.
// - A Hersir that starts after the take shows it at once (the sender's first read; opening the shared project reads too).
// - `keep_listed`: what this computer took stays its own; this computer's own listed claim isn't another's; a card let go
//   here that nobody holds stays let go; `only` keeps to the cards a `claim.changed` named; a failed read after a
//   `claim.changed` forgets another computer's claim of that card.
// - The fake's list: every role reads it, a lapsed claim isn't listed.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_cloud_client::Api;
use gizai_cloud_client::api::NewDevice;
use gizai_cloud_client::fake::{self, Failure, FakeCloud};
use gizai_cloud_client::keys::DeviceKeys;
use gizai_core::cloud_claims::{self, Listed};
use gizai_core::model::*;
use gizai_core::{ids, projects, tasks};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, RemoteChange};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, claims, workspaces};

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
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

struct Side {
    st: AppState,
    dir: tempfile::TempDir,
    /// The `claims-changed` events this Hersir sent, oldest first.
    notes: Arc<Mutex<Vec<Option<String>>>>,
}

impl Drop for Side {
    fn drop(&mut self) {
        workspaces::stop(&self.st);
        remote::stop(&self.st);
    }
}

fn side(f: &FakeCloud, account_id: &str, computer: &str) -> Side {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let notes: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let n = notes.clone();
    st.notify = Arc::new(move |note| {
        if let Note::ClaimsChanged(t) = note {
            n.lock().unwrap().push(t);
        }
    });
    gizai_core::devices::rename(&st.db, computer).unwrap();
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    f.sign_in_as(account_id);
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    Side { st, dir, notes }
}

impl Side {
    fn seen(&self, card: &str) -> Option<claims::CardClaim> {
        claims::card_claim(&self.st, card).unwrap()
    }
    fn mine(&self, card: &str) -> bool {
        cloud_claims::mine(&self.st.db, card).unwrap()
    }
    fn member(&self, ws: &str, you: bool) -> (String, String) {
        let m = workspaces::members_of(&self.st, ws).unwrap().into_iter().find(|m| m.is_you == you).unwrap();
        (m.member_id, m.name)
    }
    /// The doorbell up (it hears `claim.changed` and `ws.changed`) and the sender running, as the app runs them.
    fn listen(&self, f: &FakeCloud, name: &str) {
        remote::set(&self.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
        remote::start(&self.st);
        let id = self.st.db.device_id().to_ascii_lowercase();
        until(&format!("{name}'s doorbell connects"), Duration::from_secs(30), || (self.st.remote.connected() && f.online(&id)).then_some(()));
        workspaces::start(&self.st);
    }
    fn noted(&self, card: &str) -> bool {
        self.notes.lock().unwrap().iter().any(|n| n.as_deref() == Some(card) || n.is_none())
    }
}

struct Two {
    f: FakeCloud,
    a: Side,
    b: Side,
    ws: String,
    kade: String,
    /// Two cards made on A before KADE was shared.
    cards: Vec<String>,
}

fn two(open_on_b: bool) -> Two {
    let f = FakeCloud::start().unwrap();
    let owner = f.account().id;
    let a = side(&f, &owner, "Ana's PC");
    let kade = projects::create(&a.st.db, &a.st.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some(a.dir.path().join("kade").to_string_lossy().to_string()), ..Default::default()
    }).unwrap();
    let cards: Vec<String> = ["Sign-in page", "Password reset"].iter().map(|t| tasks::create(&a.st.db, &a.st.you_id, TaskInput {
        project_id: kade.clone(), title: t.to_string(), ..Default::default() }).unwrap()).collect();
    let ws = f.add_workspace(&owner, "Yotech").id;
    workspaces::share(&a.st, &kade, &ws).expect("shared");
    let bo = f.add_account("bo@example.com").id;
    f.add_member(&ws, &bo, "member");
    let b = side(&f, &bo, "Bo's laptop");
    let t = Two { f, a, b, ws, kade, cards };
    if open_on_b {
        t.open_on_b();
    }
    workspaces::members_of(&t.a.st, &t.ws).unwrap();
    t
}

impl Two {
    fn open_on_b(&self) {
        let folder = self.b.dir.path().join("kade-clone");
        std::fs::create_dir_all(&folder).unwrap();
        workspaces::open_shared(&self.b.st, &self.ws, &self.kade, &folder.to_string_lossy(), BTreeMap::new()).expect("opened on B");
        workspaces::members_of(&self.b.st, &self.ws).unwrap();
    }
}

// ---- criterion 2: B's Take shows on A within a few seconds, release and expiry clear it ----

#[test]
fn bs_take_shows_on_a_within_a_few_seconds_without_a_take_on_a_and_bs_release_clears_it() {
    let t = two(true);
    let card = t.cards[0].clone();
    t.a.listen(&t.f, "A");
    t.b.listen(&t.f, "B");
    assert!(t.a.seen(&card).is_none(), "nobody holds it yet");
    assert!(t.a.mine(&card), "made on A for A: A's to act on");
    let (b_member, b_name) = t.a.member(&t.ws, false);
    // the doorbell joins the workspace's channel once it is up: let the first reads settle before the take
    std::thread::sleep(Duration::from_secs(1));
    t.a.notes.lock().unwrap().clear();

    claims::take(&t.b.st, &card).expect("B takes it");
    let seen = until("B's Take shows on A", Duration::from_secs(5), || t.a.seen(&card));
    assert_eq!((seen.member_id.as_str(), seen.member_name.as_str(), seen.device_name.as_str(), seen.is_yours),
               (b_member.as_str(), b_name.as_str(), "Bo's laptop", false), "{seen:?}");
    assert_eq!(claims::taken_by(&seen.member_name, &seen.device_name), format!("Taken by {b_name} on Bo's laptop"));
    assert!(seen.expires_at > ids::now_ms() + 29 * 60 * 1000, "B's lease, as Hersir Cloud lists it: {seen:?}");
    until("claims-changed on A", Duration::from_secs(2), || t.a.noted(&card).then_some(()));
    // A's agents leave it, and A never asked for it
    assert!(!t.a.mine(&card), "A's queue, board check and Chief leave B's card");
    assert_eq!(claims::before_run(&t.a.st, &card).unwrap_err(), format!("Taken by {b_name} on Bo's laptop"));
    assert_eq!(t.f.claim_of(&t.ws, &card).unwrap()["device_name"], "Bo's laptop", "B's claim stands");
    let a_takes = t.f.workspace_claim_events(&t.ws).into_iter().filter(|(k, _, m)| k == "claim.taken" && *m != b_member).count();
    assert_eq!(a_takes, 0, "A pressed no Take");
    // the other card isn't touched
    assert!(t.a.seen(&t.cards[1]).is_none());
    assert!(t.a.mine(&t.cards[1]));

    // B lets it go: A forgets it within a few seconds, and it is A's again (made there for A)
    t.a.notes.lock().unwrap().clear();
    claims::release(&t.b.st, &card).expect("B releases it");
    until("B's release clears it on A", Duration::from_secs(5), || t.a.seen(&card).is_none().then_some(()));
    assert!(t.a.mine(&card), "nobody holds it: A's again");
    until("claims-changed on A after the release", Duration::from_secs(2), || t.a.noted(&card).then_some(()));
}

#[test]
fn a_claim_that_lapses_on_hersir_cloud_is_forgotten_at_the_next_read_and_one_whose_lease_ended_here_shows_no_more() {
    let t = two(true);
    let card = t.cards[0].clone();
    claims::take(&t.b.st, &card).expect("B takes it");
    // A reads the list (as on the renew clock): B's claim is kept
    claims::read(&t.a.st, &t.ws, None).expect("A reads the claims");
    assert_eq!(t.a.seen(&card).expect("kept on A").device_name, "Bo's laptop");
    assert!(!t.a.mine(&card));

    // the lease lapses on the fake (no claim.changed): not listed any more
    t.f.lapse_claim(&t.ws, &card);
    claims::read(&t.a.st, &t.ws, None).unwrap();
    assert!(t.a.seen(&card).is_none(), "lapsed: forgotten at the next read");
    assert!(cloud_claims::of(&t.a.st.db, &card).unwrap().is_none(), "dropped, not just hidden");
    assert!(t.a.mine(&card));

    // a claim known here whose lease ended (before any read) shows no more, and the queue may have the card again
    claims::take(&t.b.st, &card).expect("B takes it again");
    claims::read(&t.a.st, &t.ws, None).unwrap();
    assert!(t.a.seen(&card).is_some());
    let mut h = cloud_claims::of(&t.a.st.db, &card).unwrap().unwrap();
    h.expires_at = ids::now_ms() - 1;
    cloud_claims::edit(&t.a.st.db, |m| {
        m.insert(card.clone(), h.clone());
    }).unwrap();
    assert!(t.a.seen(&card).is_none(), "its lease ended: cardClaim shows nothing");
    assert!(cloud_claims::tidy(&t.a.st.db).unwrap() >= 1, "tidy drops it");
    // the list still has B's live claim: the next read shows it again
    claims::read(&t.a.st, &t.ws, None).unwrap();
    assert_eq!(t.a.seen(&card).expect("shown again").device_name, "Bo's laptop");
}

// ---- criterion 3: a Hersir that starts after the take shows it at once ----

#[test]
fn a_hersir_that_starts_after_the_take_shows_it_at_once() {
    let t = two(true);
    let card = t.cards[0].clone();
    claims::take(&t.b.st, &card).expect("B takes it while A's sender isn't running");
    assert!(t.a.seen(&card).is_none(), "A hasn't read anything yet");
    // A starts (its sender, no doorbell): the first round reads the claims
    workspaces::start(&t.a.st);
    let seen = until("B's Take shows on A at its start", Duration::from_secs(5), || t.a.seen(&card));
    assert_eq!(seen.device_name, "Bo's laptop");
    assert!(!t.a.mine(&card));
}

#[test]
fn opening_a_shared_project_after_the_take_shows_it_at_once() {
    let t = two(false);
    let card = t.cards[0].clone();
    // A takes its own card before B opens the project
    assert!(claims::take(&t.a.st, &card).expect("A takes it").is_yours);
    t.open_on_b();
    let seen = t.b.seen(&card).expect("B sees A's Take as soon as the project opens");
    let (a_member, a_name) = t.b.member(&t.ws, false);
    assert_eq!((seen.member_id.as_str(), seen.device_name.as_str(), seen.is_yours), (a_member.as_str(), "Ana's PC", false), "{seen:?}");
    assert_eq!(claims::before_run(&t.b.st, &card).unwrap_err(), claims::taken_by(&a_name, "Ana's PC"));
    assert!(t.b.seen(&t.cards[1]).is_none(), "A's other card, nobody's claim");
}

// ---- keep_listed: what is this computer's stays its own ----

#[test]
fn what_this_computer_took_stays_its_own_and_its_own_listed_claim_is_not_another_computers() {
    let t = two(true);
    let card = t.cards[0].clone();
    let mine = claims::take(&t.a.st, &card).expect("A takes it");
    // A reads the list, which names A's own claim: it stays A's, with no event
    t.a.notes.lock().unwrap().clear();
    claims::read(&t.a.st, &t.ws, None).unwrap();
    let held = cloud_claims::of(&t.a.st.db, &card).unwrap().unwrap();
    assert!(held.yours, "{held:?}");
    assert!(t.a.mine(&card));
    assert!(t.a.notes.lock().unwrap().is_empty(), "nothing moved: {:?}", t.a.notes.lock().unwrap());

    // a listed claim that names A's member and A's computer name isn't another computer's, even when this computer
    // doesn't know it (its record gone here)
    let (a_member, _) = t.a.member(&t.ws, true);
    cloud_claims::forget(&t.a.st.db, &card).unwrap();
    let own = Listed { task_id: card.clone(), member_id: a_member.clone(), device_name: "ana's pc ".into(), expires_at: mine.expires_at };
    let moved = cloud_claims::keep_listed(&t.a.st.db, &t.ws, Some(&a_member), "Ana's PC", &[own], None).unwrap();
    assert!(moved.is_empty(), "{moved:?}");
    assert!(cloud_claims::of(&t.a.st.db, &card).unwrap().is_none(), "not kept as another computer's");

    // the same member on another computer is another computer's claim (your member, on Laptop)
    let laptop = Listed { task_id: card.clone(), member_id: a_member.clone(), device_name: "Laptop".into(), expires_at: ids::now_ms() + 60_000 };
    let moved = cloud_claims::keep_listed(&t.a.st.db, &t.ws, Some(&a_member), "Ana's PC", &[laptop], None).unwrap();
    assert_eq!(moved, vec![card.clone()]);
    let seen = t.a.seen(&card).unwrap();
    assert_eq!((seen.member_id.as_str(), seen.device_name.as_str(), seen.is_yours), (a_member.as_str(), "Laptop", false), "{seen:?}");
    assert!(!t.a.mine(&card));

    // a card A took (lease running) isn't replaced by another computer's listed claim
    let other = &t.cards[1];
    let took = claims::take(&t.a.st, other).unwrap();
    let (b_member, _) = t.a.member(&t.ws, false);
    let theirs = Listed { task_id: other.clone(), member_id: b_member, device_name: "Bo's laptop".into(), expires_at: took.expires_at };
    cloud_claims::keep_listed(&t.a.st.db, &t.ws, Some(&a_member), "Ana's PC", &[theirs], None).unwrap();
    assert!(cloud_claims::of(&t.a.st.db, other).unwrap().unwrap().yours, "its own while its lease runs");
    assert!(t.a.mine(other));
}

#[test]
fn a_card_let_go_here_stays_let_go_and_only_the_cards_a_claim_changed_names_are_read() {
    let t = two(true);
    let (one, two_) = (t.cards[0].clone(), t.cards[1].clone());
    // A lets its card go: nobody holds it, and a read keeps it let go
    claims::take(&t.a.st, &one).unwrap();
    claims::release(&t.a.st, &one).unwrap();
    claims::read(&t.a.st, &t.ws, None).unwrap();
    let h = cloud_claims::of(&t.a.st.db, &one).unwrap().unwrap();
    assert!(h.released, "let go here, and nobody holds it: it stays let go: {h:?}");
    assert!(!t.a.mine(&one));

    // B takes both; a claim.changed names just one: A keeps only that one
    claims::take(&t.b.st, &one).unwrap();
    claims::take(&t.b.st, &two_).unwrap();
    claims::read(&t.a.st, &t.ws, Some(&[one.clone()])).unwrap();
    assert_eq!(t.a.seen(&one).expect("named: kept").device_name, "Bo's laptop", "a card let go here takes another computer's listed claim");
    assert!(t.a.seen(&two_).is_none(), "not named: not read");
    // the full read (renew clock) gets the other
    claims::read(&t.a.st, &t.ws, None).unwrap();
    assert_eq!(t.a.seen(&two_).expect("read on the clock").device_name, "Bo's laptop");
}

#[test]
fn when_the_list_cant_be_read_after_a_claim_changed_another_computers_claim_of_that_card_is_forgotten() {
    let t = two(true);
    let (one, two_) = (t.cards[0].clone(), t.cards[1].clone());
    claims::take(&t.b.st, &one).unwrap();
    claims::take(&t.b.st, &two_).unwrap();
    claims::read(&t.a.st, &t.ws, None).unwrap();
    assert!(t.a.seen(&one).is_some() && t.a.seen(&two_).is_some());
    t.a.notes.lock().unwrap().clear();
    // Hersir Cloud down for the read after a claim.changed of `one`: that one is forgotten, the other stays
    t.f.fail_next(Failure::new("GET", &format!("/workspaces/{}/claims", t.ws), 503, "unavailable", "Down for a moment."));
    claims::read_due(&t.a.st, std::slice::from_ref(&t.ws), false, vec![(t.ws.clone(), Some(one.clone()))]);
    assert!(t.a.seen(&one).is_none(), "it may have gone: forgotten, as before HT-170");
    assert!(t.a.seen(&two_).is_some(), "not named: kept");
    assert_eq!(t.a.notes.lock().unwrap().clone(), vec![Some(one.clone())]);
    // a failed full read (the clock) forgets nothing
    t.f.fail_next(Failure::new("GET", &format!("/workspaces/{}/claims", t.ws), 503, "unavailable", "Down for a moment."));
    claims::read_due(&t.a.st, std::slice::from_ref(&t.ws), true, vec![]);
    assert!(t.a.seen(&two_).is_some());
    // offline, a read is an error and changes nothing
    t.a.st.cloud.set_config(Config { server: "http://127.0.0.1:9".into(), client_id: cloud::CLIENT_ID.into(), entitlement_key: None });
    assert!(claims::read(&t.a.st, &t.ws, None).is_err());
    assert!(t.a.seen(&two_).is_some());
}

// ---- the fake's list ----

#[test]
fn every_role_reads_the_workspaces_claims_and_a_lapsed_claim_isnt_listed() {
    let t = two(true);
    let card = t.cards[0].clone();
    claims::take(&t.b.st, &card).unwrap();
    // a viewer reads the list too (a `web` device of their own account, as app.hersir.dev's tab is)
    let cas = t.f.add_account("cas@example.com").id;
    t.f.add_member(&t.ws, &cas, "viewer");
    let keys = DeviceKeys::generate().unwrap();
    let new = NewDevice {
        device_id: "7a1e5c00-48a1-4c3e-9b2d-000000170001".into(), name: "Chrome".into(), platform: "web".into(), app_version: "0.31.0".into(),
        sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "web".into(),
    };
    let reg = Api::register(t.f.url(), &t.f.browser_token(&cas), &new).expect("POST /devices for the tab");
    let api = Api::new(t.f.url(), &reg.device_token).unwrap();
    let list = api.claims(&t.ws).expect("a viewer reads GET /workspaces/{ws}/claims");
    assert_eq!(list.len(), 1, "{list:?}");
    let (b_member, _) = t.a.member(&t.ws, false);
    assert_eq!((list[0].task_id.as_str(), list[0].member_id.as_str(), list[0].device_name.as_str()), (card.as_str(), b_member.as_str(), "Bo's laptop"));
    assert_eq!(list[0].expires_at, t.f.claim_of(&t.ws, &card).unwrap()["expires_at"].as_i64().unwrap());
    // lapsed: not listed
    t.f.lapse_claim(&t.ws, &card);
    assert!(api.claims(&t.ws).unwrap().is_empty());
}
