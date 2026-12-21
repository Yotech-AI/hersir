//! HT-176 QA: the same account is the trust, against GA-358's fake Hersir Cloud. Whole Hersirs ("Linux PC", "MacBook",
//! "Laptop"), each with its own data folder and keychain, signed in to the fake; a web device (the PWA on a phone) is
//! played here: registered on the account with keys of its own, its own token and its own connection to the fake's
//! Reverb, starting Noise KK sessions with a host as src/web/client.ts does.
//!
//! - Two desktops and a web device of one account reach each other with no pairing step: sessions start and each host's
//!   directory arrives; nothing asks Hersir Cloud to pair.
//! - One truth, `GET /devices` (Jefsev's screenshot: Linux PC on, MacBook asleep): a computer the account lists is never
//!   refused as not signed in, also by a desktop that hasn't read the list yet, and a phone whose `device.added` was
//!   lost; MacBook asleep is offline, never "not signed in".
//! - Another account's device, or a removed one, can't start a session; removing a device (on the account page, or
//!   Remove from account here) ends its sessions at once.
//! - `device.added` and `device.removed` update the lists without a restart; a lost event is caught up by the reconcile.
//! - Use from other devices is on by default, also for a Hersir from before HT-176 that never saved the switch; the
//!   switch still turns it off.
//! - A desktop whose own token ran out is signed out, says so, leaves Reverb, and isn't left listed as On for the others;
//!   signing in again brings it back.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::api::{Device, NewDevice};
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::noise::{self as cloud_noise, DeviceHandshake, Frame};
use gizai_cloud_client::{Api, Error, pusher};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, Host, RemoteChange, RemoteDevice, dispatch, forward};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};

const NOT_SIGNED_IN: &str = "That computer isn't signed in to your Hersir Cloud account.";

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

/// A Hersir named `name` (with a battery or not), signed in to the fake's first account; its doorbell doesn't run yet.
/// It answers its devices' session calls (`remote_directory`) as the app does; anything else is refused.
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
    let runner: dispatch::Runner = Arc::new(|_: &AppState, cmd: &str, _: Value| Err(format!("{cmd} isn't run in this test")));
    st.remote.set_handler(dispatch::handler(runner));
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

/// A project of `h`'s, for its directory.
fn project(h: &Hersir, name: &str, key: &str) {
    gizai_core::projects::create(&h.st.db, &h.st.you_id, gizai_core::model::ProjectInput { name: name.into(), key: key.into(), ..Default::default() })
        .unwrap();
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

/// The doorbell runs and the fake has the computer in the account's presence channel.
fn start(h: &Hersir, f: &FakeCloud) {
    remote::start(&h.st);
    until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
}

/// The host `id` as `h`'s rail lists it.
fn host_of(h: &Hersir, id: &str) -> Option<Host> {
    remote::host_list(&h.st).into_iter().find(|x| x.id == id)
}

fn host_is(h: &Hersir, id: &str, state: &str, secs: u64) -> Host {
    until(&format!("{id} shows as {state}"), secs, || host_of(h, id).filter(|x| x.state == state))
}

/// The device `id` as `h`'s Use from other devices lists it.
fn device_of(h: &Hersir, id: &str) -> Option<RemoteDevice> {
    remote::status(&h.st).devices.into_iter().find(|d| d.id == id)
}

fn connected_device(h: &Hersir, id: &str) -> RemoteDevice {
    until(&format!("{id} shows connected"), 30, || device_of(h, id).filter(|d| d.connected))
}

/// A device as Hersir Cloud lists it to `api`'s device (`GET /devices`).
fn listed_to(api: &Api, id: &str) -> Device {
    api.devices().expect("GET /devices").into_iter().find(|d| d.id.eq_ignore_ascii_case(id)).unwrap_or_else(|| panic!("{id} isn't listed"))
}

/// A device on the fake, as its own account lists it.
fn on_cloud(f: &FakeCloud, account: &str, id: &str) -> Device {
    f.devices(account).into_iter().find(|d| d.id.eq_ignore_ascii_case(id)).unwrap_or_else(|| panic!("{id} isn't on Hersir Cloud"))
}

/// A web device: the PWA in a browser, that no Hersir plays. Registered on `account` with keys of its own.
struct Web {
    id: String,
    account: String,
    box_secret: [u8; 32],
    api: Api,
    sock: pusher::Socket,
}

fn web(f: &FakeCloud, account: &str, name: &str, seed: u8) -> Web {
    let id = format!("0198f176-0000-7000-8000-0000000000{seed:02x}");
    let box_secret = [seed; 32];
    let keys = DeviceKeys::from_secrets(&[seed.wrapping_add(1); 32], &box_secret);
    let registered = Api::register(f.url(), &f.browser_token(account), &NewDevice {
        device_id: id.clone(), name: name.into(), platform: "web".into(), app_version: env!("CARGO_PKG_VERSION").into(),
        sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "web".into(),
    }).expect("the web device registers");
    let api = Api::new(f.url(), &registered.device_token).unwrap();
    let sock = pusher::connect(&pusher::socket_url(f.url(), pusher::APP_KEY).unwrap()).expect("the web device reaches Reverb");
    Web { id, account: account.to_string(), box_secret, api, sock }
}

impl Web {
    /// Joins `channel` with Hersir Cloud's signature for this device: Ok once Reverb says so; Hersir Cloud's or Reverb's
    /// refusal as a sentence.
    fn join(&mut self, channel: &str) -> Result<(), String> {
        let auth = self.api.channel_auth(self.sock.socket_id(), channel).map_err(|e| e.to_string())?;
        self.sock.subscribe(channel, Some(&auth)).map_err(|e| e.to_string())?;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            match self.sock.poll().map_err(|e| e.to_string())? {
                Some(e) if e.channel.as_deref() == Some(channel) && e.event == "pusher_internal:subscription_succeeded" => return Ok(()),
                Some(e) if e.channel.as_deref() == Some(channel) && e.event == "pusher:subscription_error" => return Err(e.data.to_string()),
                _ => {}
            }
        }
        Err(format!("Reverb didn't answer joining {channel}"))
    }

    /// The next frame of session `s` on `channel` within `secs` seconds.
    fn frame(&mut self, channel: &str, s: &str, secs: u64) -> Option<Frame> {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            let Ok(Some(e)) = self.sock.poll() else { continue };
            if e.event == "client-m" && e.channel.as_deref() == Some(channel)
                && let Ok(frame) = serde_json::from_value::<Frame>(e.data)
                && frame.s == s
            {
                return Some(frame);
            }
        }
        None
    }

    /// A session with the host `host_id` (its key as Hersir Cloud lists it), started again until the host answers (it
    /// joins this device's channel once it heard of the device), and the host's answer to `cmd` in it. The host's answer
    /// to the handshake (its name and the scope) is checked: the whole account's, with everything.
    fn call(&mut self, f: &FakeCloud, host_id: &str, cmd: &str, secs: u64) -> Result<Value, String> {
        let channel = remote::doorbell::channel(host_id, &self.id);
        self.join(&channel)?;
        let host_box: [u8; 32] = STANDARD.decode(on_cloud(f, &self.account, host_id).box_pub).unwrap().try_into().unwrap();
        let end = Instant::now() + Duration::from_secs(secs);
        let payload = json!({ "v": cloud_noise::VERSION, "app": format!("hersir-web {}", env!("CARGO_PKG_VERSION")), "scope_seen": "full" });
        let (mut session, said) = loop {
            let (hs, first) = DeviceHandshake::start(&self.box_secret, &host_box, host_id, &self.id, &payload).unwrap();
            let s = hs.session_id().to_string();
            self.sock.trigger(&channel, "client-m", &serde_json::to_value(&first).unwrap()).map_err(|e| e.to_string())?;
            if let Some(answer) = self.frame(&channel, &s, 3) {
                break hs.finish(&answer).map_err(|e| e.to_string())?;
            }
            if Instant::now() > end {
                return Err("the host never answered the session".into());
            }
        };
        assert_eq!(said["scope"], "full", "{said}");
        for frame in session.seal(&json!({ "t": "call", "id": 1, "cmd": cmd, "args": {} })).unwrap() {
            self.sock.trigger(&channel, "client-m", &serde_json::to_value(&frame).unwrap()).map_err(|e| e.to_string())?;
        }
        let s = session.id().to_string();
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            let Some(frame) = self.frame(&channel, &s, 1) else { continue };
            match session.receive(&frame) {
                Ok(Some(m)) if m["id"] == 1 && m["t"] == "ok" => return Ok(m["v"].clone()),
                Ok(Some(m)) if m["id"] == 1 => return Err(m.to_string()),
                Ok(_) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Err(format!("no answer to {cmd}"))
    }
}

/// The paths of every call the fake had.
fn paths(f: &FakeCloud) -> Vec<String> {
    f.calls().into_iter().map(|c| c.path).collect()
}

// ---- two desktops and a web device, no pairing ----

#[test]
fn two_desktops_and_a_web_device_of_one_account_reach_each_other_with_no_pairing_and_the_hosts_directory_arrives() {
    let f = FakeCloud::start().unwrap();
    let account = f.account().id;
    let pc = hersir(&f, "Linux PC", false);
    let mac = hersir(&f, "MacBook", true);
    project(&pc, "Kade portal", "KADE");
    project(&mac, "Mac notes", "MACN");
    start(&pc, &f);
    start(&mac, &f);

    // the two desktops: each uses the other (the switch is on by default), and each one's directory arrives on the other
    let kade = until("MacBook has Linux PC's directory", 30, || {
        host_of(&mac, &pc.id).filter(|h| h.state == "connected" && h.projects.iter().any(|p| p.key == "KADE"))
    });
    assert_eq!(kade.name, "Linux PC");
    until("Linux PC has MacBook's directory", 30, || {
        host_of(&pc, &mac.id).filter(|h| h.state == "connected" && h.projects.iter().any(|p| p.key == "MACN"))
    });
    let d = connected_device(&pc, &mac.id);
    assert_eq!((d.name.as_str(), d.kind.as_str(), d.scope.as_str()), ("MacBook", "desktop", "full"));
    connected_device(&mac, &pc.id);

    // a phone signs in afterwards: both computers trust it at once (device.added), with no step on either
    let mut phone = web(&f, &account, "Jef's iPhone", 0x51);
    let d = until("Linux PC lists the phone", 10, || device_of(&pc, &phone.id));
    assert_eq!((d.name.as_str(), d.kind.as_str(), d.scope.as_str()), ("Jef's iPhone", "web", "full"));
    until("MacBook lists the phone", 10, || device_of(&mac, &phone.id));
    // it starts a session with each, and each one's directory arrives
    let dir = phone.call(&f, &pc.id, "remote_directory", 30).expect("Linux PC answers the phone");
    assert_eq!(dir["host"]["name"], "Linux PC", "{dir}");
    assert!(dir["projects"].as_array().unwrap().iter().any(|p| p["key"] == "KADE"), "{dir}");
    connected_device(&pc, &phone.id);
    let dir = phone.call(&f, &mac.id, "remote_directory", 30).expect("MacBook answers the phone");
    assert!(dir["projects"].as_array().unwrap().iter().any(|p| p["key"] == "MACN"), "{dir}");
    connected_device(&mac, &phone.id);
    // a phone isn't a computer: neither rail lists it as one
    assert!(host_of(&pc, &phone.id).is_none() && host_of(&mac, &phone.id).is_none());
    // and nothing asked Hersir Cloud to pair anything
    assert!(!paths(&f).iter().any(|p| p.contains("/pair")), "{:?}", paths(&f));
}

// ---- one truth: GET /devices (Jefsev's screenshot: Linux PC on, MacBook asleep) ----

#[test]
fn a_computer_the_account_lists_is_never_refused_as_not_signed_in_linux_pc_on_macbook_asleep() {
    let f = FakeCloud::start().unwrap();
    let account = f.account().id;
    let pc = hersir(&f, "Linux PC", false);
    // MacBook is asleep: signed in to the account, its Hersir not running
    let mac = hersir(&f, "MacBook", true);
    project(&pc, "Kade portal", "KADE");
    // the events that would tell the others are lost (a connection that was away): only GET /devices says who is there
    f.drop_events("device.added", true);
    start(&pc, &f);

    // the phone: Hersir Cloud lists Linux PC on, MacBook not online
    let mut phone = web(&f, &account, "Jef's iPhone", 0x52);
    let listed = listed_to(&phone.api, &pc.id);
    assert!(listed.online && listed.remote_on && listed.revoked_at.is_none() && !listed.box_pub.is_empty(), "{listed:?}");
    assert!(!listed_to(&phone.api, &mac.id).online, "MacBook is asleep");
    // Linux PC never heard device.added: the phone comes online (presence), and Linux PC reads the list again
    phone.join(&format!("presence-account.{account}")).expect("the phone is the account's");
    let dir = phone.call(&f, &pc.id, "remote_directory", 30).expect("Linux PC answers: never 'not signed in'");
    assert!(dir["projects"].as_array().unwrap().iter().any(|p| p["key"] == "KADE"), "{dir}");
    connected_device(&pc, &phone.id);

    // a desktop that signed in a moment ago and hasn't read the list yet (its doorbell isn't up): picking Linux PC looks it
    // up on Hersir Cloud instead of refusing it
    let laptop = hersir(&f, "Laptop", true);
    assert!(remote::account::host(&laptop.st, &pc.id).is_none(), "Laptop keeps no hosts yet");
    assert_eq!(forward::select(&laptop.st, &pc.id), Ok(()), "a computer GET /devices lists is never 'not signed in'");
    assert_eq!(host_of(&laptop, &pc.id).map(|h| h.name), Some("Linux PC".into()));
    start(&laptop, &f);
    host_is(&laptop, &pc.id, "connected", 30);
    until("Laptop has Linux PC's directory", 30, || host_of(&laptop, &pc.id).filter(|h| h.projects.iter().any(|p| p.key == "KADE")));
    // and a computer the account doesn't list is still refused so
    assert_eq!(forward::select(&laptop.st, "0198f176-0000-7000-8000-00000000dead"), Err(NOT_SIGNED_IN.to_string()));

    // MacBook asleep: offline on the rails, and a call says so; never "not signed in"
    for h in [&pc, &laptop] {
        let shown = host_is(h, &mac.id, "offline", 30);
        assert_eq!(shown.message.as_deref(), Some("MacBook is offline."), "{shown:?}");
        let e = remote::noise::call(&h.st, &mac.id, "board", &json!({}), Duration::from_secs(5)).unwrap_err();
        assert_eq!(e, "MacBook is offline.");
        assert_eq!(remote::noise::check_again(&h.st, &mac.id).unwrap().state, "offline");
    }
}

// ---- another account's device, a removed one ----

#[test]
fn another_accounts_device_or_a_removed_one_cant_start_a_session_and_removing_one_ends_its_sessions_at_once() {
    let f = FakeCloud::start().unwrap();
    let account = f.account().id;
    let pc = hersir(&f, "Linux PC", false);
    start(&pc, &f);

    // another account's phone: Hersir Cloud lets it join neither Linux PC's channel nor the account's, and Linux PC never
    // lists it
    let other = f.add_account("someone-else@example.com");
    let mut theirs = web(&f, &other.id, "Their phone", 0x61);
    assert!(theirs.join(&remote::doorbell::channel(&pc.id, &theirs.id)).is_err(), "another account's device");
    assert!(theirs.join(&format!("presence-account.{account}")).is_err());
    assert!(matches!(theirs.api.channel_auth(theirs.sock.socket_id(), &remote::doorbell::channel(&pc.id, &theirs.id)), Err(Error::NotYours(_))));
    remote::doorbell::reconcile(&pc.st);
    assert!(device_of(&pc, &theirs.id).is_none() && remote::account::device(&pc.st, &theirs.id).is_none());

    // the account's phone, removed on the account page: device.removed ends its session on Linux PC at once
    let mut phone = web(&f, &account, "Jef's iPhone", 0x62);
    phone.call(&f, &pc.id, "remote_directory", 30).expect("Linux PC answers its own account's phone");
    connected_device(&pc, &phone.id);
    f.remove_device(&phone.id, false);
    until("Linux PC drops the phone at once", 3, || device_of(&pc, &phone.id).is_none().then_some(()));
    assert!(remote::account::device(&pc.st, &phone.id).unwrap().removed_at.is_some(), "kept as removed");
    // it can't start another: its token is refused, so is any channel
    let ch = remote::doorbell::channel(&pc.id, &phone.id);
    assert!(matches!(phone.api.channel_auth("1.1", &ch), Err(Error::Removed(_))), "a removed device's token");
    // a reconcile doesn't bring it back: Hersir Cloud lists it as removed
    remote::doorbell::reconcile(&pc.st);
    assert!(device_of(&pc, &phone.id).is_none());

    // another phone, removed here with Remove from account: its session ends at once, and Hersir Cloud signs it out
    let mut tablet = web(&f, &account, "Jef's iPad", 0x63);
    tablet.call(&f, &pc.id, "remote_directory", 30).expect("Linux PC answers the tablet");
    connected_device(&pc, &tablet.id);
    let s = remote::account::remove(&pc.st, &tablet.id).unwrap();
    assert!(!s.devices.iter().any(|d| d.id == tablet.id), "{s:?}");
    assert!(remote::account::device(&pc.st, &tablet.id).unwrap().removed_at.is_some());
    assert!(on_cloud(&f, &account, &tablet.id).revoked_at.is_some(), "removed from the account");
    assert!(matches!(tablet.api.channel_auth("1.1", &remote::doorbell::channel(&pc.id, &tablet.id)), Err(Error::Removed(_))));
    // its connection to Reverb was closed with it
    until("the tablet's connection closes", 10, || tablet.sock.poll().is_err().then_some(()));
}

// ---- device.added and device.removed ----

#[test]
fn device_added_and_device_removed_update_the_lists_without_a_restart() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "Linux PC", false);
    let mac = hersir(&f, "MacBook", true);
    start(&pc, &f);
    start(&mac, &f);
    host_is(&mac, &pc.id, "connected", 30);
    pc.heard.lock().unwrap().clear();
    mac.heard.lock().unwrap().clear();

    // a computer signs in: both list it, as a device and as a computer, within seconds, and their windows hear it
    let laptop = hersir(&f, "Laptop", true);
    until("Linux PC lists Laptop as a device", 10, || device_of(&pc, &laptop.id));
    until("Linux PC lists Laptop as a computer", 10, || host_of(&pc, &laptop.id));
    until("MacBook lists Laptop as a computer", 10, || host_of(&mac, &laptop.id));
    // the event goes out just after the list changes
    until("Linux PC's window hears it", 5, || {
        pc.heard.lock().unwrap().iter()
            .any(|(e, v)| *e == "remote-changed" && v["devices"].as_array().unwrap().iter().any(|d| d["id"] == laptop.id.as_str()))
            .then_some(())
    });
    until("MacBook's rail hears it", 5, || {
        mac.heard.lock().unwrap().iter()
            .any(|(e, v)| *e == "hosts-changed" && v.as_array().unwrap().iter().any(|h| h["id"] == laptop.id.as_str()))
            .then_some(())
    });

    // removed on the account page: gone from both lists within seconds
    f.remove_device(&laptop.id, false);
    until("Linux PC drops Laptop", 10, || (device_of(&pc, &laptop.id).is_none() && host_of(&pc, &laptop.id).is_none()).then_some(()));
    until("MacBook drops Laptop", 10, || host_of(&mac, &laptop.id).is_none().then_some(()));
    // the two that stay still talk
    host_is(&mac, &pc.id, "connected", 30);

    // a device.added that is lost: the next reconcile (every 5 minutes, and at each connection) reads GET /devices
    f.drop_events("device.added", true);
    let tablet = hersir(&f, "Tablet", true);
    std::thread::sleep(Duration::from_secs(1));
    assert!(device_of(&pc, &tablet.id).is_none(), "the event was lost");
    remote::doorbell::reconcile(&pc.st);
    assert!(device_of(&pc, &tablet.id).is_some(), "the reconcile reads GET /devices");
    assert!(host_of(&pc, &tablet.id).is_some());
}

// ---- on by default ----

#[test]
fn use_from_other_devices_is_on_by_default_also_after_the_update_and_the_switch_still_turns_it_off() {
    let f = FakeCloud::start().unwrap();
    let pc = hersir(&f, "Linux PC", false);
    // a Hersir from before HT-176 never saved the switch (it was off by default then): after the update it is on
    assert_eq!(gizai_core::settings::get::<bool>(&pc.st.db, remote::ON_KEY).unwrap(), None);
    let s = remote::status(&pc.st);
    assert!(s.on && s.signed_in && s.problem.is_none(), "{s:?}");
    assert!(pc.st.remote.awake_held(), "kept awake: no battery, on, signed in");
    start(&pc, &f);
    let account = f.account().id;
    until("Hersir Cloud lists it with Use from other devices on", 30, || on_cloud(&f, &account, &pc.id).remote_on.then_some(()));
    // MacBook uses it with nothing turned on anywhere
    let mac = hersir(&f, "MacBook", true);
    start(&mac, &f);
    host_is(&mac, &pc.id, "connected", 30);

    // the switch still turns it off: its sessions end, Hersir Cloud hears it, and it is saved (a restart reads it)
    let s = remote::set(&pc.st, RemoteChange { on: Some(false), keep_awake: None }).unwrap();
    assert!(!s.on && !s.devices.iter().any(|d| d.connected), "{s:?}");
    assert!(!on_cloud(&f, &account, &pc.id).remote_on);
    let shown = host_is(&mac, &pc.id, "remote_off", 30);
    assert_eq!(shown.message.as_deref(), Some("Remote use is off on Linux PC."));
    assert!(!pc.st.remote.awake_held());
    assert_eq!(gizai_core::settings::get::<bool>(&pc.st.db, remote::ON_KEY).unwrap(), Some(false));
    assert!(!remote::is_on(&pc.st));
    // and on again
    assert!(remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap().on);
    host_is(&mac, &pc.id, "connected", 30);
}

// ---- a desktop whose own token ran out ----

#[test]
fn a_desktop_whose_token_ran_out_is_signed_out_leaves_reverb_and_isnt_listed_as_on_for_the_others() {
    let f = FakeCloud::start().unwrap();
    let account = f.account().id;
    let pc = hersir(&f, "Linux PC", false);
    let mac = hersir(&f, "MacBook", true);
    start(&pc, &f);
    start(&mac, &f);
    host_is(&mac, &pc.id, "connected", 30);
    let phone = web(&f, &account, "Jef's iPhone", 0x71);
    let on_for_the_others = || {
        let d = listed_to(&phone.api, &pc.id);
        d.online && d.remote_on
    };
    assert!(on_for_the_others(), "Linux PC is On for the phone");

    // Linux PC's token runs out: its next call to Hersir Cloud (here the reconcile's GET /devices) gets 401 signed_out
    f.expire_token(&pc.id);
    remote::doorbell::reconcile(&pc.st);
    // it is signed out, and Use from other devices says so (Settings shows "Signed out of Hersir Cloud" with Sign in)
    assert!(!cloud::status(&pc.st).signed_in);
    let s = remote::status(&pc.st);
    assert_eq!(s.problem.as_ref().map(|p| p.kind.as_str()), Some("signed_out"), "{s:?}");
    assert!(s.on, "the switch stays as it was");
    assert!(!pc.st.remote.awake_held(), "not kept awake while it can't be reached");
    // it leaves Reverb within seconds: Hersir Cloud lists it offline, so it isn't left On for the phone, and MacBook shows
    // it offline
    until("Linux PC leaves presence", 5, || (!f.online(&pc.id)).then_some(()));
    assert!(!on_for_the_others(), "not left listed as On");
    let shown = host_is(&mac, &pc.id, "offline", 30);
    assert_eq!(shown.message.as_deref(), Some("Linux PC is offline."));
    // and it stays away until it signs in again
    std::thread::sleep(Duration::from_secs(4));
    assert!(!f.online(&pc.id) && !pc.st.remote.connected());

    // signing in again brings it back for the others
    cloud::sign_in(&pc.st, browser, Duration::from_secs(60)).expect("signed in again");
    until("Linux PC is back in presence", 30, || f.online(&pc.id).then_some(()));
    until("On for the phone again", 30, || on_for_the_others().then_some(()));
    host_is(&mac, &pc.id, "connected", 30);
}
