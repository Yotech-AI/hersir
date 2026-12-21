//! Remote's sessions (GA-325; PROTOCOL.md, *The session*): this computer as a host, with a session per device of the
//! account, and as a device, with a session per host. The cryptography and the frames are `gizai_cloud_client::noise`'s; this is who
//! talks to whom, when, and what ends a session.
//!
//! - **A device starts**: when a computer of the account is online with its switch on (presence), when Hersir Cloud
//!   lists a new one (HT-176, `account::refresh`), on *Check again* and on a call. A handshake that gets no answer in 10
//!   seconds shows the host as offline; it is tried again when presence moves, on *Check again* or on the next call. A
//!   host answers only a device of its account that isn't removed, with the key Hersir Cloud lists for it, while its
//!   switch is on. Either side talks only to a Hersir of `MIN_VERSION` (0.22.0) or later: an older host, or a host
//!   whose `min_device` this one is older than, shows "Update Hersir on PC to use it from here."; a host keeps no session
//!   for an older device, which reads `min_device` in its answer and says so itself (GA-386).
//! - **A session ends** on a frame that is changed, replayed, out of order or doesn't open; after 12 hours; when the
//!   device is removed (`bye` `removed`), the switch goes off (`bye` `remote_off`), Hersir quits or *Disconnect*
//!   (`bye` `quit`); on a device when its host leaves presence; and on a host when a device has been out of presence
//!   for `AWAY_GRACE` (`bye` `quit`). A device leaves presence and joins it again when its own switch changes, and keeps
//!   its sessions with its hosts meanwhile. A device starts a new session when it needs one.
//! - **A call** (`call`, the device's side, for GA-373's forwarding) to a host that is offline, removed it, has its
//!   switch off or runs an older Hersir is refused at once with that host's sentence, and nothing is queued. A call on its
//!   way when the host goes fails with "PC went offline before it answered. Check on PC whether it was done.".
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::noise::{BLOB_SALT, DeviceHandshake, Frame, HostHandshake, Session};
use serde_json::{Value, json};

use super::doorbell::{self, Out};
use super::{Caller, MIN_VERSION, account, app_string, app_version, changed, events, hosts_changed, is_on, lock, now, this_version, version};
use crate::AppState;

/// How long a device waits for a host's answer to its handshake.
pub const HANDSHAKE_LIMIT: Duration = Duration::from_secs(10);
/// How long a call waits for its answer, unless the caller says otherwise.
pub const CALL_LIMIT: Duration = Duration::from_secs(60);
/// A session that is quiet this long asks the host whether it is there (`remote_ping`)…
pub const PROBE_EVERY: Duration = Duration::from_secs(20);
/// …and a host that doesn't answer in this long counts as offline: so a host that loses its power or its network shows
/// offline within a minute, before Reverb notices it left.
pub const PROBE_LIMIT: Duration = Duration::from_secs(15);
/// How long a host keeps a device's session after the device left presence. A device leaves presence and joins it again
/// when its own switch changes (presence carries `remote_on` as it was when it joined), and goes on using its sessions
/// with its hosts; one that quit or lost its connection starts a new session when it is back, which replaces this one.
pub const AWAY_GRACE: Duration = Duration::from_secs(30);

/// A device's session on this host.
pub(crate) struct HostSession {
    session: Session,
    /// The events the device asked for (`watch`), which `events` sends it.
    pub watch: Vec<String>,
}

impl HostSession {
    pub(crate) fn is_up(&self) -> bool {
        true
    }
}

/// This device's session with a host.
#[derive(Default)]
pub(crate) struct DeviceSession {
    pending: Option<(DeviceHandshake, Instant)>,
    session: Option<Session>,
    /// What the host said this device may do: "full" or "board".
    pub scope: Option<String>,
    next_id: u64,
    answers: HashMap<u64, Result<Answer, String>>,
    waiting: Vec<u64>,
    /// No new handshake before this (after a failure or a `bye`).
    retry_at: Option<Instant>,
    failures: u32,
    /// When the host last sent something, and the `remote_ping` that waits for its answer.
    last_in: Option<Instant>,
    probe: Option<(u64, Instant)>,
    /// Whether this session watches the host's events (GA-373): while the window shows that host.
    watching: bool,
}

impl DeviceSession {
    pub(crate) fn is_up(&self) -> bool {
        self.session.is_some()
    }

    /// Ends it: the calls on their way get `why`.
    fn end(&mut self, why: &str) {
        self.session = None;
        self.pending = None;
        self.watching = false;
        for id in self.waiting.drain(..) {
            self.answers.insert(id, Err(why.to_string()));
        }
    }

    /// The frames of `watch` when this session should start or stop watching the host's events (`events::rewatch`).
    pub(crate) fn watch_frames(&mut self, want: bool, watch: &Value) -> Option<Vec<Frame>> {
        if want == self.watching {
            return None;
        }
        let frames = self.session.as_mut()?.seal(watch).ok()?;
        self.watching = want;
        Some(frames)
    }
}

/// A host's answer to a call: its JSON, or a blob (GA-374: a file, or an answer over 1 MiB).
#[derive(Debug)]
pub enum Answer {
    Value(Value),
    Blob(super::files::BlobAnswer),
}

/// Whether a message fits in one session message (`noise::MAX_MESSAGE`, 1 MiB of JSON): a larger one would end the
/// session, so a host sends a larger answer as a blob (`files::reply`).
pub(crate) fn fits(message: &Value) -> bool {
    json_len(message).is_some_and(|n| n <= gizai_cloud_client::noise::MAX_MESSAGE)
}

/// The length of a message as JSON, without making it; None when it can't be written.
pub(crate) fn json_len(message: &Value) -> Option<usize> {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0 += b.len();
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut n = Count(0);
    serde_json::to_writer(&mut n, message).ok().map(|()| n.0)
}

fn host_name(st: &AppState, host_id: &str) -> String {
    account::host(st, host_id).map(|h| h.name).unwrap_or_else(|| "the other computer".into())
}

fn box_secret(st: &AppState) -> Option<zeroize::Zeroizing<[u8; 32]>> {
    crate::cloud::signed(st).ok().map(|s| s.keys.box_secret())
}

fn key32(b: &[u8]) -> Option<[u8; 32]> {
    b.try_into().ok()
}

// ---- this computer as a host ----

/// A frame from a device on `private-remote.<this computer>.<device>`.
pub(crate) fn host_frame(st: &AppState, device_id: &str, frame: &Frame) {
    let Some(dev) = account::device(st, device_id).filter(|d| d.removed_at.is_none()) else { return };
    if !is_on(st) {
        return;
    }
    let me = st.db.device_id().to_string();
    let channel = doorbell::channel(&me, device_id);
    let starts = frame.n == 0 && frame.p == 0 && frame.of == 1;
    // the first frame of the session that runs, again: a replay, which ends it
    if starts && lock(&st.remote.live).host_sessions.get(device_id).is_some_and(|h| h.session.id() == frame.s) {
        eprintln!("hersir: {}'s session ended: its first frame came again (a replay)", dev.name);
        end_hosted(st, device_id, Some("quit"));
        changed(st);
        return;
    }
    if starts {
        let Some(secret) = box_secret(st) else { return };
        let Some(dbox) = key32(&dev.box_pub) else { return };
        let (hs, payload) = match HostHandshake::read(&secret, &dbox, &me, device_id, frame) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("hersir: a session from {} didn't start: {e}", dev.name);
                return;
            }
        };
        if payload.get("v").and_then(Value::as_u64) != Some(gizai_cloud_client::noise::VERSION) {
            eprintln!("hersir: {} asked for a session version this Hersir doesn't know", dev.name);
        }
        let answer = json!({
            "v": gizai_cloud_client::noise::VERSION, "app": app_string(st), "name": crate::cloud::computer_name(st),
            "scope": dev.scope, "min_device": MIN_VERSION,
        });
        let (session, reply) = match hs.answer(&answer) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("hersir: answering {}'s session failed: {e}", dev.name);
                return;
            }
        };
        // GA-386: a Hersir older than MIN_VERSION can't talk in this session: it reads `min_device` in the answer and says
        // "Update Hersir on …" itself, and this host keeps no session for it (so it never shows as connected here)
        let device_app = payload.get("app").and_then(Value::as_str).unwrap_or_default();
        if version(app_version(device_app)) < version(MIN_VERSION) {
            eprintln!("hersir: {} runs an older Hersir ({device_app}): this one talks to {MIN_VERSION} or later, so its session isn't kept",
                      dev.name);
            {
                let mut live = lock(&st.remote.live);
                live.host_sessions.remove(device_id);
                doorbell::send(&mut live, &channel, vec![reply]);
            }
            st.remote.moved.notify_all();
            changed(st);
            return;
        }
        {
            let mut live = lock(&st.remote.live);
            live.host_sessions.insert(device_id.to_string(), HostSession { session, watch: vec![] });
            // a device that starts a session is there, whatever presence said last
            if !live.online.contains_key(device_id) {
                live.offline_since.remove(device_id);
            }
            doorbell::send(&mut live, &channel, vec![reply]);
        }
        // a new session watches nothing until the device says so
        events::watch(st, device_id, &[]);
        account::touch(st, device_id);
        st.remote.moved.notify_all();
        changed(st);
        return;
    }
    let message = {
        let mut live = lock(&st.remote.live);
        let Some(hs) = live.host_sessions.get_mut(device_id) else { return };
        match hs.session.receive(frame) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("hersir: {}'s session ended: {e}", dev.name);
                // its sending side still works: the device hears the session is over, and starts a new one when it needs one
                let bye = hs.session.seal(&json!({ "t": "bye", "why": "quit" })).ok();
                live.host_sessions.remove(device_id);
                if let Some(frames) = bye {
                    doorbell::send(&mut live, &channel, frames);
                }
                drop(live);
                st.remote.moved.notify_all();
                changed(st);
                return;
            }
        }
    };
    let Some(m) = message else { return };
    match m.get("t").and_then(Value::as_str) {
        Some("call") => {
            let id = m.get("id").cloned().unwrap_or(Value::Null);
            let cmd = m.get("cmd").and_then(Value::as_str).unwrap_or_default().to_string();
            // a device asking whether this host is there (`PROBE_EVERY`): answered at once, never by a command
            if cmd == "remote_ping" {
                send_hosted(st, device_id, &json!({ "t": "ok", "id": id, "v": {} }));
                return;
            }
            let args = m.get("args").cloned().unwrap_or(Value::Null);
            let caller = Caller { device_id: device_id.to_string(), name: dev.name.clone(), scope: dev.scope.clone() };
            let st2 = st.clone();
            let device = device_id.to_string();
            // a command may take a while: never on the doorbell's thread
            let _ = std::thread::Builder::new().name("hersir-remote-call".into()).spawn(move || {
                let me = crate::cloud::computer_name(&st2);
                let out = match st2.remote.handler() {
                    Some(h) => h(&st2, &caller, &cmd, &args),
                    None => Err((super::unknown_command(&me), "unknown".to_string())),
                };
                // a file, and an answer that doesn't fit in a message (which would end the session), go as a blob
                let reply = super::files::reply(&st2, &device, &id, &cmd, out);
                send_hosted(&st2, &device, &reply);
            });
        }
        Some("watch") => {
            let asked: Vec<String> = m.get("events").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default();
            if let Some(hs) = lock(&st.remote.live).host_sessions.get_mut(device_id) {
                hs.watch = asked.clone();
            }
            events::watch(st, device_id, &asked);
        }
        Some("bye") => {
            lock(&st.remote.live).host_sessions.remove(device_id);
            st.remote.moved.notify_all();
            changed(st);
        }
        _ => {}
    }
}

/// A message to a device in its session; a session that can't seal it ends.
pub(crate) fn send_hosted(st: &AppState, device_id: &str, message: &Value) -> bool {
    let me = st.db.device_id().to_string();
    let mut live = lock(&st.remote.live);
    let Some(hs) = live.host_sessions.get_mut(device_id) else { return false };
    match hs.session.seal(message) {
        Ok(frames) => {
            doorbell::send(&mut live, &doorbell::channel(&me, device_id), frames);
            true
        }
        Err(e) => {
            eprintln!("hersir: a device's session ended: {e}");
            live.host_sessions.remove(device_id);
            false
        }
    }
}

/// The key of a blob this host seals or opens in a device's session (GA-374), with the salt its sender picked: refused
/// for a blob id the session had before (GA-380). None when no session runs.
pub(crate) fn hosted_blob_key(st: &AppState, device_id: &str, blob_id: &str, salt: &[u8; BLOB_SALT]) -> Option<BlobKey> {
    lock(&st.remote.live).host_sessions.get_mut(&device_id.to_ascii_lowercase()).map(|h| h.session.take_blob_key(blob_id, salt))
}

/// A blob's key, or why it was refused (`Session::take_blob_key`).
pub(crate) type BlobKey = Result<zeroize::Zeroizing<[u8; 32]>, CloudError>;

/// Ends a device's session on this host, with `bye` and `why` ("removed", "remote_off", "quit") when it says one.
pub(crate) fn end_hosted(st: &AppState, device_id: &str, why: Option<&str>) {
    if let Some(why) = why {
        send_hosted(st, device_id, &json!({ "t": "bye", "why": why }));
    }
    lock(&st.remote.live).host_sessions.remove(device_id);
    st.remote.moved.notify_all();
}

/// HT-176: a host left the account (`account::gone`): this computer's session with it ends, and its calls on their way
/// fail with `why`.
pub(crate) fn forget_host(st: &AppState, host_id: &str, why: &str) {
    {
        let mut live = lock(&st.remote.live);
        if let Some(ds) = live.device_sessions.get_mut(host_id) {
            ds.end(why);
        }
        live.marks.remove(host_id);
    }
    st.remote.moved.notify_all();
}

/// Ends every device's session on this host (*Disconnect*, the switch off, quitting).
pub(crate) fn end_all_hosted(st: &AppState, why: &str) {
    let ids: Vec<String> = lock(&st.remote.live).host_sessions.keys().cloned().collect();
    for id in ids {
        end_hosted(st, &id, Some(why));
    }
}

// ---- this computer as a device ----

/// This computer quits: each host it has a session with hears `{ "t": "bye" }`, and ends it at once instead of waiting
/// `AWAY_GRACE` for this device to come back. Whether one went out (the doorbell sends it on its next round).
pub(crate) fn bye_to_hosts(st: &AppState) -> bool {
    let me = st.db.device_id().to_string();
    let mut live = lock(&st.remote.live);
    let mut byes = vec![];
    for (host, ds) in live.device_sessions.iter_mut() {
        if let Some(Ok(frames)) = ds.session.as_mut().map(|s| s.seal(&json!({ "t": "bye" }))) {
            byes.push((host.clone(), frames));
        }
    }
    let sent = !byes.is_empty();
    for (host, frames) in byes {
        doorbell::send(&mut live, &doorbell::channel(&host, &me), frames);
    }
    sent
}

/// Starts a session with a host, unless one runs or waits, or the host can't take one now. Only `force` (a call, *Check
/// again*) starts one during the pause after a failure or a `bye`.
pub(crate) fn connect(st: &AppState, host_id: &str, force: bool) {
    let Some(h) = account::host(st, host_id) else { return };
    let Some(hbox) = key32(&h.box_pub) else { return };
    {
        let live = lock(&st.remote.live);
        let usable = live.online.get(host_id).is_some_and(|m| m.remote_on);
        let marked = live.marks.get(host_id).is_some_and(|(w, _)| matches!(w.as_str(), "removed" | "old_version" | "remote_off"));
        let busy = live.device_sessions.get(host_id).is_some_and(|d| d.session.is_some() || d.pending.is_some()
            || (!force && d.retry_at.is_some_and(|r| r > Instant::now())));
        if !usable || marked || busy {
            return;
        }
    }
    let Some(secret) = box_secret(st) else { return };
    let me = st.db.device_id().to_string();
    let scope_seen = lock(&st.remote.live).device_sessions.get(host_id).and_then(|d| d.scope.clone()).unwrap_or_else(|| "full".into());
    let payload = json!({ "v": gizai_cloud_client::noise::VERSION, "app": app_string(st), "scope_seen": scope_seen });
    let (hs, first) = match DeviceHandshake::start(&secret, &hbox, host_id, &me, &payload) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("hersir: a session with {} couldn't start: {e}", h.name);
            return;
        }
    };
    let channel = doorbell::channel(host_id, &me);
    let mut live = lock(&st.remote.live);
    let ds = live.device_sessions.entry(host_id.to_string()).or_default();
    ds.pending = Some((hs, Instant::now()));
    ds.retry_at = None;
    live.outbox.push(Out::Subscribe(channel.clone()));
    doorbell::send(&mut live, &channel, vec![first]);
}

/// A host joined presence after it had left it (it quit and started again, or signed out and in again): the pause after
/// its `bye` (`quit`: 60 seconds) or a failure is over, so `presence_moved` starts a session with it at once. A host that
/// is still there keeps its pause (*Disconnect*).
pub(crate) fn came_back(live: &mut super::Live, host_id: &str) {
    if let Some(ds) = live.device_sessions.get_mut(host_id) {
        ds.retry_at = None;
    }
}

/// Presence moved, the account's devices changed or a mark went: every host that is online with its switch on gets a
/// session.
pub(crate) fn presence_moved(st: &AppState) {
    let hosts = account::hosts(st);
    {
        let mut live = lock(&st.remote.live);
        for h in &hosts {
            // a host that came back, or turned its switch on, can be tried again
            let back = live.online.get(&h.host_id).is_some_and(|m| m.remote_on);
            if back && live.marks.get(&h.host_id).is_some_and(|(w, _)| matches!(w.as_str(), "offline" | "remote_off")) {
                live.marks.remove(&h.host_id);
                // no pause after its bye either: it is back
                if let Some(ds) = live.device_sessions.get_mut(&h.host_id) {
                    ds.retry_at = None;
                }
            }
        }
    }
    for h in &hosts {
        connect(st, &h.host_id, false);
    }
    st.remote.moved.notify_all();
    hosts_changed(st);
    changed(st);
}

/// Another computer left presence. This computer as its device: the session with it ends, and the calls on their way
/// fail. As its host: the device's session stays for `AWAY_GRACE` (a device that changes its own switch leaves and joins
/// again, and goes on with its session); `tick` ends it, with `bye`, when the device isn't back by then.
pub(crate) fn went_away(st: &AppState, id: &str) {
    let name = host_name(st, id);
    {
        let mut live = lock(&st.remote.live);
        if let Some(ds) = live.device_sessions.get_mut(id) {
            ds.end(&super::went_offline(&name));
        }
    }
    st.remote.moved.notify_all();
    changed(st);
    hosts_changed(st);
}

/// A frame from a host on `private-remote.<host>.<this computer>`.
pub(crate) fn device_frame(st: &AppState, host_id: &str, frame: &Frame) {
    let name = host_name(st, host_id);
    let me = st.db.device_id().to_string();
    let mut moved = false;
    // the host's events in this frame (GA-373), for the window once the session is let go
    let mut heard: Vec<(String, Value)> = vec![];
    // a new session: the host's directory is read again (GA-374)
    let mut started = false;
    {
        let mut live = lock(&st.remote.live);
        let Some(ds) = live.device_sessions.get_mut(host_id) else { return };
        if let Some((hs, at)) = ds.pending.take() {
            if frame.s != hs.session_id() {
                ds.pending = Some((hs, at));
                return;
            }
            match hs.finish(frame) {
                Ok((session, payload)) => {
                    let v = payload.get("v").and_then(Value::as_u64);
                    let host_app = payload.get("app").and_then(Value::as_str).unwrap_or_default();
                    let min_device = payload.get("min_device").and_then(Value::as_str).unwrap_or(MIN_VERSION);
                    let old_host = v != Some(gizai_cloud_client::noise::VERSION) || version(app_version(host_app)) < version(MIN_VERSION);
                    let old_me = version(&this_version(st)) < version(min_device);
                    if old_host || old_me {
                        ds.end(&super::old_version(&name));
                        live.marks.insert(host_id.to_string(), ("old_version".into(), now()));
                    } else {
                        ds.scope = payload.get("scope").and_then(Value::as_str).map(String::from);
                        ds.session = Some(session);
                        ds.last_in = Some(Instant::now());
                        ds.probe = None;
                        ds.failures = 0;
                        ds.watching = false;
                        live.marks.remove(host_id);
                        started = true;
                    }
                }
                Err(e) => {
                    eprintln!("hersir: the session with {name} didn't start: {e}");
                    ds.failures += 1;
                    ds.retry_at = Some(Instant::now() + backoff(ds.failures));
                }
            }
            moved = true;
        } else if let Some(session) = ds.session.as_mut() {
            ds.last_in = Some(Instant::now());
            match session.receive(frame) {
                Ok(None) => {}
                Ok(Some(m)) => match m.get("t").and_then(Value::as_str) {
                    Some("ok") | Some("err") if ds.probe.is_some_and(|(p, _)| Some(p) == m.get("id").and_then(Value::as_u64)) => {
                        ds.probe = None;
                    }
                    Some("ok") | Some("err") => {
                        let id = m.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX);
                        if let Some(at) = ds.waiting.iter().position(|w| *w == id) {
                            ds.waiting.remove(at);
                            let answer = if m.get("t").and_then(Value::as_str) == Some("ok") {
                                Ok(Answer::Value(m.get("v").cloned().unwrap_or(Value::Null)))
                            } else {
                                Err(m.get("message").and_then(Value::as_str).unwrap_or("The other computer refused it.").to_string())
                            };
                            ds.answers.insert(id, answer);
                            moved = true;
                        }
                    }
                    Some("bye") => {
                        let why = m.get("why").and_then(Value::as_str).unwrap_or("quit").to_string();
                        let sentence = match why.as_str() {
                            "removed" => super::removed(&name),
                            "remote_off" => super::remote_off(&name),
                            _ => super::went_offline(&name),
                        };
                        ds.end(&sentence);
                        // Disconnect or a quit: not straight back
                        ds.retry_at = Some(Instant::now() + Duration::from_secs(60));
                        if why == "removed" || why == "remote_off" {
                            live.marks.insert(host_id.to_string(), (why, now()));
                        }
                        moved = true;
                    }
                    Some("event") => {
                        if let Some(event) = m.get("name").and_then(Value::as_str) {
                            heard.push((event.to_string(), m.get("payload").cloned().unwrap_or(Value::Null)));
                        }
                    }
                    // a file or a large answer (GA-374), with the key of this session, which may end before it is fetched:
                    // made with the salt the host picked, and refused for a blob id this session had before (GA-380)
                    Some("blob") => {
                        let id = m.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX);
                        if let Some(at) = ds.waiting.iter().position(|w| *w == id) {
                            ds.waiting.remove(at);
                            let answer = match super::files::BlobAnswer::of(&m, |blob_id, salt| session.take_blob_key(blob_id, salt)) {
                                Some(Ok(b)) => Ok(Answer::Blob(b)),
                                Some(Err(e)) => Err(e.to_string()),
                                None => Err(format!("{name}'s answer was a file this Hersir can't read.")),
                            };
                            ds.answers.insert(id, answer);
                            moved = true;
                        }
                    }
                    _ => {}
                },
                Err(e) => {
                    eprintln!("hersir: the session with {name} ended: {e}");
                    ds.end(&e.to_string());
                    ds.failures += 1;
                    ds.retry_at = Some(Instant::now() + backoff(ds.failures));
                    moved = true;
                }
            }
        }
        // a new session watches the host's events while the window shows it
        if started {
            events::rewatch(&mut live, &me);
        }
    }
    events::heard(st, host_id, heard);
    if started {
        super::directory::refresh(st, host_id);
    }
    if moved {
        st.remote.moved.notify_all();
        hosts_changed(st);
    }
}

/// How long to wait before the next try after `failures` failures in a row: 5 seconds, doubling, at most 5 minutes.
fn backoff(failures: u32) -> Duration {
    Duration::from_secs(5u64.saturating_mul(1 << failures.min(6).saturating_sub(1)).min(300))
}

/// Joining a session's channel was refused: the host's switch is off, it or this device left the account, or there is no
/// plan.
pub(crate) fn refused(st: &AppState, channel: &str, e: &CloudError) {
    let me = st.db.device_id().to_string();
    let Some((host, device)) = channel.strip_prefix("private-remote.").and_then(|r| r.split_once('.')) else { return };
    if device != me {
        eprintln!("hersir: Reverb refused a device's channel: {e}");
        return;
    }
    let message = e.to_string();
    let why = match e {
        CloudError::NotYours(m) if m.contains("turned off") => "remote_off",
        // HT-176: the host or this device is no longer the account's (Hersir Cloud's own words, or an older one's)
        CloudError::NotYours(m) if m.contains("not paired") || m.contains("removed") || m.contains("not on this account") => "removed",
        CloudError::PlanRequired(_) => "offline",
        _ => "offline",
    };
    {
        let mut live = lock(&st.remote.live);
        live.marks.insert(host.to_string(), (why.to_string(), now()));
        if let Some(ds) = live.device_sessions.get_mut(host) {
            ds.end(&message);
            ds.failures += 1;
            ds.retry_at = Some(Instant::now() + backoff(ds.failures));
        }
    }
    st.remote.moved.notify_all();
    hosts_changed(st);
}

/// Every second: a handshake's 10 seconds, a session's 12 hours, hosts whose pause is over, and devices that left
/// presence `AWAY_GRACE` ago.
pub(crate) fn tick(st: &AppState) {
    let mut moved = false;
    let mut retry = false;
    let me = st.db.device_id().to_string();
    let left: Vec<String> = {
        let mut live = lock(&st.remote.live);
        let mut timed_out = vec![];
        let mut gone = vec![];
        let mut probes = vec![];
        for (host, ds) in live.device_sessions.iter_mut() {
            // a quiet session asks whether the host is there; one that doesn't answer has gone
            if ds.probe.is_some_and(|(_, at)| at.elapsed() > PROBE_LIMIT) {
                ds.probe = None;
                gone.push(host.clone());
            } else if ds.probe.is_none()
                && ds.last_in.is_some_and(|t| t.elapsed() > PROBE_EVERY)
                && let Some(session) = ds.session.as_mut()
            {
                ds.next_id += 1;
                let id = ds.next_id;
                if let Ok(frames) = session.seal(&json!({ "t": "call", "id": id, "cmd": "remote_ping", "args": {} })) {
                    ds.probe = Some((id, Instant::now()));
                    probes.push((host.clone(), frames));
                }
            }
            if ds.pending.as_ref().is_some_and(|(_, at)| at.elapsed() > HANDSHAKE_LIMIT) {
                ds.pending = None;
                ds.failures += 1;
                ds.retry_at = Some(Instant::now() + backoff(ds.failures));
                timed_out.push(host.clone());
                moved = true;
            }
            if ds.session.as_ref().is_some_and(Session::expired) {
                ds.end("The session ended after 12 hours.");
                moved = true;
                retry = true;
            }
            if ds.session.is_none() && ds.pending.is_none() && ds.retry_at.is_some_and(|r| r <= Instant::now()) {
                ds.retry_at = None;
                retry = true;
            }
        }
        for host in timed_out {
            live.marks.insert(host, ("offline".into(), now()));
        }
        for (host, frames) in probes {
            doorbell::send(&mut live, &doorbell::channel(&host, &me), frames);
        }
        for host in gone {
            let name = account::host(st, &host).map(|h| h.name).unwrap_or_else(|| "the other computer".into());
            if let Some(ds) = live.device_sessions.get_mut(&host) {
                ds.end(&super::went_offline(&name));
            }
            live.marks.insert(host.clone(), ("offline".into(), now()));
            live.offline_since.entry(host).or_insert_with(now);
            moved = true;
        }
        let before = live.host_sessions.len();
        live.host_sessions.retain(|_, s| !s.session.expired());
        moved |= live.host_sessions.len() != before;
        // devices that left presence and aren't back
        let (at, grace) = (now(), AWAY_GRACE.as_millis() as i64);
        live.host_sessions.keys().filter(|id| live.away_since(id).is_some_and(|t| at - t >= grace)).cloned().collect()
    };
    for id in &left {
        // with a `bye`, should the device be there after all: it starts a new session when it needs one
        let name = account::device(st, id).map(|d| d.name).unwrap_or_else(|| "A device".into());
        eprintln!("hersir: {name}'s session ended: it left {} seconds ago and isn't back", AWAY_GRACE.as_secs());
        end_hosted(st, id, Some("quit"));
        moved = true;
    }
    if moved {
        st.remote.moved.notify_all();
        hosts_changed(st);
        changed(st);
    }
    if retry {
        let hosts = account::hosts(st);
        for h in hosts {
            connect(st, &h.host_id, false);
        }
    }
}

/// A command on a host (GA-373's forwarding): its answer, or the host's refusal. Refused at once, with nothing queued,
/// when the host is offline ("PC is offline."), removed this device, has its switch off or runs an older Hersir; a host
/// that is online gets up to 10 seconds to start a session first. An answer the host sent as a blob (over 1 MiB, GA-374)
/// is downloaded and read; a file (`open_file`, `screenshot_bytes`) needs `call_answer`.
pub fn call(st: &AppState, host_id: &str, cmd: &str, args: &Value, limit: Duration) -> Result<Value, String> {
    call_measured(st, host_id, cmd, args, limit, false).0
}

/// How a call went (GA-421, the forwarded calls in the log at debug level): the size of its answer, whether it came as a
/// blob, and how long it took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measure {
    /// The answer's size in bytes: its JSON, or the blob's; 0 for a refusal, and for an answer in the session when the
    /// call wasn't asked to count it.
    pub bytes: u64,
    /// The host sent it as a blob (over 1 MiB, `fits`): an upload and a download over HTTP besides the relay.
    pub blob: bool,
    /// From sending the call to its answer in the session (a blob's id and key).
    pub answered: Duration,
    /// From sending the call to its answer read, a blob's download included.
    pub total: Duration,
}

/// `call`, and how it went (`Measure`); `count`: measure the size of an answer that came in the session too (its JSON
/// written once more, only to count it).
pub fn call_measured(st: &AppState, host_id: &str, cmd: &str, args: &Value, limit: Duration, count: bool) -> (Result<Value, String>, Measure) {
    let started = Instant::now();
    let answer = call_answer(st, host_id, cmd, args, limit);
    let mut m = Measure { answered: started.elapsed(), ..Measure::default() };
    let out = match answer {
        Err(e) => Err(e),
        Ok(Answer::Value(v)) => {
            if count {
                m.bytes = json_len(&v).unwrap_or_default() as u64;
            }
            Ok(v)
        }
        Ok(Answer::Blob(b)) if b.is_json() => {
            m.blob = true;
            m.bytes = b.bytes;
            super::files::fetch(st, &b, gizai_cloud_client::blob::MAX_ANSWER).and_then(|bytes| {
                serde_json::from_slice(&bytes).map_err(|_| "The other computer's answer wasn't one Hersir can read.".to_string())
            })
        }
        Ok(Answer::Blob(b)) => {
            m.blob = true;
            m.bytes = b.bytes;
            Err(format!("{cmd}'s answer is a file, which Hersir doesn't expect here."))
        }
    };
    m.total = started.elapsed();
    (out, m)
}

/// A session with the host, started if need be: refused at once, with nothing queued, when the host is offline, removed
/// this device, has its switch off or runs an older Hersir; a host that is online gets up to 10 seconds to start one.
pub(crate) fn session_up(st: &AppState, host_id: &str) -> Result<(), String> {
    let host_id = host_id.trim().to_ascii_lowercase();
    let Some(h) = account::host_now(st, &host_id) else { return Err(account::NOT_ACCOUNTS.into()) };
    {
        let live = lock(&st.remote.live);
        let (state, message) = super::host_state(&live, &host_id, &h.name);
        if matches!(state, "offline" | "removed" | "remote_off" | "old_version") {
            return Err(message.unwrap_or_else(|| super::offline(&h.name)));
        }
    }
    connect(st, &host_id, true);
    super::wait_until(st, HANDSHAKE_LIMIT, |live| {
        live.device_sessions.get(&host_id).is_none_or(|d| d.is_up() || d.pending.is_none())
    });
    let live = lock(&st.remote.live);
    if live.device_sessions.get(&host_id).is_some_and(DeviceSession::is_up) {
        return Ok(());
    }
    let (state, message) = super::host_state(&live, &host_id, &h.name);
    Err(match state {
        "removed" | "remote_off" | "old_version" => message.unwrap_or_else(|| super::offline(&h.name)),
        _ => super::offline(&h.name),
    })
}

/// The id of this device's session with a host, while one runs (GA-374: a blob's key is its session's).
pub(crate) fn device_session_id(st: &AppState, host_id: &str) -> Option<String> {
    lock(&st.remote.live).device_sessions.get(&host_id.to_ascii_lowercase()).and_then(|d| d.session.as_ref()).map(|s| s.id().to_string())
}

/// The key of a blob this device seals in its session with a host (GA-374), with the salt it picked: refused for a blob
/// id the session had before (GA-380). None when no session runs.
pub(crate) fn device_blob_key(st: &AppState, host_id: &str, blob_id: &str, salt: &[u8; BLOB_SALT]) -> Option<BlobKey> {
    lock(&st.remote.live).device_sessions.get_mut(&host_id.to_ascii_lowercase()).and_then(|d| d.session.as_mut())
        .map(|s| s.take_blob_key(blob_id, salt))
}

/// `call`, with a blob answer as it came (a file of the host's, or an answer over 1 MiB): the caller fetches it.
pub fn call_answer(st: &AppState, host_id: &str, cmd: &str, args: &Value, limit: Duration) -> Result<Answer, String> {
    let host_id = host_id.trim().to_ascii_lowercase();
    session_up(st, &host_id)?;
    let Some(h) = account::host(st, &host_id) else { return Err(account::NOT_ACCOUNTS.into()) };
    let me = st.db.device_id().to_string();
    let id = {
        let mut live = lock(&st.remote.live);
        let (state, message) = super::host_state(&live, &host_id, &h.name);
        let Some(ds) = live.device_sessions.get_mut(&host_id).filter(|d| d.is_up()) else {
            return Err(match state {
                "removed" | "remote_off" | "old_version" => message.unwrap_or_else(|| super::offline(&h.name)),
                _ => super::offline(&h.name),
            });
        };
        ds.next_id += 1;
        let id = ds.next_id;
        let frames = match ds.session.as_mut().map(|s| s.seal(&json!({ "t": "call", "id": id, "cmd": cmd, "args": args }))) {
            Some(Ok(f)) => f,
            Some(Err(e)) => {
                ds.end(&e.to_string());
                return Err(e.to_string());
            }
            None => return Err(super::offline(&h.name)),
        };
        ds.waiting.push(id);
        doorbell::send(&mut live, &doorbell::channel(&host_id, &me), frames);
        id
    };
    let answered = super::wait_until(st, limit, |live| live.device_sessions.get(&host_id).is_none_or(|d| d.answers.contains_key(&id)));
    let mut live = lock(&st.remote.live);
    let Some(ds) = live.device_sessions.get_mut(&host_id) else { return Err(super::went_offline(&h.name)) };
    ds.waiting.retain(|w| *w != id);
    match ds.answers.remove(&id) {
        Some(a) => a,
        None if answered => Err(super::went_offline(&h.name)),
        None => Err(format!("{} didn't answer in time. Check on {} whether it was done.", h.name, h.name)),
    }
}

/// *Check again* (`host_check_again`): asks Hersir Cloud whether the host is online (`GET /devices`), forgets why it
/// couldn't be used, keeps the account's devices from that list (`account::refresh_with`, so the computers take their
/// names from it at once, GA-386), and starts a session; the host as it is after at most 10 seconds.
pub fn check_again(st: &AppState, host_id: &str) -> Result<super::Host, String> {
    let host_id = host_id.trim().to_ascii_lowercase();
    if account::host_now(st, &host_id).is_none() {
        return Err(account::NOT_ACCOUNTS.into());
    }
    let mut listed = None;
    if let Ok(s) = crate::cloud::signed(st) {
        match s.api.devices() {
            Ok(devices) => {
                let mut live = lock(&st.remote.live);
                match devices.iter().find(|d| d.id.eq_ignore_ascii_case(&host_id)) {
                    Some(d) if d.online => {
                        live.offline_since.remove(&host_id);
                        let m = live.online.entry(host_id.clone()).or_default();
                        m.name = d.name.clone();
                        m.kind = d.kind.clone();
                        m.remote_on = d.remote_on;
                    }
                    _ => {
                        if live.online.remove(&host_id).is_some() {
                            live.offline_since.insert(host_id.clone(), now());
                        }
                    }
                }
                drop(live);
                listed = Some(devices);
            }
            Err(e @ (CloudError::SignedOut(_) | CloudError::Removed(_))) => return Err(crate::cloud::refused(st, e)),
            Err(_) => {}
        }
    }
    {
        let mut live = lock(&st.remote.live);
        if live.marks.get(&host_id).is_some_and(|(w, _)| w != "removed") {
            live.marks.remove(&host_id);
        }
        if let Some(ds) = live.device_sessions.get_mut(&host_id) {
            ds.retry_at = None;
        }
    }
    match listed {
        Some(all) => account::refresh_with(st, &all),
        None => {
            account::refresh(st);
        }
    }
    connect(st, &host_id, true);
    super::wait_until(st, HANDSHAKE_LIMIT, |live| live.device_sessions.get(&host_id).is_none_or(|d| d.pending.is_none()));
    hosts_changed(st);
    super::host_list(st).into_iter().find(|h| h.id == host_id).ok_or_else(|| account::NOT_ACCOUNTS.into())
}

/// Tests: every session of this computer as if it started `by` earlier (a session's 12 hours).
#[doc(hidden)]
pub fn age_sessions(st: &AppState, by: Duration) {
    let mut live = lock(&st.remote.live);
    for h in live.host_sessions.values_mut() {
        h.session.age_by(by);
    }
    for d in live.device_sessions.values_mut() {
        if let Some(s) = d.session.as_mut() {
            s.age_by(by);
        }
    }
}
