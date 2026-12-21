//! A push to a web device of the account, the PWA (GA-399; research 3.14 and 5.8; PROTOCOL.md, *Web Push*): what a host
//! seals for the device and posts to `POST /push`. Hersir Cloud hands the sealed bytes to the device's push service as they are
//! and can't read them; the PWA's service worker opens them with its side of the push key.
//!
//! - **The push key** (`key`): `HKDF-SHA256(salt = none, ikm = X25519(this side's box secret, the other side's box
//!   key), info = "hersir-push-1" ‖ host id ‖ device id)`, 32 bytes. The ids are the devices' Hersir Cloud ids as text,
//!   in lowercase, with nothing between them. As for `noise.rs`'s blob keys (`"hersir-blob" ‖ blob id ‖ salt`), HKDF's
//!   salt is left out, which RFC 5869 makes 32 zero bytes. The host uses its own box secret and the device's `box_pub`
//!   as `GET /devices` lists it; the device its own box secret and the host's `box_pub`: X25519 gives both the same
//!   secret. A key that makes the all-zero secret (a low-order point) is refused. The key is never stored or sent: the host derives it
//!   for each push and it is wiped after (`Zeroizing`).
//! - **The sealed body** (`seal`): `"HP1"` (3 bytes) ‖ nonce (12 random bytes) ‖ AES-256-GCM(push key, nonce, JSON),
//!   with no associated data and the 16-byte tag at the end, as WebCrypto's `encrypt` gives it. The JSON is
//!   `{ "kind", "title", "body", "url", "host" }`, in that order (`Push`), UTF-8, as `serde_json` writes it. At most
//!   2,048 bytes (`MAX_BODY`), which is what `POST /push` takes: `fit` shortens the body and then the title to fit, and
//!   `seal` refuses a body over it, so one is never posted.
//! - **`POST /push`** (`Api::push`): `{ "to": <device id>, "body": <base64 of the sealed body> }` → 202; 409
//!   `no_subscription` when the device has no push subscription (it subscribes again), 403 `not_yours` when the host
//!   isn't its host, 402 `plan_required`, 429 `slow_down` past 100 a day.
//!
//! The test vector for the PWA's service worker (fixed keys, ids and nonce, the JSON and the sealed bytes) is
//! `tests/push-vector.json`, made by `examples/push-vector.rs`.
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::api::Api;
use crate::util::b64;
use crate::{Error, Result};

/// What a sealed body starts with.
pub const MAGIC: &[u8; 3] = b"HP1";
/// The push key's HKDF info starts with this; the host's and the device's ids follow.
pub const INFO: &str = "hersir-push-1";
/// The nonce: 12 random bytes for each push.
pub const NONCE: usize = 12;
/// AES-GCM's tag, at the end.
pub const TAG: usize = 16;
/// What sealing adds to the JSON: `MAGIC`, the nonce and the tag.
pub const OVERHEAD: usize = MAGIC.len() + NONCE + TAG;
/// The most a sealed body may be (PROTOCOL.md's `POST /push`).
pub const MAX_BODY: usize = 2048;

/// What a push says: its kind (`"leadAsks"`, `"leadAnswered"` or `"approval"`; research 5.8 also names `"hold"` and
/// `"waiting"`, which Hersir doesn't send), the notification's title and the text under it, what a tap opens
/// (`#/chat/<id>`, or `#/chat?item=<id>` for what the Chief asks, HT-7) and the host's id. Serialised in this order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Push {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub host: String,
}

/// The push key's HKDF info: `"hersir-push-1" ‖ host id ‖ device id`, the ids trimmed and in lowercase.
pub fn info(host_id: &str, device_id: &str) -> Vec<u8> {
    let mut info = INFO.as_bytes().to_vec();
    info.extend_from_slice(host_id.trim().to_ascii_lowercase().as_bytes());
    info.extend_from_slice(device_id.trim().to_ascii_lowercase().as_bytes());
    info
}

/// The push key between a host and a device, from this side's X25519 secret and the other side's public key (the host:
/// its own box secret and the device's pinned `box_pub`; the device: its own and the host's). `Error::Damaged` for a
/// public key that gives the all-zero secret.
pub fn key(box_secret: &[u8; 32], their_box_pub: &[u8; 32], host_id: &str, device_id: &str) -> Result<Zeroizing<[u8; 32]>> {
    let secret = x25519_dalek::StaticSecret::from(*box_secret);
    let shared = secret.diffie_hellman(&x25519_dalek::PublicKey::from(*their_box_pub));
    if !shared.was_contributory() {
        return Err(Error::Damaged("That device's key can't make a push key.".into()));
    }
    let shared = Zeroizing::new(shared.to_bytes());
    Ok(key_from_shared(&shared, host_id, device_id))
}

/// The push key from the X25519 shared secret itself.
pub fn key_from_shared(shared: &[u8; 32], host_id: &str, device_id: &str) -> Zeroizing<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(None, shared);
    let mut key = Zeroizing::new([0u8; 32]);
    let _ = hk.expand(&info(host_id, device_id), key.as_mut());
    key
}

/// The push's JSON, as it is sealed.
pub fn json_of(push: &Push) -> Result<Zeroizing<Vec<u8>>> {
    serde_json::to_vec(push).map(Zeroizing::new).map_err(|e| Error::Local(e.to_string()))
}

/// The size of the push sealed.
pub fn sealed_len(push: &Push) -> usize {
    json_of(push).map_or(usize::MAX, |j| j.len() + OVERHEAD)
}

/// Seals a push with a new random nonce. `Error::Local` when it would be over `MAX_BODY` (`fit` it first).
pub fn seal(key: &[u8; 32], push: &Push) -> Result<Vec<u8>> {
    seal_with(key, push, &crate::util::random::<NONCE>()?)
}

/// `seal` with a given nonce: only for test vectors. A nonce must never be used twice with one key.
#[doc(hidden)]
pub fn seal_with(key: &[u8; 32], push: &Push, nonce: &[u8; NONCE]) -> Result<Vec<u8>> {
    let json = json_of(push)?;
    if json.len() + OVERHEAD > MAX_BODY {
        return Err(Error::Local(format!("A push can be up to {MAX_BODY} bytes sealed.")));
    }
    let sealed = Aes256Gcm::new(key.into()).encrypt(Nonce::from_slice(nonce), Payload { msg: &json, aad: &[] })
        .map_err(|_| Error::Local("A push couldn't be sealed.".into()))?;
    let mut out = Vec::with_capacity(OVERHEAD + json.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Opens a sealed body with the push key (the device's side; tests). `Error::Damaged` when it isn't one, was changed
/// or was sealed with another key.
pub fn open(key: &[u8; 32], sealed: &[u8]) -> Result<Push> {
    let damaged = || Error::Damaged("This push doesn't open with this key.".into());
    if sealed.len() < OVERHEAD || &sealed[..MAGIC.len()] != MAGIC {
        return Err(damaged());
    }
    let (nonce, data) = sealed[MAGIC.len()..].split_at(NONCE);
    let json = Zeroizing::new(Aes256Gcm::new(key.into()).decrypt(Nonce::from_slice(nonce), Payload { msg: data, aad: &[] })
        .map_err(|_| damaged())?);
    serde_json::from_slice(&json).map_err(|_| damaged())
}

/// The push made to fit in `MAX_BODY` sealed: as it is when it fits; else its body cut on a character, with "…", as
/// long as it fits (empty if need be), and then its title the same way. None when even an empty title and body don't
/// fit (a url or host id no push has).
pub fn fit(mut push: Push) -> Option<Push> {
    if sealed_len(&push) <= MAX_BODY {
        return Some(push);
    }
    let body = std::mem::take(&mut push.body);
    if sealed_len(&push) <= MAX_BODY {
        push.body = longest(&body, |b| sealed_len(&Push { body: b.to_string(), ..push.clone() }) <= MAX_BODY);
        return Some(push);
    }
    let title = std::mem::take(&mut push.title);
    if sealed_len(&push) > MAX_BODY {
        return None;
    }
    push.title = longest(&title, |t| sealed_len(&Push { title: t.to_string(), ..push.clone() }) <= MAX_BODY);
    Some(push)
}

/// The longest start of `text` (cut on a character, with "…") that `fits` takes; "" when none does.
fn longest(text: &str, fits: impl Fn(&str) -> bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| -> String {
        if n == 0 {
            return String::new();
        }
        format!("{}…", chars[..n].iter().collect::<String>().trim_end())
    };
    // the most characters that fit: at least 0, fewer than all (all of them didn't fit)
    let (mut lo, mut hi) = (0usize, chars.len().saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(&cut(mid)) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let best = cut(lo);
    if fits(&best) { best } else { String::new() }
}

impl Api {
    /// `POST /push` (host): a sealed push (`seal`, at most 2,048 bytes) for `to`, a web device this computer is the host
    /// of. `Error::NoSubscription` when the device has no push subscription (it subscribes again), `Error::NotYours` when
    /// this computer isn't its host, `Error::PlanRequired` without a plan, `Error::SlowDown` past 100 a day.
    pub fn push(&self, to: &str, sealed: &[u8]) -> Result<()> {
        if sealed.is_empty() || sealed.len() > MAX_BODY {
            return Err(Error::Local(format!("A push can be up to {MAX_BODY} bytes sealed.")));
        }
        let body = json!({ "to": to.trim().to_ascii_lowercase(), "body": b64(sealed) });
        self.send("POST", "/push", Some(&body)).map(drop)
    }
}
