//! HT-155: reading a project's website (`gizai_core::site`) from the app. After a save that gives a project a new website
//! address, its read runs in the background, on a thread of its own, so the save never waits for it; when it ends the
//! screens hear `projects` changed and reload it. Refresh (`refresh_project_site`) reads it again and waits for it.
//!
//! Which addresses a read may reach is `Sites`' guard: `Guard::strict` in the app; a test sets
//! `Guard::loopback_for_tests` for its local test server (a debug build only).

use crate::AppState;
use crate::runs::Note;
use gizai_core::model::Project;
use gizai_core::site::{self, Guard};
use std::collections::HashSet;
use std::sync::Mutex;

/// The reads under way, and the guard they go through.
pub struct Sites {
    guard: Mutex<Guard>,
    /// (project id, address) of each read running in the background: one per address at a time.
    busy: Mutex<HashSet<(String, String)>>,
}

impl Default for Sites {
    fn default() -> Sites {
        Sites { guard: Mutex::new(Guard::from_env()), busy: Mutex::default() }
    }
}

impl Sites {
    /// The guard the reads from now on go through. Tests set `Guard::loopback_for_tests` (`strict` in a release build).
    pub fn set_guard(&self, guard: Guard) {
        *self.guard.lock().unwrap() = guard;
    }

    pub fn guard(&self) -> Guard {
        *self.guard.lock().unwrap()
    }
}

/// After project `id` was saved (the project form, the Chief's create_project and update_project): when it has a website
/// that wasn't read since its address was set, reads it on a thread of its own and keeps what it gives; then the
/// screens hear `projects` changed. Returns at once. A read of the same address already under way isn't started again.
pub fn after_save(st: &AppState, id: &str) {
    let Ok(Some((url, false))) = site::pending(&st.db, id) else { return };
    let key = (id.to_string(), url.clone());
    if !st.sites.busy.lock().unwrap().insert(key.clone()) {
        return;
    }
    let sites = st.sites.clone();
    let st = st.clone();
    let mine = key.clone();
    let spawned = std::thread::Builder::new().name("site-read".into()).spawn(move || {
        let read = site::read(&url, st.sites.guard());
        match site::store(&st.db, &mine.0, &url, &read) {
            Ok(true) => (st.notify)(Note::RowsChanged("projects")),
            Ok(false) => {}
            Err(e) => eprintln!("hersir: a project's website read wasn't kept: {e}"),
        }
        st.sites.busy.lock().unwrap().remove(&mine);
    });
    if let Err(e) = spawned {
        // Nothing is under way: a later save or Refresh reads it
        eprintln!("hersir: a project's website read didn't start: {e}");
        sites.busy.lock().unwrap().remove(&key);
    }
}

/// Refresh: reads project `id`'s website again now, keeps what it gives and returns the project with it. A project without
/// a website comes back as it is.
pub fn refresh(st: &AppState, id: &str) -> gizai_core::Result<Project> {
    let project = gizai_core::projects::get(&st.db, id)?;
    let Some(url) = project.website_url.clone().filter(|u| !u.is_empty()) else { return Ok(project) };
    let read = site::read(&url, st.sites.guard());
    site::store(&st.db, id, &url, &read)?;
    gizai_core::projects::get(&st.db, id)
}
