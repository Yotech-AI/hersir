//! GA-325 QA: the pairing code and the MACs (`pairing.rs`) as docs/remote.md describes them for the PWA, worked out here
//! on their own: `HP-` and 40 characters in ten groups of four (the pairing id's 16 bytes, the secret's 8, 3 bits of the
//! host's hint, and a Luhn mod 32 check character), typed in any case with O for 0 and I or L for 1; the QR link; the
//! device's and the host's HMAC-SHA256 under HKDF-SHA256("hersir-pair-1", secret, pairing id) over length-prefixed fields.
use base64::Engine;
use gizai_cloud_client::pairing::{self, DeviceSide, HostSide, Secret};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const PAIRING: &str = "0193A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B";
const HOST: &str = "0193A1B2-0000-7000-8000-00000000AAAA";
const DEVICE: &str = "0193a1b2-0000-7000-8000-00000000bbbb";

fn secret() -> Secret {
    Secret::from_bytes([0xde, 0xad, 0xbe, 0xef, 0x01, 0x23, 0x45, 0x67])
}

/// Luhn mod 32 over values: from the right, every second one (starting with the rightmost) doubled and its two base-32
/// digits added; the check value makes the sum a multiple of 32.
fn luhn32(values: &[u8]) -> u8 {
    let mut sum = 0u32;
    for (i, v) in values.iter().rev().enumerate() {
        let mut a = u32::from(*v);
        if i % 2 == 0 {
            a *= 2;
            a = a / 32 + a % 32;
        }
        sum += a;
    }
    ((32 - sum % 32) % 32) as u8
}

#[test]
fn a_code_holds_the_pairing_the_secret_and_the_hosts_hint_as_documented() {
    let code = pairing::code(PAIRING, &secret(), HOST).unwrap();
    let groups: Vec<&str> = code.split('-').collect();
    assert_eq!(groups[0], "HP");
    assert_eq!(groups.len(), 11, "HP and ten groups: {code}");
    assert!(groups[1..].iter().all(|g| g.len() == 4 && g.bytes().all(|b| ALPHABET.contains(&b))), "{code}");
    let values: Vec<u8> = groups[1..].concat().bytes().map(|b| ALPHABET.iter().position(|a| *a == b).unwrap() as u8).collect();
    assert_eq!(values.len(), 40);

    // the first 39 characters: 195 bits, the first bit first
    let bits: Vec<u8> = values[..39].iter().flat_map(|v| (0..5).rev().map(move |i| (v >> i) & 1)).collect();
    let byte = |i: usize| bits[i * 8..i * 8 + 8].iter().fold(0u8, |a, b| (a << 1) | b);
    let id: Vec<u8> = (0..16).map(byte).collect();
    let secret_bytes: Vec<u8> = (16..24).map(byte).collect();
    let hint = bits[192..195].iter().fold(0u8, |a, b| (a << 1) | b);
    assert_eq!(pairing::uuid_text(&id.clone().try_into().unwrap()), PAIRING.to_lowercase());
    assert_eq!(secret_bytes, secret().as_bytes().to_vec());
    let want_hint = Sha256::digest(HOST.to_lowercase().as_bytes())[0] & 7;
    assert_eq!(hint, want_hint, "the 3 lowest bits of SHA-256 of the host id in lowercase");
    assert_eq!(pairing::host_hint(HOST), want_hint);
    assert_eq!(values[39], luhn32(&values[..39]), "the last character is Luhn mod 32 over the other 39");
    assert_eq!(pairing::CODE_CHARS, 40);
    assert_eq!(pairing::PAIRING_MS, 5 * 60 * 1000, "a pairing works for 5 minutes");
}

#[test]
fn a_code_reads_back_however_it_is_typed() {
    let code = pairing::code(PAIRING, &secret(), HOST).unwrap();
    let read = pairing::parse_code(&code).unwrap();
    assert_eq!(read.pairing_id, PAIRING.to_lowercase());
    assert_eq!(read.secret.as_bytes(), secret().as_bytes());
    assert_eq!(read.host_hint, pairing::host_hint(HOST));
    let bare = code.trim_start_matches("HP-").replace('-', "");
    let typed = [
        code.to_lowercase(),
        format!("  {}  ", code.replace('-', " ")),
        bare.clone(),
        format!("hp{bare}"),
        code.replace('0', "O").replace('1', "I"),
        code.replace('1', "l").to_lowercase(),
        code.replace('-', "\u{2013}"),
    ];
    for t in typed {
        let r = pairing::parse_code(&t).unwrap_or_else(|e| panic!("{t:?}: {e}"));
        assert_eq!((r.pairing_id.as_str(), r.secret.as_bytes(), r.host_hint), (read.pairing_id.as_str(), read.secret.as_bytes(), read.host_hint), "{t:?}");
    }
}

#[test]
fn a_mistyped_code_is_refused_whichever_character_is_wrong() {
    let code = pairing::code(PAIRING, &secret(), HOST).unwrap();
    let chars: Vec<char> = code.trim_start_matches("HP-").replace('-', "").chars().collect();
    for at in 0..chars.len() {
        for other in [1usize, 17] {
            let mut c = chars.clone();
            let v = ALPHABET.iter().position(|a| char::from(*a) == c[at]).unwrap();
            c[at] = char::from(ALPHABET[(v + other) % 32]);
            let typed: String = c.into_iter().collect();
            let e = pairing::parse_code(&typed).err().unwrap_or_else(|| panic!("character {at} changed by {other} was taken"));
            assert!(e.to_string().contains("typing mistake"), "{e}");
        }
    }
    let not_in_alphabet = format!("HP-{}", "U".repeat(40));
    for wrong in ["", "HP-1234", &format!("{code}-A"), &not_in_alphabet] {
        assert!(pairing::parse_code(wrong).is_err(), "{wrong:?}");
    }
}

#[test]
fn the_qr_link_is_the_pairing_the_host_and_the_secret() {
    let link = pairing::qr_link(PAIRING, HOST, &secret());
    let s = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(secret().as_bytes());
    assert_eq!(link, format!("https://app.hersir.dev/pair#p={}&h={}&s={s}", PAIRING.to_lowercase(), HOST.to_lowercase()));
    assert!(!s.contains('='));
}

fn documented_mac(secret: &Secret, pairing_id: &str, fields: &[&[u8]]) -> [u8; 32] {
    let hk = Hkdf::<Sha256>::new(Some(b"hersir-pair-1"), secret.as_bytes());
    let mut key = [0u8; 32];
    hk.expand(pairing_id.to_lowercase().as_bytes(), &mut key).unwrap();
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(&key).unwrap();
    for f in fields {
        m.update(&(f.len() as u16).to_be_bytes());
        m.update(f);
    }
    m.finalize().into_bytes().into()
}

#[test]
fn the_macs_are_hmac_under_the_codes_key_over_each_field_as_documented() {
    let (dbox, dsign, hbox, hsign) = ([1u8; 32], [2u8; 32], [3u8; 32], [4u8; 32]);
    let device = DeviceSide { device_id: DEVICE, name: "MacBook", kind: "desktop", box_pub: &dbox, sign_pub: &dsign };
    let host = HostSide { host_id: HOST, box_pub: &hbox, sign_pub: &hsign };
    let s = secret();
    let p = PAIRING.to_lowercase();
    let (d, h) = (DEVICE.to_lowercase(), HOST.to_lowercase());
    let want = documented_mac(&s, PAIRING, &[b"device", p.as_bytes(), d.as_bytes(), b"MacBook", b"desktop", &dbox, &dsign]);
    assert_eq!(pairing::device_mac(&s, PAIRING, &device), want);
    for both in [true, false] {
        let want = documented_mac(&s, PAIRING, &[b"host", p.as_bytes(), h.as_bytes(), d.as_bytes(), &hbox, &hsign, &dbox, &dsign, &[u8::from(both)]]);
        assert_eq!(pairing::host_mac(&s, PAIRING, &host, &device, both), want, "both ways: {both}");
    }
    assert_ne!(pairing::host_mac(&s, PAIRING, &host, &device, true), pairing::host_mac(&s, PAIRING, &host, &device, false));
}

#[test]
fn any_field_a_server_could_change_changes_the_macs() {
    let (dbox, dsign, hbox, hsign, other) = ([1u8; 32], [2u8; 32], [3u8; 32], [4u8; 32], [5u8; 32]);
    let s = secret();
    let device = DeviceSide { device_id: DEVICE, name: "MacBook", kind: "desktop", box_pub: &dbox, sign_pub: &dsign };
    let host = HostSide { host_id: HOST, box_pub: &hbox, sign_pub: &hsign };
    let mac = pairing::device_mac(&s, PAIRING, &device);
    assert!(pairing::mac_matches(&mac, &mac));
    assert!(!pairing::mac_matches(&mac[..31], &mac), "a shorter MAC");
    let changed = [
        pairing::device_mac(&s, PAIRING, &DeviceSide { box_pub: &other, ..device.clone() }),
        pairing::device_mac(&s, PAIRING, &DeviceSide { sign_pub: &other, ..device.clone() }),
        pairing::device_mac(&s, PAIRING, &DeviceSide { name: "MacBook Pro", ..device.clone() }),
        pairing::device_mac(&s, PAIRING, &DeviceSide { kind: "web", ..device.clone() }),
        pairing::device_mac(&s, PAIRING, &DeviceSide { device_id: HOST, ..device.clone() }),
        pairing::device_mac(&s, "0193a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5c", &device),
        pairing::device_mac(&Secret::from_bytes([0; 8]), PAIRING, &device),
    ];
    for (i, c) in changed.iter().enumerate() {
        assert!(!pairing::mac_matches(c, &mac), "change {i} kept the device's MAC");
    }
    // ids in any case are the same ids
    assert_eq!(pairing::device_mac(&s, &PAIRING.to_lowercase(), &DeviceSide { device_id: &DEVICE.to_uppercase(), ..device.clone() }), mac);

    let mac = pairing::host_mac(&s, PAIRING, &host, &device, true);
    let changed = [
        pairing::host_mac(&s, PAIRING, &HostSide { box_pub: &other, ..host.clone() }, &device, true),
        pairing::host_mac(&s, PAIRING, &HostSide { sign_pub: &other, ..host.clone() }, &device, true),
        pairing::host_mac(&s, PAIRING, &HostSide { host_id: DEVICE, ..host.clone() }, &device, true),
        pairing::host_mac(&s, PAIRING, &host, &DeviceSide { box_pub: &other, ..device.clone() }, true),
        pairing::host_mac(&s, PAIRING, &host, &device, false),
    ];
    for (i, c) in changed.iter().enumerate() {
        assert!(!pairing::mac_matches(c, &mac), "change {i} kept the host's MAC");
    }
}
