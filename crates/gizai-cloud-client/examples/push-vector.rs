//! Makes the test vector of a host's sealed push (GA-399, `gizai_cloud_client::push`) for the PWA's service worker:
//! `cargo run -q -p gizai-cloud-client --example push-vector > crates/gizai-cloud-client/tests/push-vector.json`.
//!
//! Everything in it is fixed, so the same file comes out each time: the X25519 keys are RFC 7748's (section 6.1: Alice
//! is the host, Bob the device), so their shared secret is the RFC's too; the ids, the nonce and the push are made up.
//! It checks what it prints before it prints it: both sides derive the same push key, and the sealed body opens with it.
use gizai_cloud_client::push::{self, Push};
use serde_json::json;

const HOST_ID: &str = "0193a5b0-7e1f-7c3a-9d2e-1f2a3b4c5d6e";
const DEVICE_ID: &str = "0193a5b1-2c3d-7e4f-8a5b-6c7d8e9f0a1b";
/// RFC 7748, 6.1: Alice's private and public key…
const HOST_SECRET: &str = "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a";
const HOST_PUB: &str = "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a";
/// …Bob's…
const DEVICE_SECRET: &str = "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb";
const DEVICE_PUB: &str = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
/// …and their shared secret.
const SHARED: &str = "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742";
const NONCE: &str = "000102030405060708090a0b";
const THREAD_ID: &str = "0193a5c2-4d5e-7f60-8172-93a4b5c6d7e8";

fn main() {
    let (host_secret, host_pub, device_secret, device_pub) = (key(HOST_SECRET), key(HOST_PUB), key(DEVICE_SECRET), key(DEVICE_PUB));
    // the public keys are the secrets' (x25519-dalek, as the app makes them)
    assert_eq!(gizai_cloud_client::keys::DeviceKeys::from_secrets(&[1; 32], &host_secret).box_pub(), host_pub, "the host's public key");
    assert_eq!(gizai_cloud_client::keys::DeviceKeys::from_secrets(&[1; 32], &device_secret).box_pub(), device_pub, "the device's public key");
    let host_key = push::key(&host_secret, &device_pub, HOST_ID, DEVICE_ID).expect("the host's push key");
    let device_key = push::key(&device_secret, &host_pub, HOST_ID, DEVICE_ID).expect("the device's push key");
    assert_eq!(*host_key, *device_key, "both sides derive the same push key");
    assert_eq!(*push::key_from_shared(&key(SHARED), HOST_ID, DEVICE_ID), *host_key, "the push key is HKDF of RFC 7748's shared secret");
    let message = Push {
        kind: "approval".into(),
        title: "PC: The Chief waits for your OK: Café opening hours".into(),
        body: "2 actions to approve or discard".into(),
        url: format!("#/chat/{THREAD_ID}"),
        host: HOST_ID.into(),
    };
    let nonce: [u8; push::NONCE] = unhex(NONCE).try_into().expect("12 bytes");
    let sealed = push::seal_with(&host_key, &message, &nonce).expect("sealed");
    assert_eq!(push::open(&device_key, &sealed).expect("it opens"), message, "the device opens what the host sealed");
    let json_text = String::from_utf8(push::json_of(&message).expect("JSON").to_vec()).expect("UTF-8");
    let vector = json!({
        "about": "GA-399: a host's sealed push to a paired web device (gizai_cloud_client::push; docs/remote.md, Pushes to the phone). Made by crates/gizai-cloud-client/examples/push-vector.rs. Byte strings are lowercase hex, except sealed_base64.",
        "push_key": "HKDF-SHA256 with no salt (32 zero bytes), ikm = the X25519 shared secret, info = \"hersir-push-1\" followed by the host id and the device id (UTF-8, lowercase, nothing between them), 32 bytes",
        "sealed": "\"HP1\" (3 bytes), the nonce (12 bytes), then AES-256-GCM(push key, nonce, the JSON's UTF-8 bytes) with no associated data and its 16-byte tag at the end",
        "x25519_keys": "RFC 7748, section 6.1: the host is Alice, the device is Bob",
        "host_id": HOST_ID,
        "device_id": DEVICE_ID,
        "host_box_secret": HOST_SECRET,
        "host_box_pub": HOST_PUB,
        "device_box_secret": DEVICE_SECRET,
        "device_box_pub": DEVICE_PUB,
        "shared_secret": SHARED,
        "info": hex(&push::info(HOST_ID, DEVICE_ID)),
        "push_key_hex": hex(host_key.as_slice()),
        "nonce": NONCE,
        "json": json_text,
        "sealed_hex": hex(&sealed),
        "sealed_base64": base64(&sealed),
        "sealed_bytes": sealed.len(),
        "post_push": { "to": DEVICE_ID, "body": base64(&sealed) },
    });
    println!("{}", serde_json::to_string_pretty(&vector).expect("JSON"));
}

fn key(h: &str) -> [u8; 32] {
    unhex(h).try_into().expect("32 bytes")
}

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).expect("hex")).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn base64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}
