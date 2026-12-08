//! The session's test vectors for the PWA (GA-396; PROTOCOL.md, *The session*): what `noise.rs` and `blob.rs` make with
//! fixed keys and fixed ephemeral keys, so `src/web/noise.ts` can be checked against them, and what the PWA made, opened
//! here.
//!
//! - `cargo run -p gizai-cloud-client --example web-vectors` prints the vectors as JSON: both sides' keys (secret and
//!   public, hex), the ids, the handshake's two frames and its hash, messages each way (one under 1 KiB, one deflated, one
//!   of several parts) with their frames, and a blob's key and sealed bytes.
//! - `… --example web-vectors -- --open <file>` reads what the PWA made from the same keys (JSON: `{ "session_id",
//!   "handshake": [<device's frame>], "device_to_host": [{ "message", "frames" }] }`) and opens it as the host: each message
//!   must come out as it says. It prints `ok` or why not, and exits 1 then.
use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::blob;
use gizai_cloud_client::noise::{DeviceHandshake, Frame, HostHandshake, Session};
use serde_json::{Value, json};

const DEVICE_SECRET: [u8; 32] = [0x11; 32];
const HOST_SECRET: [u8; 32] = [0x22; 32];
const DEVICE_EPHEMERAL: [u8; 32] = [0x33; 32];
const HOST_EPHEMERAL: [u8; 32] = [0x44; 32];
const HOST_ID: &str = "0193a5b0-7c1e-7d2a-9f00-00000000a001";
const DEVICE_ID: &str = "0193a5b0-7c1e-7d2a-9f00-00000000d001";
const BLOB_ID: &str = "0193a5b0-7c1e-7d2a-9f00-00000000b001";
const SALT: [u8; 32] = [0x55; 32];

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn public(secret: &[u8; 32]) -> [u8; 32] {
    x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(*secret)).to_bytes()
}

fn key(secret: &[u8; 32]) -> Value {
    json!({ "secret": hex(secret), "pub": hex(&public(secret)) })
}

fn device_payload() -> Value {
    json!({ "v": 1, "app": "hersir-web 0.22.1", "scope_seen": "full" })
}

fn host_payload() -> Value {
    json!({ "v": 1, "app": "hersir-desktop 0.22.1", "name": "PC", "scope": "full", "min_device": "0.22.0" })
}

/// The messages each way: short, deflated (over 1 KiB) and in several parts (over one part even when deflated).
fn messages(from: &str) -> Vec<Value> {
    // not deflatable to one part: varied text, about 120 KB
    let mut long = String::new();
    let mut x: u32 = 2_463_534_242;
    while long.len() < 120_000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        long.push_str(&format!("{x:08x}"));
    }
    vec![
        json!({ "t": "call", "id": 1, "cmd": "list_chat_threads", "args": {}, "from": from }),
        json!({ "t": "event", "name": "chat-events", "payload": { "text": "Hello from the Chief. ".repeat(80) }, "from": from }),
        json!({ "t": "ok", "id": 2, "v": { "long": long }, "from": from }),
    ]
}

fn sealed(session: &mut Session, list: &[Value]) -> Vec<Value> {
    list.iter().map(|m| json!({ "message": m, "frames": session.seal(m).expect("it seals") })).collect()
}

fn start() -> (Session, Session, Value) {
    let host_pub = public(&HOST_SECRET);
    let device_pub = public(&DEVICE_SECRET);
    let (hs, first) = DeviceHandshake::start_with(&DEVICE_SECRET, &host_pub, HOST_ID, DEVICE_ID, &device_payload(), Some(&DEVICE_EPHEMERAL))
        .expect("the device starts");
    let (host_hs, _) = HostHandshake::read_with(&HOST_SECRET, &device_pub, HOST_ID, DEVICE_ID, &first, Some(&HOST_EPHEMERAL)).expect("the host reads it");
    let (host, answer) = host_hs.answer(&host_payload()).expect("the host answers");
    let (device, _) = hs.finish(&answer).expect("the device finishes");
    (device, host, json!([first, answer]))
}

fn print() {
    let (mut device, mut host, handshake) = start();
    let hash = hex(device.handshake_hash());
    assert_eq!(hash, hex(host.handshake_hash()));
    let to_host = sealed(&mut device, &messages("device"));
    let to_device = sealed(&mut host, &messages("host"));
    let key = device.blob_key(BLOB_ID, &SALT);
    // a blob of two chunks, the last one short
    let plain: Vec<u8> = (0..(blob::CHUNK + 1000)).map(|i| (i % 251) as u8).collect();
    let sealed_blob = blob::seal(&key, &plain).expect("it seals");
    let out = json!({
        "pattern": gizai_cloud_client::noise::PATTERN,
        "device": key_of(&DEVICE_SECRET), "host": key_of(&HOST_SECRET),
        "device_ephemeral": key_of(&DEVICE_EPHEMERAL), "host_ephemeral": key_of(&HOST_EPHEMERAL),
        "host_id": HOST_ID, "device_id": DEVICE_ID,
        "session_id": handshake[0]["s"],
        "handshake": handshake, "device_payload": device_payload(), "host_payload": host_payload(),
        "handshake_hash": hash,
        "device_to_host": to_host, "host_to_device": to_device,
        "blob": {
            "blob_id": BLOB_ID, "salt": hex(&SALT), "key": hex(key.as_ref()),
            "bytes": plain.len(), "plain_sha256": hex(&<sha2::Sha256 as sha2::Digest>::digest(&plain)),
            "sealed_sha256": hex(&<sha2::Sha256 as sha2::Digest>::digest(&sealed_blob)), "sealed_bytes": sealed_blob.len(),
            "plain": "bytes i % 251 for i in 0..bytes",
            "sealed_tail_base64": STANDARD.encode(&sealed_blob[sealed_blob.len() - 1016..]),
        },
    });
    println!("{}", serde_json::to_string_pretty(&out).expect("JSON"));
}

fn key_of(secret: &[u8; 32]) -> Value {
    key(secret)
}

fn open(path: &str) -> Result<(), String> {
    let mut text = String::new();
    std::fs::File::open(path).and_then(|mut f| f.read_to_string(&mut text)).map_err(|e| format!("{path}: {e}"))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{path} isn't JSON: {e}"))?;
    let first: Frame = serde_json::from_value(doc["handshake"][0].clone()).map_err(|e| format!("the handshake's frame: {e}"))?;
    let device_pub = public(&DEVICE_SECRET);
    let (hs, payload) = HostHandshake::read_with(&HOST_SECRET, &device_pub, HOST_ID, DEVICE_ID, &first, Some(&HOST_EPHEMERAL))
        .map_err(|e| format!("the PWA's first frame: {e}"))?;
    if payload != device_payload() {
        return Err(format!("the PWA's payload is {payload}"));
    }
    let (mut host, answer) = hs.answer(&host_payload()).map_err(|e| e.to_string())?;
    if let Some(expected) = doc.get("host_answer") {
        let got = serde_json::to_value(&answer).map_err(|e| e.to_string())?;
        if got["d"] != expected["d"] {
            return Err("the host's answer isn't the one the PWA read".into());
        }
    }
    let list = doc["device_to_host"].as_array().cloned().unwrap_or_default();
    for (i, m) in list.iter().enumerate() {
        let frames: Vec<Frame> = serde_json::from_value(m["frames"].clone()).map_err(|e| format!("message {i}'s frames: {e}"))?;
        let mut got = None;
        for f in &frames {
            got = host.receive(f).map_err(|e| format!("message {i}: {e}"))?;
        }
        if got.as_ref() != Some(&m["message"]) {
            return Err(format!("message {i} came out differently"));
        }
    }
    let _ = hex(host.handshake_hash());
    println!("ok: the handshake and {} messages", list.len());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.iter().position(|a| a == "--open") {
        Some(i) => {
            let Some(path) = args.get(i + 1) else {
                eprintln!("web-vectors: --open needs a file");
                std::process::exit(2);
            };
            if let Err(e) = open(path) {
                eprintln!("web-vectors: {e}");
                std::process::exit(1);
            }
        }
        None => print(),
    }
}
