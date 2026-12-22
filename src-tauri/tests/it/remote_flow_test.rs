// GA-325 QA: Hersir on your other computers (src-tauri/src/remote/), two Hersirs in one test, each with its own data
// folder and keychain (`test_state`), signed in to the same account of GA-358's fake Hersir Cloud, whose relay and Reverb
// (fake_relay.rs) carry the sessions. "PC" is the host, "MacBook" the device. HT-176: nothing pairs them, the account is
// the trust.
//
// - Connecting: with no step in between, the host shows the device (with everything) and the device shows the host
//   connected; two desktops of the account use each other.
// - What ends a session (a relay that tampers): a changed byte either way, a replayed frame, two swapped frames, Remove
//   from account (which signs the device out of Hersir Cloud), the switch turned off; and a session older than 12 hours.
//   A call after it starts a new session.
// - A host that goes off: shown offline within a minute, quitting, losing its connection, or going silent; a call then
//   gets "PC is offline." at once and nothing is queued for when it is back.
// - Keep-awake follows the switch, which is on by default (HT-176), on by default without a battery; the switch tells
//   Hersir Cloud; the tray's item turns it the other way; the contract's JSON and the events `remote-changed` and
//   `hosts-changed`.
// - GA-380 QA: a frame whose `p` or `of` the relay changed ends the session either way, and GA-375's lost `stop_run`
//   (glued to the deflated call before it) ends it too. HT-176: Remove from account while Hersir Cloud can't be reached
//   is refused with "Hersir Cloud couldn't be reached." and changes nothing.
// - GA-388 QA: the glued stop_run test's branch for a fast PC, taken every time: stop_run sent after PC's bye starts a
//   session whose handshake takes the relay's second change, answers "PC is offline.", and Check again brings PC back.
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::fake::{self, FakeCloud, Tamper};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, Host, RemoteChange, RemoteStatus};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};

const OFFLINE: &str = "PC is offline.";
const REMOTE_OFF: &str = "Remote use is off on PC.";
const WENT_OFFLINE: &str = "PC went offline before it answered. Check on PC whether it was done.";
const UNKNOWN: &str = "Update Hersir on PC to do this from here.";
const UNREACHABLE: &str = "Hersir Cloud couldn't be reached.";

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

/// A Hersir named `name` (with a battery or not), signed in to the fake; its doorbell doesn't run yet.
fn hersir(f: &FakeCloud, name: &str, battery: bool) -> Hersir {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let heard: Heard = Arc::default();
    let h = heard.clone();
    st.notify = Arc::new(move |n| match n {
        runs::Note::RemoteChanged(s) => h.lock().unwrap().push(("remote-changed", serde_json::to_value(&s).unwrap())),
        runs::Note::HostsChanged(x) => h.lock().unwrap().push(("hosts-changed", serde_json::to_value(&x).unwrap())),
        _ => {}
    });
    st.remote.set_battery(battery);
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    let s = cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in");
    assert!(s.signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    Hersir { st, id, heard, _dir: dir }
}

/// Waits up to `secs` seconds for `ok`.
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

/// What `ok` gives within `secs` seconds, or None: for something that may not come at all.
fn within<T>(secs: u64, mut ok: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = ok() {
            return Some(t);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn set(h: &Hersir, on: Option<bool>, keep_awake: Option<bool>) -> Result<RemoteStatus, String> {
    remote::set(&h.st, RemoteChange { on, keep_awake })
}

/// The doorbell runs and the fake has the computer in the account's presence channel.
fn start(h: &Hersir, f: &FakeCloud) {
    remote::start(&h.st);
    until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
}

/// The host `id` as `h` lists it.
fn host(h: &Hersir, id: &str) -> Host {
    remote::host_list(&h.st).into_iter().find(|x| x.id == id).unwrap_or_else(|| panic!("{id} isn't among the hosts"))
}

fn state_is(h: &Hersir, id: &str, state: &str, secs: u64) -> Host {
    until(&format!("{id} shows as {state}"), secs, || Some(host(h, id)).filter(|x| x.state == state))
}

/// The device `id` as the host lists it, when it is connected.
fn connected_device(h: &Hersir, id: &str) -> remote::RemoteDevice {
    until("the host shows the device connected", 30, || remote::status(&h.st).devices.into_iter().find(|d| d.id == id && d.connected))
}

/// HT-176: nothing pairs them. PC keeps MacBook as a device and MacBook keeps PC as a host from Hersir Cloud's list, and
/// MacBook starts its session with PC by itself. MacBook's hosts once it shows PC connected and PC shows it connected.
fn connect(pc: &Hersir, mac: &Hersir) -> Vec<Host> {
    state_is(mac, &pc.id, "connected", 30);
    connected_device(pc, &mac.id);
    remote::host_list(&mac.st)
}

/// PC (switch on) and MacBook (switch off), signed in to the same account and connected to the fake's Reverb, their
/// session up.
fn same_account(f: &FakeCloud) -> (Hersir, Hersir) {
    let pc = hersir(f, "PC", false);
    let mac = hersir(f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    set(&mac, Some(false), None).unwrap();
    start(&pc, f);
    start(&mac, f);
    connect(&pc, &mac);
    // GA-374: at a session's start MacBook reads PC's directory (`remote_directory`). The tests below count or drop the
    // frames that come after it, so they start once PC has answered that read (a sealed frame of PC's).
    let ch = remote::doorbell::channel(&pc.id, &mac.id);
    until("PC answers MacBook's directory read", 30, || {
        f.relayed().iter().any(|r| r.channel.eq_ignore_ascii_case(&ch) && r.from == pc.id && r.data["n"].as_u64().is_some_and(|n| n > 0))
            .then_some(())
    });
    (pc, mac)
}

fn call(mac: &Hersir, pc: &Hersir) -> Result<Value, String> {
    remote::noise::call(&mac.st, &pc.id, "board", &json!({ "projectId": "p1" }), Duration::from_secs(20))
}

/// The sessions MacBook started so far: the distinct `s` of its handshake frames.
fn sessions_started(f: &FakeCloud, mac: &Hersir) -> HashSet<String> {
    f.relayed().into_iter().filter(|r| r.from == mac.id && r.data["n"] == 0).map(|r| r.data["s"].as_str().unwrap().to_string()).collect()
}

/// After a session ended: PC no longer shows MacBook connected, and MacBook's next call starts a new session that PC
/// answers (until GA-373, with its "Update Hersir" sentence).
fn a_new_session_follows(f: &FakeCloud, pc: &Hersir, mac: &Hersir, before: &HashSet<String>) {
    until("PC's session with MacBook ended", 30, || {
        (!remote::status(&pc.st).devices.iter().any(|d| d.id == mac.id && d.connected)).then_some(())
    });
    until("MacBook's session ended too", 30, || (host(mac, &pc.id).state != "connected").then_some(()));
    assert_eq!(call(mac, pc).unwrap_err(), UNKNOWN, "the next call starts a new session, and PC answers it");
    let now = sessions_started(f, mac);
    assert!(now.len() > before.len() && now.is_superset(before), "a new session: {before:?} → {now:?}");
    connected_device(pc, &mac.id);
}

// ---- connecting: the same account, no pairing (HT-176) ----

#[test]
fn two_hersirs_of_one_account_connect_with_no_pairing_the_host_shows_the_device_and_the_device_shows_the_host_connected() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    assert_ne!(pc.id, mac.id);
    // on by default (HT-176): nothing to turn on, nothing to pair
    let on = remote::status(&pc.st);
    assert!(on.on && on.signed_in && on.plan && on.problem.is_none(), "{on:?}");
    set(&mac, Some(false), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);

    let hosts = connect(&pc, &mac);
    // MacBook: this computer first, then PC, connected
    assert_eq!(hosts[0].state, "this");
    assert_eq!(hosts[0].id, mac.id);
    assert_eq!((hosts[1].id.as_str(), hosts[1].name.as_str(), hosts[1].state.as_str()), (pc.id.as_str(), "PC", "connected"));
    assert_eq!(hosts[1].message, None);
    assert_eq!(hosts[1].offline_since, None);

    // PC: MacBook with everything (the same account), connected and online, and when it was last seen
    let d = connected_device(&pc, &mac.id);
    assert_eq!((d.name.as_str(), d.kind.as_str(), d.scope.as_str()), ("MacBook", "desktop", "full"));
    assert!(d.online && d.last_seen_at.is_some() && d.paired_at > 0 && !d.push, "{d:?}");
    // with the keys Hersir Cloud lists for MacBook, both ways
    let listed = |id: &str| f.devices(&f.account().id).into_iter().find(|x| x.id == id).unwrap();
    let row = remote::account::device(&pc.st, &mac.id).unwrap();
    assert_eq!((STANDARD.encode(&row.box_pub), STANDARD.encode(&row.sign_pub)), (listed(&mac.id).box_pub, listed(&mac.id).sign_pub));
    let h = remote::account::host(&mac.st, &pc.id).unwrap();
    assert_eq!((STANDARD.encode(&h.box_pub), STANDARD.encode(&h.sign_pub)), (listed(&pc.id).box_pub, listed(&pc.id).sign_pub));
    // no pairing call reached Hersir Cloud
    let paths: Vec<String> = f.calls().into_iter().map(|c| c.path).collect();
    assert!(!paths.iter().any(|p| p.contains("/pair")), "{paths:?}");

    // a call goes through the session and PC answers it
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
    // and nothing readable passed the relay: each frame is s, n, p, of and base64
    for r in f.relayed() {
        let o = r.data.as_object().unwrap();
        let mut k: Vec<&String> = o.keys().collect();
        k.sort();
        assert_eq!(k, ["d", "n", "of", "p", "s"]);
        assert!(!r.data["d"].as_str().unwrap().contains("board") && !r.data.to_string().contains("projectId"));
    }
}

#[test]
fn two_desktops_of_one_account_use_each_other() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    // MacBook keeps PC as a device of its own, with everything; PC keeps MacBook as a host
    let back = remote::account::device(&mac.st, &pc.id).expect("PC is MacBook's device too");
    assert_eq!((back.name.as_str(), back.scope.as_str(), back.removed_at), ("PC", "full", None));
    assert!(remote::account::host(&pc.st, &mac.id).is_some(), "MacBook is one of PC's hosts");
    assert_eq!(host(&pc, &mac.id).name, "MacBook");
    // MacBook's switch is off: PC sees it so
    assert_eq!(state_is(&pc, &mac.id, "remote_off", 30).message.as_deref(), Some("Remote use is off on MacBook."));

    // MacBook turns it on: PC uses MacBook's projects
    set(&mac, Some(true), None).unwrap();
    state_is(&pc, &mac.id, "connected", 30);
    connected_device(&mac, &pc.id);
    assert_eq!(remote::noise::call(&pc.st, &mac.id, "board", &json!({}), Duration::from_secs(20)).unwrap_err(),
               "Update Hersir on MacBook to do this from here.");
}

#[test]
fn a_device_that_turns_its_own_switch_on_or_off_keeps_using_its_host() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    for on in [true, false] {
        // MacBook's own switch: it joins presence again with remote_on changed, and PC sees it leave and come back
        set(&mac, Some(on), None).unwrap();
        until("PC sees MacBook's switch", 30, || {
            let want = if on { "connected" } else { "remote_off" };
            (host(&pc, &mac.id).state == want).then_some(())
        });
        // MacBook shows PC connected, and a call to PC is answered
        state_is(&mac, &pc.id, "connected", 30);
        assert_eq!(call(&mac, &pc), Err(UNKNOWN.to_string()), "MacBook's switch {}: its session with PC still works", if on { "on" } else { "off" });
        // and PC shows MacBook connected again once it is back in presence
        connected_device(&pc, &mac.id);
    }
}

#[test]
fn a_changed_byte_from_the_device_ends_the_session_and_the_next_call_starts_a_new_one() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&mac.id), Tamper::FlipByte);
    assert_eq!(call(&mac, &pc).unwrap_err(), WENT_OFFLINE, "PC ends the session: the call isn't answered");
    a_new_session_follows(&f, &pc, &mac, &before);
}

#[test]
fn a_changed_byte_from_the_host_ends_the_session_and_the_next_call_starts_a_new_one() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&pc.id), Tamper::FlipByte);
    let e = call(&mac, &pc).unwrap_err();
    assert!(e.contains("The remote session ended") && e.contains("changed"), "{e}");
    assert_ne!(host(&mac, &pc.id).state, "connected");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN, "a new session");
    assert!(sessions_started(&f, &mac).len() > before.len());
}

#[test]
fn a_replayed_frame_ends_the_session() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&mac.id), Tamper::Replay);
    // the first copy may be answered before the second ends the session
    let first = call(&mac, &pc).unwrap_err();
    assert!(first == UNKNOWN || first == WENT_OFFLINE, "{first}");
    a_new_session_follows(&f, &pc, &mac, &before);
}

#[test]
fn two_swapped_frames_end_the_session() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&mac.id), Tamper::Swap);
    let calls: Vec<_> = (0..2).map(|i| {
        let st = mac.st.clone();
        let id = pc.id.clone();
        std::thread::sleep(Duration::from_millis(300 * i));
        std::thread::spawn(move || remote::noise::call(&st, &id, "board", &json!({ "i": i }), Duration::from_secs(20)))
    }).collect();
    for c in calls {
        assert_eq!(c.join().unwrap().unwrap_err(), WENT_OFFLINE, "neither call is answered");
    }
    a_new_session_follows(&f, &pc, &mac, &before);
}

#[test]
fn remove_from_account_signs_the_device_out_ends_its_session_at_once_and_it_cant_start_another() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let s = remote::account::remove(&pc.st, &mac.id).unwrap();
    // PC: no longer listed, kept as removed, and its session ended at once
    assert!(s.devices.is_empty(), "{s:?}");
    assert!(remote::account::device(&pc.st, &mac.id).unwrap().removed_at.is_some());
    // Hersir Cloud removed it from the account (DELETE /devices/{id}), so MacBook is signed out of it
    assert!(f.devices(&f.account().id).into_iter().find(|d| d.id == mac.id).unwrap().revoked_at.is_some());
    let deleted = f.calls().into_iter().any(|c| c.method == "DELETE" && c.path.ends_with(&format!("/devices/{}", mac.id)) && c.status == 204);
    assert!(deleted, "DELETE /devices/{{id}}");
    until("MacBook is signed out of Hersir Cloud", 30, || (!cloud::status(&mac.st).signed_in).then_some(()));
    until("MacBook no longer shows PC connected", 30, || (host(&mac, &pc.id).state != "connected").then_some(()));
    // its calls are refused at once, and nothing reaches PC
    let sent = f.relayed().len();
    let t = Instant::now();
    assert!(call(&mac, &pc).is_err());
    assert!(t.elapsed() < Duration::from_secs(1), "at once: {:?}", t.elapsed());
    // Check again doesn't bring it back
    assert_ne!(remote::noise::check_again(&mac.st, &pc.id).unwrap().state, "connected");
    assert!(call(&mac, &pc).is_err());
    assert_eq!(f.relayed().len(), sent, "nothing went to the relay");
    assert!(remote::status(&pc.st).devices.is_empty());
    // a reconcile on PC doesn't bring it back either: Hersir Cloud lists it as removed
    remote::doorbell::reconcile(&pc.st);
    assert!(remote::status(&pc.st).devices.is_empty());

    // Remove from account refuses this computer itself and an empty id, and sends nothing
    let before = f.calls().len();
    assert_eq!(remote::account::remove(&pc.st, &pc.id).unwrap_err(), "This is this computer: sign out of Hersir Cloud instead.");
    assert_eq!(remote::account::remove(&pc.st, " ").unwrap_err(), "Which device? Its id is missing.");
    assert_eq!(f.calls().len(), before);
}

#[test]
fn turning_the_switch_off_ends_the_session_and_says_so_on_the_device() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let s = set(&pc, Some(false), None).unwrap();
    assert!(!s.on);
    assert!(!s.devices.iter().any(|d| d.connected), "{s:?}");
    let shown = state_is(&mac, &pc.id, "remote_off", 30);
    assert_eq!(shown.message.as_deref(), Some(REMOTE_OFF));
    assert_eq!(call(&mac, &pc).unwrap_err(), REMOTE_OFF);
    assert!(!f.devices(&f.account().id).into_iter().find(|d| d.id == pc.id).unwrap().remote_on, "Hersir Cloud heard it");
    // on again: MacBook connects again by itself
    set(&pc, Some(true), None).unwrap();
    state_is(&mac, &pc.id, "connected", 30);
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
}

#[test]
fn a_session_older_than_twelve_hours_ends_and_a_new_one_starts() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    remote::noise::age_sessions(&mac.st, Duration::from_secs(12 * 60 * 60));
    until("MacBook starts a new session", 30, || (sessions_started(&f, &mac).len() > before.len()).then_some(()));
    state_is(&mac, &pc.id, "connected", 30);
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
}

// ---- a host that goes off ----

/// A call to a host shown offline is refused at once with "PC is offline.", and sends nothing.
fn refused_at_once(f: &FakeCloud, pc: &Hersir, mac: &Hersir) {
    let sent = f.relayed().len();
    let t = Instant::now();
    assert_eq!(call(mac, pc).unwrap_err(), OFFLINE);
    assert!(t.elapsed() < Duration::from_secs(1), "at once: {:?}", t.elapsed());
    assert_eq!(f.relayed().len(), sent, "nothing went to the relay");
}

#[test]
fn a_host_that_quits_shows_offline_and_a_call_is_refused_at_once_with_nothing_queued() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let t = Instant::now();
    remote::stop(&pc.st);
    let shown = state_is(&mac, &pc.id, "offline", 60);
    assert!(t.elapsed() < Duration::from_secs(60), "{:?}", t.elapsed());
    assert_eq!(shown.message.as_deref(), Some(OFFLINE));
    assert!(shown.offline_since.is_some());
    refused_at_once(&f, &pc, &mac);
    refused_at_once(&f, &pc, &mac);

    // PC comes back: the refused calls were never sent, and a new call works at once. HT-176: a host that comes back is
    // connected at once (no pause after its bye), so MacBook's new session is its handshake (n 0) and the directory call
    // every new session sends (n 1); the two refused calls would have been n 2 and 3.
    let mark = f.relayed().len();
    remote::start(&pc.st);
    until("PC is back", 30, || (f.online(&pc.id) && host(&mac, &pc.id).state != "offline").then_some(()));
    std::thread::sleep(Duration::from_secs(2));
    let after: Vec<_> = f.relayed().into_iter().skip(mark).filter(|r| r.from == mac.id).collect();
    assert!(after.iter().all(|r| r.data["n"] == 0 || r.data["n"] == 1), "a new handshake and its directory call from MacBook, no refused call: {after:?}");
    assert!(after.iter().filter(|r| r.data["n"] == 1).count() <= 1, "one directory call: {after:?}");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
    assert_eq!(state_is(&mac, &pc.id, "connected", 5).offline_since, None);
}

#[test]
fn a_host_that_loses_its_connection_shows_offline_within_a_minute() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let t = Instant::now();
    // no bye: its doorbell just stops, as when the power goes
    remote::doorbell::stop(&pc.st);
    state_is(&mac, &pc.id, "offline", 60);
    assert!(t.elapsed() < Duration::from_secs(60), "{:?}", t.elapsed());
    refused_at_once(&f, &pc, &mac);
    // Check again asks Hersir Cloud, which says it is still away
    assert_eq!(remote::noise::check_again(&mac.st, &pc.id).unwrap().state, "offline");
}

#[test]
fn a_host_that_goes_silent_without_leaving_presence_shows_offline_within_a_minute() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    // PC's next frame (its answer to MacBook's probe) never arrives: Reverb still has it in presence
    f.tamper_next(Some(&pc.id), Tamper::Drop);
    let t = Instant::now();
    let shown = state_is(&mac, &pc.id, "offline", 70);
    assert!(t.elapsed() < Duration::from_secs(60), "shown offline after {:?}", t.elapsed());
    assert!(f.online(&pc.id), "presence still has PC");
    assert_eq!(shown.message.as_deref(), Some(OFFLINE));
    refused_at_once(&f, &pc, &mac);
}

// ---- a device that goes: its host keeps its session for noise::AWAY_GRACE, unless the device said bye ----

/// What `who` sent on PC and MacBook's session channel since `mark`.
fn sent_on_their_channel(f: &FakeCloud, pc: &Hersir, mac: &Hersir, who: &Hersir, mark: usize) -> Vec<Value> {
    let ch = remote::doorbell::channel(&pc.id, &mac.id);
    f.relayed().into_iter().skip(mark).filter(|r| r.channel.eq_ignore_ascii_case(&ch) && r.from == who.id).map(|r| r.data).collect()
}

fn not_connected_on(pc: &Hersir, mac: &Hersir) {
    until("PC shows MacBook not connected", 10, || {
        (!remote::status(&pc.st).devices.iter().any(|d| d.id == mac.id && d.connected)).then_some(())
    });
}

#[test]
fn a_device_that_quits_says_bye_and_its_host_ends_the_session_without_waiting() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let mark = f.relayed().len();
    let t = Instant::now();
    remote::stop(&mac.st);
    // PC shows MacBook gone at once, not after the grace
    not_connected_on(&pc, &mac);
    assert!(t.elapsed() < remote::noise::AWAY_GRACE / 3, "{:?}", t.elapsed());
    // MacBook's bye went through the session: a sealed frame, not a handshake
    let bye = sent_on_their_channel(&f, &pc, &mac, &mac, mark);
    assert!(bye.iter().any(|d| d["n"].as_u64().is_some_and(|n| n > 0)), "MacBook said bye to PC: {bye:?}");
    // PC ended the session at the bye: past the grace it has no session of MacBook's left to end with a bye of its own
    std::thread::sleep(remote::noise::AWAY_GRACE + Duration::from_secs(3));
    let from_pc = sent_on_their_channel(&f, &pc, &mac, &pc, mark);
    assert!(from_pc.is_empty(), "PC had nothing left to end: {from_pc:?}");

    // MacBook is back: a new session, and its call is answered
    let before = sessions_started(&f, &mac);
    start(&mac, &f);
    state_is(&mac, &pc.id, "connected", 30);
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
    assert!(sessions_started(&f, &mac).len() > before.len(), "a new session");
    connected_device(&pc, &mac.id);
}

#[test]
fn a_device_that_loses_its_connection_shows_not_connected_at_once_and_its_session_ends_after_the_grace() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let mark = f.relayed().len();
    let t = Instant::now();
    // no bye: MacBook's doorbell just stops, as when its network goes
    remote::doorbell::stop(&mac.st);
    not_connected_on(&pc, &mac);
    assert!(t.elapsed() < remote::noise::AWAY_GRACE / 3, "{:?}", t.elapsed());
    assert!(!f.online(&mac.id));
    // PC keeps MacBook's session for the grace, then ends it with a bye of its own
    until("PC ends MacBook's session", remote::noise::AWAY_GRACE.as_secs() + 15, || {
        (!sent_on_their_channel(&f, &pc, &mac, &pc, mark).is_empty()).then_some(())
    });
    let ended = t.elapsed();
    assert!(ended + Duration::from_secs(1) >= remote::noise::AWAY_GRACE, "not before the grace: {ended:?}");
    assert!(ended < remote::noise::AWAY_GRACE + Duration::from_secs(10), "soon after it: {ended:?}");
    assert!(sent_on_their_channel(&f, &pc, &mac, &pc, mark).iter().all(|d| d["n"].as_u64().is_some_and(|n| n > 0)), "a sealed bye");
    assert!(!remote::status(&pc.st).devices.iter().any(|d| d.connected));

    // MacBook is back: it starts a new session, and its call is answered
    let before = sessions_started(&f, &mac);
    start(&mac, &f);
    state_is(&mac, &pc.id, "connected", 30);
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
    assert!(sessions_started(&f, &mac).len() > before.len(), "a new session");
    connected_device(&pc, &mac.id);
}

#[test]
fn a_device_back_within_the_grace_keeps_the_session_it_started_when_it_came_back() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let t = Instant::now();
    remote::doorbell::stop(&mac.st);
    not_connected_on(&pc, &mac);
    // back a moment later, well within the grace
    start(&mac, &f);
    state_is(&mac, &pc.id, "connected", 30);
    connected_device(&pc, &mac.id);
    assert!(t.elapsed() < remote::noise::AWAY_GRACE / 2, "{:?}", t.elapsed());
    let sessions = sessions_started(&f, &mac);
    // past the grace from when it left: PC doesn't end the session MacBook started when it came back
    std::thread::sleep(remote::noise::AWAY_GRACE + Duration::from_secs(3));
    assert_eq!(host(&mac, &pc.id).state, "connected");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
    assert_eq!(sessions_started(&f, &mac), sessions, "the same session, no new one");
    connected_device(&pc, &mac.id);
}

// ---- the switch, keep-awake, the contract ----

#[test]
fn keep_awake_follows_the_switch_and_is_on_by_default_without_a_battery() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let laptop = hersir(&f, "MacBook", true);
    assert!(remote::status(&pc.st).keep_awake, "a computer without a battery keeps itself awake by default");
    assert!(!remote::status(&laptop.st).keep_awake, "a laptop doesn't");
    // HT-176: the switch is on by default, so a computer without a battery is kept awake as soon as it is signed in
    assert!(remote::is_on(&pc.st) && remote::is_on(&laptop.st), "the switch is on by default");
    assert_eq!(gizai_core::settings::get::<bool>(&pc.st.db, "remote_on").unwrap(), None, "nothing saved: on is the default");
    assert!(pc.st.remote.awake_held(), "on and signed in: kept awake");
    assert!(!laptop.st.remote.awake_held(), "a laptop isn't kept awake by default");
    set(&pc, Some(false), None).unwrap();
    assert!(!pc.st.remote.awake_held(), "off: not kept awake");

    assert!(set(&pc, Some(true), None).unwrap().on);
    assert!(pc.st.remote.awake_held(), "on: kept awake");
    set(&pc, None, Some(false)).unwrap();
    assert!(!pc.st.remote.awake_held(), "Keep PC awake off");
    set(&pc, None, Some(true)).unwrap();
    assert!(pc.st.remote.awake_held());
    set(&pc, Some(false), None).unwrap();
    assert!(!pc.st.remote.awake_held(), "the switch off lets go");
    assert!(remote::status(&pc.st).keep_awake, "the setting stays");

    assert!(set(&laptop, Some(true), None).unwrap().on);
    assert!(!laptop.st.remote.awake_held(), "a laptop isn't kept awake by default");
    let s = set(&laptop, None, Some(true)).unwrap();
    assert!(s.keep_awake && laptop.st.remote.awake_held(), "unless it is asked to");

    // the settings are this computer's: a restore keeps them, sync never sends them
    for key in ["remote_on", "remote_keep_awake", "remote_last_host"] {
        assert!(gizai_core::scope::this_computer(key), "{key}");
    }
    assert_eq!(gizai_core::scope::THIS_COMPUTER_TABLES, ["remote_devices", "remote_log", "remote_hosts",
        "cloud_workspaces", "cloud_projects", "cloud_members", "cloud_outbox", "cloud_audit_heads"]);
    // and they live in the settings
    assert_eq!(gizai_core::settings::get::<bool>(&pc.st.db, "remote_on").unwrap(), Some(false));
    assert_eq!(gizai_core::settings::get::<Option<bool>>(&laptop.st.db, "remote_keep_awake").unwrap(), Some(Some(true)));
    remote::set_last_host(&laptop.st, Some(&pc.id)).unwrap();
    assert_eq!(remote::last_host(&laptop.st), Some(pc.id.clone()));
    assert_eq!(remote::tray_text(true), "Remote use: on · Turn off");
    assert_eq!(remote::tray_text(false), "Remote use: off · Turn on");
}

#[test]
fn the_switch_tells_hersir_cloud_and_needs_a_sign_in() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let remote_on = || f.devices(&f.account().id).into_iter().find(|d| d.id == pc.id).unwrap().remote_on;
    // HT-176: on by default; Hersir Cloud hears it once the doorbell connects (signing in sets it off there)
    assert!(remote::is_on(&pc.st));
    start(&pc, &f);
    until("Hersir Cloud hears the switch is on", 30, || remote_on().then_some(()));
    set(&pc, Some(false), None).unwrap();
    assert!(!remote_on(), "PUT /devices/me remote_on false");
    set(&pc, Some(true), None).unwrap();
    assert!(remote_on(), "PUT /devices/me remote_on true");

    // signed out: on by default all the same, the status says why it can't be used; off works, on again needs a sign-in
    let dir = tempfile::tempdir().unwrap();
    let out = gizai_lib::test_state(dir.path());
    let s = remote::status(&out);
    assert!(s.on && !s.signed_in && !s.plan, "{s:?}");
    assert_eq!(s.problem.as_ref().map(|p| p.kind.as_str()), Some("signed_out"));
    assert!(!remote::set(&out, RemoteChange { on: Some(false), keep_awake: None }).unwrap().on);
    assert!(remote::set(&out, RemoteChange { on: Some(true), keep_awake: None }).is_err());
    assert!(!remote::is_on(&out));
}

/// The last `remote-changed` heard: whether it said the switch is on.
fn last_said_on(heard: &Heard) -> Option<bool> {
    heard.lock().unwrap().iter().rev().find(|(name, _)| *name == "remote-changed").map(|(_, s)| s["on"].as_bool().unwrap())
}

// Round 3: Remote keeps a function that sets the tray's text instead of the tray's item (Windows test programs). Here,
// without a tray, the item's click turns the switch the other way, and a click that is refused still tells the window
// (and so the item) that the switch stays off.
#[test]
fn the_trays_item_turns_the_switch_the_other_way_and_a_refused_click_still_says_it_is_off() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let remote_on = || f.devices(&f.account().id).into_iter().find(|d| d.id == pc.id).unwrap().remote_on;

    // HT-176: on by default, so the first click turns it off
    assert!(remote::is_on(&pc.st));
    remote::tray_clicked(&pc.st);
    until("the tray's click turns the switch off", 30, || (!remote::is_on(&pc.st)).then_some(()));
    until("the window hears it off", 30, || (last_said_on(&pc.heard) == Some(false)).then_some(()));
    assert!(!remote_on() && !pc.st.remote.awake_held());

    remote::tray_clicked(&pc.st);
    until("a second click turns it on", 30, || remote::is_on(&pc.st).then_some(()));
    until("the window hears it on", 30, || (last_said_on(&pc.heard) == Some(true)).then_some(()));
    assert!(remote_on(), "Hersir Cloud hears it too");
    assert!(pc.st.remote.awake_held(), "PC is kept awake");

    // signed out: the click can't turn it on, and the window still hears that it is off
    let dir = tempfile::tempdir().unwrap();
    let mut out = gizai_lib::test_state(dir.path());
    let heard: Heard = Arc::default();
    let h = heard.clone();
    out.notify = Arc::new(move |n| {
        if let runs::Note::RemoteChanged(s) = n {
            h.lock().unwrap().push(("remote-changed", serde_json::to_value(&s).unwrap()));
        }
    });
    // (on by default: a click turns it off, which needs no sign-in)
    remote::set(&out, RemoteChange { on: Some(false), keep_awake: None }).unwrap();
    heard.lock().unwrap().clear();
    remote::tray_clicked(&out);
    until("the refused click says the switch is off", 30, || (last_said_on(&heard) == Some(false)).then_some(()));
    assert!(!remote::is_on(&out) && !out.remote.awake_held());
}

fn keys_of(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap_or_else(|| panic!("not an object: {v}")).keys().cloned().collect();
    k.sort();
    k
}

#[test]
fn the_commands_answer_with_5_8s_types_and_the_window_hears_remote_changed_and_hosts_changed() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);
    // HT-176: the same account, no pairing: PC lists MacBook by itself
    connected_device(&pc, &mac.id);
    let s = serde_json::to_value(remote::status(&pc.st)).unwrap();
    // 5.8's RemoteStatus: no `pairing` or HT-148's `request` any more
    assert_eq!(keys_of(&s), ["devices", "keepAwake", "on", "plan", "problem", "signedIn"]);
    assert_eq!(keys_of(&s["devices"][0]), ["connected", "id", "kind", "lastSeenAt", "name", "online", "pairedAt", "push", "scope"]);
    assert_eq!(s["devices"][0]["scope"], "full");
    state_is(&mac, &pc.id, "connected", 30);
    let hosts = serde_json::to_value(remote::host_list(&mac.st)).unwrap();
    for h in hosts.as_array().unwrap() {
        assert_eq!(keys_of(h), ["id", "inbox", "message", "name", "offlineSince", "projects", "state"]);
    }
    assert_eq!(hosts[0]["state"], "this");
    assert_eq!(hosts[1]["state"], "connected");

    // the events: the host's status as `remote-changed`, the device's hosts as `hosts-changed`. A window hears of a change
    // just after the state has it, so each event is waited for
    until("PC's window hears MacBook was added", 30, || pc.heard.lock().unwrap().iter().any(|(e, v)| *e == "remote-changed"
        && v["devices"].as_array().is_some_and(|d| d.iter().any(|d| d["id"] == mac.id.as_str()))).then_some(()));
    until("MacBook's window hears PC is connected", 30, || mac.heard.lock().unwrap().iter().any(|(e, v)| *e == "hosts-changed"
        && v.as_array().is_some_and(|h| h.iter().any(|h| h["id"] == pc.id.as_str() && h["state"] == "connected"))).then_some(()));
    let pc_heard = pc.heard.lock().unwrap().clone();
    assert!(pc_heard.iter().all(|(e, v)| *e != "remote-changed" || (v.get("pairing").is_none() && v.get("request").is_none())),
            "and nothing about pairing");

    // PC goes: MacBook's window hears it is offline
    remote::stop(&pc.st);
    until("MacBook's window hears PC is offline", 60, || mac.heard.lock().unwrap().iter().any(|(e, v)| *e == "hosts-changed"
        && v.as_array().is_some_and(|h| h.iter().any(|h| h["id"] == pc.id.as_str() && h["state"] == "offline"
            && h["message"] == OFFLINE && h["offlineSince"].is_i64()))).then_some(()));

    // the commands are the app's, and the window can call them
    let lib = include_str!("../../src/lib.rs");
    for c in ["remote::remote_status", "remote::remote_set", "remote::remote_remove_device", "remote::remote_disconnect_all",
              "remote::hosts", "remote::host_check_again"] {
        assert!(lib.contains(c), "{c} isn't in the invoke handler");
    }
    // HT-176: pairing's commands are gone
    for c in ["remote_pair_start", "remote_pair_answer", "remote_pair_cancel", "remote_pair_request_answer", "host_pair"] {
        assert!(!lib.contains(&format!("remote::{c}")), "{c} is still in the invoke handler");
    }
    // GA-373: the window's event for each note is `Note::event` (runs.rs), which the window's notifier emits as it is
    let runs_rs = include_str!("../../src/runs.rs");
    assert!(runs_rs.contains(r#"Note::RemoteChanged(status) => ("remote-changed".into(), value(to_value(status)))"#)
        && runs_rs.contains(r#"Note::HostsChanged(hosts) => ("hosts-changed".into(), value(to_value(hosts)))"#));
    assert!(lib.contains("let (name, payload) = note.event();\n        let _ = app.emit(&name, payload);"));
}

/// The names of a `#[tauri::command]`'s arguments after its state, from the source.
fn command_args(src: &str, name: &str) -> Vec<String> {
    let head = format!("pub async fn {name}(");
    let at = src.find(&head).unwrap_or_else(|| panic!("{name} isn't a command in remote/mod.rs")) + head.len();
    let list = &src[at..at + src[at..].find(") ->").unwrap()];
    list.split(',').filter_map(|p| p.split_once(':')).map(|(n, _)| n.trim().to_string()).filter(|n| n != "st").collect()
}

#[test]
fn the_commands_take_5_8s_argument_names_as_the_window_sends_them() {
    // Tauri hands the window's camelCase names to the commands' snake_case arguments: 5.8's remoteSet(s),
    // remoteRemoveDevice(id) and hostCheckAgain(hostId), as GA-328's src/api.ts sends them (HT-176: pairing's are gone)
    let src = include_str!("../../src/remote/mod.rs");
    let want: [(&str, &[&str]); 6] = [
        ("remote_status", &[]),
        ("remote_set", &["s"]),
        ("remote_remove_device", &["id"]),
        ("remote_disconnect_all", &[]),
        ("hosts", &[]),
        ("host_check_again", &["host_id"]),
    ];
    for (name, args) in want {
        assert_eq!(command_args(src, name), args, "{name}'s arguments");
    }
    for gone in ["remote_pair_start", "remote_pair_answer", "remote_pair_cancel", "remote_pair_request_answer", "host_pair"] {
        assert!(!src.contains(&format!("pub async fn {gone}(")), "{gone} is still a command");
    }
    // remote_set's s: { on?, keepAwake? }, each one optional
    let s: RemoteChange = serde_json::from_value(json!({ "on": true, "keepAwake": false })).unwrap();
    assert_eq!(s, RemoteChange { on: Some(true), keep_awake: Some(false) });
    let s: RemoteChange = serde_json::from_value(json!({ "keepAwake": true })).unwrap();
    assert_eq!(s, RemoteChange { on: None, keep_awake: Some(true) });
    assert_eq!(serde_json::from_value::<RemoteChange>(json!({})).unwrap(), RemoteChange::default());
}

// ---- GA-380 QA: a part's p and of are sealed (GA-375's #6), and Remove works while Hersir Cloud can't be reached (#8) ----

#[test]
fn a_frame_whose_p_or_of_the_relay_changed_ends_the_session_and_the_next_call_starts_a_new_one() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    // MacBook's call says it is the first part of two
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&mac.id), Tamper::Part { p: 0, of: 2 });
    assert_eq!(call(&mac, &pc).unwrap_err(), WENT_OFFLINE, "PC ends the session: the call isn't answered");
    a_new_session_follows(&f, &pc, &mac, &before);
    // PC's answer says so
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&pc.id), Tamper::Part { p: 0, of: 3 });
    let e = call(&mac, &pc).unwrap_err();
    assert!(e.contains("The remote session ended") && e.contains("changed"), "{e}");
    assert_ne!(host(&mac, &pc.id).state, "connected");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN, "a new session");
    assert!(sessions_started(&f, &mac).len() > before.len());
}

#[test]
fn a_stop_run_glued_to_the_deflated_call_before_it_ends_the_session_instead_of_vanishing() {
    // GA-375's lost stop_run: a deflated call and then stop_run, passed on as p 0 of 2 and p 1 of 2, so PC read one
    // message (the first) and stop_run was gone without a word. Now PC ends the session at the first frame.
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    let mark = f.relayed().len();
    f.tamper_next(Some(&mac.id), Tamper::Part { p: 0, of: 2 });
    f.tamper_next(Some(&mac.id), Tamper::Part { p: 1, of: 2 });
    let st = mac.st.clone();
    let id = pc.id.clone();
    let big = std::thread::spawn(move || {
        remote::noise::call(&st, &id, "board", &json!({ "note": "The board's columns and cards. ".repeat(100) }), Duration::from_secs(20))
    });
    std::thread::sleep(Duration::from_millis(50));
    let st = mac.st.clone();
    let id = pc.id.clone();
    let stop =std::thread::spawn(move || remote::noise::call(&st, &id, "stop_run", &json!({ "runId": "r1" }), Duration::from_secs(20)));
    // before GA-380 PC answered the first call ("Update Hersir…"), and stop_run vanished
    assert_eq!(big.join().unwrap().unwrap_err(), WENT_OFFLINE, "the session ended at the first frame");
    let stopped = stop.join().unwrap();
    assert!(stopped.is_err() && stopped != Err(UNKNOWN.to_string()), "stop_run wasn't taken as part of the first: {stopped:?}");
    // MacBook sends nothing between the first frame and stop_run's, so stop_run's frame, when it sent one, is the one the
    // relay passed on as p 1 of 2. GA-388: MacBook's doorbell sends what a call queued on its own thread, and PC's bye can
    // end stop_run's call before that frame has gone out (on Windows CI this read came too early, and took the branch of
    // a change still waiting). So the branch is picked once it has gone: a few seconds at most, as stop_run may send nothing.
    let second_change = || {
        f.relayed().into_iter().skip(mark).find(|r| r.from == mac.id && r.data["p"] == 1 && r.data["of"] == 2).map(|r| r.data)
    };
    let second = within(5, second_change);
    // the first frame went with p 0 of 2
    let sent: Vec<Value> = f.relayed().into_iter().skip(mark).filter(|r| r.from == mac.id).map(|r| r.data).collect();
    let glued: Vec<&Value> = sent.iter().filter(|d| d["n"] != 0).collect();
    assert!(glued.first().is_some_and(|d| d["p"] == 0 && d["of"] == 2), "{glued:?}");
    match second {
        Some(d) if d["n"] != 0 => {
            // stop_run went in the same session, glued to the first, as in GA-375's probe; PC's bye ended its call
            assert_eq!(d["s"], glued[0]["s"], "stop_run's frame is in the first frame's session");
            assert_eq!(stopped, Err(WENT_OFFLINE.to_string()), "PC's bye ended stop_run's call");
            a_new_session_follows(&f, &pc, &mac, &before);
            return;
        }
        // PC's bye reached MacBook before stop_run went (a fast PC, as on macOS and Windows CI): stop_run started a new
        // session, and the relay's second change hit its handshake, which PC never answers: after its 10 seconds stop_run
        // answered "PC is offline."
        Some(_) => assert_eq!(stopped, Err(OFFLINE.to_string()), "stop_run's session didn't start"),
        // PC's bye came between stop_run's look at the session and its call: stop_run sent nothing and answered "PC is
        // offline." at once, so the change hits the next call's handshake, which fails the same way
        None => {
            assert_eq!(stopped, Err(OFFLINE.to_string()), "no frame of stop_run's reached the relay: it found the session gone");
            assert_eq!(call(&mac, &pc).unwrap_err(), OFFLINE, "the next session's handshake was changed");
            let took = second_change();
            assert!(took.as_ref().is_some_and(|d| d["n"] == 0), "the next call's handshake took the change: {took:?}");
        }
    }
    // either way MacBook shows PC offline, and Check again brings back a session that PC answers
    state_is(&mac, &pc.id, "offline", 30);
    assert_eq!(remote::noise::check_again(&mac.st, &pc.id).unwrap().state, "connected", "Check again starts a session");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN, "and PC answers it");
    let now = sessions_started(&f, &mac);
    assert!(now.len() > before.len() && now.is_superset(&before), "a new session: {before:?} → {now:?}");
}

#[test]
fn a_stop_run_sent_after_pcs_bye_takes_the_relays_second_change_on_its_own_handshake_and_check_again_brings_pc_back() {
    // GA-388 QA: the glued test's branch for a fast PC (Windows CI, macOS), which Linux doesn't reach: PC's bye ended the
    // first session before stop_run went, so stop_run starts a new session and the relay's second change (p 1 of 2) hits
    // that handshake. Here stop_run goes once the deflated call has failed, so this branch is taken every time.
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    let before = sessions_started(&f, &mac);
    let mark = f.relayed().len();
    f.tamper_next(Some(&mac.id), Tamper::Part { p: 0, of: 2 });
    f.tamper_next(Some(&mac.id), Tamper::Part { p: 1, of: 2 });
    let big = call_cmd(&mac, &pc, "board", json!({ "note": "The board's columns and cards. ".repeat(100) }));
    assert_eq!(big.unwrap_err(), WENT_OFFLINE, "the session ended at the first frame");
    assert_ne!(host(&mac, &pc.id).state, "connected", "PC's bye ended MacBook's session too");

    let t = Instant::now();
    let stopped = call_cmd(&mac, &pc, "stop_run", json!({ "runId": "r1" }));
    assert_eq!(stopped, Err(OFFLINE.to_string()), "stop_run's session didn't start");
    assert!(t.elapsed() >= remote::noise::HANDSHAKE_LIMIT - Duration::from_secs(1), "after its 10 seconds: {:?}", t.elapsed());
    // MacBook sent the deflated call, passed on as p 0 of 2, and then only stop_run's handshake, a new session, passed on
    // as p 1 of 2 (the glued test picks its branch from that frame)
    let sent: Vec<Value> = f.relayed().into_iter().skip(mark).filter(|r| r.from == mac.id).map(|r| r.data).collect();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent[0]["n"] != 0 && sent[0]["p"] == 0 && sent[0]["of"] == 2, "the deflated call: {sent:?}");
    assert!(sent[1]["n"] == 0 && sent[1]["p"] == 1 && sent[1]["of"] == 2 && sent[1]["s"] != sent[0]["s"], "stop_run's handshake: {sent:?}");
    // PC never answered that handshake
    assert!(!f.relayed().iter().skip(mark).any(|r| r.from == pc.id && r.data["s"] == sent[1]["s"]), "PC answered a changed handshake");

    // MacBook shows PC offline, and Check again brings back a session that PC answers
    state_is(&mac, &pc.id, "offline", 30);
    assert_eq!(remote::noise::check_again(&mac.st, &pc.id).unwrap().state, "connected", "Check again starts a session");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN, "and PC answers it");
    let now = sessions_started(&f, &mac);
    assert!(now.len() >= before.len() + 2 && now.is_superset(&before), "stop_run's session and Check again's: {before:?} → {now:?}");
}

fn call_cmd(mac: &Hersir, pc: &Hersir, cmd: &str, args: Value) -> Result<Value, String> {
    remote::noise::call(&mac.st, &pc.id, cmd, &args, Duration::from_secs(20))
}

#[test]
fn remove_from_account_while_hersir_cloud_cant_be_reached_is_refused_and_changes_nothing() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = same_account(&f);
    // HT-176: removing signs the device out of the account, so only Hersir Cloud can do it: nothing is removed here first
    f.fail_next(fake::Failure::new("DELETE", &format!("/devices/{}", mac.id), 503, "", "Hersir Cloud is down."));
    assert_eq!(remote::account::remove(&pc.st, &mac.id).unwrap_err(), UNREACHABLE);
    // a refusal that isn't the network's is said as it is, and changes nothing either
    f.fail_next(fake::Failure::new("DELETE", &format!("/devices/{}", mac.id), 403, "not_yours", "This device is another account's."));
    assert_eq!(remote::account::remove(&pc.st, &mac.id).unwrap_err(), "This device is another account's.");
    // MacBook is still the account's, listed and connected on PC, signed in, and its calls are answered
    assert!(remote::account::device(&pc.st, &mac.id).unwrap().removed_at.is_none());
    assert!(f.devices(&f.account().id).into_iter().find(|d| d.id == mac.id).unwrap().revoked_at.is_none());
    connected_device(&pc, &mac.id);
    assert!(cloud::status(&mac.st).signed_in);
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
}
