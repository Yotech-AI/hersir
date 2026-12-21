//! The account's devices (HT-176): every device signed in to this computer's Hersir Cloud account is trusted by every
//! computer of that account, at once. Nothing pairs them: Hersir Cloud's sign-in (with its 2FA) is the check, and a
//! session is still Noise KK with the keys Hersir Cloud lists for each device (`GET /devices`).
//!
//! - **`remote_devices`** (this computer as a host): every other device of the account that isn't removed, desktop or
//!   web, with its name and keys. A session from one of them is answered while *Use from other devices* is on.
//! - **`remote_hosts`** (this computer as a device): every other `desktop` of the account; the rail shows them, and a
//!   session starts with each that is online with its switch on.
//! - **`refresh`** fills both from `GET /devices`: when the doorbell connects (each start), on `device.added` and
//!   `device.removed` on the account's channel, when a device joins presence that isn't known here yet, every 5 minutes
//!   and on *Check again*. A device that is gone from the list (or listed as removed) is removed here at once (`gone`):
//!   its session ends with `bye` `removed`, its channel is left, and as a host it leaves the list. A device whose keys
//!   changed (signed in again) starts a new session. The same read gives the computers their names (GA-386) and tells
//!   Hersir Cloud this computer's name and version (`cloud::tell_device`).
//! - **Remove from account** (`remove`, `remote_remove_device`): `DELETE /devices/{id}`, then `gone`, so its sessions
//!   end at once; Hersir Cloud tells the account's other devices with `device.removed`.
//!
//! No migration (A8): the tables stay as they were and are filled by themselves. `scope` stays: a device kept as `board`
//! before GA-381 keeps it; every other one is `full`.
use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::api::Device;
use gizai_core::db::Db;
use rusqlite::params;

use super::doorbell::{self, Out};
use super::{RemoteStatus, changed, hosts_changed, is_on, lock, noise, now};
use crate::AppState;

/// What a call says about a computer that isn't another computer of this account. Word for word.
pub const NOT_ACCOUNTS: &str = "That computer isn't signed in to your Hersir Cloud account.";

// ---- the tables ----

/// A device of the account, as this computer hosts it (`remote_devices`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRow {
    pub device_id: String,
    pub name: String,
    pub kind: String,
    pub box_pub: Vec<u8>,
    pub sign_pub: Vec<u8>,
    pub scope: String,
    pub push_on: bool,
    /// When it was first kept here (the column keeps its name, A8).
    pub paired_at: i64,
    pub last_seen_at: Option<i64>,
    pub removed_at: Option<i64>,
}

/// A computer of the account this computer can use (`remote_hosts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRow {
    pub host_id: String,
    pub name: String,
    pub box_pub: Vec<u8>,
    pub sign_pub: Vec<u8>,
    /// When it was first kept here (the column keeps its name, A8).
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

/// The account's other devices this computer hosts, not removed, oldest first.
pub fn devices(st: &AppState) -> Vec<DeviceRow> {
    device_rows(&st.db, "WHERE removed_at IS NULL", None)
}

/// A device of the account, removed or not.
pub fn device(st: &AppState, id: &str) -> Option<DeviceRow> {
    device_rows(&st.db, "WHERE device_id = ?1", Some(&id.to_ascii_lowercase())).into_iter().next()
}

/// The account's other computers this computer can use, oldest first.
pub fn hosts(st: &AppState) -> Vec<HostRow> {
    host_rows(&st.db, None)
}

/// One of them.
pub fn host(st: &AppState, id: &str) -> Option<HostRow> {
    host_rows(&st.db, Some(&id.to_ascii_lowercase())).into_iter().next()
}

/// One of them, with `GET /devices` as the one truth: a computer this one doesn't keep (yet: its `device.added` was
/// missed, or it signed in a moment ago) is looked up on Hersir Cloud before it is refused, so a computer the account lists
/// is never refused as not signed in (HT-176, the web app's list showing PC on while picking it said otherwise).
pub(crate) fn host_now(st: &AppState, id: &str) -> Option<HostRow> {
    let id = id.trim().to_ascii_lowercase();
    if id.is_empty() || id.eq_ignore_ascii_case(st.db.device_id()) {
        return None;
    }
    host(st, &id).or_else(|| {
        refresh(st);
        host(st, &id)
    })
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

/// A device's session started: when it was last connected.
pub(crate) fn touch(st: &AppState, id: &str) {
    let at = now();
    let _ = st.db.write(None, |w| {
        let c = w.conn();
        c.execute("UPDATE remote_devices SET last_seen_at = ?2 WHERE device_id = ?1", params![id.to_ascii_lowercase(), at])?;
        Ok(())
    });
}

/// A device is no longer the account's: it stays listed as removed (`removed_at`), its keys no longer open a session.
pub(crate) fn mark_removed(st: &AppState, id: &str) {
    let at = now();
    let _ = st.db.write(None, |w| {
        let c = w.conn();
        c.execute("UPDATE remote_devices SET removed_at = ?2 WHERE device_id = ?1 AND removed_at IS NULL", params![id.to_ascii_lowercase(), at])?;
        Ok(())
    });
}

// ---- the account's devices, from Hersir Cloud ----

fn unb64(s: &str) -> Option<[u8; 32]> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s.trim()).ok().and_then(|b| b.try_into().ok())
}

/// A name as it is kept: without control characters, trimmed, at most 255 characters; None when that leaves nothing.
fn clean_name(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(255).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// A device of the account as `GET /devices` lists it, ready to keep: its id in lowercase, its name, kind and keys.
struct Listed {
    id: String,
    name: String,
    kind: String,
    box_pub: [u8; 32],
    sign_pub: [u8; 32],
    last_seen_at: Option<i64>,
}

/// The account's other devices that aren't removed and have both keys, from `GET /devices`' answer.
fn others(st: &AppState, all: &[Device]) -> Vec<Listed> {
    let me = st.db.device_id().to_ascii_lowercase();
    all.iter()
        .filter(|d| d.revoked_at.is_none() && !d.this && !d.id.eq_ignore_ascii_case(&me))
        .filter_map(|d| {
            let (box_pub, sign_pub) = (unb64(&d.box_pub)?, unb64(&d.sign_pub)?);
            let id = d.id.trim().to_ascii_lowercase();
            let kind = if d.kind == "web" { "web" } else { "desktop" };
            let name = clean_name(&d.name).unwrap_or_else(|| if kind == "web" { "A browser".into() } else { "Another computer".into() });
            (!id.is_empty()).then(|| Listed { id, name, kind: kind.into(), box_pub, sign_pub, last_seen_at: d.last_seen_at })
        })
        .collect()
}

/// What `take` changed.
#[derive(Debug, Default)]
struct Took {
    /// A device or host came, went, or got other keys: the sessions and presence are looked at again.
    moved: bool,
    /// Only names or times changed.
    renamed: bool,
}

/// Keeps the account's devices as `GET /devices` lists them now (`all`): each other device that isn't removed in
/// `remote_devices`, each other desktop in `remote_hosts`; the ones that are gone are removed here (`gone`).
fn take(st: &AppState, all: &[Device]) -> Took {
    let listed = others(st, all);
    let me = st.db.device_id().to_string();
    let mut took = Took::default();
    let known: Vec<DeviceRow> = device_rows(&st.db, "", None);
    let known_hosts: Vec<HostRow> = hosts(st);
    // a device whose keys changed (it signed in again): its session, with the old keys, ends
    let mut rekeyed: Vec<String> = vec![];
    let mut new: Vec<String> = vec![];
    for d in &listed {
        let before = known.iter().find(|k| k.device_id == d.id);
        match before {
            Some(k) if k.removed_at.is_none() && k.box_pub == d.box_pub && k.sign_pub == d.sign_pub => {
                if k.name != d.name || k.kind != d.kind || d.last_seen_at.is_some_and(|t| k.last_seen_at.is_none_or(|l| t > l)) {
                    took.renamed = true;
                }
            }
            Some(k) if k.removed_at.is_none() => rekeyed.push(d.id.clone()),
            _ => new.push(d.id.clone()),
        }
        let host_before = known_hosts.iter().find(|h| h.host_id == d.id);
        if d.kind == "desktop" {
            match host_before {
                Some(h) if h.box_pub == d.box_pub && h.sign_pub == d.sign_pub => took.renamed |= h.name != d.name,
                Some(_) => {
                    if !rekeyed.contains(&d.id) {
                        rekeyed.push(d.id.clone());
                    }
                }
                None => took.moved = true,
            }
        } else if host_before.is_some() {
            took.moved = true;
        }
    }
    let saved = st.db.write(None, |w| {
        let c = w.conn();
        for d in &listed {
            let at = now();
            // a new device is `full`; one kept before keeps its scope and its push switch
            c.execute("INSERT INTO remote_devices(device_id, name, kind, box_pub, sign_pub, scope, push_on, paired_at, last_seen_at, removed_at)
                       VALUES (?1, ?2, ?3, ?4, ?5, 'full', 0, ?6, ?7, NULL)
                       ON CONFLICT(device_id) DO UPDATE SET name = excluded.name, kind = excluded.kind, box_pub = excluded.box_pub,
                         sign_pub = excluded.sign_pub, removed_at = NULL,
                         last_seen_at = MAX(COALESCE(remote_devices.last_seen_at, 0), COALESCE(excluded.last_seen_at, 0))",
                      params![d.id, d.name, d.kind, d.box_pub.to_vec(), d.sign_pub.to_vec(), at, d.last_seen_at])?;
            if d.kind == "desktop" {
                c.execute("INSERT INTO remote_hosts(host_id, name, box_pub, sign_pub, paired_at) VALUES (?1, ?2, ?3, ?4, ?5)
                           ON CONFLICT(host_id) DO UPDATE SET name = excluded.name, box_pub = excluded.box_pub, sign_pub = excluded.sign_pub",
                          params![d.id, d.name, d.box_pub.to_vec(), d.sign_pub.to_vec(), at])?;
            } else {
                c.execute("DELETE FROM remote_hosts WHERE host_id = ?1", params![d.id])?;
            }
        }
        Ok(())
    });
    if let Err(e) = saved {
        eprintln!("hersir: keeping the account's devices failed: {e}");
        return took;
    }
    // the ones that are gone: removed from the account, or signed out
    let gone_ids: Vec<String> = known.iter().filter(|k| k.removed_at.is_none() && !listed.iter().any(|d| d.id == k.device_id))
        .map(|k| k.device_id.clone())
        .chain(known_hosts.iter().filter(|h| !listed.iter().any(|d| d.id == h.host_id && d.kind == "desktop")).map(|h| h.host_id.clone()))
        .collect();
    for id in gone_ids.iter() {
        gone_here(st, id);
        took.moved = true;
    }
    for id in &rekeyed {
        // as its host: the device starts a new session with its new keys; as its device: this computer does
        noise::end_hosted(st, id, Some("quit"));
        let name = listed.iter().find(|d| d.id == *id).map(|d| d.name.clone()).unwrap_or_default();
        noise::forget_host(st, id, &super::went_offline(&name));
        took.moved = true;
    }
    if !new.is_empty() {
        let on = is_on(st);
        let mut live = lock(&st.remote.live);
        for id in &new {
            live.marks.remove(id);
            if on {
                live.outbox.push(Out::Subscribe(doorbell::channel(&me, id)));
            }
        }
        took.moved = true;
    }
    if took.moved {
        st.remote.moved.notify_all();
    }
    took
}

/// A device is no longer the account's, here: as a host's device it is marked removed, its session ends at once with
/// `bye` `removed` and its channel is left; as a host it leaves the list, and this computer's session with it ends.
fn gone_here(st: &AppState, id: &str) {
    let id = id.trim().to_ascii_lowercase();
    let me = st.db.device_id().to_string();
    if device(st, &id).is_some_and(|d| d.removed_at.is_none()) {
        mark_removed(st, &id);
        noise::end_hosted(st, &id, Some("removed"));
        lock(&st.remote.live).outbox.push(Out::Unsubscribe(doorbell::channel(&me, &id)));
    }
    if let Some(h) = host(st, &id) {
        let _ = st.db.write(None, |w| {
            w.conn().execute("DELETE FROM remote_hosts WHERE host_id = ?1", params![id])?;
            Ok(())
        });
        noise::forget_host(st, &id, &super::left_account(&h.name));
        let mut live = lock(&st.remote.live);
        live.notify_back.remove(&id);
        live.outbox.push(Out::Unsubscribe(doorbell::channel(&id, &me)));
    }
    st.remote.moved.notify_all();
}

/// `device.removed { id }`, or a device removed here (`remove`, Settings → Hersir Cloud's *Remove…*): it is gone here at
/// once, before Hersir Cloud is asked again (`refresh`).
pub(crate) fn gone(st: &AppState, id: &str) {
    let id = id.trim().to_ascii_lowercase();
    if id.is_empty() || id.eq_ignore_ascii_case(st.db.device_id()) {
        return;
    }
    gone_here(st, &id);
    changed(st);
    hosts_changed(st);
    noise::presence_moved(st);
}

/// Reads the account's devices (`GET /devices`) and keeps them (`take`), tells Hersir Cloud this computer's name and
/// version when either differs from what it has (`cloud::tell_device`, GA-386), and tells the window when something
/// changed. A 401 signs this computer out (its own removal ends its sign-in). Whether it could read them.
pub fn refresh(st: &AppState) -> bool {
    let Ok(signed) = crate::cloud::signed(st) else { return false };
    match signed.api.devices() {
        Ok(all) => {
            refresh_with(st, &all);
            true
        }
        Err(e @ (CloudError::SignedOut(_) | CloudError::Removed(_))) => {
            crate::cloud::refused(st, e);
            false
        }
        Err(e) => {
            eprintln!("hersir: reading the account's devices failed: {e}");
            false
        }
    }
}

/// `refresh`, with the account's devices when they were just read (`noise::check_again`), so they aren't read twice.
pub(crate) fn refresh_with(st: &AppState, all: &[Device]) {
    let took = take(st, all);
    if let Ok(signed) = crate::cloud::signed(st) {
        crate::cloud::tell_device(st, &signed.api, &signed.account, Some(all));
    }
    if took.moved {
        changed(st);
        hosts_changed(st);
        noise::presence_moved(st);
    } else if took.renamed {
        changed(st);
        hosts_changed(st);
    }
}

/// Whether a device is one this computer knows as the account's (not removed), as host or as device.
pub(crate) fn known(st: &AppState, id: &str) -> bool {
    device(st, id).is_some_and(|d| d.removed_at.is_none()) || host(st, id).is_some()
}

/// *Remove from account* (`remote_remove_device`, Settings → Use from other devices): `DELETE /devices/{id}`, which
/// signs that device out of the account; then it is gone here at once (its sessions end with `bye` `removed`), and Hersir
/// Cloud tells the account's other devices (`device.removed`). One Hersir Cloud no longer has counts as removed.
pub fn remove(st: &AppState, id: &str) -> Result<RemoteStatus, String> {
    let id = id.trim().to_ascii_lowercase();
    if id.is_empty() {
        return Err("Which device? Its id is missing.".into());
    }
    if id.eq_ignore_ascii_case(st.db.device_id()) {
        return Err("This is this computer: sign out of Hersir Cloud instead.".into());
    }
    let signed = crate::cloud::signed(st)?;
    match signed.api.remove_device(&id, false) {
        Ok(()) | Err(CloudError::NotFound { .. }) => {}
        Err(e) => return Err(crate::cloud::refused(st, e)),
    }
    gone(st, &id);
    Ok(super::status(st))
}
