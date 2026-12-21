//! Pairing a device with a host (research 3.13, GA-325): the pairing secret, the `HP-` code and the QR link that carry it,
//! and the two MACs that keep Hersir Cloud from putting its own keys in between. The server only passes keys and MACs on
//! (PROTOCOL.md, *Pairing*); it never sees the secret, so a key it changed fails a MAC.
//!
//! - **The secret**: 8 random bytes the host makes for one pairing. Enough against a guess within the pairing's 5
//!   minutes, and short enough to type.
//! - **The code** (`code`, `parse_code`): `HP-` and 40 characters in groups of four, of the recovery code's alphabet
//!   (`keys::CODE_ALPHABET`). The 39 first hold the pairing id's 16 bytes, the secret's 8 and a 3-bit hint of the host
//!   (`host_hint`: which of the account's computers showed it, for a sentence before the host is known), 5 bits each, the
//!   first bit first; the last is the check character (Luhn mod 32, as the recovery code's). The whole pairing id is in
//!   it: the server has no short form to look one up by.
//! - **The QR link** (`qr_link`): `https://app.hersir.dev/pair#p=<pairing id>&h=<host id>&s=<secret, base64url>`; the
//!   part after `#` never leaves the phone in a request.
//! - **The MACs** (`device_mac`, `host_mac`): HMAC-SHA256 under `HKDF-SHA256(salt "hersir-pair-1", the secret, info the
//!   pairing id)`, over the fields below, each as its length (2 bytes, big-endian) and its bytes:
//!   - the device's (`POST /pairings/{id}/join`): `"device"`, the pairing id, the device's id, name and kind, its X25519
//!     and Ed25519 public keys;
//!   - the host's (`POST /pairings/{id}/confirm`): `"host"`, the pairing id, the host's id, the device's id, the host's
//!     two public keys, the device's two, and one byte for both ways (1) or not (0). So the device knows the host saw
//!     its own keys, and whether the host is its device too.
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::keys::{CODE_ALPHABET, check_value, is_dash, same};
use crate::util::random;
use crate::{Error, Result};

/// What the code is shown with: `HP-`.
pub const CODE_PREFIX: &str = "HP";
/// The code's characters after `HP-`: 39 for its 195 bits, and the check character.
pub const CODE_CHARS: usize = 40;
/// The secret's bytes.
pub const SECRET_LEN: usize = 8;
/// Where the PWA pairs (the QR code's link).
pub const PAIR_LINK: &str = "https://app.hersir.dev/pair";
/// How long a pairing can be joined and confirmed: 5 minutes (PROTOCOL.md).
pub const PAIRING_MS: i64 = 5 * 60 * 1000;

/// A pairing's secret: 8 random bytes, never sent to Hersir Cloud.
#[derive(Clone)]
pub struct Secret(Zeroizing<[u8; SECRET_LEN]>);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(•••)")
    }
}

impl Secret {
    /// A new secret from the system's random bytes.
    pub fn generate() -> Result<Secret> {
        Ok(Secret(Zeroizing::new(random::<SECRET_LEN>()?)))
    }

    pub fn from_bytes(bytes: [u8; SECRET_LEN]) -> Secret {
        Secret(Zeroizing::new(bytes))
    }

    pub fn as_bytes(&self) -> &[u8; SECRET_LEN] {
        &self.0
    }
}

/// A typed code, read: the pairing it is for, its secret, and the hint of the host that showed it.
#[derive(Debug, Clone)]
pub struct Code {
    /// The pairing id, as a lowercase UUID (`8-4-4-4-12`).
    pub pairing_id: String,
    pub secret: Secret,
    /// `host_hint` of the host that showed it.
    pub host_hint: u8,
}

/// The 3 bits that tell which of the account's computers showed a code: the first byte of SHA-256 of its device id (in
/// lowercase), its 3 lowest bits.
pub fn host_hint(host_id: &str) -> u8 {
    Sha256::digest(host_id.trim().to_ascii_lowercase().as_bytes())[0] & 7
}

/// The code a host shows for a pairing: `HP-` and 40 characters in groups of four.
pub fn code(pairing_id: &str, secret: &Secret, host_id: &str) -> Result<String> {
    let id = uuid_bytes(pairing_id).ok_or_else(|| Error::Local(format!("{pairing_id} isn't a pairing id (a UUID)")))?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(16 + SECRET_LEN));
    bytes.extend_from_slice(&id);
    bytes.extend_from_slice(secret.as_bytes());
    let mut values = Zeroizing::new(Vec::with_capacity(CODE_CHARS));
    let mut acc: u32 = 0;
    let mut bits = 0;
    for b in bytes.iter() {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            values.push(((acc >> bits) & 31) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    // 192 bits: 38 characters and 2 bits left over, then the host's 3 bits.
    values.push((((acc << 3) | u32::from(host_hint(host_id))) & 31) as u8);
    let check = check_value(&values);
    values.push(check);
    let chars: Zeroizing<String> = Zeroizing::new(values.iter().map(|v| char::from(CODE_ALPHABET[usize::from(*v)])).collect());
    let groups: Vec<&str> = chars.as_bytes().chunks(4).map(|g| std::str::from_utf8(g).unwrap_or_default()).collect();
    Ok(format!("{CODE_PREFIX}-{}", groups.join("-")))
}

/// Reads a typed code: any case, spaces and dashes ignored, with or without `HP` in front; O is read as 0, I and L as 1.
/// `Error::NotARecoveryCode` (with a sentence about the pairing code) for the wrong length, another character or a
/// wrong check character.
pub fn parse_code(typed: &str) -> Result<Code> {
    let wrong = |why: String| Error::NotARecoveryCode(why);
    let mut chars: Zeroizing<Vec<char>> =
        Zeroizing::new(typed.chars().filter(|c| !c.is_whitespace() && !is_dash(*c)).map(|c| c.to_ascii_uppercase()).collect());
    if chars.len() == CODE_CHARS + CODE_PREFIX.len() && chars.starts_with(&['H', 'P']) {
        chars.drain(..CODE_PREFIX.len());
    }
    if chars.len() != CODE_CHARS {
        return Err(wrong(format!("A pairing code has {CODE_CHARS} characters after {CODE_PREFIX}-: check it and type it again.")));
    }
    let mut values = Zeroizing::new(Vec::with_capacity(CODE_CHARS));
    for c in chars.iter() {
        let c = match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => *c,
        };
        match CODE_ALPHABET.iter().position(|a| char::from(*a) == c) {
            Some(v) => values.push(v as u8),
            None => return Err(wrong(format!("A pairing code has only the letters and digits it was shown with, not {c}."))),
        }
    }
    let check = values.pop().unwrap_or_default();
    if check_value(&values) != check {
        return Err(wrong("That pairing code has a typing mistake: check each character and try again.".into()));
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(16 + SECRET_LEN));
    let mut acc: u32 = 0;
    let mut bits = 0;
    let (last, data) = values.split_last().ok_or_else(|| wrong("That isn't a pairing code.".into()))?;
    for v in data {
        acc = (acc << 5) | u32::from(*v);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((acc >> bits) & 0xff) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    // 38 characters: 23 bytes and 6 bits; the last character's 2 high bits end the 24th byte, its 3 low ones are the hint
    acc = (acc << 2) | (u32::from(*last) >> 3);
    bytes.push((acc & 0xff) as u8);
    let host_hint = last & 7;
    let id: [u8; 16] = bytes[..16].try_into().map_err(|_| wrong("That isn't a pairing code.".into()))?;
    let secret: [u8; SECRET_LEN] = bytes[16..].try_into().map_err(|_| wrong("That isn't a pairing code.".into()))?;
    Ok(Code { pairing_id: uuid_text(&id), secret: Secret::from_bytes(secret), host_hint })
}

/// The QR code's link for the PWA: `https://app.hersir.dev/pair#p=<pairing id>&h=<host id>&s=<secret, base64url>`.
pub fn qr_link(pairing_id: &str, host_id: &str, secret: &Secret) -> String {
    use base64::Engine;
    let s = Zeroizing::new(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(secret.as_bytes()));
    format!("{PAIR_LINK}#p={}&h={}&s={}", pairing_id.trim().to_ascii_lowercase(), host_id.trim().to_ascii_lowercase(), s.as_str())
}

/// The device's side of a pairing, as its MAC covers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSide<'a> {
    pub device_id: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    pub box_pub: &'a [u8; 32],
    pub sign_pub: &'a [u8; 32],
}

/// The host's side, as its MAC covers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSide<'a> {
    pub host_id: &'a str,
    pub box_pub: &'a [u8; 32],
    pub sign_pub: &'a [u8; 32],
}

/// The device's MAC (32 bytes), sent with `POST /pairings/{id}/join`.
pub fn device_mac(secret: &Secret, pairing_id: &str, device: &DeviceSide) -> [u8; 32] {
    let mut m = mac(secret, pairing_id);
    for part in [b"device".as_slice(), id(pairing_id).as_bytes(), id(device.device_id).as_bytes(), device.name.as_bytes(),
                 device.kind.as_bytes(), device.box_pub, device.sign_pub] {
        field(&mut m, part);
    }
    m.finalize().into_bytes().into()
}

/// The host's MAC (32 bytes), sent with `POST /pairings/{id}/confirm`.
pub fn host_mac(secret: &Secret, pairing_id: &str, host: &HostSide, device: &DeviceSide, both_ways: bool) -> [u8; 32] {
    let mut m = mac(secret, pairing_id);
    for part in [b"host".as_slice(), id(pairing_id).as_bytes(), id(host.host_id).as_bytes(), id(device.device_id).as_bytes(),
                 host.box_pub, host.sign_pub, device.box_pub, device.sign_pub, &[u8::from(both_ways)]] {
        field(&mut m, part);
    }
    m.finalize().into_bytes().into()
}

/// Whether `got` is the MAC `want`, compared in constant time.
pub fn mac_matches(got: &[u8], want: &[u8; 32]) -> bool {
    same(got, want)
}

fn mac(secret: &Secret, pairing_id: &str) -> Hmac<Sha256> {
    let hk = Hkdf::<Sha256>::new(Some(b"hersir-pair-1"), secret.as_bytes());
    let mut key = Zeroizing::new([0u8; 32]);
    // 32 bytes is far below HKDF-SHA256's limit
    let _ = hk.expand(id(pairing_id).as_bytes(), key.as_mut());
    <Hmac<Sha256> as Mac>::new_from_slice(key.as_ref()).expect("HMAC takes a key of any length")
}

fn field(m: &mut Hmac<Sha256>, bytes: &[u8]) {
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    m.update(&len.to_be_bytes());
    m.update(&bytes[..usize::from(len)]);
}

// ---- HT-148: a signed-in phone's request, and its two numbers ----

/// How long a phone's request to a computer waits for Add or Not this phone (`POST /pairings/requests`): 2 minutes.
pub const REQUEST_MS: i64 = 2 * 60 * 1000;
/// What the two numbers' hash starts with.
pub const NUMBERS_LABEL: &[u8] = b"hersir-pair-numbers-1";

/// The two numbers the phone and the computer both show for a phone's request (HT-148), each 0 to 999, from the four
/// public keys of the pair it makes: `SHA-256("hersir-pair-numbers-1" ‖ the computer's X25519 key ‖ its Ed25519 key ‖ the
/// phone's X25519 key ‖ its Ed25519 key)` (each key its raw 32 bytes); its first 4 bytes as a big-endian number, modulo
/// 1,000,000; the first number is that divided by 1,000, the second the rest. A request with any other key (a look-alike
/// from another device, or a key put in between) shows other numbers, but for one chance in a million.
pub fn pairing_numbers(host_box: &[u8; 32], host_sign: &[u8; 32], phone_box: &[u8; 32], phone_sign: &[u8; 32]) -> [u16; 2] {
    let mut h = Sha256::new();
    for part in [NUMBERS_LABEL, host_box, host_sign, phone_box, phone_sign] {
        h.update(part);
    }
    let d = h.finalize();
    let n = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    [(n / 1000) as u16, (n % 1000) as u16]
}

/// A number as the screens show it: three digits, with zeros in front ("047").
pub fn number_text(n: u16) -> String {
    format!("{n:03}")
}

/// An id as the MACs take it: trimmed, in lowercase.
fn id(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

/// A UUID's 16 bytes, from its text (with or without dashes, any case).
pub fn uuid_bytes(text: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = text.trim().bytes().filter(|b| *b != b'-').collect();
    if hex.len() != 32 {
        return None;
    }
    let digit = |b: u8| char::from(b).to_digit(16).map(|d| d as u8);
    let mut out = [0u8; 16];
    for (i, pair) in hex.chunks(2).enumerate() {
        out[i] = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(out)
}

/// A UUID's text, in lowercase with dashes.
pub fn uuid_text(bytes: &[u8; 16]) -> String {
    let h = crate::util::hex(bytes);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
