//! GA-383 QA: a host's waiting pairing finds the device that joined it by asking Hersir Cloud every 3 seconds
//! (`GET /pairings/{id}`) when Hersir Cloud's `pairing.joined` doesn't come, and Hersir's log says so, word for word, only
//! then. Two Hersirs signed in to the fake Hersir Cloud, as in tests/it/remote_flow_test.rs: "PC" is the host, "MacBook"
//! the device.
//!
//! - The fake drops `pairing.joined`: MacBook shows on PC within 4 seconds of joining, Add pairs both computers, the
//!   device is read once, the window asks once, and the log has the line once.
//! - With the event: PC shows MacBook at once, reads it once, asks once, pairs as before, and the log has no line, also
//!   after the 5 seconds the asking waits for the event.
//! - The event sent while PC's connection to Reverb was away is lost: PC asks at once when the connection is back, before
//!   its next 3-second ask, and the log has the line.
//! - A device key replaced on the way, found by asking: the pairing ends on the MAC, and the log has the line.
//!
//! A program of its own: it reads Hersir's log, which `logs::start` makes once per process (process-wide state), so its
//! tests take turns (`turn`) and each counts the lines its own pairing added.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, Host, RemoteChange};
use gizai_lib::{AppState, logs, runs};
use serde_json::Value;

/// The card's line, word for word.
const FOUND_BY_ASKING: &str = "hersir: a pairing's device was found by asking Hersir Cloud; its pairing.joined event didn't come.";
const DEVICE_MISMATCH: &str = "A device joined with a code that doesn't match. Show a new code and try again.";

static TURN: Mutex<()> = Mutex::new(());
static LOG: OnceLock<PathBuf> = OnceLock::new();

/// This test's turn, and Hersir's log for this process (made the first time).
fn turn() -> MutexGuard<'static, ()> {
    let guard = TURN.lock().unwrap_or_else(|e| e.into_inner());
    LOG.get_or_init(|| {
        let dir: &'static tempfile::TempDir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
        logs::start(&dir.path().join("data"), false).expect("Hersir's log")
    });
    guard
}

/// How many times Hersir's log has the line.
fn found_lines() -> usize {
    std::fs::read_to_string(LOG.get().unwrap()).unwrap().lines().filter(|l| *l == FOUND_BY_ASKING).count()
}

type Heard = Arc<Mutex<Vec<(&'static str, Value)>>>;

/// One Hersir: its own data folder and keychain, signed in to the fake as `name`. Its doorbell stops when it is dropped.
struct Hersir {
    st: AppState,
    id: String,
    heard: Heard,
    _dir: tempfile::TempDir,
}

impl Drop for Hersir {
    fn drop(&mut self) {
        remote::stop(&self.st);
    }
}

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

fn hersir(f: &FakeCloud, name: &str, battery: bool) -> Hersir {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let heard: Heard = Arc::default();
    let h = heard.clone();
    st.notify = Arc::new(move |n| {
        if let runs::Note::RemoteChanged(s) = n {
            h.lock().unwrap().push(("remote-changed", serde_json::to_value(&s).unwrap()));
        }
    });
    st.remote.set_battery(battery);
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    Hersir { st, id, heard, _dir: dir }
}

/// Waits up to `secs` seconds for `ok`, looking every 20 ms.
fn until<T>(what: &str, secs: u64, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "timed out after {secs} s: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// PC (switch on) and MacBook, both connected to the fake's Reverb.
fn two(f: &FakeCloud) -> (Hersir, Hersir) {
    let pc = hersir(f, "PC", false);
    let mac = hersir(f, "MacBook", true);
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    for h in [&pc, &mac] {
        remote::start(&h.st);
        until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
    }
    (pc, mac)
}

/// How often PC asked whether a device joined pairing `id` (`GET /pairings/{id}`), and how many of those found one (200).
fn asked(f: &FakeCloud, id: &str) -> (usize, usize) {
    let end = format!("/pairings/{}", id.to_ascii_lowercase());
    let calls: Vec<_> = f.calls().into_iter().filter(|c| c.method == "GET" && c.path.to_ascii_lowercase().ends_with(&end)).collect();
    (calls.len(), calls.iter().filter(|c| c.status == 200).count())
}

/// Whether MacBook's join of pairing `id` (`POST /pairings/{id}/join`) went through.
fn did_join(f: &FakeCloud, id: &str) -> bool {
    let end = format!("/pairings/{}/join", id.to_ascii_lowercase());
    f.calls().iter().any(|c| c.method == "POST" && c.status == 202 && c.path.to_ascii_lowercase().ends_with(&end))
}

/// MacBook types `code` on a thread of its own.
fn type_code(mac: &Hersir, code: &str) -> JoinHandle<Result<Vec<Host>, String>> {
    let (st, code) = (mac.st.clone(), code.to_string());
    std::thread::spawn(move || remote::pairing::pair(&st, &code, None))
}

/// When PC shows MacBook as the device that joined its pairing.
fn shown_at(pc: &Hersir, mac: &Hersir) -> Instant {
    let joined = until("PC shows MacBook", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    let at = Instant::now();
    assert_eq!((joined.device_id.as_str(), joined.name.as_str(), joined.kind.as_str()), (mac.id.as_str(), "MacBook", "desktop"));
    at
}

/// MacBook types the code; returns its thread and how long after its join PC showed it.
fn join(f: &FakeCloud, pc: &Hersir, mac: &Hersir, code: &str, id: &str) -> (JoinHandle<Result<Vec<Host>, String>>, Duration) {
    let joining = type_code(mac, code);
    let joined_at = until("MacBook joins", 30, || did_join(f, id).then(Instant::now));
    let took = shown_at(pc, mac).duration_since(joined_at);
    eprintln!("PC showed MacBook {took:?} after it joined");
    (joining, took)
}

/// How many times the window was told a device joined (a `remote-changed` whose pairing went from no device to one):
/// how many times PC asks *Add MacBook to PC?*.
fn questions(h: &Hersir) -> usize {
    let heard = h.heard.lock().unwrap();
    let mut had = false;
    let mut n = 0;
    for (_, v) in heard.iter().filter(|(k, _)| *k == "remote-changed") {
        let has = !v["pairing"]["joined"].is_null();
        n += usize::from(has && !had);
        had = has;
    }
    n
}

/// Add on PC: MacBook's pair ends well, and both computers keep each other, both ways for two desktops. Add is pressed once
/// PC asks, as in the window: `remote::status` shows the device a moment before the `remote-changed` that asks (HT-94).
fn add_completes(f: &FakeCloud, pc: &Hersir, mac: &Hersir, id: &str, joining: JoinHandle<Result<Vec<Host>, String>>) {
    until("PC asks whether to add MacBook", 10, || (questions(pc) >= 1).then_some(()));
    remote::pairing::answer(&pc.st, id, true, "full").unwrap();
    let hosts = joining.join().unwrap().expect("MacBook paired");
    assert!(hosts.iter().any(|h| h.id == pc.id && h.name == "PC"), "MacBook lists PC: {hosts:?}");
    assert!(remote::status(&pc.st).pairing.is_none(), "the pairing is done");
    let d = remote::status(&pc.st).devices.into_iter().find(|d| d.id == mac.id).expect("PC lists MacBook");
    assert_eq!((d.name.as_str(), d.kind.as_str(), d.scope.as_str()), ("MacBook", "desktop", "full"));
    assert!(remote::pairing::device(&pc.st, &mac.id).is_some(), "PC keeps MacBook's keys");
    assert!(remote::pairing::host(&mac.st, &pc.id).is_some(), "MacBook keeps PC as its host");
    assert!(remote::pairing::device(&mac.st, &pc.id).is_some() && remote::pairing::host(&pc.st, &mac.id).is_some(), "both ways");
    let pairs = f.pairs();
    assert!(pairs.contains(&(pc.id.clone(), mac.id.clone())) && pairs.contains(&(mac.id.clone(), pc.id.clone())), "{pairs:?}");
    until("MacBook shows PC connected", 30, || {
        remote::host_list(&mac.st).into_iter().find(|h| h.id == pc.id).filter(|h| h.state == "connected").map(drop)
    });
}

/// Long enough for two more asks, had the asking gone on.
fn two_asks_later() {
    std::thread::sleep(remote::pairing::ASK_EVERY * 2 + Duration::from_secs(1));
}

#[test]
fn with_pairing_joined_dropped_the_device_shows_on_the_host_within_4_seconds_add_pairs_both_and_the_log_says_so() {
    let _turn = turn();
    assert_eq!(remote::pairing::FOUND_BY_ASKING, FOUND_BY_ASKING, "the log's line, word for word");
    let f = FakeCloud::start().unwrap();
    f.drop_events("pairing.joined", true);
    let (pc, mac) = two(&f);
    let before = found_lines();
    let p = remote::pairing::start(&pc.st).unwrap();
    let (joining, took) = join(&f, &pc, &mac, &p.code, &p.pairing_id);
    assert!(took <= Duration::from_secs(4), "PC showed MacBook {took:?} after it joined, not within 4 s");
    add_completes(&f, &pc, &mac, &p.pairing_id, joining);
    let (n, found) = asked(&f, &p.pairing_id);
    assert_eq!(found, 1, "PC read MacBook once");
    assert_eq!(questions(&pc), 1, "PC asked once whether to add MacBook");
    // the line comes once the asking waited for the event in vain
    until("the log says asking found the device", 15, || (found_lines() > before).then_some(()));
    two_asks_later();
    assert_eq!(found_lines(), before + 1, "the line once");
    assert_eq!(asked(&f, &p.pairing_id).0, n, "PC stopped asking once it found MacBook");
}

#[test]
fn with_pairing_joined_the_host_shows_the_device_at_once_reads_it_once_pairs_as_before_and_the_log_says_nothing() {
    let _turn = turn();
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = two(&f);
    let before = found_lines();
    let p = remote::pairing::start(&pc.st).unwrap();
    // let the asking ask before the device joins, so both are at work
    until("PC asks about its pairing", 15, || (asked(&f, &p.pairing_id).0 >= 1).then_some(()));
    let (joining, took) = join(&f, &pc, &mac, &p.code, &p.pairing_id);
    assert!(took < Duration::from_secs(1), "the event shows MacBook at once, as before, not after {took:?}");
    add_completes(&f, &pc, &mac, &p.pairing_id, joining);
    let (n, found) = asked(&f, &p.pairing_id);
    assert_eq!(found, 1, "PC read MacBook once, by the event or the asking, not both");
    assert_eq!(questions(&pc), 1, "PC asked once whether to add MacBook");
    // the event came: no line, also after the time the asking waits for it
    std::thread::sleep(remote::pairing::EVENT_GRACE + Duration::from_secs(2));
    assert_eq!(found_lines(), before, "the log says the event didn't come, but it did");
    assert_eq!(asked(&f, &p.pairing_id).0, n, "PC still asks after the event found MacBook");
}

#[test]
fn a_pairing_joined_lost_while_the_hosts_connection_to_reverb_was_away_is_asked_about_at_once_when_it_is_back() {
    let _turn = turn();
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = two(&f);
    let before = found_lines();
    let p = remote::pairing::start(&pc.st).unwrap();
    // right after an ask, PC's connection to Reverb drops (it comes back 2 s later)
    let asked_at = until("PC asks about its pairing", 15, || (asked(&f, &p.pairing_id).0 >= 1).then(Instant::now));
    f.disconnect(&pc.id);
    until("PC sees its connection drop", 5, || (!pc.st.remote.connected()).then_some(()));
    // MacBook joins meanwhile: its pairing.joined reaches MacBook only, and is lost for PC
    let joining = type_code(&mac, &p.code);
    until("MacBook joins", 10, || did_join(&f, &p.pairing_id).then_some(()));
    assert!(!pc.st.remote.connected(), "MacBook joined while PC was away");
    assert_eq!(remote::status(&pc.st).pairing.and_then(|x| x.joined), None);
    let back = until("PC's connection is back", 15, || pc.st.remote.connected().then(Instant::now));
    let shown = shown_at(&pc, &mac);
    eprintln!("PC was back {:?} after its ask, and showed MacBook {:?} after that", back - asked_at, shown - back);
    assert!(shown - back < Duration::from_millis(1_500), "PC showed MacBook {:?} after its connection came back", shown - back);
    assert!(shown - asked_at < remote::pairing::ASK_EVERY - Duration::from_millis(200),
            "PC showed MacBook {:?} after its last ask: it asked at once when the connection was back, not at its next ask", shown - asked_at);
    add_completes(&f, &pc, &mac, &p.pairing_id, joining);
    assert_eq!(asked(&f, &p.pairing_id).1, 1, "PC read MacBook once");
    assert_eq!(questions(&pc), 1, "PC asked once whether to add MacBook");
    until("the log says asking found the device", 15, || (found_lines() > before).then_some(()));
    assert_eq!(found_lines(), before + 1);
}

#[test]
fn a_device_key_replaced_on_the_way_and_found_by_asking_ends_the_pairing_and_the_log_says_so() {
    let _turn = turn();
    let f = FakeCloud::start().unwrap();
    f.drop_events("pairing.joined", true);
    f.replace_next_join_key();
    let (pc, mac) = two(&f);
    let before = found_lines();
    let p = remote::pairing::start(&pc.st).unwrap();
    let joining = type_code(&mac, &p.code);
    let shown = until("PC finds MacBook's MAC wrong", 10, || remote::status(&pc.st).pairing.filter(|x| x.problem.is_some()));
    assert_eq!(shown.problem.as_deref(), Some(DEVICE_MISMATCH));
    assert_eq!(shown.joined, None, "PC never asks to add it");
    assert_eq!(questions(&pc), 0);
    assert!(remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").is_err(), "and can't add it");
    let (n, found) = asked(&f, &p.pairing_id);
    assert_eq!(found, 1, "PC read MacBook once");
    until("the log says asking found the device", 15, || (found_lines() > before).then_some(()));
    two_asks_later();
    assert_eq!(found_lines(), before + 1);
    assert_eq!(asked(&f, &p.pairing_id).0, n, "PC still asks about a pairing that ended on the MAC");
    assert!(remote::status(&pc.st).devices.is_empty() && f.pairs().is_empty(), "nothing was paired");
    remote::pairing::cancel(&mac.st, "").unwrap();
    assert_eq!(joining.join().unwrap().unwrap_err(), "The pairing was cancelled.");
}
