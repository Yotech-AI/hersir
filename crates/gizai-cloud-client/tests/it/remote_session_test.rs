//! GA-325 QA: Remote's session without a network (`noise.rs`, PROTOCOL.md *The session*, docs/remote.md).
//!
//! - Noise's own test vectors for `Noise_KK_25519_AESGCM_SHA256` (cacophony's, as snow ships them) through the snow build
//!   and the parameters the session uses (`noise::snow`, `noise::params()`), both as initiator and as responder.
//! - The session's handshake and first transport message byte for byte against a plain snow run with the same keys,
//!   ephemerals and the documented prologue (`"hersir-remote/1" ‖ host id ‖ device id`, in lowercase), and a message's
//!   flag byte in front of its JSON.
//! - Frames: `{ s, n, p, of, d }`, counters from 1 after the handshake, parts of at most 49,152 bytes, deflate over
//!   1 KiB, at most 1 MiB.
//! - What ends a session: a changed byte, a replayed, swapped or left-out frame, a frame of another session, a part out
//!   of order, 12 hours; and a key that isn't the one pinned at pairing, or another prologue, never starts one.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::noise::{self, DeviceHandshake, Frame, HostHandshake, Session, snow};
use serde_json::{Value, json};

use crate::common;

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0, "{s}");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

// ---- Noise's test vectors: cacophony's Noise_KK_25519_AESGCM_SHA256 (snow-0.10.0/tests/vectors/cacophony.txt) ----

const V_PROLOGUE: &str = "4a6f686e2047616c74";
const V_INIT_STATIC: &str = "e61ef9919cde45dd5f82166404bd08e38bceb5dfdfded0a34c8df7ed542214d1";
const V_INIT_EPHEMERAL: &str = "893e28b9dc6ca8d611ab664754b8ceb7bac5117349a4439a6b0569da977c464a";
const V_INIT_REMOTE_STATIC: &str = "31e0303fd6418d2f8c0e78b91f22e8caed0fbe48656dcf4767e4834f701b8f62";
const V_RESP_STATIC: &str = "4a3acbfdb163dec651dfa3194dece676d437029c62a408b4c5ea9114246e4893";
const V_RESP_EPHEMERAL: &str = "bbdb4cdbd309f1a1f2e1456967fe288cadd6f712d65dc7b7793d5e63da6b375b";
const V_RESP_REMOTE_STATIC: &str = "6bc3822a2aa7f4e6981d6538692b3cdf3e6df9eea6ed269eb41d93c22757b75a";
const V_HANDSHAKE_HASH: &str = "c03693acd830588fac76dd414c9e100e8c601d27511de855100239f7705fa3f2";
/// (payload, ciphertext): the first two are the handshake (initiator, responder), then transport messages, alternating.
const V_MESSAGES: [(&str, &str); 6] = [
    ("4c756477696720766f6e204d69736573",
     "ca35def5ae56cec33dc2036731ab14896bc4c75dbb07a61f879f8e3afa4c79448564738a841228e693caeec4c497a8bd562231c3e51a1f03c4fd45dfe3a67870"),
    ("4d757272617920526f746862617264",
     "95ebc60d2b1fa672c1f46a8aa265ef51bfe38e7ccb39ec5be34069f144808843b94504c4d83506f5dd2568b68490eba8ed6f9cf2cca194a273c56d7ae3c558"),
    ("462e20412e20486179656b", "6a5c10a201d4e3a08f79f64949e55731f774913a4d949bda3fcebf"),
    ("4361726c204d656e676572", "4e8a1bf06926fdd74e2f516e2b0c11cc1dc3387fadeb75389d4342"),
    ("4a65616e2d426170746973746520536179", "c1df7194ca8ea51d4dd99059bc9b90288112d47237d8481f1773fb26a31629a05c"),
    ("457567656e2042f6686d20766f6e2042617765726b", "3edba4feaf590ee88dd8f5fba51db4bee651cf41afd410fe476c524ac9b1db24252fc55ff8"),
];

#[test]
fn the_session_runs_noises_test_vectors_for_its_pattern() {
    assert_eq!(noise::PATTERN, "Noise_KK_25519_AESGCM_SHA256");
    let (is, ie, ir) = (unhex(V_INIT_STATIC), unhex(V_INIT_EPHEMERAL), unhex(V_INIT_REMOTE_STATIC));
    let (rs, re, rr) = (unhex(V_RESP_STATIC), unhex(V_RESP_EPHEMERAL), unhex(V_RESP_REMOTE_STATIC));
    let prologue = unhex(V_PROLOGUE);
    let mut init = snow::Builder::new(noise::params()).local_private_key(&is).unwrap().remote_public_key(&ir).unwrap()
        .prologue(&prologue).unwrap().fixed_ephemeral_key_for_testing_only(&ie).build_initiator().unwrap();
    let mut resp = snow::Builder::new(noise::params()).local_private_key(&rs).unwrap().remote_public_key(&rr).unwrap()
        .prologue(&prologue).unwrap().fixed_ephemeral_key_for_testing_only(&re).build_responder().unwrap();

    let mut buf = vec![0u8; 65_535];
    let mut read = vec![0u8; 65_535];
    // the handshake: -> e, es, ss and <- e, ee, se
    let (p0, c0) = V_MESSAGES[0];
    let n = init.write_message(&unhex(p0), &mut buf).unwrap();
    assert_eq!(buf[..n], unhex(c0)[..], "the initiator's handshake message is the vector's");
    let m = resp.read_message(&buf[..n], &mut read).unwrap();
    assert_eq!(read[..m], unhex(p0)[..]);
    let (p1, c1) = V_MESSAGES[1];
    let n = resp.write_message(&unhex(p1), &mut buf).unwrap();
    assert_eq!(buf[..n], unhex(c1)[..], "the responder's handshake message is the vector's");
    let m = init.read_message(&buf[..n], &mut read).unwrap();
    assert_eq!(read[..m], unhex(p1)[..]);
    assert!(init.is_handshake_finished() && resp.is_handshake_finished());
    assert_eq!(init.get_handshake_hash(), unhex(V_HANDSHAKE_HASH).as_slice());
    assert_eq!(resp.get_handshake_hash(), unhex(V_HANDSHAKE_HASH).as_slice());

    // transport: initiator, responder, initiator, responder
    let mut init = init.into_transport_mode().unwrap();
    let mut resp = resp.into_transport_mode().unwrap();
    for (i, (p, c)) in V_MESSAGES.iter().enumerate().skip(2) {
        let (from, to) = if i % 2 == 0 { (&mut init, &mut resp) } else { (&mut resp, &mut init) };
        let n = from.write_message(&unhex(p), &mut buf).unwrap();
        assert_eq!(buf[..n], unhex(c)[..], "transport message {i} is the vector's");
        let m = to.read_message(&buf[..n], &mut read).unwrap();
        assert_eq!(read[..m], unhex(p)[..], "transport message {i} opens");
    }
}

// ---- the session against plain snow ----

const HOST: &str = "0193A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B";
const DEVICE: &str = "0193a1b2-c3d4-7e5f-8a9b-ffeeddccbbaa";

struct Pair {
    device: Session,
    host: Session,
    device_said: Value,
    host_said: Value,
}

fn keys() -> (DeviceKeys, DeviceKeys) {
    (DeviceKeys::generate().unwrap(), DeviceKeys::generate().unwrap())
}

fn device_payload() -> Value {
    json!({ "v": 1, "app": "hersir-desktop 0.21.0", "scope_seen": "full" })
}

fn host_payload() -> Value {
    json!({ "v": 1, "app": "hersir-desktop 0.21.0", "name": "PC", "scope": "board", "min_device": "0.21.0" })
}

/// A device and a host after their handshake.
fn session(host: &DeviceKeys, device: &DeviceKeys) -> Pair {
    let (hs, first) = DeviceHandshake::start(&device.box_secret(), &host.box_pub(), HOST, DEVICE, &device_payload()).unwrap();
    let (hh, device_said) = HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, DEVICE, &first).unwrap();
    let (host_session, answer) = hh.answer(&host_payload()).unwrap();
    let (device_session, host_said) = hs.finish(&answer).unwrap();
    Pair { device: device_session, host: host_session, device_said, host_said }
}

fn data(f: &Frame) -> Vec<u8> {
    STANDARD.decode(&f.d).unwrap()
}

#[test]
fn the_handshake_and_a_message_are_plain_noise_kk_with_the_documented_prologue() {
    let (host, device) = keys();
    let (e_device, e_host) = ([7u8; 32], [9u8; 32]);
    let payload = device_payload();
    // ids in any case: the prologue has them in lowercase
    let (hs, first) = DeviceHandshake::start_with(&device.box_secret(), &host.box_pub(), HOST, &DEVICE.to_uppercase(), &payload, Some(&e_device)).unwrap();
    assert_eq!((first.n, first.p, first.of), (0, 0, 1), "the handshake's message is frame 0, one part");
    assert_eq!(first.s, hs.session_id());

    let mut prologue = b"hersir-remote/1".to_vec();
    prologue.extend_from_slice(HOST.to_ascii_lowercase().as_bytes());
    prologue.extend_from_slice(DEVICE.as_bytes());
    assert_eq!(noise::prologue(HOST, DEVICE), prologue);
    let device_secret = device.box_secret();
    let host_secret = host.box_secret();
    let (host_pub, device_pub) = (host.box_pub(), device.box_pub());
    let mut init = snow::Builder::new(noise::params()).local_private_key(&device_secret[..]).unwrap()
        .remote_public_key(&host_pub).unwrap().prologue(&prologue).unwrap()
        .fixed_ephemeral_key_for_testing_only(&e_device).build_initiator().unwrap();
    let mut resp = snow::Builder::new(noise::params()).local_private_key(&host_secret[..]).unwrap()
        .remote_public_key(&device_pub).unwrap().prologue(&prologue).unwrap()
        .fixed_ephemeral_key_for_testing_only(&e_host).build_responder().unwrap();
    let mut buf = vec![0u8; 65_535];
    let mut read = vec![0u8; 65_535];
    let n = init.write_message(&serde_json::to_vec(&payload).unwrap(), &mut buf).unwrap();
    assert_eq!(data(&first), buf[..n], "the device's first frame is Noise KK's first message over its payload's JSON");

    let (hh, said) = HostHandshake::read_with(&host.box_secret(), &device.box_pub(), &HOST.to_lowercase(), DEVICE, &first, Some(&e_host)).unwrap();
    assert_eq!(said, payload);
    assert_eq!(hh.session_id(), first.s);
    let m = resp.read_message(&buf[..n], &mut read).unwrap();
    assert_eq!(read[..m], serde_json::to_vec(&payload).unwrap()[..]);
    let (mut host_session, answer) = hh.answer(&host_payload()).unwrap();
    let n = resp.write_message(&serde_json::to_vec(&host_payload()).unwrap(), &mut buf).unwrap();
    assert_eq!(data(&answer), buf[..n], "the host's answer is Noise KK's second message over its payload's JSON");
    assert_eq!((answer.s.as_str(), answer.n, answer.p, answer.of), (first.s.as_str(), 0, 0, 1));
    let (device_session, host_said) = hs.finish(&answer).unwrap();
    assert_eq!(host_said, host_payload());
    let _ = init.read_message(&buf[..n], &mut read).unwrap();
    assert_eq!(device_session.handshake_hash(), init.get_handshake_hash());
    assert_eq!(host_session.handshake_hash(), init.get_handshake_hash());

    // a message: one flag byte (0: as it is) in front of its JSON, one Noise transport message per frame, from n 1
    let mut resp = resp.into_transport_mode().unwrap();
    let message = json!({ "t": "ok", "id": 1, "v": { "ok": true } });
    let frames = host_session.seal(&message).unwrap();
    assert_eq!(frames.len(), 1);
    let mut plain = vec![0u8];
    plain.extend_from_slice(&serde_json::to_vec(&message).unwrap());
    let n = resp.write_message(&plain, &mut buf).unwrap();
    assert_eq!(data(&frames[0]), buf[..n], "a message is flag 0 and its JSON, sealed by Noise as it is");
    assert_eq!((frames[0].n, frames[0].p, frames[0].of), (1, 0, 1));
}

#[test]
fn a_session_carries_messages_both_ways_and_says_what_each_side_is() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    assert_eq!(s.device_said, device_payload());
    assert_eq!(s.host_said, host_payload());
    assert_eq!(s.device.id(), s.host.id());
    assert!(s.device.id().len() == 32 && s.device.id().bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "a session id is 32 lowercase hex characters: {}", s.device.id());
    for i in 0..3u64 {
        let call = json!({ "t": "call", "id": i, "cmd": "remote_ping", "args": {} });
        let frames = s.device.seal(&call).unwrap();
        assert_eq!(frames.iter().map(|f| f.n).collect::<Vec<_>>(), vec![i + 1], "each frame one more than the last");
        assert_eq!(s.host.receive(&frames[0]).unwrap(), Some(call));
        let ok = json!({ "t": "ok", "id": i, "v": {} });
        let frames = s.host.seal(&ok).unwrap();
        assert_eq!(frames[0].n, i + 1);
        assert_eq!(s.device.receive(&frames[0]).unwrap(), Some(ok));
    }
    // the frame as JSON: exactly s, n, p, of and d
    let frame = s.device.seal(&json!({ "t": "bye", "why": "quit" })).unwrap().remove(0);
    let v = serde_json::to_value(&frame).unwrap();
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["d", "n", "of", "p", "s"]);
    // both sides derive the same blob key from the handshake hash; another blob gets another key
    assert_eq!(*s.device.blob_key("B1"), *s.host.blob_key("b1"));
    assert_ne!(*s.device.blob_key("b1"), *s.device.blob_key("b2"));
    assert_ne!(noise::new_session_id().unwrap(), noise::new_session_id().unwrap());
}

#[test]
fn a_large_message_is_deflated_and_one_too_large_for_a_frame_goes_in_parts() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    // over 1 KiB and repetitive: deflated, so its frame is far smaller than its JSON
    let text = "The board's columns and cards. ".repeat(400);
    let m = json!({ "t": "ok", "id": 1, "v": text });
    let frames = s.host.seal(&m).unwrap();
    assert_eq!(frames.len(), 1);
    assert!(data(&frames[0]).len() < serde_json::to_vec(&m).unwrap().len() / 4, "deflated: {} bytes", data(&frames[0]).len());
    assert_eq!(s.device.receive(&frames[0]).unwrap(), Some(m));

    // about 600 KB of hex that deflate can only halve: several parts, each one Noise message of at most 49,152 bytes
    let big: String = common::noise(325, 300_000).iter().map(|b| format!("{b:02x}")).collect();
    let m = json!({ "t": "ok", "id": 2, "v": big });
    let frames = s.host.seal(&m).unwrap();
    assert!(frames.len() >= 4, "{} parts", frames.len());
    let of = frames.len() as u32;
    for (i, f) in frames.iter().enumerate() {
        assert_eq!((f.n, f.p, f.of), (2 + i as u64, i as u32, of), "frame {i}");
        assert!(data(f).len() <= noise::FRAME_DATA, "frame {i} has {} bytes", data(f).len());
        assert_eq!(f.s, s.host.id());
    }
    for (i, f) in frames.iter().enumerate() {
        let got = s.device.receive(f).unwrap();
        if i + 1 < frames.len() {
            assert_eq!(got, None, "nothing until the last part");
        } else {
            assert_eq!(got, Some(m.clone()));
        }
    }
    // and the next message counts on from there
    let after = s.host.seal(&json!({ "t": "ok", "id": 3, "v": {} })).unwrap();
    assert_eq!(after[0].n, 2 + u64::from(of));
    assert!(s.device.receive(&after[0]).unwrap().is_some());

    // over 1 MiB of JSON: refused before anything is sent
    let too_big: String = common::noise(7, 600_000).iter().map(|b| format!("{b:02x}")).collect();
    assert!(s.host.seal(&json!({ "t": "ok", "id": 4, "v": too_big })).is_err(), "a message over 1 MiB is refused");
}

fn err_of(r: gizai_cloud_client::Result<Option<Value>>) -> String {
    match r {
        Ok(v) => panic!("the frame was taken: {v:?}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_changed_byte_ends_the_session() {
    let (host, device) = keys();
    for bit in [0usize, 7, 100, 300] {
        let mut s = session(&host, &device);
        let mut f = s.device.seal(&json!({ "t": "call", "id": 1, "cmd": "board", "args": { "projectId": "p1" } })).unwrap().remove(0);
        let mut d = data(&f);
        let at = (bit / 8) % d.len();
        d[at] ^= 1 << (bit % 8);
        f.d = STANDARD.encode(&d);
        let e = err_of(s.host.receive(&f));
        assert!(e.contains("The remote session ended") && e.contains("changed"), "byte {at}: {e}");
    }
    // the tag at the end too
    let mut s = session(&host, &device);
    let mut f = s.host.seal(&json!({ "t": "ok", "id": 1, "v": {} })).unwrap().remove(0);
    let mut d = data(&f);
    let last = d.len() - 1;
    d[last] ^= 0x80;
    f.d = STANDARD.encode(&d);
    assert!(err_of(s.device.receive(&f)).contains("changed"));
}

#[test]
fn a_replayed_frame_ends_the_session() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    let f = s.device.seal(&json!({ "t": "call", "id": 1, "cmd": "card_run", "args": {} })).unwrap().remove(0);
    assert!(s.host.receive(&f).unwrap().is_some());
    let e = err_of(s.host.receive(&f));
    assert!(e.contains("came again"), "{e}");
    // an older frame later on as well
    let mut s = session(&host, &device);
    let a = s.device.seal(&json!({ "t": "call", "id": 1 })).unwrap().remove(0);
    let b = s.device.seal(&json!({ "t": "call", "id": 2 })).unwrap().remove(0);
    assert!(s.host.receive(&a).unwrap().is_some());
    assert!(s.host.receive(&b).unwrap().is_some());
    assert!(err_of(s.host.receive(&a)).contains("came again"));
}

#[test]
fn a_reordered_or_left_out_frame_ends_the_session() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    let a = s.device.seal(&json!({ "t": "call", "id": 1 })).unwrap().remove(0);
    let b = s.device.seal(&json!({ "t": "call", "id": 2 })).unwrap().remove(0);
    let e = err_of(s.host.receive(&b));
    assert!(e.contains("out of order"), "two swapped: {e}");
    let _ = a;

    // a frame with the next n but a counter-fitting copy of another frame's data (the relay renumbers it): Noise's own
    // nonce refuses it
    let mut s = session(&host, &device);
    let a = s.device.seal(&json!({ "t": "call", "id": 1 })).unwrap().remove(0);
    let mut b = s.device.seal(&json!({ "t": "call", "id": 2 })).unwrap().remove(0);
    b.n = a.n;
    assert!(err_of(s.host.receive(&b)).contains("changed"), "a renumbered frame doesn't open");

    // the handshake's frame again, inside a session that runs
    let (hs, first) = DeviceHandshake::start(&device.box_secret(), &host.box_pub(), HOST, DEVICE, &device_payload()).unwrap();
    let (hh, _) = HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, DEVICE, &first).unwrap();
    let (mut host_session, answer) = hh.answer(&host_payload()).unwrap();
    let (_, _) = hs.finish(&answer).unwrap();
    assert!(err_of(host_session.receive(&first)).contains("came again"), "frame 0 of a running session is a replay");
}

#[test]
fn a_frame_of_another_session_or_a_part_out_of_order_ends_the_session() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    let mut other = session(&host, &device);
    let f = other.device.seal(&json!({ "t": "call", "id": 1 })).unwrap().remove(0);
    assert!(err_of(s.host.receive(&f)).contains("another session"));

    let mut s = session(&host, &device);
    let big: String = common::noise(9, 120_000).iter().map(|b| format!("{b:02x}")).collect();
    let mut frames = s.device.seal(&json!({ "t": "call", "id": 1, "args": big })).unwrap();
    assert!(frames.len() >= 3);
    frames[1].p = 2;
    assert!(s.host.receive(&frames[0]).unwrap().is_none());
    assert!(err_of(s.host.receive(&frames[1])).contains("parts"), "a part that isn't the next one");

    let mut s = session(&host, &device);
    let mut frames = s.device.seal(&json!({ "t": "call", "id": 1, "args": big })).unwrap();
    frames[1].of += 1;
    assert!(s.host.receive(&frames[0]).unwrap().is_none());
    assert!(err_of(s.host.receive(&frames[1])).contains("parts"), "a part that says another number of parts");
}

#[test]
fn a_session_lasts_twelve_hours_at_most() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    assert_eq!(noise::MAX_AGE, std::time::Duration::from_secs(12 * 60 * 60));
    s.device.age_by(noise::MAX_AGE - std::time::Duration::from_secs(60));
    assert!(!s.device.expired());
    let f = s.device.seal(&json!({ "t": "call", "id": 1 })).unwrap().remove(0);
    s.host.age_by(noise::MAX_AGE);
    assert!(s.host.expired());
    assert!(err_of(s.host.receive(&f)).contains("12 hours"));
    assert!(s.host.seal(&json!({ "t": "ok", "id": 1 })).unwrap_err().to_string().contains("12 hours"));
    s.device.age_by(std::time::Duration::from_secs(61));
    assert!(s.device.expired());
    assert!(s.device.seal(&json!({ "t": "call", "id": 2 })).is_err());
}

#[test]
fn only_the_keys_pinned_at_pairing_and_the_right_ids_start_a_session() {
    let (host, device) = keys();
    let stranger = DeviceKeys::generate().unwrap();
    // a device whose key isn't the one the host pinned
    let (_, first) = DeviceHandshake::start(&stranger.box_secret(), &host.box_pub(), HOST, DEVICE, &device_payload()).unwrap();
    assert!(HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, DEVICE, &first).is_err(), "another device's key");
    // a server that answers in the host's place with its own key
    let (hs, first) = DeviceHandshake::start(&device.box_secret(), &host.box_pub(), HOST, DEVICE, &device_payload()).unwrap();
    assert!(HostHandshake::read(&stranger.box_secret(), &device.box_pub(), HOST, DEVICE, &first).is_err(), "a host without the host's key");
    // the host reads it, but a stranger's answer in its place doesn't finish the device's handshake
    let (_, first2) = DeviceHandshake::start(&device.box_secret(), &stranger.box_pub(), HOST, DEVICE, &device_payload()).unwrap();
    let (hh, _) = HostHandshake::read(&stranger.box_secret(), &device.box_pub(), HOST, DEVICE, &first2).unwrap();
    let (_, wrong_answer) = hh.answer(&host_payload()).unwrap();
    let wrong_answer = Frame { s: hs.session_id().to_string(), ..wrong_answer };
    assert!(hs.finish(&wrong_answer).is_err(), "an answer from another key");
    // another host or device id in the prologue
    let (_, first) = DeviceHandshake::start(&device.box_secret(), &host.box_pub(), HOST, DEVICE, &device_payload()).unwrap();
    assert!(HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, "0193a1b2-c3d4-7e5f-8a9b-000000000000", &first).is_err());
    assert!(HostHandshake::read(&host.box_secret(), &device.box_pub(), "0193a1b2-c3d4-7e5f-8a9b-111111111111", DEVICE, &first).is_err());
    // a first frame that isn't one: n, p, of or a session id that isn't 32 hex characters
    for bad in [Frame { n: 1, ..first.clone() }, Frame { of: 2, ..first.clone() }, Frame { s: "x".repeat(32), ..first.clone() }] {
        assert!(HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, DEVICE, &bad).is_err(), "{bad:?}");
    }
    assert!(HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, DEVICE, &first).is_ok());
}
