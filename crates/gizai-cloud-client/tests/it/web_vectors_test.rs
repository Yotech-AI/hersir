// GA-396 QA: the PWA's session (src/web/noise.ts) and noise.rs, both ways, from the files the PWA's tests use.
//
// - src/web/noise.vectors.json is what `cargo run -p gizai-cloud-client --example web-vectors` printed: noise.rs still
//   makes it (the handshake's frames and hash, a short message's frame, the blob key), so the PWA's tests check noise.ts
//   against the noise.rs of today.
// - src/web/noise.pwa-vectors.json is what noise.ts sealed with the same keys (src/web/noise.test.ts makes it): noise.rs
//   opens it as the host, every message as the file says, the deflated ones and the one of two parts included.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::noise::{DeviceHandshake, Frame, HostHandshake, PATTERN};
use serde_json::Value;

const VECTORS: &str = include_str!("../../../../src/web/noise.vectors.json");
const PWA: &str = include_str!("../../../../src/web/noise.pwa-vectors.json");

fn hex32(v: &Value) -> [u8; 32] {
    let s = v.as_str().expect("hex");
    let b: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex")).collect();
    b.try_into().expect("32 bytes")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn frame(v: &Value) -> Frame {
    serde_json::from_value(v.clone()).expect("a frame")
}

fn frames(v: &Value) -> Vec<Frame> {
    v.as_array().expect("frames").iter().map(frame).collect()
}

/// A frame without its session id (noise.rs picks a new one each run): its counter, part and sealed bytes.
fn sealed(f: &Frame) -> (u64, u32, u32, String) {
    (f.n, f.p, f.of, f.d.clone())
}

#[test]
fn noise_rs_still_makes_the_vectors_the_pwas_tests_check_noise_ts_against() {
    let v: Value = serde_json::from_str(VECTORS).expect("JSON");
    assert_eq!(v["pattern"], PATTERN);
    let (device_secret, host_secret) = (hex32(&v["device"]["secret"]), hex32(&v["host"]["secret"]));
    let (device_pub, host_pub) = (hex32(&v["device"]["pub"]), hex32(&v["host"]["pub"]));
    let (host_id, device_id) = (v["host_id"].as_str().unwrap(), v["device_id"].as_str().unwrap());

    let (hs, first) = DeviceHandshake::start_with(&device_secret, &host_pub, host_id, device_id, &v["device_payload"],
        Some(&hex32(&v["device_ephemeral"]["secret"]))).expect("the device starts");
    assert_eq!(first.d, v["handshake"][0]["d"].as_str().unwrap(), "the device's first frame");
    let (host_hs, payload) = HostHandshake::read_with(&host_secret, &device_pub, host_id, device_id, &first,
        Some(&hex32(&v["host_ephemeral"]["secret"]))).expect("the host reads it");
    assert_eq!(payload, v["device_payload"]);
    let (mut host, answer) = host_hs.answer(&v["host_payload"]).expect("the host answers");
    assert_eq!(answer.d, v["handshake"][1]["d"].as_str().unwrap(), "the host's answer");
    let (mut device, host_payload) = hs.finish(&answer).expect("the device finishes");
    assert_eq!(host_payload, v["host_payload"]);
    assert_eq!(hex(device.handshake_hash()), v["handshake_hash"].as_str().unwrap());
    assert_eq!(hex(host.handshake_hash()), v["handshake_hash"].as_str().unwrap());

    // the short message each way, frame for frame; the deflated ones as their counters and parts
    for (side, list) in [(&mut device, &v["device_to_host"]), (&mut host, &v["host_to_device"])] {
        for (i, m) in list.as_array().unwrap().iter().enumerate() {
            let got: Vec<_> = side.seal(&m["message"]).expect("it seals").iter().map(sealed).collect();
            let want: Vec<_> = frames(&m["frames"]).iter().map(sealed).collect();
            if i == 0 {
                assert_eq!(got, want, "message 0");
            } else {
                assert_eq!(got.iter().map(|f| (f.0, f.1, f.2)).collect::<Vec<_>>(), want.iter().map(|f| (f.0, f.1, f.2)).collect::<Vec<_>>(), "message {i}");
            }
        }
    }

    let salt = hex32(&v["blob"]["salt"]);
    let key = device.blob_key(v["blob"]["blob_id"].as_str().unwrap(), &salt);
    assert_eq!(hex(key.as_ref()), v["blob"]["key"].as_str().unwrap());
    // the blob's last bytes, as blob.rs seals them with that key
    let len = v["blob"]["bytes"].as_u64().unwrap() as usize;
    let plain: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
    let out = gizai_cloud_client::blob::seal(&key, &plain).expect("it seals");
    assert_eq!(out.len() as u64, v["blob"]["sealed_bytes"].as_u64().unwrap());
    assert_eq!(STANDARD.encode(&out[out.len() - 1016..]), v["blob"]["sealed_tail_base64"].as_str().unwrap());
}

#[test]
fn noise_rs_opens_what_noise_ts_sealed_the_handshake_and_every_message() {
    let v: Value = serde_json::from_str(VECTORS).expect("JSON");
    let pwa: Value = serde_json::from_str(PWA).expect("JSON");
    let (host_secret, device_pub) = (hex32(&v["host"]["secret"]), hex32(&v["device"]["pub"]));
    let (host_id, device_id) = (v["host_id"].as_str().unwrap(), v["device_id"].as_str().unwrap());

    let first = frame(&pwa["handshake"][0]);
    let (hs, payload) = HostHandshake::read_with(&host_secret, &device_pub, host_id, device_id, &first,
        Some(&hex32(&v["host_ephemeral"]["secret"]))).expect("noise.rs reads noise.ts's first frame");
    assert_eq!(payload, v["device_payload"]);
    let (mut host, answer) = hs.answer(&v["host_payload"]).expect("the host answers");
    assert_eq!(answer.d, pwa["host_answer"]["d"].as_str().unwrap(), "the answer noise.ts read is noise.rs's");

    let list = pwa["device_to_host"].as_array().expect("messages");
    assert_eq!(list.len(), 4);
    for (i, m) in list.iter().enumerate() {
        let mut got = None;
        for f in frames(&m["frames"]) {
            got = host.receive(&f).unwrap_or_else(|e| panic!("message {i}: {e}"));
        }
        assert_eq!(got.as_ref(), Some(&m["message"]), "message {i}");
    }
    // the long one came in two parts, deflated
    assert_eq!(list[2]["frames"].as_array().unwrap().len(), 2);
    assert!(list[3]["message"]["args"]["text"].as_str().unwrap().contains("café ☕"));
}

#[test]
fn a_byte_changed_in_noise_ts_frame_ends_the_session_in_noise_rs() {
    let v: Value = serde_json::from_str(VECTORS).expect("JSON");
    let pwa: Value = serde_json::from_str(PWA).expect("JSON");
    let first = frame(&pwa["handshake"][0]);
    let (hs, _) = HostHandshake::read_with(&hex32(&v["host"]["secret"]), &hex32(&v["device"]["pub"]), v["host_id"].as_str().unwrap(),
        v["device_id"].as_str().unwrap(), &first, Some(&hex32(&v["host_ephemeral"]["secret"]))).expect("it reads");
    let (mut host, _) = hs.answer(&v["host_payload"]).expect("it answers");
    let mut f = frame(&pwa["device_to_host"][0]["frames"][0]);
    let mut d = STANDARD.decode(&f.d).unwrap();
    d[12] ^= 1;
    f.d = STANDARD.encode(&d);
    assert!(host.receive(&f).is_err(), "a changed frame doesn't open");
}
