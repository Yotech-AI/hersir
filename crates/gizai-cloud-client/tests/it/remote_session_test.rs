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

    // a message: the part's place (p and of, 4 bytes each, big-endian, GA-380), then one flag byte (0: as it is) in front
    // of its JSON, one Noise transport message per frame, from n 1
    let mut resp = resp.into_transport_mode().unwrap();
    let message = json!({ "t": "ok", "id": 1, "v": { "ok": true } });
    let frames = host_session.seal(&message).unwrap();
    assert_eq!(frames.len(), 1);
    let mut plain = vec![0, 0, 0, 0, 0, 0, 0, 1, 0u8];
    assert_eq!(noise::PART_HEAD, 8);
    plain.extend_from_slice(&serde_json::to_vec(&message).unwrap());
    let n = resp.write_message(&plain, &mut buf).unwrap();
    assert_eq!(data(&frames[0]), buf[..n], "a message is p 0, of 1, flag 0 and its JSON, sealed by Noise as it is");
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
    // both sides derive the same blob key from the handshake hash and the salt; another blob gets another key
    let salt = [5u8; noise::BLOB_SALT];
    assert_eq!(*s.device.blob_key("B1", &salt), *s.host.blob_key("b1", &salt));
    assert_ne!(*s.device.blob_key("b1", &salt), *s.device.blob_key("b2", &salt));
    assert_ne!(noise::new_session_id().unwrap(), noise::new_session_id().unwrap());
}

// ---- GA-380: blob keys with a salt, each blob id once in a session ----

/// HKDF-SHA256(ikm = the handshake hash, info = "hersir-blob" ‖ blob id ‖ salt), as docs/remote.md has it.
fn documented_blob_key(hash: &[u8], blob_id: &str, salt: &[u8]) -> [u8; 32] {
    let mut info = b"hersir-blob".to_vec();
    info.extend_from_slice(blob_id.as_bytes());
    info.extend_from_slice(salt);
    let mut key = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(None, hash).expand(&info, &mut key).unwrap();
    key
}

#[test]
fn a_blob_key_is_the_documented_hkdf_of_the_handshake_hash_the_blob_id_and_the_salt() {
    let (host, device) = keys();
    let s = session(&host, &device);
    let (a, b) = ([1u8; noise::BLOB_SALT], [2u8; noise::BLOB_SALT]);
    let id = "0198c0de-0000-7000-8000-000000000001";
    assert_eq!(*s.device.blob_key(id, &a), documented_blob_key(s.device.handshake_hash(), id, &a));
    // the blob id in lowercase
    assert_eq!(*s.device.blob_key(&id.to_uppercase(), &a), documented_blob_key(s.device.handshake_hash(), id, &a));
    // one blob id with two salts: two keys (GA-375's #4: a Hersir Cloud that repeats an id no longer gives one key twice)
    assert_ne!(*s.device.blob_key(id, &a), *s.device.blob_key(id, &b));
    assert_ne!(*s.device.blob_key(id, &a), documented_blob_key(s.device.handshake_hash(), id, &[]), "the salt counts");
    // another session, the same id and salt: another key
    let other = session(&host, &device);
    assert_ne!(*s.device.blob_key(id, &a), *other.device.blob_key(id, &a));
}

#[test]
fn each_side_takes_a_blob_id_once_in_a_session() {
    let (host, device) = keys();
    let mut s = session(&host, &device);
    let (a, b) = ([1u8; noise::BLOB_SALT], [2u8; noise::BLOB_SALT]);
    let id = "0198c0de-0000-7000-8000-000000000001";
    let sealed = s.device.take_blob_key(id, &a).unwrap();
    assert_eq!(*sealed, *s.device.blob_key(id, &a));
    // the host opens it once with the same key
    assert_eq!(*s.host.take_blob_key(id, &a).unwrap(), *sealed);
    // the id again, with any salt and in any case: refused on both sides, with the sentence word for word
    for (side, salt) in [(&mut s.device, &b), (&mut s.host, &a)] {
        let e = side.take_blob_key(&format!(" {} ", id.to_uppercase()), salt).unwrap_err();
        assert!(matches!(e, gizai_cloud_client::Error::Damaged(_)), "{e:?}");
        assert_eq!(e.to_string(), noise::BLOB_AGAIN);
    }
    assert_eq!(noise::BLOB_AGAIN, "That file has the id of an earlier file in this session, so Hersir didn't use it. Try again.");
    // another id is fine, and a new session starts with none taken
    assert!(s.device.take_blob_key("0198c0de-0000-7000-8000-000000000002", &a).is_ok());
    let mut fresh = session(&host, &device);
    assert!(fresh.device.take_blob_key(id, &a).is_ok());
}

#[test]
fn two_files_with_one_blob_id_in_a_session_no_longer_xor_back_to_each_other() {
    // GA-375's XOR probe: Hersir Cloud gave two files one blob id in one session; with one key and the same nonces, the
    // two sealed files XORed with one known file gave the other back
    let (host, device) = keys();
    let s = session(&host, &device);
    let id = "0198c0de-0000-7000-8000-000000000001";
    let known: Vec<u8> = (0..5000).map(|i| (i % 7) as u8).collect();
    let secret: Vec<u8> = b"-----BEGIN OPENSSH PRIVATE KEY----- the other file's secret bytes ".repeat(100)[..5000].to_vec();
    let xor_back = |k1: &[u8; 32], k2: &[u8; 32]| -> Vec<u8> {
        let c1 = gizai_cloud_client::blob::seal(k1, &known).unwrap();
        let c2 = gizai_cloud_client::blob::seal(k2, &secret).unwrap();
        c1.iter().zip(&c2).zip(&known).map(|((a, b), k)| a ^ b ^ k).collect()
    };
    // the probe as it was: one key for both
    let old = documented_blob_key(s.device.handshake_hash(), id, &[]);
    assert_eq!(xor_back(&old, &old), secret, "the probe itself works on one shared key");
    // now: each file its own salt, so its own key
    let (a, b) = ([1u8; noise::BLOB_SALT], [2u8; noise::BLOB_SALT]);
    let got = xor_back(&s.device.blob_key(id, &a), &s.device.blob_key(id, &b));
    assert_ne!(got, secret);
    assert!(got.iter().zip(&secret).filter(|(x, y)| x == y).count() < 200, "no more than chance in common");
}

// ---- GA-380: a part's p and of are sealed in it, and a deflated message uses every byte ----

#[test]
fn a_frame_whose_p_or_of_the_relay_changed_ends_the_session() {
    let (host, device) = keys();
    // one part that says it is the first of two: its sealed of is 1
    let mut s = session(&host, &device);
    let mut f = s.device.seal(&json!({ "t": "call", "id": 1, "cmd": "board" })).unwrap().remove(0);
    f.of = 2;
    let e = err_of(s.host.receive(&f));
    assert!(e.contains("The remote session ended") && e.contains("part was changed"), "{e}");

    // a message in three parts whose last the relay drops, the other two renumbered as a whole message of two
    let mut s = session(&host, &device);
    let big: String = common::noise(11, 120_000).iter().map(|b| format!("{b:02x}")).collect();
    let mut frames = s.device.seal(&json!({ "t": "call", "id": 1, "args": big })).unwrap();
    assert!(frames.len() >= 3, "{}", frames.len());
    for f in &mut frames {
        f.of = 2;
    }
    assert!(err_of(s.host.receive(&frames[0])).contains("part was changed"));

    // two parts swapped by number only (p 1 and p 0 in each other's place): the first frame's sealed p is 0
    let mut s = session(&host, &device);
    let mut frames = s.device.seal(&json!({ "t": "call", "id": 1, "args": big })).unwrap();
    frames[0].p = 1;
    frames[1].p = 0;
    let e = err_of(s.host.receive(&frames[0]));
    assert!(e.contains("parts") || e.contains("part was changed"), "{e}");
}

#[test]
fn a_message_glued_to_the_deflated_one_before_it_ends_the_session_instead_of_vanishing() {
    // GA-375's probe: a deflated answer, then stop_run; the relay passed them as p 0 of 2 and p 1 of 2, so the receiver
    // took them for one message, inflated the first and dropped stop_run unseen
    let (host, device) = keys();
    let mut s = session(&host, &device);
    let first = json!({ "t": "call", "id": 1, "cmd": "board", "args": { "note": "The board's columns and cards. ".repeat(100) } });
    let stop = json!({ "t": "call", "id": 2, "cmd": "stop_run", "args": { "runId": "r1" } });
    let mut a = s.device.seal(&first).unwrap();
    let mut b = s.device.seal(&stop).unwrap();
    assert_eq!((a.len(), b.len()), (1, 1));
    a[0].of = 2;
    b[0].p = 1;
    b[0].of = 2;
    let e = err_of(s.host.receive(&a[0]));
    assert!(e.contains("The remote session ended") && e.contains("part was changed"), "{e}");
    // untouched, both arrive one by one
    let mut s = session(&host, &device);
    let a = s.device.seal(&first).unwrap().remove(0);
    let b = s.device.seal(&stop).unwrap().remove(0);
    assert_eq!(s.host.receive(&a).unwrap(), Some(first));
    assert_eq!(s.host.receive(&b).unwrap(), Some(stop));
}

/// A host's session and, beside it, the device's side as a plain snow transport that writes what the test wants it to:
/// the session's id, the session and the twin.
fn host_with_raw_device() -> (String, Session, snow::TransportState) {
    let (host, device) = keys();
    let e_device = [7u8; 32];
    let (_, first) = DeviceHandshake::start_with(&device.box_secret(), &host.box_pub(), HOST, DEVICE, &device_payload(), Some(&e_device)).unwrap();
    let (hh, _) = HostHandshake::read(&host.box_secret(), &device.box_pub(), HOST, DEVICE, &first).unwrap();
    let (host_session, answer) = hh.answer(&host_payload()).unwrap();
    let device_secret = device.box_secret();
    let host_pub = host.box_pub();
    let mut init = snow::Builder::new(noise::params()).local_private_key(&device_secret[..]).unwrap()
        .remote_public_key(&host_pub).unwrap().prologue(&noise::prologue(HOST, DEVICE)).unwrap()
        .fixed_ephemeral_key_for_testing_only(&e_device).build_initiator().unwrap();
    let mut buf = vec![0u8; 65_535];
    let n = init.write_message(&serde_json::to_vec(&device_payload()).unwrap(), &mut buf).unwrap();
    assert_eq!(data(&first), buf[..n]);
    init.read_message(&data(&answer), &mut buf).unwrap();
    (first.s.clone(), host_session, init.into_transport_mode().unwrap())
}

/// A frame of one part, `n`, with this plaintext (the part's place included) sealed by the twin.
fn raw_frame(s: &str, twin: &mut snow::TransportState, n: u64, plain: &[u8]) -> Frame {
    let mut out = vec![0u8; plain.len() + 16];
    let len = twin.write_message(plain, &mut out).unwrap();
    Frame { s: s.to_string(), n, p: 0, of: 1, d: STANDARD.encode(&out[..len]) }
}

fn deflated(json: &Value) -> Vec<u8> {
    use std::io::Write;
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&serde_json::to_vec(json).unwrap()).unwrap();
    z.finish().unwrap()
}

#[test]
fn a_deflated_message_must_use_every_byte_it_carries() {
    let m = json!({ "t": "call", "id": 1, "cmd": "board", "args": { "note": "x".repeat(2000) } });
    let head = [0u8, 0, 0, 0, 0, 0, 0, 1];
    // as it should be: p 0 of 1, flag 1, one DEFLATE stream to the end
    let (id, mut host, mut twin) = host_with_raw_device();
    let mut plain = head.to_vec();
    plain.push(1);
    plain.extend_from_slice(&deflated(&m));
    assert_eq!(host.receive(&raw_frame(&id, &mut twin, 1, &plain)).unwrap(), Some(m.clone()));

    // another message's bytes after the stream (glued on): the session ends
    let stop = json!({ "t": "call", "id": 2, "cmd": "stop_run", "args": {} });
    for tail in [deflated(&stop), serde_json::to_vec(&stop).unwrap(), vec![0u8]] {
        let (id, mut host, mut twin) = host_with_raw_device();
        let mut plain = head.to_vec();
        plain.push(1);
        plain.extend_from_slice(&deflated(&m));
        plain.extend_from_slice(&tail);
        let e = err_of(host.receive(&raw_frame(&id, &mut twin, 1, &plain)));
        assert!(e.contains("The remote session ended") && e.contains("more than its text"), "{e}");
    }

    // a stream cut short: the session ends
    let (id, mut host, mut twin) = host_with_raw_device();
    let whole = deflated(&m);
    let mut plain = head.to_vec();
    plain.push(1);
    plain.extend_from_slice(&whole[..whole.len() - 3]);
    let e = err_of(host.receive(&raw_frame(&id, &mut twin, 1, &plain)));
    assert!(e.contains("The remote session ended") && e.contains("inflate"), "{e}");

    // a sealed head that isn't the frame's (p 0 of 2 in a frame of p 0 of 1): the session ends
    let (id, mut host, mut twin) = host_with_raw_device();
    let mut plain = vec![0u8, 0, 0, 0, 0, 0, 0, 2, 0];
    plain.extend_from_slice(&serde_json::to_vec(&stop).unwrap());
    assert!(err_of(host.receive(&raw_frame(&id, &mut twin, 1, &plain))).contains("part was changed"));

    // a plaintext shorter than its head
    let (id, mut host, mut twin) = host_with_raw_device();
    assert!(host.receive(&raw_frame(&id, &mut twin, 1, &[0, 0, 0])).is_err());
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
