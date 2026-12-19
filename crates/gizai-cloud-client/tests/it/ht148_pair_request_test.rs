//! HT-148 QA: a signed-in phone's request to one of the account's computers.
//!
//! - The two numbers (`pairing::pairing_numbers`), as docs/remote.md writes the rule out: SHA-256 of
//!   "hersir-pair-numbers-1" and the four keys, its first 4 bytes big-endian mod 1,000,000, split into two of three
//!   digits. The fixed vectors are the PWA's too (src/web/pairing.test.ts), so the phone and the computer agree.
//! - A look-alike (any other key on either side) shows other numbers.
//! - The fake's calls (PROTOCOL.md's section in docs/remote.md): `POST /pairings/requests` refuses what isn't one of the
//!   account's computers (404 `no_such_device`), one that isn't online (409 `offline`) and keys that aren't 32 bytes (422);
//!   `GET /pairings/requests/{id}` is the asked computer's only.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::Error;
use gizai_cloud_client::pairing::{NUMBERS_LABEL, REQUEST_MS, number_text, pairing_numbers};
use sha2::{Digest, Sha256};

use crate::common;

fn documented(keys: [&[u8; 32]; 4]) -> [String; 2] {
    let mut h = Sha256::new();
    h.update(b"hersir-pair-numbers-1");
    for k in keys {
        h.update(k);
    }
    let d = h.finalize();
    let n = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    [format!("{:03}", n / 1000), format!("{:03}", n % 1000)]
}

fn rand32() -> [u8; 32] {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).unwrap();
    b
}

#[test]
fn the_two_numbers_are_the_documented_rule_and_the_pwas_fixed_vectors() {
    assert_eq!(NUMBERS_LABEL, b"hersir-pair-numbers-1");
    assert_eq!(REQUEST_MS, 120_000);
    let k = |b: u8| [b; 32];
    assert_eq!(pairing_numbers(&k(1), &k(2), &k(3), &k(4)).map(number_text), ["819", "509"]);
    assert_eq!(pairing_numbers(&k(0), &k(0), &k(0), &k(0)).map(number_text), ["853", "564"]);
    assert_eq!(pairing_numbers(&k(3), &k(4), &k(1), &k(2)).map(number_text), ["609", "635"]);
    for _ in 0..50 {
        let (a, b, c, d) = (rand32(), rand32(), rand32(), rand32());
        let got = pairing_numbers(&a, &b, &c, &d);
        assert!(got.iter().all(|n| *n < 1000), "{got:?}");
        assert_eq!(got.map(number_text), documented([&a, &b, &c, &d]));
    }
    assert_eq!(number_text(7), "007");
    assert_eq!(number_text(47), "047");
    assert_eq!(number_text(912), "912");
}

#[test]
fn a_look_alike_request_shows_other_numbers() {
    let (a, b, c, d) = (rand32(), rand32(), rand32(), rand32());
    let real = pairing_numbers(&a, &b, &c, &d);
    for _ in 0..20 {
        let x = rand32();
        for other in [pairing_numbers(&x, &b, &c, &d), pairing_numbers(&a, &x, &c, &d), pairing_numbers(&a, &b, &x, &d), pairing_numbers(&a, &b, &c, &x)] {
            assert_ne!(other, real);
        }
    }
    let mut one_bit = c;
    one_bit[31] ^= 1;
    assert_ne!(pairing_numbers(&a, &b, &one_bit, &d), real);
}

#[test]
fn the_fakes_request_refuses_what_isnt_an_online_computer_of_the_account() {
    let c = common::cloud();
    let keys = (STANDARD.encode([1u8; 32]), STANDARD.encode([2u8; 32]));
    // the computer isn't online (no Reverb connection): 409 offline
    match c.api.request_pairing(&c.device_id, &keys.0, &keys.1) {
        // the caller is this computer itself: no such device for it
        Err(Error::Server { status: 404, code, .. }) => assert_eq!(code.as_deref(), Some("no_such_device")),
        r => panic!("{r:?}"),
    }
    // a second computer of the account asks the first, which isn't online
    let other_id = common::device_id();
    let reg = gizai_cloud_client::Api::register(c.fake.url(), &c.fake.browser_token(&c.account_id()), &common::new_device(&other_id, "MacBook"))
        .unwrap();
    let other = gizai_cloud_client::Api::new(c.fake.url(), &reg.device_token).unwrap();
    match other.request_pairing(&c.device_id, &keys.0, &keys.1) {
        Err(Error::Server { status: 409, code, .. }) => assert_eq!(code.as_deref(), Some("offline")),
        r => panic!("{r:?}"),
    }
    match other.request_pairing(&common::device_id(), &keys.0, &keys.1) {
        Err(Error::Server { status: 404, code, .. }) => assert_eq!(code.as_deref(), Some("no_such_device")),
        r => panic!("{r:?}"),
    }
    match other.request_pairing(&c.device_id, "c2hvcnQ=", &keys.1) {
        Err(Error::Invalid { .. }) => {}
        r => panic!("{r:?}"),
    }
    assert!(c.fake.pairing_requests().is_empty());
    // a request id nobody made: not found, and its answer too
    assert!(matches!(c.api.pairing_request("0190a000-0000-7000-8000-000000000000"), Err(Error::NotFound { .. })), "GET");
    assert!(matches!(c.api.answer_pairing_request("0190a000-0000-7000-8000-000000000000", true), Err(Error::NotFound { .. })), "answer");
}
