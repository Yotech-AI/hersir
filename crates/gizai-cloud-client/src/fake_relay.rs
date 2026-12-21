//! The fake Hersir Cloud's relay (GA-325; PROTOCOL.md, *The relay* and *Reverb*), part of `fake`:
//!
//! - the relay's calls: pairings (join, read, confirm, confirmation, cancel), pairs, and `POST /broadcasting/auth` with
//!   the channel rules (the account's channels; `private-remote.<host>.<device>` only for that host or device, both the
//!   account's and not removed, paired, the host's Remote on, and an active plan);
//! - Reverb: the Pusher protocol (version 7) over a WebSocket at `/app/<key>` on the fake's own port: subscriptions
//!   checked against the signature `/broadcasting/auth` gave, presence with `member_added` and `member_removed`, the
//!   server's events on `private-account.<user id>` (`device.online`, `device.offline`, `device.removed`,
//!   `pairing.joined`, `pairing.confirmed`), pings, and `client-m` passed between a remote channel's two members as it
//!   came, never echoed and never stored, except in `relayed` for tests;
//! - the relay's blobs (GA-374): `POST /relay/blobs` (a device of the account paired either way, at most 100 MB and 1%
//!   sealed, 2 GB a day per account, an active plan), the presigned `PUT` to `b/<account>/<blob id>`, `…/sent` (R2's
//!   size checked against the one given), `…/download` (the receiver only, after `sent`, within 24 hours) and `DELETE`;
//! - Web Push (GA-399): `PUT` and `DELETE /devices/me/push` (a device's subscription) and `POST /push` (a host's sealed
//!   body of 1 to 2,048 bytes for a device it is the host of, with a subscription, an active plan, 100 a day per device),
//!   kept in `pushes` instead of going to a push service; `set_push_subscription` gives a device one without its
//!   token, `push_gone_next` plays a push service that dropped it, and `add_pair` pairs a host with a device (a web
//!   device no Hersir plays) without the pairing's calls;
//! - HT-148, a signed-in phone's request to a computer: `POST /pairings/requests` (the phone: one of the account's
//!   computers, `404 no_such_device` else, online, `409 offline` else, for 2 minutes), `pairing.requested` to that
//!   computer's connections only, `GET /pairings/requests/{id}` and `…/answer` (that computer only; `410 expired` after the
//!   2 minutes), which makes the pair as a confirmed pairing does and sends `pairing.answered` to the phone's connections
//!   only;
//! - for tests: `tamper_next` changes a byte of, replays, swaps, drops or changes the `p` and `of` of the next
//!   `client-m`; `disconnect` closes a device's connections, as when it quits or loses the network; `expire_pairing` ends
//!   a pairing's 5 minutes; `relay_blobs`, `relay_blob_bytes` and `expire_relay_blob` show and age the blobs, and
//!   `repeat_next_blob_id` plays a Hersir Cloud that gives a blob id twice (GA-380); `drop_events` keeps the server's
//!   events of a name, such as `pairing.joined`, from everyone, and `set_pairing_length` makes new pairings shorter
//!   (GA-383); `set_relay_delay` makes each `client-m` reach the other member that much later, in order, as over a
//!   slow relay (GA-421). HT-148: `pairing_requests` lists the phones' requests, `expire_pairing_request` ends one's 2
//!   minutes, `set_request_length` makes new ones shorter, and `replace_next_request_key` puts another X25519 key in the
//!   next request as its computer reads it. HT-172: `hide_request_route` plays a Hersir Cloud without that route yet: a
//!   bare 404 (or 405) with no `error`, as production answered on 21 Dec.
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use tungstenite::Message;

use super::{DAY, MINUTE, Plan, Reply, Request, Shared, State, invalid, is_key, not_found};
use crate::util::{hex, now_ms, random, unb64};

/// The fake Reverb's app secret: what it signs channel subscriptions with.
const APP_SECRET: &str = "fake-reverb-secret";
/// How long a connection waits for a message before it looks at what it has to send.
const TICK: Duration = Duration::from_millis(20);

/// What to do with the next `client-m` (`FakeCloud::tamper_next`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tamper {
    /// Flip one bit of its Noise message.
    FlipByte,
    /// Pass it on, then once more.
    Replay,
    /// Hold it back and pass it on after the next one.
    Swap,
    /// Don't pass it on.
    Drop,
    /// Pass it on with this `p` and `of` (GA-380: they are sealed in its Noise message too, so the receiver ends the
    /// session). Two in a row play GA-375's probe that glued a message to the deflated one before it.
    Part { p: u32, of: u32 },
}

/// A `client-m` the fake passed on: its channel, the device that sent it, and its `data`.
#[derive(Debug, Clone, PartialEq)]
pub struct Relayed {
    pub channel: String,
    pub from: String,
    pub data: Value,
}

#[derive(Default)]
pub(super) struct RelayState {
    pairings: Vec<PairingState>,
    /// HT-148: the phones' requests to a computer, oldest first.
    requests: Vec<RequestState>,
    /// How long a new request lasts, in ms (`set_request_length`); None: 2 minutes.
    request_ms: Option<i64>,
    /// The next request's X25519 key is another one as its computer reads it (`replace_next_request_key`).
    swap_request: bool,
    /// HT-172: `POST /pairings/requests` answers this bare status (404 or 405, no `error`), as a Hersir Cloud without the
    /// route does (`hide_request_route`); None: the route as above.
    no_request_route: Option<u16>,
    /// (host, device, account, created_at)
    pairs: Vec<(String, String, String, i64)>,
    sockets: HashMap<String, SocketState>,
    next_socket: u64,
    /// What `/broadcasting/auth` signed: (socket id, channel) → the device that asked, and the presence data.
    auths: HashMap<(String, String), (String, Option<String>)>,
    tamper: Vec<(Option<String>, Tamper)>,
    held: Option<(String, String, Value)>,
    relayed: Vec<Relayed>,
    /// How much later each `client-m` reaches the other member (`set_relay_delay`).
    delay: Duration,
    /// The next join's, or confirmation's, X25519 key is replaced (`replace_next_join_key`).
    swap_join: bool,
    swap_confirm: bool,
    /// The relay's blobs (GA-374), oldest first.
    blobs: Vec<BlobState>,
    /// What each account relayed each day (UTC): (account, day) → bytes.
    relayed_bytes: HashMap<(String, i64), u64>,
    /// The next blob gets the id of the one before it (`repeat_next_blob_id`).
    repeat_blob_id: bool,
    /// The server's events that go to no one (`drop_events`), by name.
    dropped: HashSet<String>,
    /// How long a new pairing lasts, in ms (`set_pairing_length`); None: 5 minutes.
    pairing_ms: Option<i64>,
    /// The devices' push subscriptions (GA-399): device → its endpoint.
    subscriptions: HashMap<String, String>,
    /// The pushes hosts sent, oldest first.
    pushes: Vec<PushSent>,
    /// How many pushes each device got each day (UTC): (device, day) → count.
    push_days: HashMap<(String, i64), u32>,
    /// Devices whose next push finds their subscription gone at the push service (`push_gone_next`).
    push_gone: HashSet<String>,
}

/// A push a host sent (`POST /push`, GA-399): the host, the device, the sealed body's bytes as the push service would get
/// them, and when (ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushSent {
    pub from: String,
    pub to: String,
    pub body: Vec<u8>,
    pub at: i64,
}

/// The most a push's sealed body may be (PROTOCOL.md).
pub const MAX_PUSH: usize = 2048;
/// How many pushes a device may get a day.
pub const DAILY_PUSHES: u32 = 100;

/// A relay blob: its sender and receiver, its sealed size, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayBlob {
    pub id: String,
    pub account: String,
    pub from: String,
    pub to: String,
    /// The sealed size `POST /relay/blobs` was told.
    pub bytes: u64,
    pub created_at: i64,
    /// `…/sent` was said and checked.
    pub sent: bool,
    /// The receiver said it has it (`DELETE`).
    pub deleted: bool,
}

type BlobState = RelayBlob;

/// The most a relay blob may be: 100 MB and 1% for sealing (PROTOCOL.md).
pub const MAX_BLOB: u64 = 105_906_176;
/// What an account may relay a day: 2 GB.
pub const DAILY_BLOBS: u64 = 2_147_483_648;

struct PairingState {
    id: String,
    account: String,
    host: String,
    expires_at: i64,
    join: Option<Value>,
    device: Option<String>,
    confirm: Option<Value>,
    cancelled: bool,
}

/// A phone's request to a computer (HT-148), as `pairing_requests` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingRequestSent {
    pub id: String,
    pub account: String,
    /// The phone that asked, and the computer it asked.
    pub phone: String,
    pub host: String,
    pub phone_name: String,
    /// Base64 of 32 bytes each, as the computer reads them.
    pub phone_x25519_pub: String,
    pub phone_ed25519_pub: String,
    pub expires_at: i64,
    /// The computer's answer: Add (true) or Not this phone (false); None while it waits.
    pub answer: Option<bool>,
}

type RequestState = PairingRequestSent;

struct SocketState {
    device: Option<String>,
    channels: HashSet<String>,
    out: mpsc::Sender<Out>,
}

enum Out {
    Text(String),
    /// A `client-m` sent at this time, after the ones before it (`set_relay_delay`).
    Later(Instant, String),
    Close,
}

impl RelayState {
    /// Whether a device has a connection in its account's presence channel.
    pub(super) fn online(&self, device: &str) -> bool {
        self.sockets.values().any(|s| s.device.as_deref() == Some(device) && s.channels.iter().any(|c| c.starts_with("presence-account.")))
    }

    fn paired(&self, host: &str, device: &str) -> bool {
        self.pairs.iter().any(|(h, d, _, _)| h == host && d == device)
    }

    /// An event on `private-account.<account>`, to every connection there but `except`'s; to none when a test drops its
    /// kind (`drop_events`).
    pub(super) fn broadcast(&self, account: &str, event: &str, data: &Value, except: Option<&str>) {
        if self.dropped.contains(event) {
            return;
        }
        let channel = format!("private-account.{account}");
        let text = json!({ "event": event, "channel": channel, "data": data.to_string() }).to_string();
        for s in self.sockets.values() {
            if s.channels.contains(&channel) && (except.is_none() || s.device.as_deref() != except) {
                let _ = s.out.send(Out::Text(text.clone()));
            }
        }
    }

    /// HT-148: an event on `private-account.<account>` to `device`'s connections only; to none when a test drops its kind.
    pub(super) fn broadcast_to(&self, account: &str, event: &str, data: &Value, device: &str) {
        if self.dropped.contains(event) {
            return;
        }
        let channel = format!("private-account.{account}");
        let text = json!({ "event": event, "channel": channel, "data": data.to_string() }).to_string();
        for s in self.sockets.values() {
            if s.channels.contains(&channel) && s.device.as_deref() == Some(device) {
                let _ = s.out.send(Out::Text(text.clone()));
            }
        }
    }

    /// HT-136: an event on any channel (`private-workspace.<ws>`'s `ws.changed`, `members.changed`), to every connection
    /// that joined it; to none when a test drops its kind (`drop_events`).
    pub(super) fn broadcast_on(&self, channel: &str, event: &str, data: &Value) {
        if self.dropped.contains(event) {
            return;
        }
        let text = json!({ "event": event, "channel": channel, "data": data.to_string() }).to_string();
        for s in self.sockets.values() {
            if s.channels.contains(channel) {
                let _ = s.out.send(Out::Text(text.clone()));
            }
        }
    }

    /// HT-136: takes every connection of `account`'s devices out of `channel` (a member removed from a workspace).
    pub(super) fn leave_channel(&mut self, channel: &str, devices: &[String]) {
        for s in self.sockets.values_mut() {
            if s.device.as_ref().is_some_and(|d| devices.contains(d)) {
                s.channels.remove(channel);
            }
        }
    }

    /// A device was removed or signed out: its pairs and pairings go, the account hears `device.removed`, and its
    /// connections close.
    pub(super) fn device_removed(&mut self, account: &str, device: &str) {
        self.pairs.retain(|(h, d, _, _)| h != device && d != device);
        self.subscriptions.remove(device);
        for p in self.pairings.iter_mut().filter(|p| p.host == device || p.device.as_deref() == Some(device)) {
            p.cancelled = true;
        }
        self.requests.retain(|r| r.host != device && r.phone != device);
        self.broadcast(account, "device.removed", &json!({ "id": device }), Some(device));
        for s in self.sockets.values().filter(|s| s.device.as_deref() == Some(device)) {
            let _ = s.out.send(Out::Close);
        }
    }

    /// Takes a pair's two members out of its channel (Reverb refuses it from then on).
    fn leave_remote(&mut self, host: &str, device: &str) {
        let channel = format!("private-remote.{host}.{device}");
        for s in self.sockets.values_mut() {
            s.channels.remove(&channel);
        }
    }
}

// ---- what a test can do ----

impl super::FakeCloud {
    /// The next `client-m` (from `from`, a device id; None: from anyone) is tampered with as `how` says.
    pub fn tamper_next(&self, from: Option<&str>, how: Tamper) {
        self.state().relay.tamper.push((from.map(|f| f.to_ascii_lowercase()), how));
    }

    /// Each `client-m` reaches the other member `delay` later from now on, in the order they came, as over a slow relay
    /// (GA-421: a call and its answer each take one); `Duration::ZERO`: at once, as before.
    pub fn set_relay_delay(&self, delay: Duration) {
        self.state().relay.delay = delay;
    }

    /// Closes a device's connections to Reverb, as when its Hersir quits or its network goes: presence says it left.
    pub fn disconnect(&self, device_id: &str) {
        let s = self.state();
        for sock in s.relay.sockets.values().filter(|x| x.device.as_deref() == Some(device_id.to_ascii_lowercase().as_str())) {
            let _ = sock.out.send(Out::Close);
        }
    }

    /// Whether a device is in its account's presence channel now.
    pub fn online(&self, device_id: &str) -> bool {
        self.state().relay.online(&device_id.to_ascii_lowercase())
    }

    /// Ends a pairing's 5 minutes now: joining or confirming it answers 404.
    pub fn expire_pairing(&self, pairing_id: &str) {
        let mut s = self.state();
        if let Some(p) = s.relay.pairings.iter_mut().find(|p| p.id == pairing_id.to_ascii_lowercase()) {
            p.expires_at = now_ms() - 1;
        }
    }

    /// Plays a server that puts its own key in between: the next device to join a pairing has its X25519 key replaced by
    /// another one, as the host reads it (`GET /pairings/{id}`). The host's check of the device's MAC fails.
    pub fn replace_next_join_key(&self) {
        self.state().relay.swap_join = true;
    }

    /// The same for the next host to confirm a pairing: its X25519 key, as the device reads it
    /// (`GET /pairings/{id}/confirmation`), is another one. The device's check of the host's MAC fails.
    pub fn replace_next_confirm_key(&self) {
        self.state().relay.swap_confirm = true;
    }

    /// The pairings offered so far, oldest first.
    pub fn pairing_ids(&self) -> Vec<String> {
        self.state().relay.pairings.iter().map(|p| p.id.clone()).collect()
    }

    /// The pairs, as (host, device).
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.state().relay.pairs.iter().map(|(h, d, _, _)| (h.clone(), d.clone())).collect()
    }

    /// Every `client-m` passed on so far, in order.
    pub fn relayed(&self) -> Vec<Relayed> {
        self.state().relay.relayed.clone()
    }

    /// The relay's blobs so far, oldest first (GA-374).
    pub fn relay_blobs(&self) -> Vec<RelayBlob> {
        self.state().relay.blobs.clone()
    }

    /// A relay blob's sealed bytes as R2 holds them: None before its upload and after the receiver deleted it.
    pub fn relay_blob_bytes(&self, blob_id: &str) -> Option<Vec<u8>> {
        let s = self.state();
        let b = s.relay.blobs.iter().rev().find(|b| b.id == blob_id.to_ascii_lowercase())?;
        s.r2.get(&format!("b/{}/{}", b.account, b.id)).cloned()
    }

    /// Plays a blob's 24 hours being over: the API refuses it from then on, and R2 no longer has it.
    pub fn expire_relay_blob(&self, blob_id: &str) {
        let mut s = self.state();
        let id = blob_id.to_ascii_lowercase();
        let Some(b) = s.relay.blobs.iter_mut().rev().find(|b| b.id == id) else { return };
        b.created_at = now_ms() - DAY - 1;
        let key = format!("b/{}/{}", b.account, b.id);
        s.r2.remove(&key);
    }

    /// Plays a Hersir Cloud that gives a blob id twice (GA-375's #4): the next `POST /relay/blobs` answers with the id of
    /// the blob made before it, whichever device sent that one. Its bytes go to the same place in R2.
    pub fn repeat_next_blob_id(&self) {
        self.state().relay.repeat_blob_id = true;
    }

    /// From now on the server's events named `event` (such as `pairing.joined`) go to no one (`on` true), as when
    /// Hersir Cloud couldn't send them or they came while a connection to Reverb was away (GA-383); `on` false sends
    /// them again. What the API answers doesn't change.
    pub fn drop_events(&self, event: &str, on: bool) {
        let mut s = self.state();
        if on {
            s.relay.dropped.insert(event.to_string());
        } else {
            s.relay.dropped.remove(event);
        }
    }

    /// From now on a new pairing lasts `ms` (5 minutes to begin with), in its `expires_at` too, so the host's own clock
    /// ends it as well (GA-383); `expire_pairing` ends only the fake's.
    pub fn set_pairing_length(&self, ms: i64) {
        self.state().relay.pairing_ms = Some(ms);
    }

    /// HT-148: the phones' requests to a computer so far, oldest first.
    pub fn pairing_requests(&self) -> Vec<PairingRequestSent> {
        self.state().relay.requests.clone()
    }

    /// Ends a request's 2 minutes now: reading or answering it answers `410 expired`.
    pub fn expire_pairing_request(&self, id: &str) {
        let mut s = self.state();
        if let Some(r) = s.relay.requests.iter_mut().find(|r| r.id == id.to_ascii_lowercase()) {
            r.expires_at = now_ms() - 1;
        }
    }

    /// From now on a new request lasts `ms` (2 minutes to begin with), in its `expires_at` too.
    pub fn set_request_length(&self, ms: i64) {
        self.state().relay.request_ms = Some(ms);
    }

    /// HT-172: plays a Hersir Cloud that has no `POST /pairings/requests` yet (production on 21 Dec): from now on it answers
    /// a bare `status`, Laravel's answer to an unknown route, with a `message` and no `error`: 404, or 405 when another
    /// method has the path. None: the route answers again. Nothing else changes.
    pub fn hide_request_route(&self, status: Option<u16>) {
        self.state().relay.no_request_route = status;
    }

    /// Plays a server that puts its own key in between: the next request's X25519 key, as its computer reads it
    /// (`GET /pairings/requests/{id}`), is another one, so the computer shows other numbers than the phone.
    pub fn replace_next_request_key(&self) {
        self.state().relay.swap_request = true;
    }

    /// Pairs two devices of one account as (host, device) without the pairing's calls and MACs, as when a PWA paired with
    /// the host (GA-399: a test's web device, which no Hersir plays). False when either isn't a device of the fake, they
    /// are another account's each, or they are paired that way already.
    pub fn add_pair(&self, host_id: &str, device_id: &str) -> bool {
        let mut s = self.state();
        let (host, device) = (host_id.to_ascii_lowercase(), device_id.to_ascii_lowercase());
        let account = |id: &str| s.devices.iter().find(|d| d.id == id && d.revoked_at.is_none()).map(|d| d.account.clone());
        let (Some(a), Some(b)) = (account(&host), account(&device)) else { return false };
        if a != b || host == device || s.relay.paired(&host, &device) {
            return false;
        }
        s.relay.pairs.push((host, device, a, now_ms()));
        true
    }

    /// The pushes hosts sent so far (`POST /push` answered 202, GA-399), oldest first, with their sealed bytes.
    pub fn pushes(&self) -> Vec<PushSent> {
        self.state().relay.pushes.clone()
    }

    /// Gives a device a push subscription (`on` true), as the PWA's `PUT /devices/me/push` does, or takes it away, as
    /// `DELETE /devices/me/push` does.
    pub fn set_push_subscription(&self, device_id: &str, on: bool) {
        let mut s = self.state();
        let id = device_id.to_ascii_lowercase();
        if on {
            s.relay.subscriptions.insert(id.clone(), format!("https://push.example.com/send/{id}"));
        } else {
            s.relay.subscriptions.remove(&id);
        }
    }

    /// Whether a device has a push subscription now.
    pub fn has_push_subscription(&self, device_id: &str) -> bool {
        self.state().relay.subscriptions.contains_key(&device_id.to_ascii_lowercase())
    }

    /// Plays a push service that says a device's subscription is gone: the next push to it deletes the subscription and
    /// answers `409 no_subscription`, as Hersir Cloud does.
    pub fn push_gone_next(&self, device_id: &str) {
        self.state().relay.push_gone.insert(device_id.to_ascii_lowercase());
    }
}

/// A push subscription's key: base64url (with or without padding) of `len` bytes.
fn push_key_ok(v: Option<&Value>, len: usize) -> bool {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    v.and_then(Value::as_str).and_then(|k| URL_SAFE_NO_PAD.decode(k.trim().trim_end_matches('=')).ok()).is_some_and(|b| b.len() == len)
}

fn no_subscription() -> Reply {
    Reply::error(409, "no_subscription", "This device has not turned on notifications from Hersir Cloud.")
}

// ---- the API ----

fn uuid7() -> String {
    let mut b = random::<16>().unwrap_or([9u8; 16]);
    let ms = now_ms().to_be_bytes();
    b[..6].copy_from_slice(&ms[2..8]);
    b[6] = (b[6] & 0x0f) | 0x70;
    b[8] = (b[8] & 0x3f) | 0x80;
    crate::pairing::uuid_text(&b)
}

fn plan_active(s: &State, account: &str) -> bool {
    s.account(account).is_some_and(|a| matches!(a.plan, Plan::Active { .. } | Plan::PastDue))
}

fn plan_required() -> Reply {
    Reply::error(402, "plan_required", "Hersir on your other devices needs a Hersir Cloud plan.")
}

/// A request after its 2 minutes (HT-148).
fn request_expired() -> Reply {
    Reply::error(410, "expired", "This request ended: ask again on the phone.")
}

fn is_mac(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).and_then(unb64).is_some_and(|m| (16..=64).contains(&m.len()))
}

/// The relay's calls under `/api/v1`, with the caller's account and device; None when the path isn't one of them.
pub(super) fn api(shared: &Shared, method: &str, parts: &[&str], account: &str, device: &str, body: &Value) -> Option<Reply> {
    let mut s = shared.state();
    let now = now_ms();
    let reply = match (method, parts) {
        // HT-148: a signed-in phone asks one of the account's computers to add it
        ("POST", ["pairings", "requests"]) => {
            // HT-172: a Hersir Cloud without the route answers before anything else, with no `error`
            match s.relay.no_request_route {
                Some(405) => return Some(Reply::json(405, &json!({
                    "message": "The POST method is not supported for route api/v1/pairings/requests. Supported methods: GET, HEAD.",
                }))),
                Some(status) => return Some(Reply::json(status, &json!({ "message": "The route api/v1/pairings/requests could not be found." }))),
                None => {}
            }
            if !plan_active(&s, account) {
                return Some(plan_required());
            }
            let text = |k: &str| body.get(k).and_then(Value::as_str).map(str::to_string);
            let (Some(host), Some(x25519), Some(ed25519)) = (text("host_device_id"), text("phone_x25519_pub"), text("phone_ed25519_pub")) else {
                return Some(invalid("host_device_id, phone_x25519_pub and phone_ed25519_pub are needed."));
            };
            if !is_key(&x25519) || !is_key(&ed25519) {
                return Some(invalid("phone_x25519_pub and phone_ed25519_pub must be the base64 of 32 bytes."));
            }
            let host = host.trim().to_ascii_lowercase();
            let computer = s.devices.iter().find(|d| d.id == host && d.account == account && d.revoked_at.is_none() && d.kind == "desktop");
            if host == device || computer.is_none() {
                return Some(Reply::error(404, "no_such_device", "That isn't one of this account's computers."));
            }
            if !s.relay.online(&host) {
                return Some(Reply::error(409, "offline", "That computer isn't online: it is asleep, or Hersir is closed there."));
            }
            let phone_name = s.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_default();
            let id = uuid7();
            let expires_at = now + s.relay.request_ms.unwrap_or(crate::pairing::REQUEST_MS);
            let mut x25519 = x25519.trim().to_string();
            if std::mem::take(&mut s.relay.swap_request) {
                x25519 = STANDARD.encode(random::<32>().unwrap_or([3; 32]));
            }
            s.relay.requests.push(RequestState {
                id: id.clone(), account: account.into(), phone: device.into(), host: host.clone(), phone_name: phone_name.clone(),
                phone_x25519_pub: x25519, phone_ed25519_pub: ed25519.trim().to_string(), expires_at, answer: None,
            });
            s.relay.broadcast_to(account, "pairing.requested", &json!({ "id": id, "phone_device_id": device, "phone_name": phone_name }), &host);
            Reply::json(201, &json!({ "id": id, "expires_at": expires_at }))
        }
        ("GET", ["pairings", "requests", id]) => {
            let id = id.to_ascii_lowercase();
            match s.relay.requests.iter().find(|r| r.id == id && r.account == account && r.host == device && r.answer.is_none()) {
                Some(r) if r.expires_at < now => request_expired(),
                Some(r) => Reply::json(200, &json!({
                    "id": r.id, "phone_device_id": r.phone, "phone_name": r.phone_name, "phone_x25519_pub": r.phone_x25519_pub,
                    "phone_ed25519_pub": r.phone_ed25519_pub, "expires_at": r.expires_at,
                })),
                None => not_found("There is no such request for this computer."),
            }
        }
        ("POST", ["pairings", "requests", id, "answer"]) => {
            let Some(accept) = body.get("accept").and_then(Value::as_bool) else {
                return Some(invalid("accept must be true or false."));
            };
            let id = id.to_ascii_lowercase();
            let Some(r) = s.relay.requests.iter_mut().find(|r| r.id == id && r.account == account && r.host == device && r.answer.is_none()) else {
                return Some(not_found("There is no such request for this computer."));
            };
            if r.expires_at < now {
                return Some(request_expired());
            }
            r.answer = Some(accept);
            let phone = r.phone.clone();
            if accept && !s.relay.paired(device, &phone) {
                s.relay.pairs.push((device.to_string(), phone.clone(), account.to_string(), now));
            }
            s.relay.broadcast_to(account, "pairing.answered", &json!({ "id": id, "accepted": accept }), &phone);
            Reply::json(200, &json!({}))
        }
        ("POST", ["pairings"]) => {
            if !plan_active(&s, account) {
                return Some(plan_required());
            }
            let id = uuid7();
            let expires_at = now + s.relay.pairing_ms.unwrap_or(5 * MINUTE);
            s.relay.pairings.push(PairingState {
                id: id.clone(), account: account.into(), host: device.into(), expires_at, join: None, device: None, confirm: None, cancelled: false,
            });
            Reply::json(201, &json!({ "pairing_id": id, "expires_at": expires_at }))
        }
        ("POST", ["pairings", id, "join"]) => {
            let text = |k: &str| body.get(k).and_then(Value::as_str).map(str::to_string);
            if text("device_id").map(|d| d.to_ascii_lowercase()) != Some(device.to_string()) {
                return Some(invalid("device_id must be this device's own id."));
            }
            if !text("name").is_some_and(|n| (1..=255).contains(&n.chars().count())) {
                return Some(invalid("name must be 1 to 255 characters."));
            }
            if !matches!(text("kind").as_deref(), Some("desktop" | "web")) {
                return Some(invalid("kind must be \"desktop\" or \"web\"."));
            }
            if !text("box_pub").is_some_and(|k| is_key(&k)) || !text("sign_pub").is_some_and(|k| is_key(&k)) || !is_mac(body.get("mac")) {
                return Some(invalid("box_pub and sign_pub must be the base64 of 32 bytes, and mac of 16 to 64."));
            }
            let id = id.to_ascii_lowercase();
            let Some(p) = s.relay.pairings.iter_mut().find(|p| p.id == id && p.account == account) else {
                return Some(not_found("There is no such pairing, or it expired."));
            };
            if p.host == device {
                return Some(invalid("A device can't pair with itself."));
            }
            if p.cancelled || p.join.is_some() || p.expires_at < now {
                return Some(not_found("There is no such pairing, or it expired."));
            }
            p.join = Some(json!({
                "device_id": device, "name": text("name"), "kind": text("kind"), "box_pub": text("box_pub"),
                "sign_pub": text("sign_pub"), "mac": text("mac"),
            }));
            p.device = Some(device.to_string());
            if std::mem::take(&mut s.relay.swap_join)
                && let Some(j) = s.relay.pairings.iter_mut().find(|p| p.id == id).and_then(|p| p.join.as_mut())
            {
                j["box_pub"] = Value::String(STANDARD.encode(random::<32>().unwrap_or([3; 32])));
            }
            s.relay.broadcast(account, "pairing.joined", &json!({ "pairing_id": id }), None);
            Reply::json(202, &json!({}))
        }
        ("GET", ["pairings", id]) => {
            let id = id.to_ascii_lowercase();
            match s.relay.pairings.iter().find(|p| p.id == id && p.account == account && p.host == device) {
                Some(PairingState { join: Some(j), expires_at, cancelled: false, .. }) if *expires_at >= now => Reply::json(200, j),
                _ => not_found("No device joined this pairing, or it expired."),
            }
        }
        ("POST", ["pairings", id, "confirm"]) => {
            if !body.get("host_box_pub").and_then(Value::as_str).is_some_and(is_key)
                || !body.get("host_sign_pub").and_then(Value::as_str).is_some_and(is_key)
                || !is_mac(body.get("mac"))
            {
                return Some(invalid("host_box_pub and host_sign_pub must be the base64 of 32 bytes, and mac of 16 to 64."));
            }
            let Some(both) = body.get("both_ways").and_then(Value::as_bool) else {
                return Some(invalid("both_ways must be true or false."));
            };
            let id = id.to_ascii_lowercase();
            let removed: HashSet<String> = s.devices.iter().filter(|d| d.revoked_at.is_some()).map(|d| d.id.clone()).collect();
            let Some(p) = s.relay.pairings.iter_mut().find(|p| p.id == id && p.account == account && p.host == device) else {
                return Some(not_found("There is no such pairing."));
            };
            let joined = p.device.clone().filter(|d| !removed.contains(d));
            if p.cancelled || p.confirm.is_some() || p.expires_at < now || joined.is_none() {
                return Some(not_found("No device joined this pairing, or it expired."));
            }
            let joined = joined.unwrap_or_default();
            if both && p.join.as_ref().and_then(|j| j.get("kind")).and_then(Value::as_str) == Some("web") {
                return Some(invalid("A web device can't be a host: both_ways must be false."));
            }
            p.confirm = Some(json!({
                "host_id": device, "host_box_pub": body["host_box_pub"], "host_sign_pub": body["host_sign_pub"], "mac": body["mac"],
            }));
            if std::mem::take(&mut s.relay.swap_confirm)
                && let Some(c) = s.relay.pairings.iter_mut().find(|p| p.id == id).and_then(|p| p.confirm.as_mut())
            {
                c["host_box_pub"] = Value::String(STANDARD.encode(random::<32>().unwrap_or([3; 32])));
            }
            if !s.relay.paired(device, &joined) {
                s.relay.pairs.push((device.to_string(), joined.clone(), account.to_string(), now));
            }
            if both && !s.relay.paired(&joined, device) {
                s.relay.pairs.push((joined.clone(), device.to_string(), account.to_string(), now));
            }
            s.relay.broadcast(account, "pairing.confirmed", &json!({ "pairing_id": id }), None);
            Reply::json(200, &json!({}))
        }
        ("GET", ["pairings", id, "confirmation"]) => {
            let id = id.to_ascii_lowercase();
            match s.relay.pairings.iter().find(|p| p.id == id && p.account == account && p.device.as_deref() == Some(device)) {
                Some(PairingState { confirm: Some(c), expires_at, .. }) if *expires_at + DAY >= now => Reply::json(200, c),
                _ => not_found("The host hasn't confirmed this pairing."),
            }
        }
        ("DELETE", ["pairings", id]) => {
            let id = id.to_ascii_lowercase();
            match s.relay.pairings.iter_mut().find(|p| p.id == id && p.account == account && (p.host == device || p.device.as_deref() == Some(device))) {
                Some(p) => {
                    p.cancelled = true;
                    Reply::empty(204)
                }
                None => not_found("There is no such pairing."),
            }
        }
        ("GET", ["pairs"]) => {
            let mine: Vec<Value> = s.relay.pairs.iter().filter(|(h, d, a, _)| a == account && (h == device || d == device))
                .map(|(h, d, _, at)| json!({ "host_id": h, "device_id": d, "created_at": at })).collect();
            Reply::json(200, &Value::Array(mine))
        }
        ("DELETE", ["pairs", host, dev]) => {
            let (host, dev) = (host.to_ascii_lowercase(), dev.to_ascii_lowercase());
            if device != host && device != dev {
                return Some(Reply::error(403, "not_yours", "Only the host or the device of a pair can remove it."));
            }
            let before = s.relay.pairs.len();
            s.relay.pairs.retain(|(h, d, a, _)| !(h == &host && d == &dev && a == account));
            if s.relay.pairs.len() == before {
                return Some(not_found("There is no such pair."));
            }
            s.relay.leave_remote(&host, &dev);
            s.relay.broadcast(account, "device.removed", &json!({ "id": dev }), None);
            Reply::empty(204)
        }
        ("POST", ["relay", "blobs"]) => {
            let Some(to) = body.get("to").and_then(Value::as_str).map(str::to_ascii_lowercase) else {
                return Some(invalid("to must be a device of the account."));
            };
            let Some(bytes) = body.get("bytes").and_then(Value::as_u64).filter(|b| *b >= 1) else {
                return Some(invalid("bytes must be the sealed file's size, from 1."));
            };
            if to == device {
                return Some(invalid("A device can't send a file to itself."));
            }
            let Some(d) = s.devices.iter().find(|d| d.id == to) else { return Some(not_found("There is no such device.")) };
            if d.account != account || d.revoked_at.is_some() || !(s.relay.paired(device, &to) || s.relay.paired(&to, device)) {
                return Some(Reply::error(403, "not_yours", "These two devices are not paired."));
            }
            if !plan_active(&s, account) {
                return Some(plan_required());
            }
            if bytes > MAX_BLOB {
                return Some(Reply::error(413, "file_too_large", "Files from another device can be up to 100 MB."));
            }
            let day = now.div_euclid(DAY);
            let used = s.relay.relayed_bytes.get(&(account.to_string(), day)).copied().unwrap_or(0);
            if used + bytes > DAILY_BLOBS {
                let mut r = Reply::error(429, "slow_down", "Your devices have sent 2 GB of files today: try again tomorrow.");
                r.headers.push(("Retry-After".into(), ((day + 1) * DAY - now).div_euclid(1000).max(1).to_string()));
                return Some(r);
            }
            s.relay.relayed_bytes.insert((account.to_string(), day), used + bytes);
            let again = std::mem::take(&mut s.relay.repeat_blob_id);
            let id = match s.relay.blobs.last() {
                Some(b) if again => b.id.clone(),
                _ => uuid7(),
            };
            let (t, check) = (super::token("put"), super::token("chk"));
            let expires_at = now + super::HOUR;
            let key = format!("b/{account}/{id}");
            s.presigned.insert(t.clone(), super::Presigned { method: "PUT", key: key.clone(), id: id.clone(), expires_at, header: Some(check.clone()) });
            s.relay.blobs.push(RelayBlob {
                id: id.clone(), account: account.into(), from: device.into(), to, bytes, created_at: now, sent: false, deleted: false,
            });
            Reply::json(201, &json!({
                "blob_id": id,
                "url": format!("{}/r2/hersir-cloud-objects/{key}?X-Amz-Signature={t}", shared.url),
                "headers": { super::UPLOAD_HEADER: check },
                "expires_at": expires_at,
            }))
        }
        ("POST", ["relay", "blobs", id, "sent"]) => {
            let id = id.to_ascii_lowercase();
            // the newest first: a blob id may come twice (`repeat_next_blob_id`)
            let Some(b) = s.relay.blobs.iter().rev().find(|b| b.id == id && b.account == account && b.from == device && !b.deleted
                && b.created_at + DAY > now).cloned() else {
                return Some(not_found("There is no such file."));
            };
            let key = format!("b/{account}/{id}");
            let Some(size) = s.r2.get(&key).map(|v| v.len() as u64) else {
                return Some(invalid("The file isn't uploaded yet."));
            };
            if size > MAX_BLOB {
                s.r2.remove(&key);
                return Some(Reply::error(413, "file_too_large", "Files from another device can be up to 100 MB."));
            }
            if size != b.bytes {
                return Some(invalid("The file uploaded isn't the size given: upload it again."));
            }
            if let Some(b) = s.relay.blobs.iter_mut().rev().find(|b| b.id == id && b.from == device && !b.deleted) {
                b.sent = true;
            }
            Reply::json(200, &json!({}))
        }
        ("POST", ["relay", "blobs", id, "download"]) => {
            let id = id.to_ascii_lowercase();
            let Some(b) = s.relay.blobs.iter().rev().find(|b| b.id == id && b.account == account && b.to == device && b.sent && !b.deleted
                && b.created_at + DAY > now).cloned() else {
                return Some(not_found("There is no such file, or it is gone."));
            };
            let t = super::token("get");
            let expires_at = (now + super::HOUR).min(b.created_at + DAY);
            let key = format!("b/{account}/{id}");
            s.presigned.insert(t.clone(), super::Presigned { method: "GET", key: key.clone(), id: id.clone(), expires_at, header: None });
            Reply::json(200, &json!({
                "url": format!("{}/r2/hersir-cloud-objects/{key}?X-Amz-Signature={t}", shared.url),
                "bytes": b.bytes,
                "expires_at": expires_at,
            }))
        }
        ("DELETE", ["relay", "blobs", id]) => {
            let id = id.to_ascii_lowercase();
            // the receiver's own, the newest first (a blob id may come twice, `repeat_next_blob_id`)
            let mine = |b: &RelayBlob| b.id == id && b.account == account && b.to == device;
            let Some(at) = s.relay.blobs.iter().rposition(|b| mine(b) && !b.deleted).or_else(|| s.relay.blobs.iter().rposition(mine)) else {
                return Some(not_found("There is no such file."));
            };
            s.relay.blobs[at].deleted = true;
            s.r2.remove(&format!("b/{account}/{id}"));
            Reply::empty(204)
        }
        // Web Push (GA-399): the PWA's subscription, as `PushSubscription.toJSON()` gives it
        ("PUT", ["devices", "me", "push"]) => {
            let endpoint = body.get("endpoint").and_then(Value::as_str).unwrap_or_default().trim();
            if !endpoint.starts_with("https://") || endpoint.len() > 2048 {
                return Some(invalid("endpoint must be the https:// address of the browser's push service, at most 2,048 characters."));
            }
            let keys = body.get("keys");
            if !push_key_ok(keys.and_then(|k| k.get("p256dh")), 65) || !push_key_ok(keys.and_then(|k| k.get("auth")), 16) {
                return Some(invalid("keys must hold p256dh (65 bytes) and auth (16 bytes) in base64url."));
            }
            s.relay.subscriptions.insert(device.to_string(), endpoint.to_string());
            Reply::empty(204)
        }
        ("DELETE", ["devices", "me", "push"]) => {
            s.relay.subscriptions.remove(device);
            Reply::empty(204)
        }
        // a host's sealed push for a device it is the host of, checked in Hersir Cloud's order
        ("POST", ["push"]) => {
            let Some(to) = body.get("to").and_then(Value::as_str).map(str::to_ascii_lowercase).filter(|t| super::is_uuid(t)) else {
                return Some(invalid("The to field must be a valid UUID."));
            };
            let Some(sealed) = body.get("body").and_then(Value::as_str).and_then(unb64).filter(|b| (1..=MAX_PUSH).contains(&b.len())) else {
                return Some(invalid("The body field must be base64 of 1 to 2,048 bytes."));
            };
            if !plan_active(&s, account) {
                return Some(plan_required());
            }
            match s.devices.iter().find(|d| d.id == to) {
                Some(d) if d.account == account && d.revoked_at.is_none() => {}
                Some(d) if d.account != account => return Some(Reply::error(403, "not_yours", "This belongs to another Hersir Cloud account.")),
                _ => return Some(not_found("There is no such device on Hersir Cloud.")),
            }
            if to == device {
                return Some(invalid("The to field must be another device than this one."));
            }
            if !s.relay.paired(device, &to) {
                return Some(Reply::error(403, "not_yours", "These two devices are not paired."));
            }
            if !s.relay.subscriptions.contains_key(&to) {
                return Some(no_subscription());
            }
            let day = now.div_euclid(DAY);
            let today = s.relay.push_days.get(&(to.clone(), day)).copied().unwrap_or(0);
            if today >= DAILY_PUSHES {
                let mut r = Reply::error(429, "slow_down", "Hersir Cloud sends up to 100 notifications a day to a device. Try again tomorrow.");
                r.headers.push(("Retry-After".into(), ((day + 1) * DAY - now).div_euclid(1000).max(1).to_string()));
                return Some(r);
            }
            // counted also when the push service refuses it, as on Hersir Cloud
            s.relay.push_days.insert((to.clone(), day), today + 1);
            if s.relay.push_gone.remove(&to) {
                s.relay.subscriptions.remove(&to);
                return Some(no_subscription());
            }
            s.relay.pushes.push(PushSent { from: device.to_string(), to, body: sealed, at: now });
            Reply::json(202, &json!({}))
        }
        _ => return None,
    };
    Some(reply)
}

/// `POST /broadcasting/auth`: the signature for a connection to subscribe to a channel, after the channel's rules.
pub(super) fn channel_auth(shared: &Shared, r: &Request, account: &str, device: &str) -> Reply {
    let body = match r.json() {
        Ok(v) if v.is_object() && v.as_object().is_some_and(|o| !o.is_empty()) => v,
        _ => {
            let f = r.form();
            json!({ "socket_id": f.get("socket_id"), "channel_name": f.get("channel_name") })
        }
    };
    let (Some(socket_id), Some(channel)) = (body.get("socket_id").and_then(Value::as_str), body.get("channel_name").and_then(Value::as_str)) else {
        return invalid("socket_id and channel_name are needed.");
    };
    let mut s = shared.state();
    let not_yours = |why: &str| Reply::error(403, "not_yours", why);
    let mut channel_data = None;
    if let Some(user) = channel.strip_prefix("private-account.") {
        if user != account {
            return not_yours("This channel is another account's.");
        }
    } else if let Some(user) = channel.strip_prefix("presence-account.") {
        if user != account {
            return not_yours("This channel is another account's.");
        }
        let Some(d) = s.devices.iter().find(|d| d.id == device) else { return not_yours("This device isn't on the account.") };
        let info = json!({ "device_id": d.id, "name": d.name, "kind": d.kind, "remote_on": d.remote_on });
        channel_data = Some(json!({ "user_id": d.id, "user_info": info }).to_string());
    } else if let Some(ws) = channel.strip_prefix("private-workspace.") {
        // HT-136: a workspace's channel, for its active members' computers
        if !super::teams::member_active(&s, ws, account) {
            return not_yours("This computer's account isn't a member of this workspace.");
        }
    } else if let Some((host, dev)) = channel.strip_prefix("private-remote.").and_then(|r| r.split_once('.')) {
        if device != host && device != dev {
            return not_yours("Only the host and the device of this channel can join it.");
        }
        let active = |id: &str| s.devices.iter().find(|d| d.id == id && d.account == account && d.revoked_at.is_none());
        let (Some(h), Some(_)) = (active(host), active(dev)) else {
            return not_yours("The host or the device of this channel is not on this account, or was removed.");
        };
        let remote_on = h.remote_on;
        if !s.relay.paired(host, dev) {
            return not_yours("This device is not paired with this host.");
        }
        if !remote_on {
            return not_yours("The host has Remote turned off.");
        }
        if !plan_active(&s, account) {
            return plan_required();
        }
    } else {
        return not_yours("There is no such channel.");
    }
    let auth = format!("{}:{}", crate::pusher::APP_KEY, sign(socket_id, channel, channel_data.as_deref()));
    s.relay.auths.insert((socket_id.to_string(), channel.to_string()), (device.to_string(), channel_data.clone()));
    match channel_data {
        Some(cd) => Reply::json(200, &json!({ "auth": auth, "channel_data": cd })),
        None => Reply::json(200, &json!({ "auth": auth })),
    }
}

fn sign(socket_id: &str, channel: &str, channel_data: Option<&str>) -> String {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(APP_SECRET.as_bytes()).expect("HMAC takes any key");
    m.update(format!("{socket_id}:{channel}").as_bytes());
    if let Some(cd) = channel_data {
        m.update(format!(":{cd}").as_bytes());
    }
    hex(&m.finalize().into_bytes())
}

// ---- Reverb ----

/// Whether a connection's first bytes are a WebSocket request for Reverb (`GET /app/…`).
pub(super) fn is_socket(stream: &TcpStream) -> bool {
    let mut buf = [0u8; 9];
    for _ in 0..50 {
        match stream.peek(&mut buf) {
            Ok(n) if n >= 9 => return &buf == b"GET /app/",
            Ok(0) | Err(_) => return false,
            Ok(n) if !b"GET /app/".starts_with(&buf[..n]) => return false,
            Ok(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    false
}

/// One connection to the fake Reverb, until it closes.
pub(super) fn socket(shared: &Shared, stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let key_ok = std::cell::Cell::new(false);
    let check = |req: &tungstenite::handshake::server::Request, resp| {
        key_ok.set(req.uri().path() == format!("/app/{}", crate::pusher::APP_KEY));
        Ok(resp)
    };
    let Ok(mut ws) = tungstenite::accept_hdr(stream, check) else { return };
    let _ = ws.get_ref().set_read_timeout(Some(TICK));
    if !key_ok.get() {
        let _ = ws.send(Message::Text(json!({ "event": "pusher:error", "data": { "code": 4001, "message": "Application does not exist" } }).to_string().into()));
        let _ = ws.close(None);
        return;
    }
    let (tx, rx) = mpsc::channel();
    let socket_id = {
        let mut s = shared.state();
        s.relay.next_socket += 1;
        let id = format!("{}.{}", 100_000 + s.relay.next_socket, u32::from_be_bytes(random::<4>().unwrap_or([1; 4])) % 1_000_000);
        s.relay.sockets.insert(id.clone(), SocketState { device: None, channels: HashSet::new(), out: tx });
        id
    };
    let hello = json!({ "socket_id": socket_id, "activity_timeout": 30 });
    let mut alive = ws.send(Message::Text(json!({ "event": "pusher:connection_established", "data": hello.to_string() }).to_string().into())).is_ok();
    // delayed client-m, in the order they came (set_relay_delay)
    let mut later: VecDeque<(Instant, String)> = VecDeque::new();
    while alive && !shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
        match ws.read() {
            Ok(Message::Text(t)) => handle(shared, &socket_id, &t),
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
        while let Ok(out) = rx.try_recv() {
            match out {
                Out::Text(t) => alive = ws.send(Message::Text(t.into())).is_ok(),
                Out::Later(at, t) => later.push_back((at, t)),
                Out::Close => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    alive = false;
                }
            }
            if !alive {
                break;
            }
        }
        while alive && later.front().is_some_and(|(at, _)| *at <= Instant::now()) {
            let Some((_, t)) = later.pop_front() else { break };
            alive = ws.send(Message::Text(t.into())).is_ok();
        }
    }
    gone(shared, &socket_id);
}

fn to(s: &State, socket_id: &str, v: &Value) {
    if let Some(sock) = s.relay.sockets.get(socket_id) {
        let _ = sock.out.send(Out::Text(v.to_string()));
    }
}

fn presence_members(s: &State, channel: &str) -> (Vec<String>, serde_json::Map<String, Value>) {
    let mut ids = Vec::new();
    let mut hash = serde_json::Map::new();
    for (sid, sock) in &s.relay.sockets {
        if sock.channels.contains(channel)
            && let Some(dev) = &sock.device
            && !ids.contains(dev)
        {
            ids.push(dev.clone());
            let info = s.relay.auths.get(&(sid.clone(), channel.to_string())).and_then(|(_, cd)| cd.clone())
                .and_then(|cd| serde_json::from_str::<Value>(&cd).ok()).and_then(|v| v.get("user_info").cloned()).unwrap_or(Value::Null);
            hash.insert(dev.clone(), info);
        }
    }
    (ids, hash)
}

fn handle(shared: &Shared, socket_id: &str, text: &str) {
    let Some(e) = crate::pusher::parse(text) else { return };
    let mut s = shared.state();
    match e.event.as_str() {
        "pusher:ping" => to(&s, socket_id, &json!({ "event": "pusher:pong", "data": "{}" })),
        "pusher:subscribe" => {
            let channel = e.data.get("channel").and_then(Value::as_str).unwrap_or_default().to_string();
            let auth = e.data.get("auth").and_then(Value::as_str).unwrap_or_default();
            let channel_data = e.data.get("channel_data").and_then(Value::as_str).map(String::from);
            let want = format!("{}:{}", crate::pusher::APP_KEY, sign(socket_id, &channel, channel_data.as_deref()));
            let signed = s.relay.auths.get(&(socket_id.to_string(), channel.clone())).cloned();
            let Some((device, _)) = signed.filter(|_| auth == want) else {
                let err = json!({ "type": "AuthError", "error": "The subscription's signature doesn't match.", "status": 401 });
                to(&s, socket_id, &json!({ "event": "pusher:subscription_error", "channel": channel, "data": err.to_string() }));
                return;
            };
            let first = channel.starts_with("presence-")
                && !s.relay.sockets.values().any(|x| x.device.as_deref() == Some(device.as_str()) && x.channels.contains(&channel));
            if let Some(sock) = s.relay.sockets.get_mut(socket_id) {
                sock.device = Some(device.clone());
                sock.channels.insert(channel.clone());
            }
            if channel.starts_with("presence-") {
                let (ids, hash) = presence_members(&s, &channel);
                let data = json!({ "presence": { "ids": ids, "hash": hash, "count": ids.len() } });
                to(&s, socket_id, &json!({ "event": "pusher_internal:subscription_succeeded", "channel": channel, "data": data.to_string() }));
                if first {
                    let info = channel_data.as_deref().and_then(|cd| serde_json::from_str::<Value>(cd).ok()).and_then(|v| v.get("user_info").cloned());
                    let added = json!({ "event": "pusher_internal:member_added", "channel": channel,
                                        "data": json!({ "user_id": device, "user_info": info }).to_string() });
                    for (sid, sock) in &s.relay.sockets {
                        if sid != socket_id && sock.channels.contains(&channel) && sock.device.as_deref() != Some(device.as_str()) {
                            let _ = sock.out.send(Out::Text(added.to_string()));
                        }
                    }
                    let account = channel.trim_start_matches("presence-account.").to_string();
                    s.relay.broadcast(&account, "device.online", &json!({ "id": device }), Some(&device));
                }
            } else {
                to(&s, socket_id, &json!({ "event": "pusher_internal:subscription_succeeded", "channel": channel, "data": "{}" }));
            }
        }
        "pusher:unsubscribe" => {
            let channel = e.data.get("channel").and_then(Value::as_str).unwrap_or_default().to_string();
            leave(&mut s, socket_id, &channel);
        }
        ev if ev.starts_with("client-") => {
            let channel = e.channel.clone().unwrap_or_default();
            let Some(sock) = s.relay.sockets.get(socket_id) else { return };
            let from = sock.device.clone().unwrap_or_default();
            if ev != "client-m" || !channel.starts_with("private-remote.") || !sock.channels.contains(&channel) || !e.data.is_object() {
                let err = json!({ "code": 4009, "message": "Client events only as client-m on a remote channel this connection joined." });
                to(&s, socket_id, &json!({ "event": "pusher:error", "data": err }));
                return;
            }
            let at = s.relay.tamper.iter().position(|(who, _)| who.as_deref().is_none_or(|w| w == from));
            let how = at.map(|i| s.relay.tamper.remove(i).1);
            let mut data = e.data.clone();
            match how {
                Some(Tamper::Drop) => return,
                Some(Tamper::Swap) => {
                    s.relay.held = Some((channel, from, data));
                    return;
                }
                Some(Tamper::FlipByte) => {
                    if let Some(mut d) = data.get("d").and_then(Value::as_str).and_then(|d| STANDARD.decode(d).ok()) {
                        let i = d.len() / 2;
                        if let Some(b) = d.get_mut(i) {
                            *b ^= 0x01;
                        }
                        data["d"] = Value::String(STANDARD.encode(&d));
                    }
                }
                Some(Tamper::Part { p, of }) => {
                    data["p"] = json!(p);
                    data["of"] = json!(of);
                }
                _ => {}
            }
            pass(&mut s, socket_id, &channel, &from, &data);
            if how == Some(Tamper::Replay) {
                pass(&mut s, socket_id, &channel, &from, &data);
            }
            if let Some((ch, who, held)) = s.relay.held.take() {
                if ch == channel && who == from {
                    pass(&mut s, socket_id, &ch, &who, &held);
                } else {
                    s.relay.held = Some((ch, who, held));
                }
            }
        }
        _ => {}
    }
}

/// A client event to the channel's other members, as it came.
fn pass(s: &mut State, socket_id: &str, channel: &str, from: &str, data: &Value) {
    s.relay.relayed.push(Relayed { channel: channel.to_string(), from: from.to_string(), data: data.clone() });
    let text = json!({ "event": "client-m", "channel": channel, "data": data }).to_string();
    let delay = s.relay.delay;
    for (sid, sock) in &s.relay.sockets {
        if sid != socket_id && sock.channels.contains(channel) {
            let out = if delay.is_zero() { Out::Text(text.clone()) } else { Out::Later(Instant::now() + delay, text.clone()) };
            let _ = sock.out.send(out);
        }
    }
}

/// A connection leaves a channel: on a presence channel, the last connection of a device makes it leave (`member_removed`,
/// `device.offline`).
fn leave(s: &mut State, socket_id: &str, channel: &str) {
    let Some(sock) = s.relay.sockets.get_mut(socket_id) else { return };
    if !sock.channels.remove(channel) {
        return;
    }
    let Some(device) = sock.device.clone() else { return };
    if channel.starts_with("presence-")
        && !s.relay.sockets.values().any(|x| x.device.as_deref() == Some(device.as_str()) && x.channels.contains(channel))
    {
        let removed = json!({ "event": "pusher_internal:member_removed", "channel": channel, "data": json!({ "user_id": device }).to_string() });
        for x in s.relay.sockets.values() {
            if x.channels.contains(channel) {
                let _ = x.out.send(Out::Text(removed.to_string()));
            }
        }
        let account = channel.trim_start_matches("presence-account.").to_string();
        s.relay.broadcast(&account, "device.offline", &json!({ "id": device }), Some(&device));
    }
}

/// A connection closed: it leaves every channel, then it is forgotten.
fn gone(shared: &Shared, socket_id: &str) {
    let mut s = shared.state();
    let channels: Vec<String> = s.relay.sockets.get(socket_id).map(|x| x.channels.iter().cloned().collect()).unwrap_or_default();
    // the private ones first, so the account channel still hears device.offline
    let mut ordered: Vec<&String> = channels.iter().filter(|c| c.starts_with("presence-")).collect();
    ordered.extend(channels.iter().filter(|c| !c.starts_with("presence-")));
    for c in ordered {
        leave(&mut s, socket_id, c);
    }
    s.relay.sockets.remove(socket_id);
    s.relay.auths.retain(|(sid, _), _| sid != socket_id);
}
