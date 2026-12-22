//! GA-399 QA: a host's sealed push to a web device of its account (`gizai_cloud_client::push`), on its own and against the
//! fake Hersir Cloud's `POST /push`.
//!
//! - The test vector for card 5's service worker (`tests/push-vector.json`) is what this crate makes and opens: its
//!   public keys are its secrets', its shared secret is X25519's, its info, push key, JSON and sealed bytes come out of
//!   `push` the same, and they agree with HKDF (salt left out = 32 zero bytes) and AES-256-GCM worked out here on their
//!   own, so the service worker can follow the file's words.
//! - The push key is the same from both sides, with ids in any case, refused for a low-order key, and differs per device.
//! - A sealed push opens only with its key and unchanged; each seal takes a new nonce.
//! - A push is never over 2,048 bytes sealed: `fit` cuts the body and then the title on a character with "…", `seal`
//!   refuses more, and `Api::push` refuses it before anything is sent.
//! - `POST /push` against the fake: 202 with the sealed bytes as they were and `to` in lowercase; `409 no_subscription`
//!   without a subscription or when the push service dropped it (`Error::NoSubscription`); HT-176: no pairing, so a web
//!   device of the same account is enough, `403 not_yours` for another account's device and 404 for a removed one.
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::api::NewDevice;
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::push::{self, Push};
use gizai_cloud_client::{Api, Error};
use hkdf::Hkdf;
use serde_json::Value;
use sha2::Sha256;

use crate::common;

const VECTOR: &str = include_str!("../push-vector.json");

fn unhex(h: &str) -> Vec<u8> {
    assert!(h.len() % 2 == 0 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "lowercase hex: {h}");
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn key32(h: &str) -> [u8; 32] {
    unhex(h).try_into().expect("32 bytes")
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_else(|| panic!("the vector has no {k}"))
}

fn sample(body: &str) -> Push {
    Push {
        kind: "leadAnswered".into(),
        title: "PC: The Chief answered: Plan the login page".into(),
        body: body.into(),
        url: "#/chat/0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8".into(),
        host: "0193a5b0-7e1f-7c3a-9d2e-1f2a3b4c5d6e".into(),
    }
}

// ---- the test vector ----

#[test]
fn the_test_vector_is_what_this_crate_makes_and_opens_and_its_words_are_enough_to_open_it_without_it() {
    let v: Value = serde_json::from_str(VECTOR).expect("the vector is JSON");
    let (host_id, device_id) = (text(&v, "host_id"), text(&v, "device_id"));
    assert_eq!(host_id, host_id.to_ascii_lowercase(), "ids in lowercase");
    assert_eq!(device_id, device_id.to_ascii_lowercase());
    let (host_secret, host_pub) = (key32(text(&v, "host_box_secret")), key32(text(&v, "host_box_pub")));
    let (device_secret, device_pub) = (key32(text(&v, "device_box_secret")), key32(text(&v, "device_box_pub")));

    // the public keys are the secrets', as the app makes them, and the shared secret is X25519's from either side
    assert_eq!(DeviceKeys::from_secrets(&[7; 32], &host_secret).box_pub(), host_pub, "the host's box_pub");
    assert_eq!(DeviceKeys::from_secrets(&[7; 32], &device_secret).box_pub(), device_pub, "the device's box_pub");
    let shared = x25519_dalek::StaticSecret::from(host_secret).diffie_hellman(&x25519_dalek::PublicKey::from(device_pub)).to_bytes();
    let shared_too = x25519_dalek::StaticSecret::from(device_secret).diffie_hellman(&x25519_dalek::PublicKey::from(host_pub)).to_bytes();
    assert_eq!(shared, shared_too);
    assert_eq!(hex(&shared), text(&v, "shared_secret"));

    // info: "hersir-push-1" ‖ host id ‖ device id, nothing between them
    let info = format!("hersir-push-1{host_id}{device_id}");
    assert_eq!(text(&v, "info"), hex(info.as_bytes()));
    assert_eq!(push::info(host_id, device_id), info.as_bytes());

    // the push key: push::key from both sides, from the shared secret, and HKDF-SHA256 with 32 zero bytes of salt
    let want = key32(text(&v, "push_key_hex"));
    assert_eq!(*push::key(&host_secret, &device_pub, host_id, device_id).unwrap(), want, "the host's side");
    assert_eq!(*push::key(&device_secret, &host_pub, host_id, device_id).unwrap(), want, "the device's side");
    assert_eq!(*push::key_from_shared(&shared, host_id, device_id), want);
    let mut by_hand = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&[0u8; 32]), &shared).expand(info.as_bytes(), &mut by_hand).unwrap();
    assert_eq!(by_hand, want, "no salt is RFC 5869's 32 zero bytes, as the file says");

    // the JSON: { kind, title, body, url, host } in that order, as push::json_of writes the Push
    let json_text = text(&v, "json");
    let message: Push = serde_json::from_str(json_text).expect("the JSON is a Push");
    assert_eq!(push::json_of(&message).unwrap().as_slice(), json_text.as_bytes(), "byte for byte");
    let keys: Vec<&str> = ["\"kind\"", "\"title\"", "\"body\"", "\"url\"", "\"host\""].into_iter()
        .map(|k| { assert!(json_text.contains(k), "{k} in {json_text}"); k }).collect();
    let at: Vec<usize> = keys.iter().map(|k| json_text.find(k).unwrap()).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "in the order kind, title, body, url, host: {json_text}");
    assert_eq!(message.host, host_id);
    assert!(message.url.starts_with("#/chat/"), "{}", message.url);
    assert!(message.title.starts_with("PC: The Chief waits for your OK: "), "{}", message.title);

    // the sealed body: "HP1" ‖ nonce ‖ AES-256-GCM(JSON) with the tag at the end, no AAD
    let nonce: [u8; push::NONCE] = unhex(text(&v, "nonce")).try_into().expect("12 bytes");
    let sealed = unhex(text(&v, "sealed_hex"));
    assert_eq!(push::seal_with(&want, &message, &nonce).unwrap(), sealed, "seal_with makes the vector's bytes");
    assert_eq!(&sealed[..3], b"HP1");
    assert_eq!(&sealed[3..15], nonce.as_slice());
    assert_eq!(sealed.len(), 3 + 12 + json_text.len() + 16);
    assert_eq!(v["sealed_bytes"].as_u64(), Some(sealed.len() as u64));
    assert!(sealed.len() <= push::MAX_BODY);
    let opened = Aes256Gcm::new((&want).into())
        .decrypt(Nonce::from_slice(&nonce), Payload { msg: &sealed[15..], aad: &[] })
        .expect("AES-256-GCM opens it without push::open");
    assert_eq!(opened, json_text.as_bytes());
    assert_eq!(push::open(&want, &sealed).unwrap(), message, "push::open, as the device would");

    // base64 as POST /push sends it
    assert_eq!(text(&v, "sealed_base64"), STANDARD.encode(&sealed));
    assert_eq!(v["post_push"]["to"], device_id);
    assert_eq!(v["post_push"]["body"], text(&v, "sealed_base64"));
}

#[test]
fn the_example_that_makes_the_vector_and_the_vector_name_the_same_keys_ids_and_nonce() {
    let example = include_str!("../../examples/push-vector.rs");
    let v: Value = serde_json::from_str(VECTOR).unwrap();
    for k in ["host_id", "device_id", "host_box_secret", "host_box_pub", "device_box_secret", "device_box_pub", "shared_secret", "nonce"] {
        assert!(example.contains(&format!("\"{}\"", text(&v, k))), "examples/push-vector.rs has the vector's {k}");
    }
}

// ---- the push key ----

#[test]
fn the_push_key_is_the_same_from_both_sides_in_any_case_differs_per_device_and_is_refused_for_a_low_order_key() {
    let (host, device) = ([0x11u8; 32], [0x22u8; 32]);
    let (host_pub, device_pub) = (DeviceKeys::from_secrets(&[1; 32], &host).box_pub(), DeviceKeys::from_secrets(&[1; 32], &device).box_pub());
    let (h, d) = ("0193A5B0-7E1F-7C3A-9D2E-1F2A3B4C5D6E", "0193a5b1-2c3d-7e4f-8a5b-6c7d8e9f0a1b");
    let a = push::key(&host, &device_pub, h, d).unwrap();
    let b = push::key(&device, &host_pub, &h.to_ascii_lowercase(), &d.to_ascii_uppercase()).unwrap();
    assert_eq!(*a, *b, "the ids count in lowercase");
    let other = push::key(&host, &device_pub, h, "0193a5b1-2c3d-7e4f-8a5b-6c7d8e9f0a1c").unwrap();
    assert_ne!(*a, *other, "another device id, another key");
    let swapped = push::key(&host, &device_pub, d, h).unwrap();
    assert_ne!(*a, *swapped, "host first, then device");
    assert!(matches!(push::key(&host, &[0u8; 32], h, d), Err(Error::Damaged(_))), "the all-zero key makes no push key");
    let mut one = [0u8; 32];
    one[0] = 1;
    assert!(matches!(push::key(&host, &one, h, d), Err(Error::Damaged(_))), "a low-order point makes no push key");
}

// ---- sealing and opening ----

#[test]
fn a_sealed_push_opens_only_with_its_key_and_unchanged_and_each_seal_has_a_new_nonce() {
    let key = [9u8; 32];
    let p = sample("Here is the plan: step one, step two.");
    let one = push::seal(&key, &p).unwrap();
    let two = push::seal(&key, &p).unwrap();
    assert_ne!(one[3..15], two[3..15], "a new random nonce each time");
    assert_ne!(one, two);
    assert_eq!(push::open(&key, &one).unwrap(), p);
    assert_eq!(push::open(&key, &two).unwrap(), p);
    assert!(!one.windows(9).any(|w| w == b"Here is t"), "the text isn't in the sealed bytes");

    assert!(matches!(push::open(&[8u8; 32], &one), Err(Error::Damaged(_))), "another key");
    for i in [0, 3, 15, one.len() - 1] {
        let mut changed = one.clone();
        changed[i] ^= 1;
        assert!(matches!(push::open(&key, &changed), Err(Error::Damaged(_))), "byte {i} changed");
    }
    assert!(matches!(push::open(&key, &one[..one.len() - 1]), Err(Error::Damaged(_))), "cut short");
    assert!(matches!(push::open(&key, b"HP1"), Err(Error::Damaged(_))), "too short");
    assert!(matches!(push::open(&key, &[]), Err(Error::Damaged(_))));
}

#[test]
fn a_push_is_never_over_2048_bytes_sealed_fit_cuts_the_body_then_the_title_and_seal_refuses_more() {
    let key = [3u8; 32];
    assert_eq!(push::MAX_BODY, 2048);
    assert_eq!(push::OVERHEAD, 3 + 12 + 16);

    // fits: as it is
    let small = sample("short");
    assert_eq!(push::fit(small.clone()), Some(small.clone()));

    // exactly 2,048 sealed fits; one byte more is cut
    let base = push::sealed_len(&sample(""));
    let exact = sample(&"a".repeat(2048 - base));
    assert_eq!(push::sealed_len(&exact), 2048);
    assert_eq!(push::seal(&key, &exact).unwrap().len(), 2048);
    assert_eq!(push::fit(exact.clone()), Some(exact.clone()));
    let over = sample(&"a".repeat(2049 - base));
    assert!(matches!(push::seal(&key, &over), Err(Error::Local(_))), "2,049 bytes sealed is refused");
    let cut = push::fit(over).expect("fits once cut");
    assert!(push::sealed_len(&cut) <= 2048 && cut.body.ends_with('…'), "{:?}", cut.body);
    assert_eq!(cut.title, sample("").title, "the title stays while cutting the body is enough");

    // a long body of words with accents: cut on a character, with "…"
    let long = sample(&"Café opening hours ".repeat(300));
    assert!(matches!(push::seal(&key, &long), Err(Error::Local(_))));
    let fitted = push::fit(long.clone()).unwrap();
    let sealed = push::seal(&key, &fitted).expect("seals once fitted");
    assert!(sealed.len() <= 2048, "{}", sealed.len());
    assert!(fitted.body.ends_with('…') && !fitted.body.ends_with(" …"), "{:?}", &fitted.body[fitted.body.len() - 20..]);
    assert!(long.body.starts_with(fitted.body.trim_end_matches('…')));
    assert!(fitted.body.len() > 1500, "as much of the body as fits: {}", fitted.body.len());
    assert_eq!(push::open(&key, &sealed).unwrap(), fitted);

    // a title too long for any body: the body goes, the title is cut
    let mut huge = sample("the body");
    huge.title = format!("PC: The Chief asks: {}", "ü".repeat(3000));
    let fitted = push::fit(huge.clone()).unwrap();
    assert_eq!(fitted.body, "");
    assert!(fitted.title.starts_with("PC: The Chief asks: ü") && fitted.title.ends_with('…'), "{:?}", &fitted.title[..30]);
    assert!(push::sealed_len(&fitted) <= 2048);
    assert_eq!((fitted.kind.as_str(), fitted.url.as_str(), fitted.host.as_str()), (huge.kind.as_str(), huge.url.as_str(), huge.host.as_str()));

    // a url no push has: nothing fits
    let mut bad = sample("");
    bad.url = "#/chat/".to_string() + &"x".repeat(3000);
    assert_eq!(push::fit(bad), None);
}

#[test]
fn api_push_refuses_an_empty_body_or_one_over_2048_bytes_before_anything_is_sent() {
    let c = common::cloud();
    let to = common::device_id();
    let before = c.fake.calls().len();
    assert!(matches!(c.api.push(&to, &vec![1u8; 2049]), Err(Error::Local(_))));
    assert!(matches!(c.api.push(&to, &[]), Err(Error::Local(_))));
    assert_eq!(c.fake.calls().len(), before, "no call reached Hersir Cloud");
    assert!(c.fake.pushes().is_empty());
}

// ---- POST /push against the fake ----

/// A web device (the PWA) on an account, with its own box key.
fn web_device(c: &common::Cloud, account_id: &str, box_secret: &[u8; 32]) -> String {
    let id = common::device_id();
    let keys = DeviceKeys::from_secrets(&[5; 32], box_secret);
    Api::register(c.fake.url(), &c.fake.browser_token(account_id), &NewDevice {
        device_id: id.clone(), name: "Jef's iPhone".into(), platform: "ios".into(), app_version: "0.22.0".into(),
        sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "web".into(),
    }).expect("the web device registers");
    id
}

#[test]
fn post_push_takes_a_sealed_body_for_a_web_device_of_the_account_with_a_subscription_and_says_409_without_one() {
    let c = common::cloud();
    let phone_secret = [0x44u8; 32];
    let phone = web_device(&c, &c.account_id(), &phone_secret);
    let p = sample("Here is the plan.");
    let sealed = push::seal(&[1u8; 32], &p).unwrap();

    // HT-176: another account's phone, even with a subscription: not_yours
    let other = c.fake.add_account("someone-else@example.com");
    let theirs = web_device(&c, &other.id, &[0x45u8; 32]);
    c.fake.set_push_subscription(&theirs, true);
    assert!(matches!(c.api.push(&theirs, &sealed), Err(Error::NotYours(_))), "another account's device");
    // HT-176: the account's own phone needs no pairing; without a subscription: 409 no_subscription
    assert!(matches!(c.api.push(&phone, &sealed), Err(Error::NoSubscription(_))));
    assert!(c.fake.pushes().is_empty());

    // subscribed: 202, the bytes kept as they were sent, `to` in lowercase
    c.fake.set_push_subscription(&phone, true);
    c.api.push(&phone.to_ascii_uppercase(), &sealed).expect("202");
    let sent = c.fake.pushes();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].from.as_str(), sent[0].to.as_str()), (c.device_id.as_str(), phone.as_str()));
    assert_eq!(sent[0].body, sealed);
    assert_eq!(push::open(&[1u8; 32], &sent[0].body).unwrap(), p);
    let call = c.fake.calls().into_iter().rev().find(|x| x.path.ends_with("/push")).unwrap();
    assert_eq!((call.method.as_str(), call.status), ("POST", 202));

    // the push service dropped the subscription: 409 once, and it is gone
    c.fake.push_gone_next(&phone);
    assert!(matches!(c.api.push(&phone, &sealed), Err(Error::NoSubscription(_))));
    assert!(!c.fake.has_push_subscription(&phone));
    assert!(matches!(c.api.push(&phone, &sealed), Err(Error::NoSubscription(_))));
    assert_eq!(c.fake.pushes().len(), 1);

    // HT-176: a phone removed from the account gets nothing, even subscribed again: 404
    c.fake.set_push_subscription(&phone, true);
    c.fake.remove_device(&phone, false);
    c.fake.set_push_subscription(&phone, true);
    assert!(matches!(c.api.push(&phone, &sealed), Err(Error::NotFound { .. })), "a removed device");
    assert_eq!(c.fake.pushes().len(), 1);
}
