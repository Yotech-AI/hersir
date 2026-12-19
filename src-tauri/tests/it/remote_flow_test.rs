// GA-325 QA: Hersir on your other computers (src-tauri/src/remote/), two Hersirs in one test, each with its own data
// folder and keychain (`test_state`), signed in to GA-358's fake Hersir Cloud, whose relay and Reverb (fake_relay.rs) carry
// pairing and the sessions. "PC" is the host, "MacBook" the device.
//
// - Pairing: the host shows the device with its scope and the device shows the host connected; two desktops pair both
//   ways, and each then uses the other.
// - Refusals with their sentences: the switch off, an expired code, a device's key or the host's key replaced on the
//   way (a MAC that doesn't match), a pairing joined twice, a removed device.
// - What ends a session (a relay that tampers): a changed byte either way, a replayed frame, two swapped frames, a
//   removed device, the switch turned off; and a session older than 12 hours. A call after it starts a new session.
// - A host that goes off: shown offline within a minute, quitting, losing its connection, or going silent; a call then
//   gets "PC is offline." at once and nothing is queued for when it is back.
// - Keep-awake follows the switch, on by default without a battery; the switch tells Hersir Cloud; the tray's item turns
//   it the other way; the contract's JSON and the events `remote-changed` and `hosts-changed`.
// - GA-380 QA: a frame whose `p` or `of` the relay changed ends the session either way, and GA-375's lost `stop_run`
//   (glued to the deflated call before it) ends it too; Remove while Hersir Cloud can't be reached ends the session at
//   once, says "Removed here. Hersir Cloud is told as soon as it can be reached.", and tells it once the doorbell is back.
// - GA-383 QA: a host's waiting pairing asks Hersir Cloud every 3 seconds (`GET /pairings/{id}`, counted in the fake's
//   calls), finds a device whose pairing.joined the fake dropped, and stops asking at a device found, Cancel on the
//   question, a new code, Cancel, the switch turned off, quitting, and when the pairing runs out.
// - GA-388 QA: the glued stop_run test's branch for a fast PC, taken every time: stop_run sent after PC's bye starts a
//   session whose handshake takes the relay's second change, answers "PC is offline.", and Check again brings PC back.
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_cloud_client::fake::{self, FakeCloud, Tamper};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, Host, RemoteChange, RemoteStatus};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};

const TURN_ON_FIRST: &str = "Turn on Use from other devices first.";
const EXPIRED: &str = "That code has expired: show a new one on PC.";
const REMOVED: &str = "This device was removed from PC.";
const OFFLINE: &str = "PC is offline.";
const REMOTE_OFF: &str = "Remote use is off on PC.";
const WENT_OFFLINE: &str = "PC went offline before it answered. Check on PC whether it was done.";
const UNKNOWN: &str = "Update Hersir on PC to do this from here.";
const DEVICE_MISMATCH: &str = "A device joined with a code that doesn't match. Show a new code and try again.";
const HOST_MISMATCH: &str = "PC's answer doesn't match the code: show a new one on PC and try again.";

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

/// PC with its switch on offers a pairing; MacBook types the code; PC adds it with `scope`. Returns what `host_pair` returned.
fn pair(pc: &Hersir, mac: &Hersir, scope: &str) -> Vec<Host> {
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    let joined = until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    assert_eq!((joined.device_id.as_str(), joined.name.as_str(), joined.kind.as_str()), (mac.id.as_str(), "MacBook", "desktop"));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, scope).unwrap();
    joining.join().unwrap().expect("MacBook paired")
}

/// PC (switch on) and MacBook, both connected to the fake's Reverb, paired with everything, and their session up.
fn paired(f: &FakeCloud) -> (Hersir, Hersir) {
    let pc = hersir(f, "PC", false);
    let mac = hersir(f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, f);
    start(&mac, f);
    pair(&pc, &mac, "full");
    state_is(&mac, &pc.id, "connected", 30);
    connected_device(&pc, &mac.id);
    // GA-374: at a session's start MacBook reads PC's directory (`remote_directory`). The tests below count or drop the
    // frames that come after pairing, so they start once PC has answered that read (a sealed frame of PC's).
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

// ---- pairing ----

#[test]
fn two_hersirs_pair_through_the_relay_the_host_shows_the_devices_scope_and_the_device_shows_the_host_connected() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    assert_ne!(pc.id, mac.id);
    let on = set(&pc, Some(true), None).unwrap();
    assert!(on.on && on.signed_in && on.plan && on.problem.is_none(), "{on:?}");
    start(&pc, &f);
    start(&mac, &f);

    let hosts = pair(&pc, &mac, "board");
    // MacBook: this computer first, then PC, connected (or connecting a moment longer)
    assert_eq!(hosts[0].state, "this");
    assert_eq!(hosts[0].id, mac.id);
    assert_eq!((hosts[1].id.as_str(), hosts[1].name.as_str()), (pc.id.as_str(), "PC"));
    assert!(matches!(hosts[1].state.as_str(), "connected" | "connecting"), "{:?}", hosts[1]);
    let shown = state_is(&mac, &pc.id, "connected", 30);
    assert_eq!(shown.message, None);
    assert_eq!(shown.offline_since, None);

    // PC: MacBook with what it may do, connected, and when it was last seen
    let d = connected_device(&pc, &mac.id);
    assert_eq!((d.name.as_str(), d.kind.as_str(), d.scope.as_str()), ("MacBook", "desktop", "board"));
    assert!(d.last_seen_at.is_some() && d.paired_at > 0 && !d.push);
    let row = remote::pairing::device(&pc.st, &mac.id).unwrap();
    assert_eq!(row.box_pub.len(), 32, "MacBook's key pinned at pairing");
    assert!(remote::status(&pc.st).pairing.is_none(), "the pairing is done");
    // the relay has the pair, both ways (two desktops)
    let pairs = f.pairs();
    assert!(pairs.contains(&(pc.id.clone(), mac.id.clone())) && pairs.contains(&(mac.id.clone(), pc.id.clone())), "{pairs:?}");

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
fn two_desktops_pair_both_ways_and_each_uses_the_other() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    // MacBook keeps PC as a device of its own, with everything; PC keeps MacBook as a host
    let back = remote::pairing::device(&mac.st, &pc.id).expect("PC is MacBook's device too");
    assert_eq!((back.name.as_str(), back.scope.as_str(), back.removed_at), ("PC", "full", None));
    assert!(remote::pairing::host(&pc.st, &mac.id).is_some(), "MacBook is one of PC's hosts");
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
    let (pc, mac) = paired(&f);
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
fn pairing_needs_the_switch_on_and_an_expired_code_is_refused_with_the_hosts_name() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    start(&pc, &f);
    start(&mac, &f);
    assert_eq!(remote::pairing::start(&pc.st).unwrap_err(), TURN_ON_FIRST);
    set(&pc, Some(true), None).unwrap();
    let p = remote::pairing::start(&pc.st).unwrap();
    assert!(p.code.starts_with("HP-") && p.code.len() == 3 + 40 + 9, "{}", p.code);
    assert!(p.qr.starts_with("https://app.hersir.dev/pair#p=") && p.qr.contains(&pc.id), "{}", p.qr);
    assert!(p.expires_at > gizai_core::ids::now_ms() + 4 * 60 * 1000, "about 5 minutes");
    assert_eq!(p.joined, None);

    f.expire_pairing(&p.pairing_id);
    assert_eq!(remote::pairing::pair(&mac.st, &p.code, None).unwrap_err(), EXPIRED);
    assert!(remote::pairing::hosts(&mac.st).is_empty());
    assert!(f.pairs().is_empty());
    // PC shows it ran out once its 5 minutes are over too
    // (the fake's clock ended it; PC's own counts from expires_at, so a new code is what it offers)
    let again = remote::pairing::start(&pc.st).unwrap();
    assert_ne!(again.pairing_id, p.pairing_id);
    // the switch off after Add a device: Add is refused too
    set(&pc, Some(false), None).unwrap();
    assert_eq!(remote::pairing::answer(&pc.st, &again.pairing_id, true, "full").unwrap_err(), TURN_ON_FIRST);
    assert!(remote::status(&pc.st).pairing.is_none(), "turning it off ends the pairing it offered");
}

#[test]
fn a_pairing_the_host_cancels_can_no_longer_be_joined() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    // a new Add a device replaces the code that waits
    let q = remote::pairing::start(&pc.st).unwrap();
    assert_eq!(remote::status(&pc.st).pairing.map(|x| x.pairing_id), Some(q.pairing_id.clone()));
    assert_eq!(remote::pairing::pair(&mac.st, &p.code, None).unwrap_err(), EXPIRED, "the first code was cancelled");
    // Cancel (remote_pair_cancel) on PC
    remote::pairing::cancel(&pc.st, &q.pairing_id).unwrap();
    assert!(remote::status(&pc.st).pairing.is_none());
    assert_eq!(remote::pairing::pair(&mac.st, &q.code, None).unwrap_err(), EXPIRED);
    assert!(remote::pairing::hosts(&mac.st).is_empty() && remote::status(&pc.st).devices.is_empty() && f.pairs().is_empty());
}

#[test]
fn a_device_key_replaced_on_the_way_ends_the_pairing_on_the_host() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    f.replace_next_join_key();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    let shown = until("PC finds the device's MAC wrong", 30, || remote::status(&pc.st).pairing.filter(|p| p.problem.is_some()));
    assert_eq!(shown.problem.as_deref(), Some(DEVICE_MISMATCH));
    assert_eq!(shown.joined, None, "PC never asks to add it");
    assert!(remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").is_err(), "and can't add it");
    assert!(remote::status(&pc.st).devices.is_empty());
    assert!(f.pairs().is_empty(), "no pair was made");
    // MacBook waits for an answer that won't come: Cancel ends it
    std::thread::sleep(Duration::from_millis(500));
    remote::pairing::cancel(&mac.st, "").unwrap();
    let e = joining.join().unwrap().unwrap_err();
    assert_eq!(e, "The pairing was cancelled.");
    assert!(remote::pairing::hosts(&mac.st).is_empty());
}

#[test]
fn a_host_key_replaced_on_the_way_is_refused_on_the_device_and_the_pair_goes_again() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);
    f.replace_next_confirm_key();
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").unwrap();
    assert_eq!(joining.join().unwrap().unwrap_err(), HOST_MISMATCH);
    assert!(remote::pairing::hosts(&mac.st).is_empty(), "MacBook keeps no host");
    assert!(remote::pairing::devices(&mac.st).is_empty(), "nor PC as its device");
    assert!(f.pairs().is_empty(), "the pairs the server made go again: {:?}", f.pairs());
    // PC hears the pair went, and no longer lists MacBook
    until("PC drops MacBook", 30, || remote::status(&pc.st).devices.is_empty().then_some(()));
}

#[test]
fn a_pairing_cant_be_joined_twice() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    let other = hersir(&f, "Laptop", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);
    start(&other, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    // another computer with the same code, while PC asks whether to add MacBook
    assert_eq!(remote::pairing::pair(&other.st, &p.code, None).unwrap_err(), EXPIRED);
    assert_eq!(remote::status(&pc.st).pairing.and_then(|p| p.joined).map(|j| j.device_id), Some(mac.id.clone()), "still MacBook");
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").unwrap();
    joining.join().unwrap().unwrap();
    // and after it is done, by anyone
    assert_eq!(remote::pairing::pair(&other.st, &p.code, None).unwrap_err(), EXPIRED);
    assert_eq!(remote::status(&pc.st).devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["MacBook"]);
    assert!(remote::pairing::hosts(&other.st).is_empty());
}

// ---- GA-383: the host asks about its waiting pairing itself ----
// (the log line, and the pairing.joined lost while the connection to Reverb was away: remote_pairing_asking_test.rs)

/// How often PC asked Hersir Cloud whether a device joined pairing `id` (`GET /pairings/{id}`), and how many of those
/// found one (200; a 404 is nobody yet).
fn asked(f: &FakeCloud, id: &str) -> (usize, usize) {
    let end = format!("/pairings/{}", id.to_ascii_lowercase());
    let calls: Vec<_> = f.calls().into_iter().filter(|c| c.method == "GET" && c.path.to_ascii_lowercase().ends_with(&end)).collect();
    (calls.len(), calls.iter().filter(|c| c.status == 200).count())
}

/// Waits until PC asked about pairing `id` at least `n` times.
fn asks(f: &FakeCloud, id: &str, n: usize) {
    until(&format!("PC asks about its pairing {n} times"), 15, || (asked(f, id).0 >= n).then_some(()));
}

/// Once the pairing `id` ended: how often PC asked about it by then (a moment later, so a read under way is counted).
fn when_ended(f: &FakeCloud, id: &str) -> (String, usize) {
    std::thread::sleep(Duration::from_millis(300));
    (id.to_string(), asked(f, id).0)
}

/// Long enough for two more asks, had the asking gone on.
fn two_asks_later() {
    std::thread::sleep(remote::pairing::ASK_EVERY * 2 + Duration::from_secs(1));
}

#[test]
fn ga383_a_waiting_pairing_asks_every_3_seconds_and_stops_at_a_new_code_cancel_the_switch_turned_off_and_quit() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "PC", false);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    assert_eq!(remote::pairing::ASK_EVERY, Duration::from_secs(3));

    // nobody joins: PC asks every 3 seconds, and Hersir Cloud answers 404 each time
    let began = Instant::now();
    let p1 = remote::pairing::start(&pc.st).unwrap();
    asks(&f, &p1.pairing_id, 2);
    let took = began.elapsed();
    assert!(took >= Duration::from_millis(5_500) && took < Duration::from_secs(10), "two asks after {took:?}: every 3 s");
    assert_eq!(asked(&f, &p1.pairing_id).1, 0, "nobody joined");
    assert!(remote::status(&pc.st).pairing.is_some_and(|p| p.joined.is_none() && p.problem.is_none()), "a 404 keeps it waiting");

    let mut ended = Vec::new();
    // a new code: the first one's asking stops
    let p2 = remote::pairing::start(&pc.st).unwrap();
    ended.push(when_ended(&f, &p1.pairing_id));
    asks(&f, &p2.pairing_id, 1);
    // Cancel (remote_pair_cancel)
    remote::pairing::cancel(&pc.st, &p2.pairing_id).unwrap();
    ended.push(when_ended(&f, &p2.pairing_id));
    // the switch turned off
    let p3 = remote::pairing::start(&pc.st).unwrap();
    asks(&f, &p3.pairing_id, 1);
    set(&pc, Some(false), None).unwrap();
    ended.push(when_ended(&f, &p3.pairing_id));
    // Hersir quits
    set(&pc, Some(true), None).unwrap();
    let p4 = remote::pairing::start(&pc.st).unwrap();
    asks(&f, &p4.pairing_id, 1);
    remote::stop(&pc.st);
    assert!(remote::status(&pc.st).pairing.is_none(), "quitting lets go of the pairing");
    ended.push(when_ended(&f, &p4.pairing_id));

    two_asks_later();
    for (why, (id, n)) in ["a new code", "Cancel", "the switch turned off", "quit"].into_iter().zip(ended) {
        assert_eq!(asked(&f, &id).0, n, "PC still asks about a pairing ended by {why}");
    }
}

#[test]
fn ga383_the_asking_stops_when_the_pairing_runs_out() {
    let f = FakeCloud::start().unwrap();
    f.set_pairing_length(4_000);
    let pc = hersir(&f, "PC", false);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    assert!(p.expires_at <= gizai_core::ids::now_ms() + 4_000, "the host's clock sees the shorter pairing too");
    asks(&f, &p.pairing_id, 1);
    let shown = until("PC shows the code ran out", 10, || remote::status(&pc.st).pairing.filter(|x| x.problem.is_some()));
    assert_eq!(shown.problem.as_deref(), Some("This code has expired."));
    let (id, n) = when_ended(&f, &p.pairing_id);
    two_asks_later();
    assert_eq!(asked(&f, &id).0, n, "PC still asks about a pairing that ran out");
}

#[test]
fn ga383_with_pairing_joined_dropped_the_asking_finds_the_device_stops_and_cancel_on_the_question_pairs_nothing() {
    let f = FakeCloud::start().unwrap();
    f.drop_events("pairing.joined", true);
    let pc = hersir(&f, "PC", false);
    let mac = hersir(&f, "MacBook", true);
    set(&pc, Some(true), None).unwrap();
    start(&pc, &f);
    start(&mac, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    let joined = until("PC finds MacBook by asking", 10, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    assert_eq!((joined.device_id.as_str(), joined.name.as_str()), (mac.id.as_str(), "MacBook"));
    // the device is read once, and then the asking stops, before PC's answer
    let (n, found) = asked(&f, &p.pairing_id);
    assert_eq!(found, 1, "PC read MacBook once");
    two_asks_later();
    assert_eq!(asked(&f, &p.pairing_id).0, n, "PC still asks once it found the device");
    // Cancel on the question: nothing is paired, and PC doesn't ask again
    remote::pairing::answer(&pc.st, &p.pairing_id, false, "full").unwrap();
    assert!(remote::status(&pc.st).pairing.is_none());
    two_asks_later();
    assert_eq!(asked(&f, &p.pairing_id).0, n, "PC asks again after Cancel");
    assert!(remote::status(&pc.st).devices.is_empty() && f.pairs().is_empty());
    // MacBook waits for an answer that won't come: its own Cancel ends it
    remote::pairing::cancel(&mac.st, "").unwrap();
    assert_eq!(joining.join().unwrap().unwrap_err(), "The pairing was cancelled.");
}

// ---- what ends a session ----

#[test]
fn a_changed_byte_from_the_device_ends_the_session_and_the_next_call_starts_a_new_one() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    let before = sessions_started(&f, &mac);
    f.tamper_next(Some(&mac.id), Tamper::FlipByte);
    assert_eq!(call(&mac, &pc).unwrap_err(), WENT_OFFLINE, "PC ends the session: the call isn't answered");
    a_new_session_follows(&f, &pc, &mac, &before);
}

#[test]
fn a_changed_byte_from_the_host_ends_the_session_and_the_next_call_starts_a_new_one() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
fn removing_the_device_ends_its_session_and_its_calls_are_refused() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    let s = remote::pairing::remove_device(&pc.st, &mac.id).unwrap();
    assert!(s.devices.is_empty(), "{s:?}");
    assert!(remote::pairing::device(&pc.st, &mac.id).unwrap().removed_at.is_some());
    assert!(!f.pairs().contains(&(pc.id.clone(), mac.id.clone())));
    let shown = state_is(&mac, &pc.id, "removed", 30);
    assert_eq!(shown.message.as_deref(), Some(REMOVED));
    let t = Instant::now();
    assert_eq!(call(&mac, &pc).unwrap_err(), REMOVED);
    assert!(t.elapsed() < Duration::from_secs(1), "at once: {:?}", t.elapsed());
    // Check again doesn't bring it back
    assert_eq!(remote::noise::check_again(&mac.st, &pc.id).unwrap().state, "removed");
    assert_eq!(call(&mac, &pc).unwrap_err(), REMOVED);
    assert!(remote::status(&pc.st).devices.is_empty());
}

#[test]
fn turning_the_switch_off_ends_the_session_and_says_so_on_the_device() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
    let t = Instant::now();
    remote::stop(&pc.st);
    let shown = state_is(&mac, &pc.id, "offline", 60);
    assert!(t.elapsed() < Duration::from_secs(60), "{:?}", t.elapsed());
    assert_eq!(shown.message.as_deref(), Some(OFFLINE));
    assert!(shown.offline_since.is_some());
    refused_at_once(&f, &pc, &mac);
    refused_at_once(&f, &pc, &mac);

    // PC comes back: the refused calls were never sent, and a new call works at once
    let mark = f.relayed().len();
    remote::start(&pc.st);
    until("PC is back", 30, || (f.online(&pc.id) && host(&mac, &pc.id).state != "offline").then_some(()));
    std::thread::sleep(Duration::from_secs(2));
    let after: Vec<_> = f.relayed().into_iter().skip(mark).filter(|r| r.from == mac.id).collect();
    assert!(after.iter().all(|r| r.data["n"] == 0), "at most a new handshake from MacBook, no call: {after:?}");
    assert_eq!(call(&mac, &pc).unwrap_err(), UNKNOWN);
    assert_eq!(state_is(&mac, &pc.id, "connected", 5).offline_since, None);
}

#[test]
fn a_host_that_loses_its_connection_shows_offline_within_a_minute() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    // nothing asked of the system in tests, and nothing held while the switch is off
    assert!(!pc.st.remote.awake_held() && !laptop.st.remote.awake_held());
    assert!(remote::status(&pc.st).keep_awake, "a computer without a battery keeps itself awake by default");
    assert!(!remote::status(&laptop.st).keep_awake, "a laptop doesn't");
    assert!(!remote::is_on(&pc.st), "the switch is off by default");

    assert!(set(&pc, Some(true), None).unwrap().on);
    assert!(pc.st.remote.awake_held(), "on: kept awake");
    set(&pc, None, Some(false)).unwrap();
    assert!(!pc.st.remote.awake_held(), "Keep PC awake off");
    set(&pc, None, Some(true)).unwrap();
    assert!(pc.st.remote.awake_held());
    set(&pc, Some(false), None).unwrap();
    assert!(!pc.st.remote.awake_held(), "the switch off lets go");
    assert!(remote::status(&pc.st).keep_awake, "the setting stays");

    set(&laptop, Some(true), None).unwrap();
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
    assert!(!remote_on());
    set(&pc, Some(true), None).unwrap();
    assert!(remote_on(), "PUT /devices/me remote_on true");
    set(&pc, Some(false), None).unwrap();
    assert!(!remote_on());

    // signed out: the switch can't go on, and the status says why
    let dir = tempfile::tempdir().unwrap();
    let out = gizai_lib::test_state(dir.path());
    let s = remote::status(&out);
    assert!(!s.on && !s.signed_in && !s.plan);
    assert_eq!(s.problem.as_ref().map(|p| p.kind.as_str()), Some("signed_out"));
    assert!(remote::set(&out, RemoteChange { on: Some(true), keep_awake: None }).is_err());
    assert!(!remote::is_on(&out));
    assert!(remote::pairing::start(&out).is_err());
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

    remote::tray_clicked(&pc.st);
    until("the tray's click turns the switch on", 30, || remote::is_on(&pc.st).then_some(()));
    until("the window hears it on", 30, || (last_said_on(&pc.heard) == Some(true)).then_some(()));
    assert!(remote_on(), "Hersir Cloud hears it too");
    assert!(pc.st.remote.awake_held(), "PC is kept awake");

    remote::tray_clicked(&pc.st);
    until("a second click turns it off", 30, || (!remote::is_on(&pc.st)).then_some(()));
    until("the window hears it off", 30, || (last_said_on(&pc.heard) == Some(false)).then_some(()));
    assert!(!remote_on() && !pc.st.remote.awake_held());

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
    let p = serde_json::to_value(remote::pairing::start(&pc.st).unwrap()).unwrap();
    // 5.8's Pairing, and `problem` beyond it
    assert_eq!(keys_of(&p), ["code", "expiresAt", "joined", "pairingId", "problem", "qr"]);
    let code = p["code"].as_str().unwrap().to_string();
    let st = mac.st.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    let joined = until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    assert_eq!(keys_of(&serde_json::to_value(&joined).unwrap()), ["deviceId", "kind", "name"]);
    let s = serde_json::to_value(remote::pairing::answer(&pc.st, p["pairingId"].as_str().unwrap(), true, "full").unwrap()).unwrap();
    joining.join().unwrap().unwrap();
    // 5.8's RemoteStatus, and `pairing` and HT-148's `request` (null while no phone asks) beyond it
    assert_eq!(keys_of(&s), ["devices", "keepAwake", "on", "pairing", "plan", "problem", "request", "signedIn"]);
    assert!(s["request"].is_null());
    assert_eq!(keys_of(&s["devices"][0]), ["connected", "id", "kind", "lastSeenAt", "name", "pairedAt", "push", "scope"]);
    assert_eq!(s["devices"][0]["scope"], "full");
    state_is(&mac, &pc.id, "connected", 30);
    let hosts = serde_json::to_value(remote::host_list(&mac.st)).unwrap();
    for h in hosts.as_array().unwrap() {
        assert_eq!(keys_of(h), ["id", "inbox", "message", "name", "offlineSince", "projects", "state"]);
    }
    assert_eq!(hosts[0]["state"], "this");
    assert_eq!(hosts[1]["state"], "connected");

    // the events: the host's status as `remote-changed`, the device's hosts as `hosts-changed`
    let pc_heard = pc.heard.lock().unwrap().clone();
    assert!(pc_heard.iter().any(|(e, v)| *e == "remote-changed" && v["devices"].as_array().is_some_and(|d| d.iter().any(|d| d["id"] == mac.id.as_str()))),
            "PC's window hears MacBook was added");
    assert!(pc_heard.iter().any(|(e, v)| *e == "remote-changed" && v["pairing"]["joined"]["name"] == "MacBook"), "and that it joined");
    let mac_heard = mac.heard.lock().unwrap().clone();
    assert!(mac_heard.iter().any(|(e, v)| *e == "hosts-changed"
        && v.as_array().is_some_and(|h| h.iter().any(|h| h["id"] == pc.id.as_str() && h["state"] == "connected"))),
            "MacBook's window hears PC is connected");

    // PC goes: MacBook's window hears it is offline
    remote::stop(&pc.st);
    until("MacBook's window hears PC is offline", 60, || mac.heard.lock().unwrap().iter().any(|(e, v)| *e == "hosts-changed"
        && v.as_array().is_some_and(|h| h.iter().any(|h| h["id"] == pc.id.as_str() && h["state"] == "offline"
            && h["message"] == OFFLINE && h["offlineSince"].is_i64()))).then_some(()));

    // the commands are the app's, and the window can call them
    let lib = include_str!("../../src/lib.rs");
    for c in ["remote::remote_status", "remote::remote_set", "remote::remote_pair_start", "remote::remote_pair_answer",
              "remote::remote_pair_cancel", "remote::remote_remove_device", "remote::remote_disconnect_all", "remote::hosts",
              "remote::host_pair", "remote::host_check_again"] {
        assert!(lib.contains(c), "{c} isn't in the invoke handler");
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
    // Tauri hands the window's camelCase names to the commands' snake_case arguments: 5.8's
    // remoteSet(s), remotePairAnswer(pairingId, add, scope), remotePairCancel(pairingId), remoteRemoveDevice(id),
    // hostPair(code) and hostCheckAgain(hostId), as GA-328's src/api.ts sends them
    let src = include_str!("../../src/remote/mod.rs");
    let want: [(&str, &[&str]); 10] = [
        ("remote_status", &[]),
        ("remote_set", &["s"]),
        ("remote_pair_start", &[]),
        ("remote_pair_answer", &["pairing_id", "add", "scope"]),
        ("remote_pair_cancel", &["pairing_id"]),
        ("remote_remove_device", &["id"]),
        ("remote_disconnect_all", &[]),
        ("hosts", &[]),
        ("host_pair", &["code", "host_id"]),
        ("host_check_again", &["host_id"]),
    ];
    for (name, args) in want {
        assert_eq!(command_args(src, name), args, "{name}'s arguments");
    }
    // host_pair's hostId is beyond 5.8, so the window may leave it out
    assert!(src.contains("code: String, host_id: Option<String>"), "host_pair's hostId is optional");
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
    let (pc, mac) = paired(&f);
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
fn remove_device_while_hersir_cloud_cant_be_reached_ends_the_session_at_once_and_tells_it_once_it_can() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    assert!(f.pairs().contains(&(pc.id.clone(), mac.id.clone())));
    f.fail_next(fake::Failure::new("DELETE", "/pairs", 503, "", "Hersir Cloud is down."));
    let t = Instant::now();
    let e = remote::pairing::remove_device(&pc.st, &mac.id).unwrap_err();
    assert_eq!(e, "Removed here. Hersir Cloud is told as soon as it can be reached.");
    assert_eq!(remote::pairing::REMOVED_HERE, e);
    assert!(t.elapsed() < Duration::from_secs(5), "at once: {:?}", t.elapsed());
    // here: marked removed, listed nowhere, its session ended, and kept to tell Hersir Cloud
    assert!(remote::pairing::device(&pc.st, &mac.id).unwrap().removed_at.is_some());
    assert!(remote::status(&pc.st).devices.is_empty());
    assert_eq!(remote::pairing::unpair_pending(&pc.st), vec![mac.id.clone()]);
    assert!(f.pairs().contains(&(pc.id.clone(), mac.id.clone())), "Hersir Cloud wasn't told yet");
    // MacBook heard bye removed: its calls are refused at once, and Check again doesn't bring it back
    let shown = state_is(&mac, &pc.id, "removed", 30);
    assert_eq!(shown.message.as_deref(), Some(REMOVED));
    assert_eq!(call(&mac, &pc).unwrap_err(), REMOVED);
    // Check again on MacBook while Hersir Cloud still has the pair: MacBook tries again (its reconcile reads the pair),
    // but PC no longer takes its key, so nothing is answered and no session starts
    let again = remote::noise::check_again(&mac.st, &pc.id).unwrap();
    assert_ne!(again.state, "connected", "{again:?}");
    let e = call(&mac, &pc).unwrap_err();
    assert_ne!(e, UNKNOWN, "PC never answers MacBook");
    assert!(remote::status(&pc.st).devices.is_empty(), "no session on PC");
    // Hersir Cloud can be reached again: the doorbell connects again and tells it
    f.disconnect(&pc.id);
    until("Hersir Cloud removed the pair", 60, || (!f.pairs().contains(&(pc.id.clone(), mac.id.clone()))).then_some(()));
    until("PC no longer keeps it", 10, || remote::pairing::unpair_pending(&pc.st).is_empty().then_some(()));
    // and MacBook shows it removed for good
    assert_eq!(remote::noise::check_again(&mac.st, &pc.id).unwrap().state, "removed");
    assert_eq!(call(&mac, &pc).unwrap_err(), REMOVED);
    assert!(remote::status(&pc.st).devices.is_empty());
}

#[test]
fn remove_device_with_hersir_cloud_reachable_says_nothing_more_and_keeps_nothing_to_tell() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    let s = remote::pairing::remove_device(&pc.st, &mac.id).unwrap();
    assert!(s.devices.is_empty());
    assert!(remote::pairing::unpair_pending(&pc.st).is_empty());
    assert!(!f.pairs().contains(&(pc.id.clone(), mac.id.clone())));
    // a refusal that won't pass by itself (not a network or server error) is said as it is and isn't kept
    let other = hersir(&f, "Laptop", true);
    start(&other, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    let (st, code) = (other.st.clone(), p.code.clone());
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears Laptop join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "board").unwrap();
    joining.join().unwrap().expect("Laptop paired");
    f.fail_next(fake::Failure::new("DELETE", "/pairs", 403, "forbidden", "That pair isn't yours."));
    let e = remote::pairing::remove_device(&pc.st, &other.id).unwrap_err();
    assert_ne!(e, remote::pairing::REMOVED_HERE);
    assert!(remote::pairing::device(&pc.st, &other.id).unwrap().removed_at.is_some(), "removed here all the same");
    assert!(remote::pairing::unpair_pending(&pc.st).is_empty());
}
