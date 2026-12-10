//! A host's events on its devices (GA-373; research 3.12 and 5.8, the session's `watch`): a device that shows this host
//! in its window asks for the eight events its screens follow, and gets them in its session as `{ "t": "event", "name",
//! "payload" }`, under their own names and with the payloads this host's own window gets. It emits them to its window as
//! they came (`Note::Forwarded`), so its screens refresh as they would on the host.
//!
//! - **The host**: what this computer tells its window goes through `tap` too (`AppState::notify`, `lib.rs`'s
//!   `open_data`), which queues the events each device watches. `rows-changed`, `runs-changed`, `chat-changed`,
//!   `backups-changed`, `restore-changed` and `update-changed` go on the doorbell's next round; `run-events` and
//!   `chat-events` wait for their batch, at most one message per run or chat every `BATCH` (250 ms) per device, with
//!   every event since the one before, in order. While a device's batch waits, its other events wait too, and go after
//!   it (GA-396): a change never reaches a screen before the run's or chat's events that came first. The events of
//!   another computer (`Note::Forwarded`) never go on.
//! - **The device**: it watches the host its window shows, and nothing of the others (`rewatch`, after `host_select`
//!   and when a session starts). While the window shows another computer, this computer's own eight events stay out of
//!   it (`forward::hides`).
//! - Not forwarded: `editor-updated`, `terminals-changed` and `quit-requested` (the host's own screens), and the
//!   window's own `remote-changed`, `hosts-changed` and `cloud-changed`.
//! - GA-404: **a terminal client on this computer** (the client API's `watch`, `client`) gets this computer's events
//!   through the same queues and batches (`watch_local`, `take_local`): the eight, and `terminals-changed` too
//!   (`LOCAL_EVENTS`), at once rather than on the doorbell's round, with `run-events` and `chat-events` at most once per
//!   run or chat every `BATCH`, in order, and nothing before the runs' and chats' events that came first (GA-396).
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::Notify;

use super::{Live, Remote, doorbell, lock, noise};
use crate::AppState;
use crate::runs::Note;

/// The events a device may watch (research 5.8's `watch`).
pub const FORWARDED: [&str; 8] =
    ["rows-changed", "runs-changed", "run-events", "chat-changed", "chat-events", "backups-changed", "restore-changed", "update-changed"];

/// GA-404: the events a terminal client on this computer may watch (contract C1): a device's eight, and this computer's
/// own terminals (`terminals-changed`), which a device never sees.
pub const LOCAL_EVENTS: [&str; 9] = [
    "rows-changed", "runs-changed", "run-events", "chat-changed", "chat-events", "backups-changed", "restore-changed", "update-changed",
    "terminals-changed",
];

/// `run-events` and `chat-events` go at most this often per device, per run or chat.
pub const BATCH: Duration = Duration::from_millis(250);

/// What waits for a host's devices, and for the terminal clients on this computer that watch (GA-404).
#[derive(Default)]
pub struct Queues {
    /// device → the events it watches (its session's last `watch`).
    watch: HashMap<String, Vec<String>>,
    /// device → its events that wait.
    out: HashMap<String, Waiting>,
    /// GA-404: a terminal client's connection (`client`) → the events it watches, those that wait, and what wakes it.
    local: HashMap<u64, Local>,
}

/// GA-404: a terminal client that watches (its connection's last `watch`).
struct Local {
    events: Vec<String>,
    out: Waiting,
    /// Told when an event waits for it.
    wake: Arc<Notify>,
}

/// A device's events that wait for their message (or a terminal client's: GA-404).
#[derive(Default)]
struct Waiting {
    /// To send on the next round, in order.
    now: Vec<(String, Value)>,
    /// `run-events` and `chat-events`, one message per run or chat (its id), in the order they began.
    batched: Vec<(&'static str, String, Value)>,
    /// When the first of `batched` came.
    since: Option<Instant>,
}

impl Waiting {
    /// `name`'s event with `payload` waits here: a run's or a chat's events join that run's or chat's batch; the same other
    /// event twice in one round goes once.
    fn add(&mut self, name: &'static str, payload: &Value) {
        let id = match name {
            "run-events" => payload.get("runId"),
            "chat-events" => payload.get("threadId"),
            _ => None,
        }.and_then(Value::as_str).map(String::from);
        match id {
            Some(id) => {
                let more = payload.get("events").and_then(Value::as_array).cloned().unwrap_or_default();
                match self.batched.iter_mut().find(|(n, i, _)| *n == name && *i == id) {
                    Some((_, _, p)) => {
                        if let Some(list) = p.get_mut("events").and_then(Value::as_array_mut) {
                            list.extend(more);
                        }
                    }
                    None => self.batched.push((name, id, payload.clone())),
                }
                self.since.get_or_insert_with(Instant::now);
            }
            None => {
                if !self.now.iter().any(|(n, p)| n == name && p == payload) {
                    self.now.push((name.to_string(), payload.clone()));
                }
            }
        }
    }

    /// What is due now, in order, taken out: nothing while a batch waits for its `BATCH`; then the batches, then the rest.
    /// GA-396: an event of `now` never overtakes the runs' and chats' events that wait for their batch: they go first, and
    /// `now` waits with them. A chat turn that fits in one round sent its one `chat-changed` (its start's and its end's)
    /// before its messages, and the screens took the turn's own message as a turn that still runs.
    fn due(&mut self) -> Vec<(String, Value)> {
        let batch_due = self.since.is_some_and(|t| t.elapsed() >= BATCH);
        if !self.batched.is_empty() && !batch_due {
            return vec![];
        }
        let mut msgs: Vec<(String, Value)> = self.batched.drain(..).map(|(name, _, payload)| (name.to_string(), payload)).collect();
        self.since = None;
        msgs.append(&mut self.now);
        msgs
    }

    fn is_empty(&self) -> bool {
        self.now.is_empty() && self.batched.is_empty()
    }

    /// When the batch that waits is due; None when none waits.
    fn due_at(&self) -> Option<Instant> {
        if self.batched.is_empty() { None } else { self.since.map(|t| t + BATCH) }
    }
}

/// A notifier that also queues this computer's events for its devices that watch them (`AppState::notify`). A test that
/// sets its own notifier wraps it with this to keep its devices hearing them.
pub fn tap(remote: Arc<Remote>, inner: Arc<dyn Fn(Note) + Send + Sync>) -> Arc<dyn Fn(Note) + Send + Sync> {
    Arc::new(move |note| {
        queue(&remote, &note);
        inner(note)
    })
}

/// This computer's own event of `note`, when it is one a device may watch.
fn own_event(note: &Note) -> Option<&'static str> {
    Some(match note {
        Note::RowsChanged(_) | Note::RowsChangedInWindow(_) => "rows-changed",
        Note::RunsChanged => "runs-changed",
        Note::RunEvents { .. } => "run-events",
        Note::ChatChanged => "chat-changed",
        Note::ChatEvents { .. } => "chat-events",
        Note::BackupsChanged(_) => "backups-changed",
        Note::RestoreChanged(_) => "restore-changed",
        Note::UpdateChanged => "update-changed",
        // another computer's event never goes on (two desktops pair both ways), and the rest are this window's own
        _ => return None,
    })
}

/// Whether `note` is one of this computer's own eight events.
pub(crate) fn is_own_event(note: &Note) -> bool {
    own_event(note).is_some()
}

/// GA-404: this computer's own event of `note` for a terminal client: one of the eight, or `terminals-changed`.
fn local_event(note: &Note) -> Option<&'static str> {
    match note {
        Note::TerminalsChanged(_) => Some("terminals-changed"),
        _ => own_event(note),
    }
}

/// Queues `note` for each device that watches its event, and for each terminal client on this computer that does
/// (GA-404), whom it wakes.
fn queue(remote: &Remote, note: &Note) {
    let Some(name) = local_event(note) else { return };
    let mut q = lock(&remote.events);
    let devices: Vec<String> = match own_event(note) {
        Some(_) => q.watch.iter().filter(|(_, w)| w.iter().any(|e| e == name)).map(|(d, _)| d.clone()).collect(),
        None => vec![],
    };
    let locals: Vec<u64> = q.local.iter().filter(|(_, l)| l.events.iter().any(|e| e == name)).map(|(id, _)| *id).collect();
    if devices.is_empty() && locals.is_empty() {
        return;
    }
    let (_, payload) = note.event();
    for device in devices {
        q.out.entry(device).or_default().add(name, &payload);
    }
    for id in locals {
        if let Some(l) = q.local.get_mut(&id) {
            l.out.add(name, &payload);
            l.wake.notify_one();
        }
    }
}

/// GA-404: a terminal client's connection `id` watches `events` from now on (the client API's `watch`), in place of what
/// it watched: those of `LOCAL_EVENTS`, the rest ignored; none, nothing. `wake` is told when an event waits for it
/// (`take_local`).
pub(crate) fn watch_local(remote: &Remote, id: u64, events: &[String], wake: Arc<Notify>) {
    let events: Vec<String> = LOCAL_EVENTS.iter().filter(|e| events.iter().any(|w| w == *e)).map(|e| e.to_string()).collect();
    let mut q = lock(&remote.events);
    if events.is_empty() {
        q.local.remove(&id);
        return;
    }
    match q.local.get_mut(&id) {
        Some(l) => l.events = events,
        None => {
            q.local.insert(id, Local { events, out: Waiting::default(), wake });
        }
    }
}

/// GA-404: the connection `id` has ended: it watches nothing any more.
pub(crate) fn unwatch_local(remote: &Remote, id: u64) {
    lock(&remote.events).local.remove(&id);
}

/// GA-404: what is due for the connection `id` now, in order (the events it still watches), and when its batch that
/// waits is due (None: none waits).
pub(crate) fn take_local(remote: &Remote, id: u64) -> (Vec<(String, Value)>, Option<Instant>) {
    let mut q = lock(&remote.events);
    let Some(Local { events, out, .. }) = q.local.get_mut(&id) else { return (vec![], None) };
    let due = out.due().into_iter().filter(|(name, _)| events.contains(name)).collect();
    (due, out.due_at())
}

/// A device's session asked for these events (`watch`), or started (none yet).
pub(crate) fn watch(st: &AppState, device_id: &str, events: &[String]) {
    let events: Vec<String> = events.iter().filter(|e| FORWARDED.contains(&e.as_str())).cloned().collect();
    let mut q = lock(&st.remote.events);
    if events.is_empty() {
        q.watch.remove(device_id);
        q.out.remove(device_id);
    } else {
        q.watch.insert(device_id.to_string(), events);
    }
}

/// The doorbell's round: what is due goes to each device in its session (events now, batches after `BATCH`). A device
/// whose session ended stops watching.
pub(crate) fn flush(st: &AppState) {
    if lock(&st.remote.events).out.is_empty() {
        return;
    }
    let sessions: HashMap<String, Vec<String>> = lock(&st.remote.live).host_sessions.iter().map(|(d, s)| (d.clone(), s.watch.clone())).collect();
    let due: Vec<(String, Vec<(String, Value)>)> = {
        let mut q = lock(&st.remote.events);
        q.watch.retain(|d, _| sessions.contains_key(d));
        let watched: Vec<String> = q.watch.keys().cloned().collect();
        q.out.retain(|d, _| watched.contains(d));
        // GA-396: the runs' and chats' batches first, and the rest waits with them (`Waiting::due`)
        let due: Vec<(String, Vec<(String, Value)>)> = q.out.iter_mut().filter_map(|(device, w)| {
            let msgs = w.due();
            (!msgs.is_empty()).then(|| (device.clone(), msgs))
        }).collect();
        // nothing left for a device: the next round returns at once
        q.out.retain(|_, w| !w.is_empty());
        due
    };
    for (device, msgs) in due {
        let watches = sessions.get(&device).cloned().unwrap_or_default();
        for (name, payload) in msgs {
            if !watches.contains(&name) {
                continue;
            }
            let m = json!({ "t": "event", "name": name, "payload": payload });
            if !noise::fits(&m) {
                eprintln!("hersir: a {name} event is too large to send to a device; its screens read again on the next one");
                continue;
            }
            noise::send_hosted(st, &device, &m);
        }
    }
}

/// The `watch` message a device sends: the eight events, or none.
fn watch_message(on: bool) -> Value {
    json!({ "t": "watch", "events": if on { FORWARDED.to_vec() } else { vec![] } })
}

/// This computer as a device: each host's session watches the host the window shows, and nothing of the others. Sends
/// the `watch` that changed; `me` is this computer's id.
pub(crate) fn rewatch(live: &mut Live, me: &str) {
    let shown = live.shown.clone();
    let mut out = vec![];
    for (host, ds) in live.device_sessions.iter_mut() {
        let want = shown.as_deref() == Some(host.as_str());
        if let Some(frames) = ds.watch_frames(want, &watch_message(want)) {
            out.push((host.clone(), frames));
        }
    }
    for (host, frames) in out {
        doorbell::send(live, &doorbell::channel(&host, me), frames);
    }
}

/// This computer as a device: events from a host. Only the host the window shows reaches the window, each under its own
/// name.
pub(crate) fn heard(st: &AppState, host_id: &str, events: Vec<(String, Value)>) {
    if events.is_empty() || super::forward::shown(st).as_deref() != Some(host_id) {
        return;
    }
    // the host's projects changed: its directory again (GA-374)
    super::directory::heard(st, host_id, &events);
    for (name, payload) in events {
        if FORWARDED.contains(&name.as_str()) {
            (st.notify)(Note::Forwarded { name, payload });
        }
    }
}
