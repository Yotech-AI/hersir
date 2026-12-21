//! Pairing a device with this host, and this computer with a host (GA-325; research 3.13; PROTOCOL.md, *Pairing*), and
//! the tables that keep them: `remote_devices` (on a host, the devices paired with it, with the keys pinned at pairing
//! and what each may do) and `remote_hosts` (on a device, the hosts it is paired with).
//!
//! 1. **The host** (*Connect a phone*, `start`; *Add a device* before HT-174): needs the switch on. It asks Hersir Cloud
//!    for a pairing (`POST /pairings`, 5 minutes), makes the secret, and shows the QR link and the `HP-` code
//!    (`gizai_cloud_client::pairing`). HT-174: shortly before the slot runs out (its `renew_at`) the window asks for a new
//!    one (`renew`), which takes its place while nobody joined it; the old one is cancelled.
//! 2. **The device** (`pair`, from the typed code; a phone from the QR link): joins with its name, kind, keys and MAC, and
//!    waits for the host.
//! 3. **The host** reads the device's keys and checks its MAC (`read_join`) when it hears `pairing.joined` (`joined`), or
//!    when asking Hersir Cloud every 3 seconds finds the device first (`ask_while_waiting`, GA-383: the event is only a
//!    hint, and one lost while the connection to Reverb dropped left the pairing waiting until it ran out). One that
//!    doesn't match ends the pairing. A phone (`web`) that matches is kept at once (`keep_phone`, HT-174: the secret it
//!    shows proves it was in front of this computer, and Hersir Cloud lets only the account's own devices join), and the
//!    window shows *Phone connected*. Else the window asks *Add MacBook to PC?*.
//! 4. **Add** (`answer`): the host keeps the device and confirms with its own MAC (`keep`), both ways for a desktop. The
//!    device hears `pairing.confirmed`, checks the host's MAC and keeps the host, and with both ways the host as its device
//!    too.
//!
//! **A signed-in phone** (HT-148) asks without a code: it picks this computer, and Hersir Cloud sends `pairing.requested`
//! here (`requested`). While *Use from other devices* is on, the window asks *Add iPhone to PC?* with the two numbers the
//! phone shows too (`gizai_cloud_client::pairing::pairing_numbers`, from both sides' public keys), Add and *Not this phone*
//! (`answer_request`). Add keeps the phone as Add keeps a device that joined a pairing; the request ends after 2 minutes.
//!
//! **Remove** (`remove_device`, GA-380) works here first: the device's session ends and it is marked removed at once, then
//! Hersir Cloud removes the pair; while it can't be reached, it is told once it can (`tell_unpaired`).
//!
//! **Names** (GA-386): both tables keep the other computer's name from pairing; a computer renamed since gets its new name
//! here from Hersir Cloud's `GET /devices` on each reconcile (`take_names`).
use std::time::{Duration, Instant};

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::pairing::{self as codes, DeviceSide, HostSide, Secret};
use gizai_cloud_client::relay::{Confirm, Join};
use gizai_core::db::Db;
use rusqlite::params;

use super::doorbell::{self, Out};
use super::{Host, Joined, Pairing, RemoteStatus, TURN_ON_FIRST, changed, expired, hosts_changed, is_on, lock, noise, now};
use crate::AppState;

/// The pairing a host offers now.
pub(crate) struct HostPairing {
    pub pairing_id: String,
    secret: Secret,
    code: String,
    qr: String,
    pub expires_at: i64,
    /// HT-174: when the window asks for a new slot (`renew`), shortly before this one runs out (`renew_at`).
    renew_at: i64,
    joined: Option<Join>,
    problem: Option<String>,
    /// HT-174: the device that joined was a phone (`web`) with a matching MAC, and is kept already, with no Add: the
    /// window shows *Phone connected*. Its pairing is confirmed, so it is never cancelled on Hersir Cloud.
    kept: bool,
    /// A read of the device that joined (`GET /pairings/{id}`) is under way, for the event or by the asking: the other
    /// doesn't read it too (GA-383). For a phone it lasts until the phone is kept.
    reading: bool,
    /// `pairing.joined` came while that read was under way: it reads again when it finds nobody yet.
    again: bool,
    /// The doorbell joined the account's channel again: the asking asks at once.
    ask_now: bool,
}

impl HostPairing {
    /// No device joined yet, and nothing ended it.
    fn waits(&self) -> bool {
        self.joined.is_none() && self.problem.is_none()
    }

    /// HT-174: a phone was kept with this pairing: Hersir Cloud confirmed it, so cancelling it there would undo nothing
    /// and is never asked for.
    pub(crate) fn kept(&self) -> bool {
        self.kept
    }

    /// HT-174: whether the window may swap it for a new slot (`renew`): nobody joined it and no read is under way, and
    /// nothing ended it but its time.
    fn renewable(&self) -> bool {
        self.joined.is_none() && !self.reading && !self.kept && self.problem.as_deref().is_none_or(|p| p == CODE_EXPIRED)
    }

    pub(crate) fn shown(&self) -> Pairing {
        Pairing {
            pairing_id: self.pairing_id.clone(),
            qr: self.qr.clone(),
            code: self.code.clone(),
            expires_at: self.expires_at,
            renew_at: self.renew_at,
            joined: self.joined.as_ref().map(|j| Joined { device_id: j.device_id.clone(), name: j.name.clone(), kind: j.kind.clone() }),
            problem: self.problem.clone(),
            connected: self.kept,
        }
    }
}

/// The pairing this device joined, while it waits for the host.
pub(crate) struct DevicePairing {
    pub pairing_id: String,
    /// Hersir Cloud said the host confirmed it.
    confirmed: bool,
    cancelled: bool,
}

/// The host's sentence when a device's MAC doesn't match.
pub const DEVICE_MISMATCH: &str = "A device joined with a code that doesn't match. Show a new code and try again.";
/// A pairing that ended before Add.
pub const PAIRING_ENDED: &str = "That pairing has ended: show a new code.";
/// The pairing's 5 minutes are over.
pub const CODE_EXPIRED: &str = "This code has expired.";

/// HT-174: how long before a slot runs out the window asks for a new one (`renew`): 30 seconds, or a quarter of a shorter
/// slot (the fake's, in tests), so the QR code it shows has never run out.
pub const RENEW_BEFORE_MS: i64 = 30_000;

/// When the window asks for a new slot, for one that runs out at `expires_at`, made `now`: `RENEW_BEFORE_MS` before
/// that, or a quarter of what is left when that is less; never sooner than a second from now.
pub fn renew_at(expires_at: i64, now: i64) -> i64 {
    let left = (expires_at - now).max(0);
    (expires_at - RENEW_BEFORE_MS.min(left / 4)).max(now + 1_000)
}

/// How often a host asks Hersir Cloud whether a device joined its pairing while it waits (GA-383), as a device asks for
/// the host's answer.
pub const ASK_EVERY: Duration = Duration::from_secs(3);
/// How long after the asking found a pairing's device its `pairing.joined` may still come before the log says it didn't:
/// one on its way while the asking found the device wasn't lost.
pub const EVENT_GRACE: Duration = Duration::from_secs(5);
/// The log's line when the asking found a pairing's device first and its `pairing.joined` didn't come (GA-383): whether
/// Reverb's events get lost. Word for word.
pub const FOUND_BY_ASKING: &str = "hersir: a pairing's device was found by asking Hersir Cloud; its pairing.joined event didn't come.";
/// How many pairings' `pairing.joined` are kept as heard (`Live::heard_joined`).
pub const HEARD_KEPT: usize = 16;

/// The device's sentence when the host's MAC doesn't match.
pub fn host_mismatch(host: &str) -> String {
    format!("{host}'s answer doesn't match the code: show a new one on {host} and try again.")
}

// ---- the tables ----

/// A device paired with this host (`remote_devices`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRow {
    pub device_id: String,
    pub name: String,
    pub kind: String,
    pub box_pub: Vec<u8>,
    pub sign_pub: Vec<u8>,
    pub scope: String,
    pub push_on: bool,
    pub paired_at: i64,
    pub last_seen_at: Option<i64>,
    pub removed_at: Option<i64>,
}

/// A host this computer is paired with (`remote_hosts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRow {
    pub host_id: String,
    pub name: String,
    pub box_pub: Vec<u8>,
    pub sign_pub: Vec<u8>,
    pub paired_at: i64,
    pub directory_json: Option<String>,
    pub directory_at: Option<i64>,
}

fn device_rows(db: &Db, filter: &str, arg: Option<&str>) -> Vec<DeviceRow> {
    let sql = format!("SELECT device_id, name, kind, box_pub, sign_pub, scope, push_on, paired_at, last_seen_at, removed_at
                       FROM remote_devices {filter} ORDER BY paired_at, device_id");
    db.read(|c| {
        let mut st = c.prepare(&sql)?;
        let map = |r: &rusqlite::Row| Ok(DeviceRow {
            device_id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, box_pub: r.get(3)?, sign_pub: r.get(4)?, scope: r.get(5)?,
            push_on: r.get::<_, i64>(6)? != 0, paired_at: r.get(7)?, last_seen_at: r.get(8)?, removed_at: r.get(9)?,
        });
        let rows = match arg {
            Some(a) => st.query_map([a], map)?.collect::<rusqlite::Result<Vec<_>>>()?,
            None => st.query_map([], map)?.collect::<rusqlite::Result<Vec<_>>>()?,
        };
        Ok(rows)
    }).unwrap_or_default()
}

/// The devices paired with this host, not removed, oldest first.
pub fn devices(st: &AppState) -> Vec<DeviceRow> {
    device_rows(&st.db, "WHERE removed_at IS NULL", None)
}

/// A device of this host, removed or not.
pub fn device(st: &AppState, id: &str) -> Option<DeviceRow> {
    device_rows(&st.db, "WHERE device_id = ?1", Some(&id.to_ascii_lowercase())).into_iter().next()
}

/// The hosts this computer is paired with, oldest first.
pub fn hosts(st: &AppState) -> Vec<HostRow> {
    host_rows(&st.db, None)
}

/// A host of this computer.
pub fn host(st: &AppState, id: &str) -> Option<HostRow> {
    host_rows(&st.db, Some(&id.to_ascii_lowercase())).into_iter().next()
}

fn host_rows(db: &Db, id: Option<&str>) -> Vec<HostRow> {
    let sql = format!("SELECT host_id, name, box_pub, sign_pub, paired_at, directory_json, directory_at FROM remote_hosts {} ORDER BY paired_at, host_id",
                      if id.is_some() { "WHERE host_id = ?1" } else { "" });
    db.read(|c| {
        let mut st = c.prepare(&sql)?;
        let map = |r: &rusqlite::Row| Ok(HostRow {
            host_id: r.get(0)?, name: r.get(1)?, box_pub: r.get(2)?, sign_pub: r.get(3)?, paired_at: r.get(4)?,
            directory_json: r.get(5)?, directory_at: r.get(6)?,
        });
        let rows = match id {
            Some(a) => st.query_map([a], map)?.collect::<rusqlite::Result<Vec<_>>>()?,
            None => st.query_map([], map)?.collect::<rusqlite::Result<Vec<_>>>()?,
        };
        Ok(rows)
    }).unwrap_or_default()
}

fn save_device(st: &AppState, d: &DeviceRow) -> Result<(), String> {
    st.db.write(None, |w| {
        let c = w.conn();
        c.execute("INSERT INTO remote_devices(device_id, name, kind, box_pub, sign_pub, scope, push_on, paired_at, last_seen_at, removed_at)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL)
                   ON CONFLICT(device_id) DO UPDATE SET name = excluded.name, kind = excluded.kind, box_pub = excluded.box_pub,
                     sign_pub = excluded.sign_pub, scope = excluded.scope, paired_at = excluded.paired_at, removed_at = NULL",
                  params![d.device_id, d.name, d.kind, d.box_pub, d.sign_pub, d.scope, i64::from(d.push_on), d.paired_at, d.last_seen_at])?;
        Ok(())
    }).map_err(|e| e.to_string())?;
    // paired again: its new pair is never removed for the old one (GA-380)
    change_unpair_pending(st, |ids| ids.retain(|i| !i.eq_ignore_ascii_case(&d.device_id)));
    Ok(())
}

fn save_host(st: &AppState, h: &HostRow) -> Result<(), String> {
    st.db.write(None, |w| {
        let c = w.conn();
        c.execute("INSERT INTO remote_hosts(host_id, name, box_pub, sign_pub, paired_at) VALUES (?1, ?2, ?3, ?4, ?5)
                   ON CONFLICT(host_id) DO UPDATE SET name = excluded.name, box_pub = excluded.box_pub, sign_pub = excluded.sign_pub,
                     paired_at = excluded.paired_at",
                  params![h.host_id, h.name, h.box_pub, h.sign_pub, h.paired_at])?;
        Ok(())
    }).map_err(|e| e.to_string())
}

/// A device's pair with this host is gone: it stays listed as removed (`removed_at`), its keys no longer open a session.
pub(crate) fn mark_removed(st: &AppState, id: &str) {
    let at = now();
    let _ = st.db.write(None, |w| {
        let c = w.conn();
        c.execute("UPDATE remote_devices SET removed_at = ?2 WHERE device_id = ?1 AND removed_at IS NULL", params![id.to_ascii_lowercase(), at])?;
        Ok(())
    });
}

/// A device's session started: when it was last connected.
pub(crate) fn touch(st: &AppState, id: &str) {
    let at = now();
    let _ = st.db.write(None, |w| {
        let c = w.conn();
        c.execute("UPDATE remote_devices SET last_seen_at = ?2 WHERE device_id = ?1", params![id.to_ascii_lowercase(), at])?;
        Ok(())
    });
}

/// The paired computers' names as Hersir Cloud has them now (GA-386): Hersir Cloud sends no event when a computer is
/// renamed, so its `GET /devices` is read on each reconcile (`doorbell::reconcile`: when the doorbell connects, every 5
/// minutes, and on Check again). Each host in `remote_hosts` and each device in `remote_devices` whose name there differs
/// takes it (without control characters, at most 255 characters); an empty one changes nothing. Whether a name changed.
pub(crate) fn take_names(st: &AppState, devices: &[gizai_cloud_client::api::Device]) -> bool {
    let named = |id: &str| -> Option<String> {
        let d = devices.iter().find(|d| d.id.eq_ignore_ascii_case(id))?;
        let name: String = d.name.chars().filter(|c| !c.is_control()).collect();
        let name: String = name.trim().chars().take(255).collect();
        (!name.trim().is_empty()).then(|| name.trim().to_string())
    };
    let hosts: Vec<(String, String)> = hosts(st).into_iter()
        .filter_map(|h| named(&h.host_id).filter(|n| *n != h.name).map(|n| (h.host_id, n)))
        .collect();
    let devices: Vec<(String, String)> = device_rows(&st.db, "", None).into_iter()
        .filter_map(|d| named(&d.device_id).filter(|n| *n != d.name).map(|n| (d.device_id, n)))
        .collect();
    if hosts.is_empty() && devices.is_empty() {
        return false;
    }
    let saved = st.db.write(None, |w| {
        let c = w.conn();
        for (id, name) in &hosts {
            c.execute("UPDATE remote_hosts SET name = ?2 WHERE host_id = ?1", params![id, name])?;
        }
        for (id, name) in &devices {
            c.execute("UPDATE remote_devices SET name = ?2 WHERE device_id = ?1", params![id, name])?;
        }
        Ok(())
    });
    match saved {
        Ok(()) => true,
        Err(e) => {
            eprintln!("hersir: keeping the paired computers' new names failed: {e}");
            false
        }
    }
}

fn key32(bytes: &[u8]) -> Option<[u8; 32]> {
    bytes.try_into().ok()
}

fn unb64(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s.trim()).ok()
}

fn b64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Hersir Cloud's refusal of a relay call as a sentence (a 401 signs this computer out first; no plan says so).
fn refusal(st: &AppState, e: CloudError) -> String {
    match e {
        CloudError::PlanRequired(_) => super::NO_PLAN.into(),
        e => crate::cloud::refused(st, e),
    }
}

// ---- on the host ----

/// A new pairing slot from Hersir Cloud (`POST /pairings`), with its secret, code and QR link. Needs the switch on and a
/// plan.
fn new_slot(st: &AppState) -> Result<HostPairing, String> {
    if !is_on(st) {
        return Err(TURN_ON_FIRST.into());
    }
    let signed = crate::cloud::signed(st)?;
    let slot = signed.api.create_pairing().map_err(|e| refusal(st, e))?;
    let me = st.db.device_id().to_string();
    let secret = Secret::generate().map_err(|e| e.to_string())?;
    let code = codes::code(&slot.pairing_id, &secret, &me).map_err(|e| e.to_string())?;
    let qr = codes::qr_link(&slot.pairing_id, &me, &secret);
    Ok(HostPairing {
        pairing_id: slot.pairing_id.to_ascii_lowercase(), secret, code, qr, expires_at: slot.expires_at,
        renew_at: renew_at(slot.expires_at, now()), joined: None, problem: None, kept: false, reading: false, again: false,
        ask_now: false,
    })
}

/// A new slot became the pairing this host offers (`new_id`): its asking starts, and the earlier one's stops and it is
/// cancelled on Hersir Cloud, unless it kept a phone (HT-174).
fn offered(st: &AppState, new_id: &str, old: Option<HostPairing>) {
    // the earlier pairing's asking stops
    st.remote.moved.notify_all();
    if let Some(old) = old.filter(|o| !o.kept) {
        cancel_quietly(st, &old.pairing_id);
    }
    asking(st, new_id);
    changed(st);
}

/// *Connect a phone* (`remote_pair_start`; *Add a device* before HT-174): a new pairing, its code and QR link. Needs the
/// switch on and a plan. An earlier pairing that waits is cancelled.
pub fn start(st: &AppState) -> Result<Pairing, String> {
    let p = new_slot(st)?;
    let (shown, id) = (p.shown(), p.pairing_id.clone());
    let old = lock(&st.remote.live).host_pairing.replace(p);
    offered(st, &id, old);
    Ok(shown)
}

/// HT-174, `remote_pair_renew`: the window asks for a new slot shortly before the one it shows runs out (its `renew_at`),
/// so its QR code never shows as expired. Only while that pairing is the one this host offers and nobody joined it
/// (its time over counts as nobody): the new slot takes its place and it is cancelled on Hersir Cloud, as *Show a new
/// code* does. A device that joined it, before or while the new slot was asked for, keeps it: the answer is that
/// pairing as it is, with its `joined` (or `connected` for a phone), and the new slot is cancelled again. A pairing that
/// is no longer offered (cancelled, replaced, or the switch turned off) is `PAIRING_ENDED`.
pub fn renew(st: &AppState, pairing_id: &str) -> Result<Pairing, String> {
    let id = pairing_id.trim().to_ascii_lowercase();
    match lock(&st.remote.live).host_pairing.as_ref() {
        Some(p) if p.pairing_id == id && !p.renewable() => return Ok(p.shown()),
        Some(p) if p.pairing_id == id => {}
        _ => return Err(PAIRING_ENDED.into()),
    }
    let p = new_slot(st)?;
    let (shown, new_id) = (p.shown(), p.pairing_id.clone());
    let swapped = {
        let mut live = lock(&st.remote.live);
        match live.host_pairing.as_ref() {
            Some(o) if o.pairing_id == id && o.renewable() => Ok(live.host_pairing.replace(p)),
            // a device joined meanwhile, or the pairing was answered, cancelled or replaced: the new slot isn't wanted
            other => Err(other.filter(|o| o.pairing_id == id).map(HostPairing::shown)),
        }
    };
    match swapped {
        Ok(old) => {
            offered(st, &new_id, old);
            Ok(shown)
        }
        Err(now_shown) => {
            cancel_quietly(st, &new_id);
            now_shown.ok_or_else(|| PAIRING_ENDED.into())
        }
    }
}

/// Who reads the device that joined a pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    /// `pairing.joined`.
    Event,
    /// The asking every 3 seconds (`ask_while_waiting`).
    Asking,
}

/// What a read of the device that joined came to.
enum Read {
    /// It found the device and checked its MAC: the window asks to add it, or the pairing ended on a MAC that doesn't
    /// match.
    Found,
    /// Nobody joined yet (404), or the pairing expired or was cancelled on Hersir Cloud.
    Nobody(CloudError),
    /// Hersir Cloud couldn't be asked, or refused.
    Failed(CloudError),
    /// Not read: the pairing no longer waits, or another read is under way.
    Skipped,
}

/// `pairing.joined`, Hersir Cloud's hint that a device joined a pairing: kept as heard (`Live::heard_joined`, for the
/// asking's log line), then the host reads that device (`read_join`), unless the asking found it already.
pub(crate) fn joined(st: &AppState, pairing_id: &str) {
    {
        let mut live = lock(&st.remote.live);
        live.heard_joined.push_back(pairing_id.to_string());
        while live.heard_joined.len() > HEARD_KEPT {
            live.heard_joined.pop_front();
        }
    }
    st.remote.moved.notify_all();
    // another computer's pairing, or one this host has its device of already
    if !lock(&st.remote.live).host_pairing.as_ref().is_some_and(|p| p.pairing_id == pairing_id && p.waits()) {
        return;
    }
    let Ok(signed) = crate::cloud::signed(st) else { return };
    match read_join(st, &signed, pairing_id, By::Event) {
        Read::Nobody(e) | Read::Failed(e) => eprintln!("hersir: reading the device that joined a pairing failed: {e}"),
        Read::Found | Read::Skipped => {}
    }
}

/// Reads the device that joined the host's pairing (`GET /pairings/{id}`) and checks its keys and MAC with the secret:
/// one that doesn't match ends the pairing, else the window asks to add the device. Only while the pairing waits and no
/// other read is under way, so whichever of `pairing.joined` and the asking reads the device first, the other then does
/// nothing and the window asks once (GA-383). The event that comes while the asking reads makes that read again when it
/// finds nobody yet: the device joined just after Hersir Cloud answered.
fn read_join(st: &AppState, signed: &crate::cloud::Signed, pairing_id: &str, by: By) -> Read {
    let secret = {
        let mut live = lock(&st.remote.live);
        let Some(p) = live.host_pairing.as_mut().filter(|p| p.pairing_id == pairing_id && p.waits()) else { return Read::Skipped };
        if p.reading {
            p.again |= by == By::Event;
            return Read::Skipped;
        }
        p.reading = true;
        p.again = false;
        p.secret.clone()
    };
    let join = loop {
        let read = signed.api.joined_pairing(pairing_id);
        let mut live = lock(&st.remote.live);
        // answered, cancelled or replaced meanwhile: its device isn't wanted any more
        let Some(p) = live.host_pairing.as_mut().filter(|p| p.pairing_id == pairing_id) else { return Read::Skipped };
        if !p.waits() {
            p.reading = false;
            return Read::Skipped;
        }
        match read {
            Ok(j) => break j,
            Err(CloudError::NotFound { .. }) if std::mem::take(&mut p.again) => continue,
            Err(e) => {
                p.reading = false;
                return match e {
                    CloudError::NotFound { .. } => Read::Nobody(e),
                    e => Read::Failed(e),
                };
            }
        }
    };
    let ok = match (unb64(&join.box_pub).as_deref().and_then(key32), unb64(&join.sign_pub).as_deref().and_then(key32), unb64(&join.mac)) {
        (Some(bx), Some(sg), Some(mac)) => {
            let side = DeviceSide { device_id: &join.device_id, name: &join.name, kind: &join.kind, box_pub: &bx, sign_pub: &sg };
            codes::mac_matches(&mac, &codes::device_mac(&secret, pairing_id, &side))
        }
        _ => false,
    };
    // HT-174: a phone with a matching MAC is kept at once, with no question
    let phone = ok && join.kind == "web";
    {
        let mut live = lock(&st.remote.live);
        let Some(p) = live.host_pairing.as_mut().filter(|p| p.pairing_id == pairing_id) else { return Read::Skipped };
        if !p.waits() {
            p.reading = false;
            return Read::Skipped;
        }
        // a phone's read lasts until it is kept, so nothing else reads, renews or answers its pairing meanwhile
        if !phone {
            p.reading = false;
            if ok {
                p.joined = Some(join.clone());
            } else {
                p.problem = Some(DEVICE_MISMATCH.into());
            }
        }
    }
    if phone {
        keep_phone(st, pairing_id, &secret, join);
    } else if !ok {
        cancel_quietly(st, pairing_id);
    }
    st.remote.moved.notify_all();
    changed(st);
    Read::Found
}

/// Why `keep` didn't keep a device.
enum NotKept {
    /// Hersir Cloud no longer has the pairing (404: it expired or was cancelled), or the device's keys aren't 32 bytes.
    Ended,
    /// Another refusal, as the window says it.
    Failed(String),
}

/// Confirms the host's pairing on Hersir Cloud with the host's MAC (`POST /pairings/{id}/confirm`) and keeps the device
/// that joined it with what it may do (`scope`), both ways for a desktop, then joins its channel: Add's work (`answer`),
/// and HT-174's for a phone at once (`keep_phone`). The host's pairing itself, and telling the window (`told_kept`), are
/// the caller's.
fn keep(st: &AppState, pairing_id: &str, secret: &Secret, join: &Join, scope: &str) -> Result<(), NotKept> {
    let (Some(dbox), Some(dsign)) = (unb64(&join.box_pub).as_deref().and_then(key32), unb64(&join.sign_pub).as_deref().and_then(key32)) else {
        return Err(NotKept::Ended);
    };
    let signed = crate::cloud::signed(st).map_err(NotKept::Failed)?;
    let me = st.db.device_id().to_string();
    let (hbox, hsign) = (signed.keys.box_pub(), signed.keys.sign_pub());
    let both_ways = join.kind == "desktop";
    let device_side = DeviceSide { device_id: &join.device_id, name: &join.name, kind: &join.kind, box_pub: &dbox, sign_pub: &dsign };
    let mac = codes::host_mac(secret, pairing_id, &HostSide { host_id: &me, box_pub: &hbox, sign_pub: &hsign }, &device_side, both_ways);
    let confirm = Confirm { host_box_pub: b64(&hbox), host_sign_pub: b64(&hsign), mac: b64(&mac), both_ways };
    match signed.api.confirm_pairing(pairing_id, &confirm) {
        Ok(()) => {}
        Err(CloudError::NotFound { .. }) => return Err(NotKept::Ended),
        Err(e) => return Err(NotKept::Failed(refusal(st, e))),
    }
    let device_id = join.device_id.to_ascii_lowercase();
    save_device(st, &DeviceRow {
        device_id: device_id.clone(), name: join.name.clone(), kind: join.kind.clone(), box_pub: dbox.to_vec(), sign_pub: dsign.to_vec(),
        scope: scope.into(), push_on: false, paired_at: now(), last_seen_at: None, removed_at: None,
    }).map_err(NotKept::Failed)?;
    if both_ways {
        save_host(st, &HostRow {
            host_id: device_id.clone(), name: join.name.clone(), box_pub: dbox.to_vec(), sign_pub: dsign.to_vec(), paired_at: now(),
            directory_json: None, directory_at: None,
        }).map_err(NotKept::Failed)?;
    }
    let mut live = lock(&st.remote.live);
    live.marks.remove(&device_id);
    live.outbox.push(Out::Subscribe(doorbell::channel(&me, &device_id)));
    Ok(())
}

/// After `keep`, and after the caller changed the host's pairing: the window hears it (`remote-changed`, `hosts-changed`),
/// and the sessions see the device.
fn told_kept(st: &AppState) {
    st.remote.moved.notify_all();
    changed(st);
    hosts_changed(st);
    noise::presence_moved(st);
}

/// HT-174: a phone (`web`) joined the host's pairing with a MAC that matches the secret, so it was in front of this
/// computer (and Hersir Cloud lets only a device of the same account join): it is kept at once as Add keeps a device,
/// `full`, with no question, and the window shows *Phone connected* with its name (the pairing's `connected`). A
/// pairing Hersir Cloud no longer has ended (`PAIRING_ENDED`, or its time over); any other refusal leaves the question
/// *Add iPhone to PC?*, whose Add tries again.
fn keep_phone(st: &AppState, pairing_id: &str, secret: &Secret, join: Join) {
    let kept = keep(st, pairing_id, secret, &join, "full");
    if let Err(NotKept::Failed(e)) = &kept {
        eprintln!("hersir: keeping the phone that joined a pairing failed, so the window asks to add it: {e}");
    }
    {
        let mut live = lock(&st.remote.live);
        // cancelled or replaced meanwhile: a phone kept stays in Your devices all the same
        if let Some(p) = live.host_pairing.as_mut().filter(|p| p.pairing_id == pairing_id) {
            p.reading = false;
            match &kept {
                Ok(()) => {
                    p.joined = Some(join);
                    p.kept = true;
                    p.problem = None;
                }
                Err(NotKept::Ended) => {
                    if p.problem.is_none() {
                        p.problem = Some(PAIRING_ENDED.into());
                    }
                }
                Err(NotKept::Failed(_)) => {
                    if p.problem.is_none() {
                        p.joined = Some(join);
                    }
                }
            }
        }
    }
    if kept.is_ok() {
        told_kept(st);
    }
}

/// Starts the asking for the pairing the host just offered (`ask_while_waiting`), on a thread of its own.
fn asking(st: &AppState, pairing_id: &str) {
    let (st, id) = (st.clone(), pairing_id.to_string());
    let started = std::thread::Builder::new().name("hersir-remote-pairing".into()).spawn(move || ask_while_waiting(&st, &id));
    if let Err(e) = started {
        eprintln!("hersir: asking Hersir Cloud about a pairing can't start, so only its pairing.joined event shows a device: {e}");
    }
}

/// While the host's pairing waits (no device joined, nothing ended it): asks Hersir Cloud whether a device joined it
/// (`GET /pairings/{id}`, where 404 means nobody yet) every 3 seconds, and at once when the doorbell joins the account's
/// channel again (`ask_now`), as a device asks for the host's answer. `pairing.joined` is only Hersir Cloud's hint
/// (GA-383): one lost while the connection to Reverb dropped, or one Hersir Cloud couldn't send, left the pairing waiting
/// until it ran out. A device it finds goes the event's way (`read_join`); when its event doesn't come within
/// `EVENT_GRACE` after, the log says so (`FOUND_BY_ASKING`). It stops when the pairing ends: a device found, Add or
/// Cancel, a new code, its 5 minutes over, the switch turned off, or Hersir quitting (`remote::stop`).
fn ask_while_waiting(st: &AppState, pairing_id: &str) {
    let mut next = Instant::now() + ASK_EVERY;
    let mut told = false;
    // this computer's token and keys, read once (as `pair_now` does) and again after Hersir Cloud refused the token
    let mut signed: Option<crate::cloud::Signed> = None;
    loop {
        let mut at_once = false;
        let ended = super::wait_until(st, next.saturating_duration_since(Instant::now()), |live| {
            match live.host_pairing.as_mut().filter(|p| p.pairing_id == pairing_id) {
                Some(p) if p.waits() && p.expires_at >= now() => {
                    at_once = std::mem::take(&mut p.ask_now);
                    at_once
                }
                _ => true,
            }
        }) && !at_once;
        if ended || !is_on(st) {
            return;
        }
        if signed.is_none() {
            signed = crate::cloud::signed(st).ok();
        }
        let read = match signed.as_ref() {
            Some(s) => read_join(st, s, pairing_id, By::Asking),
            // not signed in: nothing to ask with until it is
            None => Read::Skipped,
        };
        next = Instant::now() + ASK_EVERY;
        match read {
            Read::Found => {
                // its event may be on its way still: then it wasn't lost
                let came = super::wait_until(st, EVENT_GRACE, |live| live.heard_joined.iter().any(|id| id == pairing_id));
                if !came {
                    crate::logs::line(FOUND_BY_ASKING);
                }
                return;
            }
            Read::Failed(e) => {
                match &e {
                    CloudError::SlowDown { retry_after: Some(wait), .. } => {
                        next = Instant::now() + (*wait).clamp(ASK_EVERY, Duration::from_secs(60));
                    }
                    // a token renewed or signed in again meanwhile: read the one there is now
                    CloudError::SignedOut(_) | CloudError::Removed(_) => signed = None,
                    _ => {}
                }
                if !told {
                    eprintln!("hersir: asking Hersir Cloud whether a device joined a pairing failed, it asks again: {e}");
                    told = true;
                }
            }
            Read::Nobody(_) | Read::Skipped => {}
        }
    }
}

/// The doorbell joined the account's channel again (GA-383): a `pairing.joined` sent while it was away is lost, so the
/// host's waiting pairing is asked about at once.
pub(crate) fn ask_now(st: &AppState) {
    let asked = match lock(&st.remote.live).host_pairing.as_mut() {
        Some(p) if p.waits() => {
            p.ask_now = true;
            true
        }
        _ => false,
    };
    if asked {
        st.remote.moved.notify_all();
    }
}

/// The host's pairing with that id, taken: it is no longer offered, and its asking stops.
fn take_offered(st: &AppState, pairing_id: &str) -> Option<HostPairing> {
    let taken = {
        let mut live = lock(&st.remote.live);
        if live.host_pairing.as_ref().is_some_and(|p| p.pairing_id == pairing_id) { live.host_pairing.take() } else { None }
    };
    if taken.is_some() {
        st.remote.moved.notify_all();
    }
    taken
}

/// *Add* or *Cancel* on the joined device's question (`remote_pair_answer`): Add keeps the device with what it may do
/// (`scope`: "full" or "board") and confirms the pairing, both ways when the device is a desktop. HT-174: a phone kept at
/// once needs neither: Add and Cancel both only let its pairing go (*Phone connected* closes), and it stays kept.
pub fn answer(st: &AppState, pairing_id: &str, add: bool, scope: &str) -> Result<RemoteStatus, String> {
    let pairing_id = pairing_id.trim().to_ascii_lowercase();
    if !add {
        let taken = take_offered(st, &pairing_id);
        if !taken.is_some_and(|p| p.kept) {
            cancel_quietly(st, &pairing_id);
        }
        changed(st);
        return Ok(super::status(st));
    }
    if !matches!(scope, "full" | "board") {
        return Err("What a device may do is \"full\" or \"board\".".into());
    }
    if lock(&st.remote.live).host_pairing.as_ref().is_some_and(|p| p.pairing_id == pairing_id && p.kept) {
        take_offered(st, &pairing_id);
        changed(st);
        return Ok(super::status(st));
    }
    if !is_on(st) {
        return Err(TURN_ON_FIRST.into());
    }
    let (secret, join) = match lock(&st.remote.live).host_pairing.as_ref() {
        Some(p) if p.pairing_id == pairing_id && p.expires_at < now() => return Err(CODE_EXPIRED.into()),
        Some(HostPairing { pairing_id: id, secret, joined: Some(j), .. }) if *id == pairing_id => (secret.clone(), j.clone()),
        _ => return Err(PAIRING_ENDED.into()),
    };
    match keep(st, &pairing_id, &secret, &join, scope) {
        Ok(()) => {}
        Err(NotKept::Ended) => {
            lock(&st.remote.live).host_pairing = None;
            st.remote.moved.notify_all();
            changed(st);
            return Err(PAIRING_ENDED.into());
        }
        Err(NotKept::Failed(e)) => return Err(e),
    }
    lock(&st.remote.live).host_pairing = None;
    told_kept(st);
    Ok(super::status(st))
}

/// `remote_pair_cancel`: the host's pairing with that id; else the pairing this device joined and waits on (`host_pair`),
/// whatever id is given, since a device knows its pairing only from the code. HT-174: a pairing that kept a phone is
/// only let go here (closing *Phone connected*), never cancelled on Hersir Cloud: the phone stays kept.
pub fn cancel(st: &AppState, pairing_id: &str) -> Result<(), String> {
    let mut id = pairing_id.trim().to_ascii_lowercase();
    let mut kept = false;
    {
        let mut live = lock(&st.remote.live);
        if live.host_pairing.as_ref().is_some_and(|p| p.pairing_id == id) {
            kept = live.host_pairing.take().is_some_and(|p| p.kept);
        } else if let Some(p) = live.device_pairing.as_mut() {
            p.cancelled = true;
            id = p.pairing_id.clone();
        }
    }
    st.remote.moved.notify_all();
    if !id.is_empty() && !kept {
        cancel_quietly(st, &id);
    }
    changed(st);
    Ok(())
}

/// `DELETE /pairings/{id}`, when Hersir Cloud can be reached.
pub(crate) fn cancel_quietly(st: &AppState, pairing_id: &str) {
    if let Ok(s) = crate::cloud::signed(st)
        && let Err(e) = s.api.cancel_pairing(pairing_id)
        && !matches!(e, CloudError::NotFound { .. })
    {
        eprintln!("hersir: cancelling a pairing on Hersir Cloud failed: {e}");
    }
}

/// What *Remove* says when the device is removed here but Hersir Cloud couldn't be told yet (GA-380). Word for word.
pub const REMOVED_HERE: &str = "Removed here. Hersir Cloud is told as soon as it can be reached.";

/// This computer's setting (`scope::THIS_COMPUTER`): the devices removed here whose pair Hersir Cloud wasn't told to
/// remove yet (GA-380), as a list of ids.
pub const UNPAIR_KEY: &str = "remote_unpair_pending";

/// The devices removed here whose pair Hersir Cloud still has to remove (`UNPAIR_KEY`).
pub fn unpair_pending(st: &AppState) -> Vec<String> {
    gizai_core::settings::get::<Vec<String>>(&st.db, UNPAIR_KEY).ok().flatten().unwrap_or_default()
}

/// Changes that list, one change at a time.
fn change_unpair_pending(st: &AppState, change: impl FnOnce(&mut Vec<String>)) {
    let _one = lock(&st.remote.unpairing);
    let mut ids = unpair_pending(st);
    let before = ids.clone();
    change(&mut ids);
    if ids != before
        && let Err(e) = gizai_core::settings::set(&st.db, UNPAIR_KEY, &ids)
    {
        eprintln!("hersir: keeping the devices Hersir Cloud still has to hear about failed: {e}");
    }
}

/// Whether Hersir Cloud's answer to `DELETE /pairs/…` means it can't be reached now (or this computer isn't signed in),
/// so it is told later; any other refusal won't pass by itself.
fn try_later(e: &CloudError) -> bool {
    match e {
        CloudError::Network(_) | CloudError::SlowDown { .. } | CloudError::SignedOut(_) => true,
        CloudError::Server { status, .. } => *status >= 500,
        _ => false,
    }
}

/// `DELETE /pairs/{this host}/{device}`: done (or the pair was gone already), or the error. Not signed in here is
/// `SignedOut` too: Hersir Cloud hears about it after the next sign-in.
fn unpair(st: &AppState, device_id: &str) -> Result<(), CloudError> {
    let signed = crate::cloud::signed(st).map_err(CloudError::SignedOut)?;
    let me = st.db.device_id().to_string();
    match signed.api.remove_pair(&me, device_id) {
        Ok(()) | Err(CloudError::NotFound { .. }) => Ok(()),
        Err(e @ CloudError::SignedOut(_)) => {
            // Hersir Cloud's 401 signs this computer out, as with any of its calls
            let _ = crate::cloud::refused(st, e.clone());
            Err(e)
        }
        Err(e) => Err(e),
    }
}

/// `remote_remove_device` (GA-380: here first): the device's session ends at once with `bye` `removed`, it is marked
/// removed (its keys no longer open a session, and it stays listed nowhere) and its channel is left; then Hersir Cloud
/// removes their pair (`DELETE /pairs/{host}/{device}`), so Reverb refuses its channel. When Hersir Cloud can't be
/// reached, it is told once it can (`tell_unpaired`, when the doorbell connects and with each `reconcile`), and the
/// answer is `REMOVED_HERE`.
pub fn remove_device(st: &AppState, id: &str) -> Result<RemoteStatus, String> {
    let id = id.trim().to_ascii_lowercase();
    if device(st, &id).is_none() {
        return Err("That device isn't paired with this computer.".into());
    }
    let me = st.db.device_id().to_string();
    // marked first, so no frame of the device starts a session from now on
    mark_removed(st, &id);
    noise::end_hosted(st, &id, Some("removed"));
    lock(&st.remote.live).outbox.push(Out::Unsubscribe(doorbell::channel(&me, &id)));
    changed(st);
    match unpair(st, &id) {
        Ok(()) => Ok(super::status(st)),
        Err(e) if try_later(&e) => {
            eprintln!("hersir: removing a device's pair on Hersir Cloud failed, it is told later: {e}");
            change_unpair_pending(st, |ids| {
                if !ids.contains(&id) {
                    ids.push(id.clone());
                }
            });
            Err(REMOVED_HERE.into())
        }
        Err(e) => Err(refusal(st, e)),
    }
}

/// Tells Hersir Cloud about the devices removed here while it couldn't be reached (`UNPAIR_KEY`, GA-380): each pair it
/// removes, or that was gone already, leaves the list; one it refuses for good leaves it too, with a line in the log, as
/// does a device that was paired again meanwhile (its new pair stays).
pub(crate) fn tell_unpaired(st: &AppState) {
    let pending = unpair_pending(st);
    if pending.is_empty() {
        return;
    }
    let mut done = vec![];
    for id in pending {
        if device(st, &id).is_some_and(|d| d.removed_at.is_none()) {
            done.push(id);
            continue;
        }
        match unpair(st, &id) {
            Ok(()) => done.push(id),
            Err(e) if try_later(&e) => {}
            Err(e) => {
                eprintln!("hersir: Hersir Cloud refused to remove a device's pair: {e}");
                done.push(id);
            }
        }
    }
    if !done.is_empty() {
        change_unpair_pending(st, |ids| ids.retain(|i| !done.contains(i)));
    }
}

/// Every second: a pairing's 5 minutes, and a phone's request's 2 (HT-148).
pub(crate) fn tick(st: &AppState) {
    let mut moved = false;
    {
        let mut live = lock(&st.remote.live);
        // HT-148: a phone's request after its 2 minutes: the window's question goes
        let before = live.requests.len();
        let at = now();
        live.requests.retain(|r| r.expires_at >= at);
        moved |= live.requests.len() != before;
        // HT-174: a pairing that kept a phone stays Phone connected
        if let Some(p) = live.host_pairing.as_mut()
            && p.expires_at < now()
            && p.problem.is_none()
            && !p.kept
        {
            p.problem = Some(CODE_EXPIRED.into());
            moved = true;
        }
    }
    if moved {
        st.remote.moved.notify_all();
        changed(st);
    }
}

// ---- HT-148: a signed-in phone's request ----

/// A signed-in phone's request this computer asks about (`Live::requests`): the phone, its keys as Hersir Cloud passed
/// them on, the two numbers they and this computer's keys make, and when it ends.
pub(crate) struct PhoneRequest {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub kind: String,
    box_pub: [u8; 32],
    sign_pub: [u8; 32],
    numbers: [u16; 2],
    pub expires_at: i64,
}

impl PhoneRequest {
    pub(crate) fn shown(&self) -> super::PairRequest {
        super::PairRequest {
            id: self.id.clone(), device_id: self.device_id.clone(), name: self.name.clone(),
            numbers: self.numbers.map(codes::number_text), expires_at: self.expires_at,
        }
    }
}

/// How many phones' requests are kept at once: the oldest goes for a newer one.
pub const REQUESTS_KEPT: usize = 4;
/// What Add or Not this phone says when the request ended (its 2 minutes, or Hersir Cloud no longer has it). Word for
/// word.
pub const REQUEST_ENDED: &str = "This phone's request has ended. Ask again on the phone.";

/// A name as the window shows it: without control characters, trimmed, at most 255 characters; "A phone" when empty.
fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(255).collect();
    if name.trim().is_empty() { "A phone".into() } else { name.trim().to_string() }
}

/// `pairing.requested`: a signed-in phone asks this computer to add it. Only while *Use from other devices* is on: the
/// request is read (`GET /pairings/requests/{id}`), its two numbers worked out from both sides' keys, and the window asks
/// (`remote-changed`, the status's `request`). One that is asked about already, or can't be read, changes nothing. On a
/// thread of its own, so the doorbell goes on meanwhile.
pub(crate) fn requested(st: &AppState, id: &str) {
    let (st, id) = (st.clone(), id.trim().to_ascii_lowercase());
    let started = std::thread::Builder::new().name("hersir-remote-request".into()).spawn(move || {
        if let Err(e) = read_request(&st, &id) {
            eprintln!("hersir: reading a phone's request to pair failed: {e}");
        }
    });
    if let Err(e) = started {
        eprintln!("hersir: a phone's request to pair can't be read: {e}");
    }
}

fn read_request(st: &AppState, id: &str) -> Result<(), String> {
    if !is_on(st) || id.is_empty() || lock(&st.remote.live).requests.iter().any(|r| r.id == id) {
        return Ok(());
    }
    let signed = crate::cloud::signed(st)?;
    let r = signed.api.pairing_request(id).map_err(|e| e.to_string())?;
    let (Some(bx), Some(sg)) = (unb64(&r.phone_x25519_pub).as_deref().and_then(key32), unb64(&r.phone_ed25519_pub).as_deref().and_then(key32)) else {
        return Err("its keys aren't 32 bytes each".into());
    };
    let device_id = r.phone_device_id.trim().to_ascii_lowercase();
    let me = st.db.device_id().to_ascii_lowercase();
    if device_id.is_empty() || device_id == me {
        return Err("it names no other device".into());
    }
    // its kind as the account lists it: a phone is `web`
    let kind = signed.api.devices().ok().and_then(|all| all.into_iter().find(|d| d.id.eq_ignore_ascii_case(&device_id)).map(|d| d.kind))
        .filter(|k| k == "desktop").unwrap_or_else(|| "web".into());
    let numbers = codes::pairing_numbers(&signed.keys.box_pub(), &signed.keys.sign_pub(), &bx, &sg);
    let expires_at = if r.expires_at > 0 { r.expires_at } else { now() + codes::REQUEST_MS };
    if expires_at < now() || !is_on(st) {
        return Ok(());
    }
    {
        let mut live = lock(&st.remote.live);
        if live.requests.iter().any(|x| x.id == id) {
            return Ok(());
        }
        live.requests.push(PhoneRequest {
            id: id.to_string(), device_id, name: clean_name(&r.phone_name), kind, box_pub: bx, sign_pub: sg, numbers, expires_at,
        });
        while live.requests.len() > REQUESTS_KEPT {
            live.requests.remove(0);
        }
    }
    changed(st);
    // the window asks; out of sight, a notification says so, and a click shows the window
    if (st.desktop.away)() {
        let (name, host) = (clean_name(&r.phone_name), crate::cloud::computer_name(st));
        (st.desktop.show)(crate::notifications::Notice {
            kind: crate::notifications::Kind::PairRequest,
            title: format!("Add {name} to {host}?"),
            body: "Open Hersir and check that the phone shows the same two numbers.".into(),
            route: String::new(),
        });
    }
    Ok(())
}

/// Every phone's request this computer asks about now, the first that came first (the status shows only the first).
pub fn requests(st: &AppState) -> Vec<super::PairRequest> {
    lock(&st.remote.live).requests.iter().map(PhoneRequest::shown).collect()
}

/// Whether Hersir Cloud's refusal of an answer means the request is gone: answered already, or its 2 minutes over
/// (`410 expired`).
fn request_gone(e: &CloudError) -> bool {
    matches!(e, CloudError::NotFound { .. } | CloudError::Server { status: 404 | 410, .. })
}

/// `remote_pair_request_answer`: Add (`add` true) or Not this phone on a phone's request. The answer goes to Hersir Cloud
/// first (`POST /pairings/requests/{id}/answer`), which makes the pair on Add and tells the phone either way; then Add
/// keeps the phone here as a device paired with this computer (`full`, as every new device since GA-381) and joins its
/// channel. A request that ended is `REQUEST_ENDED`.
pub fn answer_request(st: &AppState, id: &str, add: bool) -> Result<RemoteStatus, String> {
    let id = id.trim().to_ascii_lowercase();
    let ended = |st: &AppState| {
        lock(&st.remote.live).requests.retain(|r| r.id != id);
        changed(st);
        Err(REQUEST_ENDED.to_string())
    };
    let found = lock(&st.remote.live).requests.iter().find(|r| r.id == id)
        .map(|r| (r.device_id.clone(), r.name.clone(), r.kind.clone(), r.box_pub, r.sign_pub, r.expires_at));
    let Some((device_id, name, kind, bx, sg, expires_at)) = found else { return Err(REQUEST_ENDED.into()) };
    if expires_at < now() {
        return ended(st);
    }
    if add && !is_on(st) {
        return Err(TURN_ON_FIRST.into());
    }
    let signed = crate::cloud::signed(st)?;
    match signed.api.answer_pairing_request(&id, add) {
        Ok(()) => {}
        Err(e) if request_gone(&e) => return ended(st),
        Err(e) => return Err(refusal(st, e)),
    }
    lock(&st.remote.live).requests.retain(|r| r.id != id);
    if add {
        save_device(st, &DeviceRow {
            device_id: device_id.clone(), name, kind, box_pub: bx.to_vec(), sign_pub: sg.to_vec(), scope: "full".into(), push_on: false,
            paired_at: now(), last_seen_at: None, removed_at: None,
        })?;
        let me = st.db.device_id().to_string();
        {
            let mut live = lock(&st.remote.live);
            live.marks.remove(&device_id);
            live.outbox.push(Out::Subscribe(doorbell::channel(&me, &device_id)));
        }
        st.remote.moved.notify_all();
        noise::presence_moved(st);
    }
    changed(st);
    Ok(super::status(st))
}

// ---- on the device ----

/// `pairing.confirmed`: the device waiting on this pairing reads the host's answer.
pub(crate) fn confirmed(st: &AppState, pairing_id: &str) {
    if let Some(p) = lock(&st.remote.live).device_pairing.as_mut().filter(|p| p.pairing_id == pairing_id) {
        p.confirmed = true;
    }
    st.remote.moved.notify_all();
}

/// Which computer of the account showed a code: the one `host_id` names (*Add a computer*'s), else the one the code's
/// hint points at (online first). Its id and name; "the other computer" when it can't be told.
fn guess_host(st: &AppState, code: &codes::Code, host_id: Option<&str>) -> (Option<String>, String) {
    let me = st.db.device_id().to_string();
    let devices = crate::cloud::signed(st).ok().and_then(|s| s.api.devices().ok()).unwrap_or_default();
    let named = |id: &str| devices.iter().find(|d| d.id.eq_ignore_ascii_case(id)).map(|d| d.name.clone());
    if let Some(id) = host_id {
        return (Some(id.to_ascii_lowercase()), named(id).unwrap_or_else(|| "the other computer".into()));
    }
    let mut fits: Vec<_> = devices.iter()
        .filter(|d| d.kind == "desktop" && !d.id.eq_ignore_ascii_case(&me) && d.revoked_at.is_none() && codes::host_hint(&d.id) == code.host_hint)
        .collect();
    fits.sort_by_key(|d| (!(d.online && d.remote_on), !d.online));
    match fits.first() {
        Some(d) => (Some(d.id.to_ascii_lowercase()), d.name.clone()),
        None => (None, "the other computer".into()),
    }
}

/// When a pairing's 5 minutes end, from its id (a UUIDv7's first 48 bits are when it was made, in ms).
fn pairing_ends(pairing_id: &str) -> i64 {
    let made = codes::uuid_bytes(pairing_id).map(|b| {
        let mut ms = [0u8; 8];
        ms[2..].copy_from_slice(&b[..6]);
        i64::from_be_bytes(ms)
    });
    let n = now();
    // a clock far off, or an id that isn't a UUIDv7: the 5 minutes from now
    match made {
        Some(m) if (n - 10 * 60 * 1000..=n + 60 * 1000).contains(&m) => m + codes::PAIRING_MS,
        _ => n + codes::PAIRING_MS,
    }
}

/// `host_pair` (on a device, *Add a computer*): joins the pairing the code names, waits for the host's Add (at most the
/// pairing's 5 minutes), checks the host's MAC, and keeps the host (and, both ways, the host as its device). The hosts,
/// with this one connected or connecting.
pub fn pair(st: &AppState, typed: &str, host_id: Option<&str>) -> Result<Vec<Host>, String> {
    let code = codes::parse_code(typed).map_err(|e| e.to_string())?;
    let signed = crate::cloud::signed(st)?;
    let (_, host_name) = guess_host(st, &code, host_id);
    let me = st.db.device_id().to_string();
    let name = crate::cloud::computer_name(st);
    let (bx, sg) = (signed.keys.box_pub(), signed.keys.sign_pub());
    let side = DeviceSide { device_id: &me, name: &name, kind: "desktop", box_pub: &bx, sign_pub: &sg };
    let mac = codes::device_mac(&code.secret, &code.pairing_id, &side);
    let join = Join { device_id: me.clone(), name: name.clone(), kind: "desktop".into(), box_pub: b64(&bx), sign_pub: b64(&sg), mac: b64(&mac) };
    lock(&st.remote.live).device_pairing = Some(DevicePairing { pairing_id: code.pairing_id.clone(), confirmed: false, cancelled: false });
    let out = pair_now(st, &signed, &code, &join, &host_name, &side);
    lock(&st.remote.live).device_pairing = None;
    match out {
        Ok(host_id) => {
            lock(&st.remote.live).marks.remove(&host_id);
            hosts_changed(st);
            changed(st);
            noise::presence_moved(st);
            // the session starts at once while the host is online: wait a moment for it
            super::wait_until(st, Duration::from_secs(5), |live| live.device_sessions.get(&host_id).is_some_and(|s| s.is_up())
                || !live.online.contains_key(&host_id));
            Ok(super::host_list(st))
        }
        Err(e) => Err(e),
    }
}

fn pair_now(st: &AppState, signed: &crate::cloud::Signed, code: &codes::Code, join: &Join, host_name: &str, side: &DeviceSide)
    -> Result<String, String> {
    match signed.api.join_pairing(&code.pairing_id, join) {
        Ok(()) => {}
        Err(CloudError::NotFound { .. }) => return Err(expired(host_name)),
        Err(e) => return Err(refusal(st, e)),
    }
    let ends = pairing_ends(&code.pairing_id);
    let confirmation = loop {
        let cancelled = |live: &mut super::Live| live.device_pairing.as_ref().is_none_or(|p| p.cancelled);
        super::wait_until(st, Duration::from_secs(3), |live| cancelled(live) || live.device_pairing.as_ref().is_some_and(|p| p.confirmed));
        if cancelled(&mut lock(&st.remote.live)) {
            return Err("The pairing was cancelled.".into());
        }
        match signed.api.pairing_confirmation(&code.pairing_id) {
            Ok(c) => break c,
            Err(CloudError::NotFound { .. }) if now() < ends + 5_000 => continue,
            Err(CloudError::NotFound { .. }) => return Err(expired(host_name)),
            Err(e) => return Err(refusal(st, e)),
        }
    };
    let host_id = confirmation.host_id.to_ascii_lowercase();
    let devices = signed.api.devices().unwrap_or_default();
    let name = devices.iter().find(|d| d.id.eq_ignore_ascii_case(&host_id)).map(|d| d.name.clone()).unwrap_or_else(|| host_name.to_string());
    let (Some(hbox), Some(hsign), Some(mac)) = (
        unb64(&confirmation.host_box_pub).as_deref().and_then(key32),
        unb64(&confirmation.host_sign_pub).as_deref().and_then(key32),
        unb64(&confirmation.mac),
    ) else {
        let _ = signed.api.remove_pair(&host_id, &side.device_id.to_ascii_lowercase());
        return Err(host_mismatch(&name));
    };
    let host_side = HostSide { host_id: &host_id, box_pub: &hbox, sign_pub: &hsign };
    let both_ways = if codes::mac_matches(&mac, &codes::host_mac(&code.secret, &code.pairing_id, &host_side, side, true)) {
        true
    } else if codes::mac_matches(&mac, &codes::host_mac(&code.secret, &code.pairing_id, &host_side, side, false)) {
        false
    } else {
        // someone else's keys: the pair Hersir Cloud made goes again
        let _ = signed.api.remove_pair(&host_id, &side.device_id.to_ascii_lowercase());
        let _ = signed.api.remove_pair(&side.device_id.to_ascii_lowercase(), &host_id);
        return Err(host_mismatch(&name));
    };
    save_host(st, &HostRow {
        host_id: host_id.clone(), name: name.clone(), box_pub: hbox.to_vec(), sign_pub: hsign.to_vec(), paired_at: now(),
        directory_json: None, directory_at: None,
    })?;
    if both_ways {
        // the host uses this computer's projects too: everything a remote device may, as the person pairing here chose
        save_device(st, &DeviceRow {
            device_id: host_id.clone(), name, kind: "desktop".into(), box_pub: hbox.to_vec(), sign_pub: hsign.to_vec(),
            scope: "full".into(), push_on: false, paired_at: now(), last_seen_at: None, removed_at: None,
        })?;
        if is_on(st) {
            let me = st.db.device_id().to_string();
            lock(&st.remote.live).outbox.push(Out::Subscribe(doorbell::channel(&me, &host_id)));
        }
    }
    Ok(host_id)
}
