//! GA-386 QA: device names, against GA-358's fake Hersir Cloud (and its relay for two Hersirs in one test).
//!
//! - Settings → Hersir Cloud's *This computer's name* (`cloud::set_name`): saving " MacBook " keeps "MacBook" in this
//!   computer's `devices` row, the status says it, the Computers rail (`hosts-changed`, `remote::host_list`) and Use from
//!   other devices (`remote-changed`) hear it at once, and Hersir Cloud's `GET /devices` says MacBook (one `PUT
//!   /devices/me`). An empty name, one of spaces, one over 60 characters or with a line break is refused with its sentence:
//!   nothing changes, nothing is sent, nothing is heard. 60 characters (letters with accents too) are fine.
//! - Signed out, the rename is kept here and reaches Hersir Cloud at the next sign-in.
//! - After an update, the next start tells Hersir Cloud the new version and the name (`PUT /devices/me`), and a start with
//!   nothing changed sends no `PUT`.
//! - Two paired computers: the other one's new name shows after its next reconcile (the 5 minutes' one,
//!   `doorbell::reconcile`), both ways (`remote_hosts` and `remote_devices`), and at once after Check again.
//! - `MIN_VERSION` is 0.22.0: a device or a host whose app string says 0.21.0 gets "Update Hersir on PC to use it from
//!   here."; two Hersirs of 0.22.0 pair and talk.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_cloud_client::api::{Api, DeviceChanges};
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_lib::cloud::{self, CloudStatus, Config};
use gizai_lib::remote::{self, Host, RemoteChange};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};

const NAME_EMPTY: &str = "Type a name for this computer.";
const NAME_TOO_LONG: &str = "A computer's name can be at most 60 characters.";
const NAME_CONTROL: &str = "A computer's name can't have line breaks or tabs.";
const OLD_PC: &str = "Update Hersir on PC to use it from here.";
const UNKNOWN: &str = "Update Hersir on PC to do this from here.";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the window heard: the event's name and its payload.
type Heard = Arc<Mutex<Vec<(String, Value)>>>;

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

/// A Hersir named `name` on new data, pointed at the fake, signed in or not; its doorbell doesn't run yet.
fn hersir(f: &FakeCloud, name: &str, sign_in: bool) -> Hersir {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let heard: Heard = Arc::default();
    let h = heard.clone();
    st.notify = Arc::new(move |n: runs::Note| {
        let (event, payload) = n.event();
        h.lock().unwrap().push((event.to_string(), payload));
    });
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    if sign_in {
        assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    }
    let id = st.db.device_id().to_ascii_lowercase();
    Hersir { st, id, heard, _dir: dir }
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

/// This computer's name in its `devices` row.
fn row_name(h: &Hersir) -> String {
    let id = h.st.db.device_id().to_string();
    h.st.db.read(|c| Ok(c.query_row("SELECT name FROM devices WHERE id = ?1", [&id], |r| r.get::<_, String>(0))?)).unwrap()
}

/// This computer as Hersir Cloud's `GET /devices` lists it: (name, app_version).
fn in_cloud(f: &FakeCloud, h: &Hersir) -> (String, String) {
    let d = f.devices(&f.account().id).into_iter().find(|d| d.id.eq_ignore_ascii_case(&h.id)).expect("this computer in Hersir Cloud");
    (d.name, d.app_version)
}

/// How many `PUT /devices/me` the fake answered so far.
fn puts(f: &FakeCloud) -> usize {
    f.calls().iter().filter(|c| c.method == "PUT" && c.path.ends_with("/devices/me")).count()
}

/// Calls to `/devices` of any kind so far.
fn device_calls(f: &FakeCloud) -> usize {
    f.calls().iter().filter(|c| c.path.contains("/devices")).count()
}

fn heard_names(h: &Hersir) -> Vec<String> {
    h.heard.lock().unwrap().iter().map(|(e, _)| e.clone()).collect()
}

/// This computer's first tile in the Computers rail.
fn rail_first(h: &Hersir) -> Host {
    remote::host_list(&h.st).into_iter().next().expect("this computer in the rail")
}

/// The host `id` as `h` lists it.
fn host(h: &Hersir, id: &str) -> Host {
    remote::host_list(&h.st).into_iter().find(|x| x.id == id).unwrap_or_else(|| panic!("{id} isn't among the hosts"))
}

fn state_is(h: &Hersir, id: &str, state: &str, secs: u64) -> Host {
    until(&format!("{id} shows as {state}"), secs, || Some(host(h, id)).filter(|x| x.state == state))
}

/// The device `id` as the host lists it.
fn device(h: &Hersir, id: &str) -> remote::RemoteDevice {
    remote::status(&h.st).devices.into_iter().find(|d| d.id == id).unwrap_or_else(|| panic!("{id} isn't among the devices"))
}

fn start(h: &Hersir, f: &FakeCloud) {
    remote::start(&h.st);
    until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
}

/// PC (switch on) offers a pairing; MacBook types the code; PC adds it with everything.
fn pair(pc: &Hersir, mac: &Hersir) {
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").unwrap();
    joining.join().unwrap().expect("MacBook paired");
}

/// PC and MacBook signed in, each saying it runs `pc_version` and `mac_version` in its sessions, the doorbells
/// connected, PC's switch on, and paired.
fn paired(f: &FakeCloud, pc_version: &str, mac_version: &str) -> (Hersir, Hersir) {
    let pc = hersir(f, "PC", true);
    let mac = hersir(f, "MacBook", true);
    pc.st.remote.set_app_version(pc_version);
    mac.st.remote.set_app_version(mac_version);
    pc.st.remote.set_battery(false);
    mac.st.remote.set_battery(true);
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    start(&pc, f);
    start(&mac, f);
    pair(&pc, &mac);
    (pc, mac)
}

// ---- This computer's name, in Settings → Hersir Cloud ----

#[test]
fn saving_macbook_shows_it_at_once_in_the_status_the_rail_and_use_from_other_devices_and_hersir_cloud_lists_it() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f, "PC", true);
    assert_eq!(cloud::status(&h.st).name, "PC", "the status has this computer's name, signed in");
    assert_eq!(in_cloud(&f, &h).0, "PC", "the sign-in told Hersir Cloud the name");
    let before = puts(&f);
    h.heard.lock().unwrap().clear();

    let s = cloud::set_name(&h.st, "  MacBook  ").expect("saved");
    // trimmed, in the row every place reads, in the answer
    assert_eq!(s.name, "MacBook");
    assert!(s.signed_in);
    assert_eq!(row_name(&h), "MacBook");
    assert_eq!(cloud::status(&h.st).name, "MacBook");
    // the Computers rail and Use from other devices hear it at once, then cloud-changed says it
    let heard = h.heard.lock().unwrap().clone();
    let rail = heard.iter().find(|(e, _)| e == "hosts-changed").unwrap_or_else(|| panic!("hosts-changed: {heard:?}"));
    assert_eq!(rail.1[0]["name"], "MacBook", "{:?}", rail.1);
    assert_eq!(rail.1[0]["state"], "this");
    assert!(heard.iter().any(|(e, _)| e == "remote-changed"), "{heard:?}");
    let changed = heard.iter().rev().find(|(e, _)| e == "cloud-changed").unwrap_or_else(|| panic!("cloud-changed: {heard:?}"));
    assert_eq!(changed.1["name"], "MacBook");
    assert_eq!(rail_first(&h).name, "MacBook");
    assert_eq!(rail_first(&h).id, h.st.db.device_id());
    // Hersir Cloud heard it before the answer: GET /devices says MacBook, after one PUT /devices/me
    assert_eq!(puts(&f), before + 1);
    assert_eq!(in_cloud(&f, &h), ("MacBook".to_string(), VERSION.to_string()));
    // the account's computers, as Your computers lists them (". this computer")
    let mine: Vec<_> = cloud::computers(&h.st).unwrap().into_iter().filter(|c| c.this).map(|c| c.name).collect();
    assert_eq!(mine, ["MacBook"]);

    // saving the same name again asks Hersir Cloud nothing
    let s = cloud::set_name(&h.st, "MacBook").unwrap();
    assert_eq!(s.name, "MacBook");
    assert_eq!(puts(&f), before + 1, "nothing to tell");
}

#[test]
fn an_empty_name_or_one_over_60_characters_is_refused_with_its_sentence_and_nothing_changes() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f, "PC", true);
    let calls = f.calls().len();
    h.heard.lock().unwrap().clear();
    let sixty_one = "x".repeat(61);
    for (typed, why) in [("", NAME_EMPTY), ("    ", NAME_EMPTY), (sixty_one.as_str(), NAME_TOO_LONG), ("Mac\nBook", NAME_CONTROL),
                         ("Mac\tBook", NAME_CONTROL)] {
        assert_eq!(cloud::set_name(&h.st, typed).unwrap_err(), why, "{typed:?}");
        assert_eq!(row_name(&h), "PC", "{typed:?} changed nothing");
        assert_eq!(cloud::status(&h.st).name, "PC");
        assert_eq!(rail_first(&h).name, "PC");
    }
    assert_eq!(f.calls().len(), calls, "nothing went to Hersir Cloud");
    assert!(heard_names(&h).is_empty(), "nothing was heard: {:?}", heard_names(&h));
    assert_eq!(in_cloud(&f, &h).0, "PC");

    // 60 characters are fine, spaces around them not counted; so are 60 letters with accents (characters, not bytes)
    let sixty = "y".repeat(60);
    assert_eq!(cloud::set_name(&h.st, &format!("  {sixty}  ")).unwrap().name, sixty);
    assert_eq!(in_cloud(&f, &h).0, sixty);
    let accents = "é".repeat(60);
    assert_eq!(cloud::set_name(&h.st, &accents).unwrap().name, accents);
    assert_eq!(row_name(&h), accents);
    assert_eq!(cloud::set_name(&h.st, &"é".repeat(61)).unwrap_err(), NAME_TOO_LONG);
    assert_eq!(row_name(&h), accents);
}

#[test]
fn a_name_saved_while_signed_out_reaches_hersir_cloud_at_the_next_sign_in() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f, "PC", false);
    let s = cloud::set_name(&h.st, "MacBook").expect("renamed while signed out");
    assert!(!s.signed_in);
    assert_eq!(s.name, "MacBook");
    assert_eq!(row_name(&h), "MacBook");
    assert_eq!(rail_first(&h).name, "MacBook", "the rail shows it signed out too");
    assert_eq!(device_calls(&f), 0, "signed out, nothing goes to Hersir Cloud");

    let s = cloud::sign_in(&h.st, browser, Duration::from_secs(60)).expect("signed in");
    assert!(s.signed_in);
    assert_eq!(s.name, "MacBook");
    assert_eq!(in_cloud(&f, &h), ("MacBook".to_string(), VERSION.to_string()), "the sign-in sent the name");
    // and the next start has nothing more to tell
    let before = puts(&f);
    cloud::tell_at_start(&h.st);
    assert_eq!(puts(&f), before, "no PUT when nothing changed");
}

#[test]
fn a_rename_hersir_cloud_cant_hear_is_done_here_and_reaches_it_at_the_next_reconcile() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f, "PC", true);
    f.fail_next(fake::Failure::new("PUT", "/devices/me", 503, "unavailable", "Hersir Cloud is down for a moment."));
    let s = cloud::set_name(&h.st, "MacBook").expect("renamed here all the same");
    assert!(s.signed_in, "a server that can't be reached signs nobody out");
    assert_eq!(s.name, "MacBook");
    assert_eq!(row_name(&h), "MacBook");
    assert_eq!(rail_first(&h).name, "MacBook");
    assert_eq!(s.backup.last_error, None, "no failure line under Last backup for it");
    assert_eq!(in_cloud(&f, &h).0, "PC", "Hersir Cloud hasn't heard yet");
    remote::doorbell::reconcile(&h.st);
    assert_eq!(in_cloud(&f, &h), ("MacBook".to_string(), VERSION.to_string()), "the reconcile told it");
}

#[test]
fn after_an_update_the_next_start_tells_hersir_cloud_the_version_and_name_and_a_start_with_nothing_changed_sends_no_put() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f, "PC", true);
    let account = f.account().id;
    // as a Hersir from before this one left it: Hersir Cloud says 0.21.0 and "this machine" (taken at its sign-in), and
    // this computer has no record of what Hersir Cloud took
    let token: Value = serde_json::from_str(&h.st.keychain.get(&cloud::keychain_key(&account, "token")).unwrap().expect("the token")).unwrap();
    let api = Api::new(f.url(), token["token"].as_str().unwrap()).unwrap();
    api.update_device(&DeviceChanges { name: Some("this machine".into()), app_version: Some("0.21.0".into()), ..Default::default() }).unwrap();
    h.st.db.write(None, |w| {
        w.conn().execute("DELETE FROM settings WHERE key = 'cloud_device_sent'", [])?;
        Ok(())
    }).unwrap();
    assert_eq!(in_cloud(&f, &h), ("this machine".to_string(), "0.21.0".to_string()));
    let before = puts(&f);

    // the next start (its doorbell's first round, then the reconcile when it connects)
    start(&h, &f);
    until("Hersir Cloud has the new version and the name", 30, || (in_cloud(&f, &h) == ("PC".to_string(), VERSION.to_string())).then_some(()));
    // give the connect's reconcile its moment: it finds nothing more to send
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(puts(&f), before + 1, "one PUT /devices/me with both");

    // Hersir quits and starts again with nothing changed: no PUT
    remote::stop(&h.st);
    let before = puts(&f);
    let calls_before = f.calls().len();
    start(&h, &f);
    until("the start's reconcile read the devices", 30, || {
        f.calls()[calls_before..].iter().any(|c| c.method == "GET" && c.path.ends_with("/devices")).then_some(())
    });
    std::thread::sleep(Duration::from_millis(500));
    cloud::tell_at_start(&h.st);
    remote::doorbell::reconcile(&h.st);
    assert_eq!(puts(&f), before, "nothing changed, nothing sent");
    assert_eq!(in_cloud(&f, &h), ("PC".to_string(), VERSION.to_string()));
}

// ---- Your other computers see the new name ----

#[test]
fn a_paired_computer_shows_the_others_new_name_after_its_next_reconcile_both_ways_and_at_once_after_check_again() {
    let f = FakeCloud::start().unwrap();
    // two Hersirs of 0.22.0, the oldest this one talks to: they pair and talk as before
    let (pc, mac) = paired(&f, "0.22.0", "0.22.0");
    state_is(&mac, &pc.id, "connected", 30);
    until("PC shows MacBook connected", 30, || Some(device(&pc, &mac.id)).filter(|d| d.connected));
    assert_eq!(remote::noise::call(&mac.st, &pc.id, "board", &json!({ "projectId": "p1" }), Duration::from_secs(20)).unwrap_err(), UNKNOWN,
               "a call goes through the session and PC answers it");
    assert_eq!(host(&mac, &pc.id).name, "PC");
    assert_eq!(device(&pc, &mac.id).name, "MacBook");

    // PC is renamed on itself: Hersir Cloud has it at once, MacBook at its next reconcile (no event comes for a rename)
    cloud::set_name(&pc.st, "Gaming PC").unwrap();
    assert_eq!(in_cloud(&f, &pc).0, "Gaming PC");
    assert_eq!(host(&mac, &pc.id).name, "PC", "MacBook has heard nothing yet");
    mac.heard.lock().unwrap().clear();
    remote::doorbell::reconcile(&mac.st);
    assert_eq!(host(&mac, &pc.id).name, "Gaming PC", "the 5 minutes' reconcile took the new name");
    assert_eq!(remote::pairing::host(&mac.st, &pc.id).unwrap().name, "Gaming PC", "remote_hosts has it");
    let heard = mac.heard.lock().unwrap().clone();
    let rail = heard.iter().rev().find(|(e, _)| e == "hosts-changed").unwrap_or_else(|| panic!("MacBook's rail hears it: {heard:?}"));
    assert!(rail.1.as_array().unwrap().iter().any(|h| h["id"] == pc.id.as_str() && h["name"] == "Gaming PC"), "{:?}", rail.1);
    // MacBook keeps PC as a device too (two desktops pair both ways): that row took the name as well
    assert_eq!(remote::pairing::device(&mac.st, &pc.id).unwrap().name, "Gaming PC", "remote_devices has it");
    // still connected, and talking
    assert_eq!(host(&mac, &pc.id).state, "connected");

    // MacBook is renamed on itself: PC's Use from other devices shows it after PC's next reconcile
    cloud::set_name(&mac.st, "MacBook Air").unwrap();
    assert_eq!(device(&pc, &mac.id).name, "MacBook");
    pc.heard.lock().unwrap().clear();
    remote::doorbell::reconcile(&pc.st);
    assert_eq!(device(&pc, &mac.id).name, "MacBook Air");
    assert_eq!(remote::pairing::device(&pc.st, &mac.id).unwrap().name, "MacBook Air");
    assert_eq!(host(&pc, &mac.id).name, "MacBook Air", "PC's own rail has MacBook as a host too");
    let heard = pc.heard.lock().unwrap().clone();
    let shown = heard.iter().rev().find(|(e, _)| e == "remote-changed").unwrap_or_else(|| panic!("PC's window hears it: {heard:?}"));
    assert!(shown.1["devices"].as_array().unwrap().iter().any(|d| d["id"] == mac.id.as_str() && d["name"] == "MacBook Air"), "{:?}", shown.1);

    // PC renamed again: MacBook's Check again shows it at once
    cloud::set_name(&pc.st, "Studio").unwrap();
    assert_eq!(host(&mac, &pc.id).name, "Gaming PC");
    let checked = remote::noise::check_again(&mac.st, &pc.id).expect("checked");
    assert_eq!(checked.name, "Studio", "{checked:?}");
    assert_eq!(host(&mac, &pc.id).name, "Studio");

    // a reconcile with nothing renamed changes nothing and says nothing
    mac.heard.lock().unwrap().clear();
    remote::doorbell::reconcile(&mac.st);
    assert_eq!(host(&mac, &pc.id).name, "Studio");
    assert!(!heard_names(&mac).iter().any(|e| e == "hosts-changed"), "{:?}", heard_names(&mac));
}

// ---- MIN_VERSION 0.22.0 ----

#[test]
fn min_version_is_0_22_0() {
    assert_eq!(remote::MIN_VERSION, "0.22.0");
}

#[test]
fn a_device_whose_app_string_says_0_21_0_is_refused_with_update_hersir_on_pc() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, VERSION, "0.21.0");
    let shown = state_is(&mac, &pc.id, "old_version", 30);
    assert_eq!(shown.message.as_deref(), Some(OLD_PC), "{shown:?}");
    assert_eq!(remote::noise::call(&mac.st, &pc.id, "board", &json!({ "projectId": "p1" }), Duration::from_secs(20)).unwrap_err(), OLD_PC);
    // PC keeps no session for it, so it never shows MacBook connected
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        assert!(!device(&pc, &mac.id).connected, "PC shows an older MacBook connected");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_host_whose_app_string_says_0_21_0_is_refused_with_update_hersir_on_pc() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "0.21.0", VERSION);
    let shown = state_is(&mac, &pc.id, "old_version", 30);
    assert_eq!(shown.message.as_deref(), Some(OLD_PC), "{shown:?}");
    assert_eq!(remote::noise::call(&mac.st, &pc.id, "board", &json!({ "projectId": "p1" }), Duration::from_secs(20)).unwrap_err(), OLD_PC);
    // Check again asks once more and still says so
    let checked = remote::noise::check_again(&mac.st, &pc.id).unwrap();
    assert_eq!((checked.state.as_str(), checked.message.as_deref()), ("old_version", Some(OLD_PC)));
    drop(pc);
}

/// The status a Settings window reads keeps the name field's value: `name` is in the contract's JSON.
#[test]
fn the_status_json_has_this_computers_name() {
    let f = FakeCloud::start().unwrap();
    let h = hersir(&f, "PC", false);
    let s: CloudStatus = cloud::status(&h.st);
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(v["name"], "PC");
}
