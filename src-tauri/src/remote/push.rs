//! Pushes to the phone (GA-399; research 3.14 and 5.8; docs/remote.md, *Pushes to the phone*): this computer, as a host,
//! sends each web device of the account (the PWA) a sealed push when the Chief asks, answers or waits for your OK, so the phone
//! shows it while the PWA is closed. Hersir Cloud passes it on without being able to read it; card 5's service worker
//! opens it.
//!
//! - **What sends one**: only the Chief's chats, from the same places as the desktop's notifications
//!   (`notifications.rs`): `leadAsks` when the Chief asks you a question or an approval (`look`), `leadAnswered` when the
//!   Chief answered (`answered`), and `approval` when an answer leaves calls waiting for your OK or cards on hold for your
//!   OK (`answered`). `leadAsks` and `leadAnswered` follow their switches in Settings → Notifications, and
//!   `leadAnswered`, like the desktop's own, only while Hersir's window is hidden, minimised or not focused.
//! - **The text** is the desktop's, with this computer's name first: "PC: The Chief waits for your OK: Release notes"
//!   (GA-321's frame N), and what a tap opens: `#/chat/<id>`, or `#/chat?item=<id>` for what the Chief asks you (HT-7).
//! - **HT-154: what else sends one**, each from the same place as the desktop's: an agent's run asks you before a tool runs
//!   (`agentAsks`, `notifications::look`'s `run_asks`), a card lands in Review and waits for your review (`review`, `look`'s
//!   `Waiting` items) and a card's run ends failed (`runFailed`, `notifications::run_failed`). These follow the phone's own
//!   switches only, not the desktop's.
//! - **Who gets it**: each web device of the account with push on (`remote_devices.push_on`, which the device sets with the session
//!   command `remote_push_set`) that isn't removed and isn't connected now: a connected one has the session. Nothing while
//!   *Use from other devices* is off, while signed out of Hersir Cloud, or while Hersir quits.
//! - **HT-154: its switches per kind** (the PWA's N1, *Tell me on this phone when*): `push_on` is the master switch (Turn off
//!   notifications), and under it each device has four switches on this computer (`Kinds`): `chief` (the Chief asks
//!   something: `leadAsks`, `leadAnswered` and `approval`), `agentAsks`, `review` and `runFailed`; on, on, on and off until
//!   the device sets them with the session command `remote_push_kinds`. They are kept in the settings table under
//!   `remote_push_kinds:<device id>` (this computer's own, `scope::THIS_COMPUTER_PREFIXES`), so no column is added; each
//!   computer has its own for each phone.
//! - **At most one push of a kind per device every 30 seconds** (`EVERY`); one Hersir Cloud didn't take doesn't count.
//! - **Sealed** (`gizai_cloud_client::push`): with the push key, `HKDF-SHA256(X25519(this computer's box key, the
//!   device's box_pub as `GET /devices` lists it), "hersir-push-1" ‖ host id ‖ device id)`, derived for each push and never
//!   stored or sent; as `"HP1" ‖ nonce ‖ AES-256-GCM(push key, { kind, title, body, url, host })`, at most 2,048 bytes
//!   (the text is shortened to fit, never posted over it), in `POST /push { to, body }`.
//! - **Hersir Cloud's answer**: 202 sent; `409 no_subscription` (the device subscribes again), `402`, `429` and any other
//!   error only go in Hersir's log, never to you.
use std::time::{Duration, Instant};

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::push::{self, Push};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Caller, account, changed, is_on, lock};
use crate::AppState;

/// At most one push of a kind to a device in this long.
pub const EVERY: Duration = Duration::from_secs(30);

/// What a push is for: its `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PushKind {
    /// The Chief asks you something: a question or an approval.
    LeadAsks,
    /// The Chief answered in a chat, or couldn't.
    LeadAnswered,
    /// An answer left calls waiting for your OK, or cards on hold for your OK.
    Approval,
    /// HT-154: an agent's run asks you before a tool runs.
    AgentAsks,
    /// HT-154: a card landed in Review and waits for your review.
    Review,
    /// HT-154: a card's run ended failed.
    RunFailed,
}

impl PushKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PushKind::LeadAsks => "leadAsks",
            PushKind::LeadAnswered => "leadAnswered",
            PushKind::Approval => "approval",
            PushKind::AgentAsks => "agentAsks",
            PushKind::Review => "review",
            PushKind::RunFailed => "runFailed",
        }
    }
}

/// HT-154: a device's switches per kind on this computer (the PWA's N1), under its `push_on`. As the PWA names them:
/// `chief` (the Chief asks something), `agentAsks` (an agent asks to run something), `review` (a card is ready for
/// review) and `runFailed` (a run failed). A switch the device never set has its default: on, on, on, off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kinds {
    pub chief: bool,
    pub agent_asks: bool,
    pub review: bool,
    pub run_failed: bool,
}

impl Default for Kinds {
    fn default() -> Self {
        Kinds { chief: true, agent_asks: true, review: true, run_failed: false }
    }
}

impl Kinds {
    /// The switch a push of `kind` goes under.
    pub fn on(&self, kind: PushKind) -> bool {
        match kind {
            PushKind::LeadAsks | PushKind::LeadAnswered | PushKind::Approval => self.chief,
            PushKind::AgentAsks => self.agent_asks,
            PushKind::Review => self.review,
            PushKind::RunFailed => self.run_failed,
        }
    }
}

/// The switches' names, as `remote_push_kinds` takes and gives them.
pub const KIND_NAMES: [&str; 4] = ["chief", "agentAsks", "review", "runFailed"];

/// Where a device's switches are kept: the settings table, under this key (this computer's own setting).
pub const KINDS_KEY: &str = "remote_push_kinds:";

fn kinds_key(device_id: &str) -> String {
    format!("{KINDS_KEY}{}", device_id.trim().to_ascii_lowercase())
}

/// A device's switches on this computer; their defaults until it sets them.
pub fn kinds(st: &AppState, device_id: &str) -> Kinds {
    gizai_core::settings::get::<Kinds>(&st.db, &kinds_key(device_id)).ok().flatten().unwrap_or_default()
}

/// The push this computer sends for a notice: `title` as the desktop says it, with this computer's name first.
pub fn message(st: &AppState, kind: PushKind, title: &str, body: &str, url: &str) -> Push {
    Push {
        kind: kind.as_str().into(),
        title: format!("{}: {title}", crate::cloud::computer_name(st)),
        body: body.to_string(),
        url: url.to_string(),
        host: st.db.device_id().to_ascii_lowercase(),
    }
}

/// Whether any push could go now: *Use from other devices* is on and a web device of the account has push on (connected or
/// not). Without one, `notifications` doesn't work out what a push would say.
pub fn wanted(st: &AppState) -> bool {
    is_on(st) && account::devices(st).iter().any(|d| d.kind == "web" && d.push_on)
}

/// The web devices of the account that get a push now: push on, not removed, not connected. `send` keeps those with its kind's
/// switch on (HT-154).
pub fn recipients(st: &AppState) -> Vec<account::DeviceRow> {
    let devices: Vec<account::DeviceRow> = account::devices(st).into_iter().filter(|d| d.kind == "web" && d.push_on).collect();
    if devices.is_empty() {
        return devices;
    }
    let live = lock(&st.remote.live);
    devices.into_iter().filter(|d| !super::connected(&live, &d.device_id)).collect()
}

/// Sends a push of `kind` (`title` and `body` as the desktop says them, `url` what a tap opens) to each web device of the account
/// with push on and that kind's switch on (HT-154) that isn't connected now, at most one of a kind per device every 30
/// seconds. Nothing while *Use from other devices* is off or Hersir quits. Hersir Cloud is asked on a thread of its own,
/// signed in there; it never says anything to you. Returns the devices it goes to, before Hersir Cloud answers.
pub fn send(st: &AppState, kind: PushKind, title: &str, body: &str, url: &str) -> Vec<String> {
    if crate::runs::is_closing(st) || !is_on(st) {
        return vec![];
    }
    let devices: Vec<account::DeviceRow> = recipients(st).into_iter().filter(|d| kinds(st, &d.device_id).on(kind)).collect();
    if devices.is_empty() {
        return vec![];
    }
    // each device's 30 seconds for this kind are taken now, so a burst sends one
    let now = Instant::now();
    let devices: Vec<account::DeviceRow> = {
        let mut pushed = lock(&st.remote.pushed);
        devices.into_iter().filter(|d| {
            let at = (d.device_id.clone(), kind);
            if pushed.get(&at).is_some_and(|t| now.duration_since(*t) < EVERY) {
                return false;
            }
            pushed.insert(at, now);
            true
        }).collect()
    };
    if devices.is_empty() {
        return vec![];
    }
    let ids: Vec<String> = devices.iter().map(|d| d.device_id.clone()).collect();
    let message = message(st, kind, title, body, url);
    let st = st.clone();
    let _ = std::thread::Builder::new().name("hersir-push".into()).spawn(move || {
        // not sent: the device's 30 seconds for this kind are given back
        let give_back = |d: &account::DeviceRow| {
            let mut pushed = lock(&st.remote.pushed);
            if pushed.get(&(d.device_id.clone(), kind)) == Some(&now) {
                pushed.remove(&(d.device_id.clone(), kind));
            }
        };
        // signed out: nothing is sent, and that is no news for the log
        let Ok(signed) = crate::cloud::signed(&st) else {
            devices.iter().for_each(give_back);
            return;
        };
        for d in &devices {
            if let Err(why) = send_one(&st, &signed, d, &message) {
                give_back(d);
                if let Some(why) = why {
                    eprintln!("hersir: a push to {} wasn't sent: {why}", d.name);
                }
            }
        }
    });
    ids
}

/// Seals `message` for one device and posts it. Err(None): Hersir Cloud says the device has no push subscription (it
/// subscribes again), which isn't worth a line in the log; Err(Some(why)) for anything else.
fn send_one(st: &AppState, s: &crate::cloud::Signed, d: &account::DeviceRow, message: &Push) -> Result<(), Option<String>> {
    let device_box: [u8; 32] = d.box_pub.as_slice().try_into().map_err(|_| Some("its key isn't 32 bytes".to_string()))?;
    let host = st.db.device_id().to_ascii_lowercase();
    let key = push::key(&s.keys.box_secret(), &device_box, &host, &d.device_id).map_err(|e| Some(e.to_string()))?;
    let fitted = push::fit(message.clone()).ok_or_else(|| Some(format!("it can't be made {} bytes or less", push::MAX_BODY)))?;
    let sealed = push::seal(&key, &fitted).map_err(|e| Some(e.to_string()))?;
    match s.api.push(&d.device_id, &sealed) {
        Ok(()) => Ok(()),
        Err(CloudError::NoSubscription(_)) => Err(None),
        Err(e) => Err(Some(e.to_string())),
    }
}

/// `remote_push_set { "on": true | false }` → `{ "on": true | false }` (GA-399): a session command every device may call,
/// which turns pushes on or off for the calling device only (`remote_devices.push_on`).
pub fn set(st: &AppState, caller: &Caller, args: &Value) -> Result<Value, (String, String)> {
    let Some(on) = args.get("on").and_then(Value::as_bool) else {
        return Err(("remote_push_set needs \"on\": true or false.".into(), "failed".into()));
    };
    let id = caller.device_id.to_ascii_lowercase();
    let set = st.db.write(None, |w| {
        Ok(w.conn().execute("UPDATE remote_devices SET push_on = ?2 WHERE device_id = ?1 AND removed_at IS NULL", params![id, i64::from(on)])?)
    });
    match set {
        Ok(0) => Err((super::removed(&crate::cloud::computer_name(st)), "refused".into())),
        Ok(_) => {
            changed(st);
            Ok(json!({ "on": on }))
        }
        Err(e) => Err((e.to_string(), "failed".into())),
    }
}

/// `remote_push_kinds {}` → `{ "on": bool, "kinds": { "chief", "agentAsks", "review", "runFailed" } }` (HT-154): a session
/// command every device may call, which reads the calling device's switches per kind on this computer (the PWA's N1) and
/// its master switch (`push_on`). With `"kinds": { "runFailed": true }` it first sets the switches it names, for the
/// calling device only; the others keep what they were. A name it doesn't know, or a value that isn't true or false,
/// changes nothing. A removed device is refused, as `remote_push_set` refuses it.
pub fn set_kinds(st: &AppState, caller: &Caller, args: &Value) -> Result<Value, (String, String)> {
    let bad = || (KINDS_ARGS.to_string(), "failed".to_string());
    let asked = match args.get("kinds") {
        None | Some(Value::Null) => None,
        Some(Value::Object(m)) => {
            if m.iter().any(|(k, v)| !KIND_NAMES.contains(&k.as_str()) || !v.is_boolean()) {
                return Err(bad());
            }
            Some(m.clone())
        }
        Some(_) => return Err(bad()),
    };
    let id = caller.device_id.trim().to_ascii_lowercase();
    let Some(device) = account::device(st, &id).filter(|d| d.removed_at.is_none()) else {
        return Err((super::removed(&crate::cloud::computer_name(st)), "refused".into()));
    };
    let mut now = kinds(st, &id);
    if let Some(m) = asked.filter(|m| !m.is_empty()) {
        for (k, v) in &m {
            let on = v.as_bool().unwrap_or_default();
            match k.as_str() {
                "chief" => now.chief = on,
                "agentAsks" => now.agent_asks = on,
                "review" => now.review = on,
                _ => now.run_failed = on,
            }
        }
        gizai_core::settings::set(&st.db, &kinds_key(&id), &now).map_err(|e| (e.to_string(), "failed".to_string()))?;
    }
    Ok(json!({ "on": device.push_on, "kinds": now }))
}

/// `remote_push_kinds`'s sentence for arguments it can't take.
pub const KINDS_ARGS: &str = "remote_push_kinds takes \"kinds\" with true or false for chief, agentAsks, review or runFailed.";
