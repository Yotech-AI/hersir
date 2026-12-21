//! HT-148 QA: a signed-in phone picks this computer and asks to be added, without a code, against the fake Hersir Cloud.
//! PC is a whole Hersir (signed in, its doorbell up); the phone is the account's `web` device calling Hersir Cloud's API as
//! the PWA does (`POST /pairings/requests` with its two public keys).
//!
//! - PC hears `pairing.requested`, reads the request and asks (the status's `request`): the phone's name and the two
//!   numbers the phone works out too, from PC's keys and the phone's (`pairing_numbers`);
//! - Add (`answer_request`, add true) makes the pair on Hersir Cloud and keeps the phone as a `web` device with `full`;
//! - Not this phone (add false) makes no pair and keeps nothing, and the phone hears it was refused;
//! - a look-alike request (another key put in between) shows other numbers on PC than on the phone;
//! - nothing is asked while *Use from other devices* is off, and turning it off lets the request go;
//! - a request that ended (its 2 minutes) can't be answered: `REQUEST_ENDED`, and the question goes;
//! - PC asleep (no doorbell): `409 offline`, the phone's P6; another account's or a phone's id: `404 no_such_device`.
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::Api;
use gizai_cloud_client::api::NewDevice;
use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::pairing::{number_text, pairing_numbers};
use gizai_lib::AppState;
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, PairRequest, RemoteChange};

struct Pc {
    st: AppState,
    id: String,
    _dir: tempfile::TempDir,
}

impl Drop for Pc {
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

/// PC: signed in to the fake, Use from other devices on, its doorbell up.
fn pc(f: &FakeCloud) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    st.db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'PC' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    remote::set(&st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    remote::start(&st);
    until("PC's doorbell connects", 30, || (st.remote.connected() && f.online(&id)).then_some(()));
    Pc { st, id, _dir: dir }
}

/// The phone: a `web` device of the account, signed in, with its own keys.
struct Phone {
    api: Api,
    id: String,
    keys: DeviceKeys,
}

fn phone(f: &FakeCloud, name: &str) -> Phone {
    let account = f.account();
    let keys = DeviceKeys::generate().unwrap();
    let id = uuid();
    let new = NewDevice {
        device_id: id.clone(), name: name.into(), platform: "ios".into(), app_version: "0.22.0".into(), sign_pub: keys.sign_pub_b64(),
        box_pub: keys.box_pub_b64(), kind: "web".into(),
    };
    let reg = Api::register(f.url(), &f.browser_token(&account.id), &new).expect("POST /devices for the phone");
    Phone { api: Api::new(f.url(), &reg.device_token).unwrap(), id, keys }
}

fn uuid() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    format!("7a1e5c00-48a1-4c3e-9b2d-{:012x}", n + 0x148000)
}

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

/// PC's two public keys as the account lists them (what the phone takes from `GET /devices`).
fn pc_keys(f: &FakeCloud, pc: &Pc) -> ([u8; 32], [u8; 32]) {
    let d = f.devices(&f.account().id).into_iter().find(|d| d.id == pc.id).expect("PC is one of the account's devices");
    let key = |b: &str| -> [u8; 32] { STANDARD.decode(b).unwrap().try_into().unwrap() };
    (key(&d.box_pub), key(&d.sign_pub))
}

/// The numbers the phone shows (the PWA's `pairingNumbers`, the same rule).
fn phone_numbers(f: &FakeCloud, pc: &Pc, p: &Phone) -> [String; 2] {
    let (bx, sg) = pc_keys(f, pc);
    pairing_numbers(&bx, &sg, &p.keys.box_pub(), &p.keys.sign_pub()).map(number_text)
}

fn asked(pc: &Pc, secs: u64) -> PairRequest {
    until("PC asks about the phone's request", secs, || remote::status(&pc.st).request)
}

#[test]
fn add_on_pc_pairs_the_phone_with_the_same_two_numbers_the_phone_shows() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let p = phone(&f, "iPhone (Safari)");
    assert!(remote::status(&pc.st).request.is_none(), "nothing is asked before a phone asks");

    let slot = p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).expect("POST /pairings/requests");
    let left = slot.expires_at - gizai_core::ids::now_ms();
    assert!((110_000..=120_000).contains(&left), "a request lasts 2 minutes: {left} ms");

    let r = asked(&pc, 30);
    assert_eq!(r.id, slot.id);
    assert_eq!(r.device_id, p.id);
    assert_eq!(r.name, "iPhone (Safari)");
    assert_eq!(r.expires_at, slot.expires_at);
    assert_eq!(r.numbers, phone_numbers(&f, &pc, &p), "PC shows the numbers the phone works out");
    assert!(r.numbers.iter().all(|n| n.len() == 3 && n.chars().all(|c| c.is_ascii_digit())), "{:?}", r.numbers);

    let st = remote::pairing::answer_request(&pc.st, &r.id, true).expect("Add");
    assert!(st.request.is_none(), "the question goes once it is answered");
    assert!(f.pairs().contains(&(pc.id.clone(), p.id.clone())), "Hersir Cloud made the pair: {:?}", f.pairs());
    let kept = remote::pairing::device(&pc.st, &p.id).expect("PC keeps the phone");
    assert_eq!((kept.name.as_str(), kept.kind.as_str(), kept.scope.as_str()), ("iPhone (Safari)", "web", "full"));
    assert_eq!(kept.box_pub, p.keys.box_pub().to_vec());
    assert_eq!(kept.sign_pub, p.keys.sign_pub().to_vec());
    assert!(kept.removed_at.is_none());
    let sent = f.pairing_requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].answer, Some(true));
    assert_eq!((sent[0].host.as_str(), sent[0].phone.as_str()), (pc.id.as_str(), p.id.as_str()));
    // answered once: a second answer finds no request
    assert_eq!(remote::pairing::answer_request(&pc.st, &r.id, true).unwrap_err(), remote::pairing::REQUEST_ENDED);
}

#[test]
fn not_this_phone_makes_no_pair_and_keeps_nothing() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let p = phone(&f, "iPhone");
    let slot = p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).unwrap();
    let r = asked(&pc, 30);
    assert_eq!(r.id, slot.id);
    let st = remote::pairing::answer_request(&pc.st, &r.id, false).expect("Not this phone");
    assert!(st.request.is_none());
    assert!(f.pairs().is_empty(), "{:?}", f.pairs());
    assert!(remote::pairing::device(&pc.st, &p.id).is_none(), "PC keeps nothing");
    assert_eq!(f.pairing_requests()[0].answer, Some(false), "the phone hears it was refused (pairing.answered, accepted false)");
}

#[test]
fn a_look_alike_request_shows_other_numbers_on_pc_than_the_phone_shows() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let p = phone(&f, "iPhone");
    f.replace_next_request_key();
    p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).unwrap();
    let r = asked(&pc, 30);
    assert_ne!(r.numbers, phone_numbers(&f, &pc, &p), "a key put in between changes the numbers PC shows");
    // another phone's request, with its own keys, shows other numbers too
    remote::pairing::answer_request(&pc.st, &r.id, false).unwrap();
    let other = phone(&f, "iPhone");
    other.api.request_pairing(&pc.id, &other.keys.box_pub_b64(), &other.keys.sign_pub_b64()).unwrap();
    let r2 = asked(&pc, 30);
    assert_eq!(r2.numbers, phone_numbers(&f, &pc, &other));
    assert_ne!(r2.numbers, phone_numbers(&f, &pc, &p), "a look-alike phone with the same name shows other numbers");
}

#[test]
fn with_use_from_other_devices_off_pc_asks_nothing_and_turning_it_off_lets_the_question_go() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let p = phone(&f, "iPhone");
    p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).unwrap();
    let r = asked(&pc, 30);
    remote::set(&pc.st, RemoteChange { on: Some(false), keep_awake: None }).unwrap();
    assert!(remote::status(&pc.st).request.is_none(), "turning it off lets the question go");
    assert_eq!(remote::pairing::answer_request(&pc.st, &r.id, true).unwrap_err(), remote::pairing::REQUEST_ENDED);
    assert!(f.pairs().is_empty());
    // a request that comes while it is off isn't asked about (the doorbell may stay up for the account's own events)
    if f.online(&pc.id) {
        p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        assert!(remote::status(&pc.st).request.is_none(), "nothing is asked while Use from other devices is off");
    }
    assert!(remote::pairing::device(&pc.st, &p.id).is_none());
}

#[test]
fn a_request_that_ended_cant_be_answered_and_its_question_goes_after_its_two_minutes() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let p = phone(&f, "iPhone");
    p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).unwrap();
    let r = asked(&pc, 30);
    f.expire_pairing_request(&r.id);
    assert_eq!(remote::pairing::answer_request(&pc.st, &r.id, true).unwrap_err(), remote::pairing::REQUEST_ENDED);
    assert!(remote::status(&pc.st).request.is_none(), "an ended request's question goes");
    assert!(f.pairs().is_empty());
    assert!(remote::pairing::device(&pc.st, &p.id).is_none());

    // a short request: PC's own clock lets the question go once it ends (tick)
    f.set_request_length(1_500);
    p.api.request_pairing(&pc.id, &p.keys.box_pub_b64(), &p.keys.sign_pub_b64()).unwrap();
    let short = asked(&pc, 30);
    assert_ne!(short.id, r.id);
    until("the question goes after the request's time", 15, || remote::status(&pc.st).request.is_none().then_some(()));
}

#[test]
fn pc_asleep_is_409_offline_and_a_device_that_isnt_one_of_the_accounts_computers_is_404() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let p = phone(&f, "iPhone");
    let b = (p.keys.box_pub_b64(), p.keys.sign_pub_b64());
    // the phone itself, another phone, and an id nobody has
    let other = phone(&f, "iPad");
    for id in [p.id.clone(), other.id.clone(), uuid()] {
        match p.api.request_pairing(&id, &b.0, &b.1) {
            Err(CloudError::Server { status: 404, code, .. }) => assert_eq!(code.as_deref(), Some("no_such_device")),
            r => panic!("{id}: {r:?}"),
        }
    }
    // PC quits: it is asleep for the phone (P6)
    remote::stop(&pc.st);
    f.disconnect(&pc.id);
    until("PC is offline on the fake", 15, || (!f.online(&pc.id)).then_some(()));
    match p.api.request_pairing(&pc.id, &b.0, &b.1) {
        Err(CloudError::Server { status: 409, code, .. }) => assert_eq!(code.as_deref(), Some("offline")),
        r => panic!("{r:?}"),
    }
    assert!(f.pairing_requests().is_empty());
}
