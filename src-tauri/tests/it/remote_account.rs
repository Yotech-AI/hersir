//! HT-176: what the remote tests share now that nothing pairs. Hersirs signed in to the same account of the fake Hersir
//! Cloud trust each other by themselves: each keeps the others from `GET /devices` when its doorbell connects (and on
//! `device.added`), and a device starts its session with a host once presence shows the host with its switch on.
#![allow(dead_code)]

use gizai_lib::AppState;

/// `host` keeps `device_id` with `scope` before `host`'s doorbell starts: "board" plays a device kept so before GA-381.
/// Hersir Cloud's list then gives the device its name and keys and leaves the scope as it is; a device new to a host is
/// always "full".
pub fn keep_as(host: &AppState, device_id: &str, scope: &str) {
    let (id, scope) = (device_id.to_ascii_lowercase(), scope.to_string());
    host.db.write(None, move |w| {
        w.conn().execute(
            "INSERT INTO remote_devices(device_id, name, kind, box_pub, sign_pub, scope, push_on, paired_at)
             VALUES (?1, 'Kept before', 'desktop', zeroblob(32), zeroblob(32), ?2, 0, 1)
             ON CONFLICT(device_id) DO UPDATE SET scope = excluded.scope",
            [&id, &scope],
        )?;
        Ok(())
    }).unwrap();
}
