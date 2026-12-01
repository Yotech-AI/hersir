//! Pairing a device with this host, and this computer with a host (GA-325; research 3.13; PROTOCOL.md, *Pairing*), and
//! the tables that keep them: `remote_devices` (on a host, the devices paired with it, with the keys pinned at pairing
//! and what each may do) and `remote_hosts` (on a device, the hosts it is paired with).
//!
//! 1. **The host** (*Add a device*, `start`): needs the switch on. It asks Hersir Cloud for a pairing (`POST /pairings`,
//!    5 minutes), makes the secret, and shows the QR link and the `HP-` code (`gizai_cloud_client::pairing`).
//! 2. **The device** (`pair`, from the typed code): joins with its name, kind, keys and MAC, and waits for the host.
//! 3. **The host** hears `pairing.joined`, reads the device's keys and checks its MAC (`joined`): one that doesn't match
//!    ends the pairing. Else the window asks *Add MacBook to PC?* with *What it may do*.
//! 4. **Add** (`answer`): the host keeps the device and confirms with its own MAC, both ways for a desktop. The device
//!    hears `pairing.confirmed`, checks the host's MAC and keeps the host, and with both ways the host as its device too.
//!
//! **Remove** (`remove_device`, GA-380) works here first: the device's session ends and it is marked removed at once, then
//! Hersir Cloud removes the pair; while it can't be reached, it is told once it can (`tell_unpaired`).
use std::time::Duration;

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
    joined: Option<Join>,
    problem: Option<String>,
}

impl HostPairing {
    pub(crate) fn shown(&self) -> Pairing {
        Pairing {
            pairing_id: self.pairing_id.clone(),
            qr: self.qr.clone(),
            code: self.code.clone(),
            expires_at: self.expires_at,
            joined: self.joined.as_ref().map(|j| Joined { device_id: j.device_id.clone(), name: j.name.clone(), kind: j.kind.clone() }),
            problem: self.problem.clone(),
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

/// *Add a device* (`remote_pair_start`): a new pairing, its code and QR link. Needs the switch on and a plan. An earlier
/// pairing that waits is cancelled.
pub fn start(st: &AppState) -> Result<Pairing, String> {
    if !is_on(st) {
        return Err(TURN_ON_FIRST.into());
    }
    let signed = crate::cloud::signed(st)?;
    let slot = signed.api.create_pairing().map_err(|e| refusal(st, e))?;
    let me = st.db.device_id().to_string();
    let secret = Secret::generate().map_err(|e| e.to_string())?;
    let code = codes::code(&slot.pairing_id, &secret, &me).map_err(|e| e.to_string())?;
    let qr = codes::qr_link(&slot.pairing_id, &me, &secret);
    let p = HostPairing { pairing_id: slot.pairing_id.to_ascii_lowercase(), secret, code, qr, expires_at: slot.expires_at, joined: None, problem: None };
    let shown = p.shown();
    let old = lock(&st.remote.live).host_pairing.replace(p);
    if let Some(old) = old {
        cancel_quietly(st, &old.pairing_id);
    }
    changed(st);
    Ok(shown)
}

/// `pairing.joined`: the device's keys and MAC, checked with the secret. One that doesn't match ends the pairing.
pub(crate) fn joined(st: &AppState, pairing_id: &str) {
    let secret = match lock(&st.remote.live).host_pairing.as_ref() {
        Some(p) if p.pairing_id == pairing_id && p.joined.is_none() && p.problem.is_none() => p.secret.clone(),
        _ => return,
    };
    let Ok(signed) = crate::cloud::signed(st) else { return };
    let join = match signed.api.joined_pairing(pairing_id) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("gizai: reading the device that joined a pairing failed: {e}");
            return;
        }
    };
    let ok = match (unb64(&join.box_pub).as_deref().and_then(key32), unb64(&join.sign_pub).as_deref().and_then(key32), unb64(&join.mac)) {
        (Some(bx), Some(sg), Some(mac)) => {
            let side = DeviceSide { device_id: &join.device_id, name: &join.name, kind: &join.kind, box_pub: &bx, sign_pub: &sg };
            codes::mac_matches(&mac, &codes::device_mac(&secret, pairing_id, &side))
        }
        _ => false,
    };
    {
        let mut live = lock(&st.remote.live);
        let Some(p) = live.host_pairing.as_mut().filter(|p| p.pairing_id == pairing_id) else { return };
        if ok {
            p.joined = Some(join);
        } else {
            p.problem = Some(DEVICE_MISMATCH.into());
        }
    }
    if !ok {
        cancel_quietly(st, pairing_id);
    }
    st.remote.moved.notify_all();
    changed(st);
}

/// *Add* or *Cancel* on the joined device's question (`remote_pair_answer`): Add keeps the device with what it may do
/// (`scope`: "full" or "board") and confirms the pairing, both ways when the device is a desktop.
pub fn answer(st: &AppState, pairing_id: &str, add: bool, scope: &str) -> Result<RemoteStatus, String> {
    let pairing_id = pairing_id.trim().to_ascii_lowercase();
    if !add {
        if lock(&st.remote.live).host_pairing.as_ref().is_some_and(|p| p.pairing_id == pairing_id) {
            lock(&st.remote.live).host_pairing = None;
        }
        cancel_quietly(st, &pairing_id);
        changed(st);
        return Ok(super::status(st));
    }
    if !matches!(scope, "full" | "board") {
        return Err("What a device may do is \"full\" or \"board\".".into());
    }
    if !is_on(st) {
        return Err(TURN_ON_FIRST.into());
    }
    let (secret, join) = match lock(&st.remote.live).host_pairing.as_ref() {
        Some(p) if p.pairing_id == pairing_id && p.expires_at < now() => return Err(CODE_EXPIRED.into()),
        Some(HostPairing { pairing_id: id, secret, joined: Some(j), .. }) if *id == pairing_id => (secret.clone(), j.clone()),
        _ => return Err(PAIRING_ENDED.into()),
    };
    let (Some(dbox), Some(dsign)) = (unb64(&join.box_pub).as_deref().and_then(key32), unb64(&join.sign_pub).as_deref().and_then(key32)) else {
        return Err(PAIRING_ENDED.into());
    };
    let signed = crate::cloud::signed(st)?;
    let me = st.db.device_id().to_string();
    let (hbox, hsign) = (signed.keys.box_pub(), signed.keys.sign_pub());
    let both_ways = join.kind == "desktop";
    let device_side = DeviceSide { device_id: &join.device_id, name: &join.name, kind: &join.kind, box_pub: &dbox, sign_pub: &dsign };
    let mac = codes::host_mac(&secret, &pairing_id, &HostSide { host_id: &me, box_pub: &hbox, sign_pub: &hsign }, &device_side, both_ways);
    let confirm = Confirm { host_box_pub: b64(&hbox), host_sign_pub: b64(&hsign), mac: b64(&mac), both_ways };
    match signed.api.confirm_pairing(&pairing_id, &confirm) {
        Ok(()) => {}
        Err(CloudError::NotFound { .. }) => {
            lock(&st.remote.live).host_pairing = None;
            changed(st);
            return Err(PAIRING_ENDED.into());
        }
        Err(e) => return Err(refusal(st, e)),
    }
    let device_id = join.device_id.to_ascii_lowercase();
    save_device(st, &DeviceRow {
        device_id: device_id.clone(), name: join.name.clone(), kind: join.kind.clone(), box_pub: dbox.to_vec(), sign_pub: dsign.to_vec(),
        scope: scope.into(), push_on: false, paired_at: now(), last_seen_at: None, removed_at: None,
    })?;
    if both_ways {
        save_host(st, &HostRow {
            host_id: device_id.clone(), name: join.name.clone(), box_pub: dbox.to_vec(), sign_pub: dsign.to_vec(), paired_at: now(),
            directory_json: None, directory_at: None,
        })?;
    }
    {
        let mut live = lock(&st.remote.live);
        live.host_pairing = None;
        live.marks.remove(&device_id);
        live.outbox.push(Out::Subscribe(doorbell::channel(&me, &device_id)));
    }
    changed(st);
    hosts_changed(st);
    noise::presence_moved(st);
    Ok(super::status(st))
}

/// `remote_pair_cancel`: the host's pairing with that id; else the pairing this device joined and waits on (`host_pair`),
/// whatever id is given, since a device knows its pairing only from the code.
pub fn cancel(st: &AppState, pairing_id: &str) -> Result<(), String> {
    let mut id = pairing_id.trim().to_ascii_lowercase();
    {
        let mut live = lock(&st.remote.live);
        if live.host_pairing.as_ref().is_some_and(|p| p.pairing_id == id) {
            live.host_pairing = None;
        } else if let Some(p) = live.device_pairing.as_mut() {
            p.cancelled = true;
            id = p.pairing_id.clone();
        }
    }
    st.remote.moved.notify_all();
    if !id.is_empty() {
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
        eprintln!("gizai: cancelling a pairing on Hersir Cloud failed: {e}");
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
        eprintln!("gizai: keeping the devices Hersir Cloud still has to hear about failed: {e}");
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
            eprintln!("gizai: removing a device's pair on Hersir Cloud failed, it is told later: {e}");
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
                eprintln!("gizai: Hersir Cloud refused to remove a device's pair: {e}");
                done.push(id);
            }
        }
    }
    if !done.is_empty() {
        change_unpair_pending(st, |ids| ids.retain(|i| !done.contains(i)));
    }
}

/// Every second: a pairing's 5 minutes.
pub(crate) fn tick(st: &AppState) {
    let mut moved = false;
    {
        let mut live = lock(&st.remote.live);
        if let Some(p) = live.host_pairing.as_mut()
            && p.expires_at < now()
            && p.problem.is_none()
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
