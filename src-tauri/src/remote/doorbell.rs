//! The doorbell (GA-325; PROTOCOL.md, *Reverb*): one connection to Hersir Cloud's Reverb while this computer is signed in,
//! on its own thread. It joins `private-account.<user>` (the server's events) and `presence-account.<user>` (which
//! devices are online), and each session's `private-remote.<host>.<device>`; it sends what the sessions and pairing put in
//! the outbox, and hands what comes in to them. A connection that drops is made again, with a growing pause (2 s up to a
//! minute); meanwhile every other device counts as offline. The server's events are hints that a connection that was
//! away misses: once the account's channel is joined again, the host's waiting pairing is asked about at once (GA-383).
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::pusher::{self, Event, Socket};
use serde_json::Value;

use super::{Member, changed, hosts_changed, is_on, lock, noise, now, pairing};
use crate::AppState;

/// What the doorbell sends next.
#[derive(Debug, Clone)]
pub(crate) enum Out {
    /// Join a session's channel (`/broadcasting/auth` first).
    Subscribe(String),
    Unsubscribe(String),
    /// A `client-m` frame on a session's channel, once that channel is joined.
    Frame { channel: String, frame: Value },
    /// Leave and join the presence channel again: this computer's switch changed, and its member data with it.
    Presence,
    /// HT-136: join (true) or leave a workspace's channel, `private-workspace.<ws>`: it opened or closed here.
    Workspace(String, bool),
}

/// The running doorbell.
pub struct Door {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Closed when the thread ends.
    done: std::sync::mpsc::Receiver<()>,
}

/// How often the sessions look at their clocks (a handshake's 10 seconds, a session's 12 hours, a pairing's 5 minutes).
const TICK: Duration = Duration::from_secs(1);
/// How often the pairs are read again, besides `device.removed`.
const RECONCILE_EVERY: Duration = Duration::from_secs(5 * 60);

/// Starts the doorbell, unless it runs.
pub fn start(st: &AppState) {
    let mut door = lock(&st.remote.door);
    if door.as_ref().is_some_and(|d| d.thread.as_ref().is_some_and(|t| !t.is_finished())) {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (st2, stop2) = (st.clone(), stop.clone());
    let (ended, done) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::Builder::new().name("hersir-remote-doorbell".into()).spawn(move || {
        run(&st2, &stop2);
        drop(ended);
    }).ok();
    *door = Some(Door { stop, thread, done });
}

/// Stops it, and waits for its thread at most 3 seconds (a connection on its way to Reverb may take longer: it is left
/// to end by itself).
pub fn stop(st: &AppState) {
    let door = lock(&st.remote.door).take();
    if let Some(mut d) = door {
        d.stop.store(true, Ordering::SeqCst);
        st.remote.moved.notify_all();
        let ended = matches!(d.done.recv_timeout(Duration::from_secs(3)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
        if ended && let Some(t) = d.thread.take() {
            let _ = t.join();
        }
    }
}

/// The switch changed: the sessions' channels are joined or left, and presence says so to the other devices (this
/// computer leaves it and joins again with its new `remote_on`; its hosts keep its sessions meanwhile,
/// `noise::AWAY_GRACE`).
pub(crate) fn switched(st: &AppState) {
    let me = st.db.device_id().to_string();
    let on = is_on(st);
    let mut live = lock(&st.remote.live);
    for d in pairing::devices(st).into_iter().filter(|d| d.removed_at.is_none()) {
        let channel = channel(&me, &d.device_id);
        live.outbox.push(if on { Out::Subscribe(channel) } else { Out::Unsubscribe(channel) });
    }
    live.outbox.push(Out::Presence);
}

/// Frames to send on a channel, in order.
pub(crate) fn send(live: &mut super::Live, channel: &str, frames: Vec<gizai_cloud_client::noise::Frame>) {
    for f in frames {
        if let Ok(v) = serde_json::to_value(&f) {
            live.outbox.push(Out::Frame { channel: channel.to_string(), frame: v });
        }
    }
}

/// HT-136: a workspace opened (`join`) or closed here: the doorbell joins or leaves its channel on its next round.
pub(crate) fn workspace(st: &AppState, workspace_id: &str, join: bool) {
    lock(&st.remote.live).outbox.push(Out::Workspace(workspace_channel(workspace_id), join));
    st.remote.moved.notify_all();
}

/// HT-136: a workspace's channel: `private-workspace.<ws>`, where Hersir Cloud rings `ws.changed` and `members.changed`
/// (HT-140: and `claim.changed`).
pub fn workspace_channel(workspace_id: &str) -> String {
    format!("private-workspace.{workspace_id}")
}

/// A session's channel: `private-remote.<host id>.<device id>`.
pub fn channel(host: &str, device: &str) -> String {
    format!("private-remote.{}.{}", host.to_ascii_lowercase(), device.to_ascii_lowercase())
}

fn sleep(stop: &AtomicBool, d: Duration) {
    let until = Instant::now() + d;
    while !stop.load(Ordering::SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn run(st: &AppState, stop: &AtomicBool) {
    let mut pause = Duration::from_secs(2);
    let mut told = false;
    while !stop.load(Ordering::SeqCst) {
        // signed out: nothing to connect to yet
        let Ok(signed) = crate::cloud::signed(st) else {
            sleep(stop, Duration::from_secs(3));
            continue;
        };
        // GA-386: once a start, before Reverb (which may not be reachable): Hersir Cloud hears this computer's name and
        // version when either changed since it last took them (after an update, say)
        if !told {
            told = true;
            crate::cloud::tell_at_start(st);
        }
        let relay = st.remote.relay(st);
        let socket = pusher::socket_url(&relay.url, &relay.key).and_then(|url| pusher::connect(&url));
        let mut sock = match socket {
            Ok(s) => s,
            Err(e) => {
                let first = !lock(&st.remote.live).unreachable;
                lock(&st.remote.live).unreachable = true;
                if first {
                    eprintln!("hersir: Hersir Cloud's Reverb can't be reached: {e}");
                    changed(st);
                }
                sleep(stop, pause);
                pause = (pause * 2).min(Duration::from_secs(60));
                continue;
            }
        };
        {
            let mut live = lock(&st.remote.live);
            live.connected = true;
            live.unreachable = false;
        }
        changed(st);
        let began = Instant::now();
        if let Err(e) = connected(st, &signed.account, &mut sock, stop) {
            eprintln!("hersir: Hersir Cloud's Reverb: {e}");
        }
        if began.elapsed() > Duration::from_secs(60) {
            pause = Duration::from_secs(2);
        }
        dropped(st);
        if !stop.load(Ordering::SeqCst) {
            sleep(stop, pause);
            pause = (pause * 2).min(Duration::from_secs(60));
        }
    }
}

/// The connection ended: every other device counts as offline, and every session ends.
fn dropped(st: &AppState) {
    let at = now();
    {
        let mut live = lock(&st.remote.live);
        live.connected = false;
        let gone: Vec<String> = live.online.drain().map(|(id, _)| id).collect();
        for id in gone {
            live.offline_since.entry(id).or_insert(at);
        }
        live.host_sessions.clear();
        live.device_sessions.clear();
        live.outbox.retain(|o| !matches!(o, Out::Frame { .. } | Out::Subscribe(_) | Out::Unsubscribe(_) | Out::Presence | Out::Workspace(..)));
    }
    st.remote.moved.notify_all();
    changed(st);
    hosts_changed(st);
}

/// Signs a channel for this connection and joins it.
fn join(st: &AppState, sock: &mut Socket, channel: &str) -> Result<(), CloudError> {
    let signed = crate::cloud::signed(st).map_err(CloudError::Local)?;
    let auth = signed.api.channel_auth(sock.socket_id(), channel)?;
    sock.subscribe(channel, Some(&auth))
}

/// One connection, until it drops or the doorbell stops.
fn connected(st: &AppState, account: &str, sock: &mut Socket, stop: &AtomicBool) -> Result<(), String> {
    let me = st.db.device_id().to_string();
    // signing in sets the switch off on Hersir Cloud: it hears this computer's again
    if is_on(st)
        && let Ok(s) = crate::cloud::signed(st)
        && let Err(e) = s.api.update_device(&gizai_cloud_client::api::DeviceChanges { remote_on: Some(true), ..Default::default() })
    {
        eprintln!("hersir: telling Hersir Cloud that Use from other devices is on failed: {e}");
    }
    let presence = format!("presence-account.{account}");
    join(st, sock, &format!("private-account.{account}")).map_err(|e| e.to_string())?;
    // a host's sessions' channels before presence, so a device that sees it come finds it listening
    if is_on(st) {
        for d in pairing::devices(st).into_iter().filter(|d| d.removed_at.is_none()) {
            remote_join(st, sock, &channel(&me, &d.device_id));
        }
    }
    join(st, sock, &presence).map_err(|e| e.to_string())?;
    // HT-136: the channels of the workspaces open here (a refusal: removed from it meanwhile, which the sender finds)
    for w in gizai_core::cloud_share::open_workspaces(&st.db).unwrap_or_default() {
        if let Err(e) = join(st, sock, &workspace_channel(&w.id)) {
            eprintln!("hersir: joining a workspace's channel failed: {e}");
        }
    }
    reconcile(st);
    let mut joined: HashSet<String> = HashSet::new();
    let mut held: Vec<(String, Value)> = Vec::new();
    let mut ticked = Instant::now();
    let mut reconciled = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        if let Some(e) = sock.poll().map_err(|e| e.to_string())? {
            event(st, &me, account, sock, e, &mut joined);
        }
        // this computer's events for its devices that are due (GA-373), before the outbox goes
        super::events::flush(st);
        let out = std::mem::take(&mut lock(&st.remote.live).outbox);
        for o in out {
            match o {
                Out::Subscribe(ch) => {
                    // joined again each time: Reverb may have dropped it (a pair removed and made again), and the rules
                    // are checked at every subscription
                    if joined.remove(&ch) {
                        sock.unsubscribe(&ch).map_err(|e| e.to_string())?;
                    }
                    remote_join(st, sock, &ch);
                }
                Out::Unsubscribe(ch) => {
                    // what waits for this channel goes first (a session's bye), then it is left
                    flush(sock, &joined, &mut held)?;
                    joined.remove(&ch);
                    held.retain(|(c, _)| c != &ch);
                    sock.unsubscribe(&ch).map_err(|e| e.to_string())?;
                }
                Out::Frame { channel, frame } => held.push((channel, frame)),
                Out::Presence => {
                    sock.unsubscribe(&presence).map_err(|e| e.to_string())?;
                    join(st, sock, &presence).map_err(|e| e.to_string())?;
                }
                Out::Workspace(ch, true) => {
                    if joined.remove(&ch) {
                        sock.unsubscribe(&ch).map_err(|e| e.to_string())?;
                    }
                    if let Err(e) = join(st, sock, &ch) {
                        eprintln!("hersir: joining a workspace's channel failed: {e}");
                    }
                }
                Out::Workspace(ch, false) => {
                    joined.remove(&ch);
                    sock.unsubscribe(&ch).map_err(|e| e.to_string())?;
                }
            }
        }
        flush(sock, &joined, &mut held)?;
        if ticked.elapsed() >= TICK {
            ticked = Instant::now();
            noise::tick(st);
            pairing::tick(st);
            super::sweep_now_and_then(st);
        }
        if reconciled.elapsed() >= RECONCILE_EVERY {
            reconciled = Instant::now();
            reconcile(st);
        }
    }
    Ok(())
}

/// Joins a session's channel; a refusal tells the session why (the host's switch is off, the pair is gone, no plan).
fn remote_join(st: &AppState, sock: &mut Socket, channel: &str) {
    if let Err(e) = join(st, sock, channel) {
        noise::refused(st, channel, &e);
    }
}

/// What came in.
fn event(st: &AppState, me: &str, account: &str, sock: &mut Socket, e: Event, joined: &mut HashSet<String>) {
    let ch = e.channel.clone().unwrap_or_default();
    let id_of = |key: &str| e.data.get(key).and_then(Value::as_str).map(|s| s.to_ascii_lowercase());
    match e.event.as_str() {
        "pusher_internal:subscription_succeeded" if ch.starts_with("presence-") => {
            let hash = e.data.get("presence").and_then(|p| p.get("hash")).and_then(Value::as_object).cloned().unwrap_or_default();
            {
                let mut live = lock(&st.remote.live);
                live.online.clear();
                for (id, info) in hash {
                    let id = id.to_ascii_lowercase();
                    if id != me {
                        live.offline_since.remove(&id);
                        live.online.insert(id, member(&info));
                    }
                }
            }
            noise::presence_moved(st);
        }
        "pusher_internal:subscription_succeeded" => {
            // the account's events come again: a pairing.joined sent while this connection was away is lost, so the
            // host's waiting pairing is asked about at once (GA-383)
            if ch == format!("private-account.{account}") {
                pairing::ask_now(st);
            }
            // HT-136: a workspace's channel joined (again): its outbox goes and its feed is read at once, since a ring
            // sent while this connection was away is lost (HT-170: and so are its claims)
            if let Some(ws) = ch.strip_prefix("private-workspace.") {
                crate::workspaces::rang(st, Some(ws));
                crate::workspaces::claims_read_due(st, ws, None);
            }
            joined.insert(ch);
        }
        "pusher:subscription_error" if ch.starts_with("private-remote.") => {
            let message = e.data.get("error").and_then(Value::as_str).unwrap_or("Reverb refused the channel").to_string();
            noise::refused(st, &ch, &CloudError::NotYours(message));
        }
        "pusher_internal:member_added" => {
            if let Some(id) = id_of("user_id").filter(|id| id != me) {
                let info = e.data.get("user_info").cloned().unwrap_or(Value::Null);
                {
                    let mut live = lock(&st.remote.live);
                    live.offline_since.remove(&id);
                    live.online.insert(id, member(&info));
                }
                noise::presence_moved(st);
            }
        }
        "pusher_internal:member_removed" | "device.offline" => {
            if let Some(id) = id_of(if e.event == "device.offline" { "id" } else { "user_id" }).filter(|id| id != me) {
                let was = {
                    let mut live = lock(&st.remote.live);
                    let was = live.online.remove(&id).is_some();
                    if was {
                        live.offline_since.insert(id.clone(), now());
                    }
                    was
                };
                if was {
                    noise::went_away(st, &id);
                }
            }
        }
        "device.removed" => reconcile(st),
        "pairing.joined" => {
            if let Some(id) = id_of("pairing_id") {
                pairing::joined(st, &id);
            }
        }
        "pairing.confirmed" => {
            if let Some(id) = id_of("pairing_id") {
                pairing::confirmed(st, &id);
            }
        }
        // HT-148: a signed-in phone asks this computer to add it
        "pairing.requested" => {
            if let Some(id) = id_of("id") {
                pairing::requested(st, &id);
            }
        }
        // HT-136: Teams' events (research 5.3)
        "ws.changed" => {
            if let Some(ws) = ch.strip_prefix("private-workspace.") {
                crate::workspaces::rang(st, Some(ws));
            }
        }
        // HT-140: a card's claim changed (taken, released, lapsed): one this computer holds is checked at once; HT-170: the
        // workspace's claims are read again, so another computer's Take shows here
        "claim.changed" => {
            if let Some(ws) = ch.strip_prefix("private-workspace.")
                && let Some(task) = e.data.get("task_id").and_then(Value::as_str)
            {
                crate::claims::claim_changed(st, ws, task);
            }
        }
        // HT-139: a workspace's members changed: they are read again (members as actors)
        "members.changed" => {
            if let Some(ws) = ch.strip_prefix("private-workspace.") {
                crate::workspaces::members_due(st, ws);
            }
            crate::workspaces::workspaces_changed(st);
        }
        "workspaces.changed" => crate::workspaces::workspaces_changed(st),
        "member.removed" => {
            if let Some(ws) = e.data.get("workspace_id").and_then(Value::as_str) {
                crate::workspaces::removed(st, ws);
            }
        }
        "entitlement.changed" => {
            crate::cloud::refresh_plan_now(st);
            changed(st);
        }
        "client-m" => {
            let Some((host, device)) = ch.strip_prefix("private-remote.").and_then(|r| r.split_once('.')) else { return };
            let Ok(frame) = serde_json::from_value::<gizai_cloud_client::noise::Frame>(e.data.clone()) else { return };
            if host == me {
                noise::host_frame(st, device, &frame);
            } else if device == me {
                noise::device_frame(st, host, &frame);
            }
        }
        "pusher:error" => eprintln!("hersir: Hersir Cloud's Reverb said: {}", e.data),
        _ => {}
    }
    let _ = (account, sock);
}

fn member(info: &Value) -> Member {
    Member {
        name: info.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        kind: info.get("kind").and_then(Value::as_str).unwrap_or("desktop").to_string(),
        remote_on: info.get("remote_on").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// Reads the pairs again (`GET /pairs`): a device whose pair with this host is gone is removed here, its session ended;
/// a host whose pair with this device is gone says "This device was removed from PC." First Hersir Cloud hears about the
/// devices removed here while it couldn't be reached (`pairing::tell_unpaired`, GA-380). Then the account's devices
/// (`GET /devices`, GA-386): the paired computers take their names from it (`pairing::take_names`), and Hersir Cloud
/// hears this computer's name and version when either differs from what it has (`cloud::tell_device`). This runs each
/// time the doorbell connects, every 5 minutes, and on Check again; a test calls it for the 5 minutes' one.
pub fn reconcile(st: &AppState) {
    reconcile_with(st, None);
}

/// `reconcile`, with the account's devices when they were just read (`noise::check_again`), so they aren't read twice.
pub(crate) fn reconcile_with(st: &AppState, devices: Option<Vec<gizai_cloud_client::api::Device>>) {
    pairing::tell_unpaired(st);
    let Ok(signed) = crate::cloud::signed(st) else { return };
    let pairs = match signed.api.pairs() {
        Ok(p) => p,
        Err(e @ (CloudError::SignedOut(_) | CloudError::Removed(_))) => {
            crate::cloud::refused(st, e);
            return;
        }
        Err(e) => {
            eprintln!("hersir: reading Remote's pairs failed: {e}");
            return;
        }
    };
    let me = st.db.device_id().to_string();
    let has = |h: &str, d: &str| pairs.iter().any(|p| p.host_id.eq_ignore_ascii_case(h) && p.device_id.eq_ignore_ascii_case(d));
    let mut moved = false;
    for d in pairing::devices(st).into_iter().filter(|d| d.removed_at.is_none()) {
        if !has(&me, &d.device_id) {
            pairing::mark_removed(st, &d.device_id);
            noise::end_hosted(st, &d.device_id, Some("removed"));
            lock(&st.remote.live).outbox.push(Out::Unsubscribe(channel(&me, &d.device_id)));
            moved = true;
        }
    }
    for h in pairing::hosts(st) {
        let gone = !has(&h.host_id, &me);
        let mut live = lock(&st.remote.live);
        let marked = live.marks.get(&h.host_id).is_some_and(|(w, _)| w == "removed");
        if gone && !marked {
            live.marks.insert(h.host_id.clone(), ("removed".into(), now()));
            live.device_sessions.remove(&h.host_id);
            moved = true;
        } else if !gone && marked {
            live.marks.remove(&h.host_id);
            moved = true;
        }
    }
    // GA-386: Hersir Cloud sends no event when a computer is renamed
    let devices = match devices {
        Some(d) => Some(d),
        None => match signed.api.devices() {
            Ok(d) => Some(d),
            Err(e @ (CloudError::SignedOut(_) | CloudError::Removed(_))) => {
                crate::cloud::refused(st, e);
                None
            }
            Err(e) => {
                eprintln!("hersir: reading the account's computers for their names failed: {e}");
                None
            }
        },
    };
    let renamed = devices.as_deref().is_some_and(|all| {
        let renamed = pairing::take_names(st, all);
        crate::cloud::tell_device(st, &signed.api, &signed.account, Some(all));
        renamed
    });
    if moved {
        st.remote.moved.notify_all();
        changed(st);
        hosts_changed(st);
        noise::presence_moved(st);
    } else if renamed {
        changed(st);
        hosts_changed(st);
    }
}

/// Sends the frames whose channel is joined, in order; the others wait (a frame never overtakes an earlier one of its
/// channel).
fn flush(sock: &mut Socket, joined: &HashSet<String>, held: &mut Vec<(String, Value)>) -> Result<(), String> {
    let mut waiting: Vec<(String, Value)> = Vec::new();
    for (ch, frame) in held.drain(..) {
        if joined.contains(&ch) && waiting.iter().all(|(c, _)| c != &ch) {
            sock.trigger(&ch, "client-m", &frame).map_err(|e| e.to_string())?;
        } else {
            waiting.push((ch, frame));
        }
    }
    *held = waiting;
    Ok(())
}
