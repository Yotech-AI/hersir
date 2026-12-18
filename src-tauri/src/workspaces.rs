//! Hersir Cloud Teams on this computer (HT-136; research 3.1, 3.6, 5.1 to 5.3, phase 2): the account's workspaces,
//! opening one here, sharing a project from the computer it lives on, and sending its changes.
//!
//! - **Workspaces** (`list`): the account's, from Hersir Cloud, each with your role and whether it is open here
//!   (`cloud_workspaces`). `open` and `close` tell Hersir Cloud (`POST`/`DELETE /workspaces/{ws}/devices`); a workspace
//!   this computer shares a project with doesn't close until the project stops being shared.
//! - **Sharing** (`share`): the project is marked shared and its rows go up in one call (`POST /workspaces/{ws}/projects`),
//!   rows whose text looks secret held back in the outbox; from then on the capture triggers put every change of its rows
//!   in the outbox (`gizai_core::cloud_share`). Only this computer writes (phase 2). `unshare` stops it on Hersir Cloud
//!   and here; what still waited for it goes.
//! - **The sender** (`start`, `send_now`): the outbox goes to Hersir Cloud in order, one workspace at a time, in pages of
//!   500, on the ring (the doorbell's `ws.changed` on `private-workspace.<ws>`, and each time it joins that channel again),
//!   soon after a write that captured something, and every 30 seconds without either (`EVERY`), also after a failure.
//!   Before a change goes, the secret check reads its text: one that looks secret is refused here with 3.6's sentence and
//!   never sent. A change Hersir Cloud refuses stays in the outbox with its reason (`outbox_items`, Try again, Drop). On the
//!   ring, the workspace's feed is read after its last seq (`pull`): in phase 2 nothing comes back to apply but this
//!   computer's own changes, with their numbers.
//! - **Events**: `workspaces-changed` (the list, shares, roles; no payload: ask `workspaces` again) and `outbox-changed`
//!   (with the outbox's items); the rows of shared projects keep using `rows-changed`.
//!
//! Usable without a Tauri app (tests): everything here blocks, the commands run it off the main thread, and a test
//! points it at the fake Hersir Cloud through `cloud::Cloud::set_config` as Cloud Backup's tests do.
use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::workspaces::{self as api, ChangeOut, ChangesIn, NewSharedProject, PAGE};
use gizai_core::cloud_share::{self, OpenWorkspace, OutboxItem, Refusal, SharedProject};
use gizai_core::{ids, sharing};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::runs::Note;

/// How often the outbox goes without the ring, and how long it waits after a send that failed.
pub const EVERY: Duration = Duration::from_secs(30);
/// How often the sender looks whether a write captured something.
const TICK: Duration = Duration::from_secs(1);

/// The refusals, word for word.
pub const NOT_SHARED: &str = "This project isn't shared with a workspace.";
pub const NOT_A_MEMBER: &str = "You aren't a member of that workspace.";
pub const NOT_HERE: &str = "This project was shared from another computer: stop sharing it there.";

/// A workspace of the account, as Settings → Hersir Cloud → Workspaces shows it (`Workspace`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// `owner`, `admin`, `member` or `viewer`.
    pub role: String,
    pub member_id: String,
    pub open_here: bool,
}

/// The sender in memory: its thread, whether it was rung, and one send at a time.
#[derive(Default)]
pub struct Teams {
    wake: Mutex<Wake>,
    woken: Condvar,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// Held while the outbox is sent, so two sends never overlap (the thread's and a command's).
    sending: Mutex<()>,
}

#[derive(Default)]
struct Wake {
    /// The workspaces that rang since the sender last looked (None: all of them, a reconnect).
    rang: Vec<Option<String>>,
    stop: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn teams(st: &AppState) -> &Teams {
    &st.cloud.teams
}

fn core(e: gizai_core::Error) -> String {
    match e {
        gizai_core::Error::Invalid(m) => m,
        e => e.to_string(),
    }
}

fn sharing_version() -> u32 {
    sharing::SharingSchema::load().map(|s| s.version).unwrap_or(1)
}

/// `workspaces-changed`.
pub fn workspaces_changed(st: &AppState) {
    (st.notify)(Note::WorkspacesChanged);
}

/// `outbox-changed`, with the outbox's items.
pub fn outbox_changed(st: &AppState) {
    (st.notify)(Note::OutboxChanged(outbox_items(st).unwrap_or_default()));
}

// ---- workspaces ----

/// The account's workspaces (`GET /workspaces`), each with whether it is open here; the open ones' names and roles are
/// kept up to date here. "Sign in to Hersir Cloud first." while signed out.
pub fn list(st: &AppState) -> Result<Vec<Workspace>, String> {
    let signed = crate::cloud::signed(st)?;
    let list = signed.api.workspaces().map_err(|e| crate::cloud::refused(st, e))?;
    let open = cloud_share::open_workspaces(&st.db).map_err(core)?;
    let mut moved = false;
    let out = list.into_iter().map(|w| {
        let open_here = open.iter().any(|o| o.id == w.id);
        if open_here {
            moved |= cloud_share::update_workspace(&st.db, &w.id, &w.name, &w.role, &w.member_id).unwrap_or(false);
        }
        Workspace { id: w.id, name: w.name, role: w.role, member_id: w.member_id, open_here }
    }).collect();
    if moved {
        workspaces_changed(st);
    }
    Ok(out)
}

/// Opens the workspace on this computer: Hersir Cloud hears it (`POST /workspaces/{ws}/devices`), the doorbell joins its
/// channel, and its changes are followed from now on.
pub fn open(st: &AppState, workspace_id: &str) -> Result<(), String> {
    let signed = crate::cloud::signed(st)?;
    let list = signed.api.workspaces().map_err(|e| crate::cloud::refused(st, e))?;
    let Some(w) = list.into_iter().find(|w| w.id == workspace_id) else { return Err(NOT_A_MEMBER.into()) };
    signed.api.open_workspace(&w.id, st.db.device_id()).map_err(|e| crate::cloud::refused(st, e))?;
    let had = cloud_share::open_workspaces(&st.db).map_err(core)?.into_iter().find(|o| o.id == w.id);
    cloud_share::open_workspace(&st.db, &OpenWorkspace {
        id: w.id.clone(),
        name: w.name,
        role: w.role,
        member_id: w.member_id,
        opened_at: had.as_ref().map(|h| h.opened_at).unwrap_or_else(ids::now_ms),
        last_seq: had.map(|h| h.last_seq).unwrap_or(0),
        sharing_version: sharing_version() as i64,
    }).map_err(core)?;
    crate::remote::doorbell::workspace(st, &w.id, true);
    workspaces_changed(st);
    rang(st, Some(&w.id));
    Ok(())
}

/// Closes the workspace on this computer. Refused while this computer shares a project with it: stop sharing first. A
/// workspace Hersir Cloud no longer has you in closes here all the same.
pub fn close(st: &AppState, workspace_id: &str) -> Result<(), String> {
    let hosted = cloud_share::shared_projects(&st.db).map_err(core)?.into_iter()
        .any(|p| p.workspace_id == workspace_id && p.mode == "host");
    if hosted {
        // the core's sentence, with the project's key
        return cloud_share::close_workspace(&st.db, workspace_id).map_err(core);
    }
    let signed = crate::cloud::signed(st)?;
    match signed.api.close_workspace(workspace_id, st.db.device_id()) {
        Ok(()) => {}
        Err(e) if api::is(&e, "not_member") || api::is(&e, "not_found") => {}
        Err(e) => return Err(crate::cloud::refused(st, e)),
    }
    cloud_share::close_workspace(&st.db, workspace_id).map_err(core)?;
    crate::remote::doorbell::workspace(st, workspace_id, false);
    workspaces_changed(st);
    outbox_changed(st);
    Ok(())
}

/// You were removed from a workspace (`member.removed`): it goes from this computer, and the projects this computer
/// shared with it stay here, no longer shared.
pub fn removed(st: &AppState, workspace_id: &str) {
    if let Err(e) = cloud_share::forget_workspace(&st.db, workspace_id) {
        eprintln!("hersir: forgetting a workspace you were removed from failed: {e}");
    }
    crate::remote::doorbell::workspace(st, workspace_id, false);
    workspaces_changed(st);
    outbox_changed(st);
}

// ---- sharing ----

/// The projects shared with a workspace, from this computer (`host`) or opened here (`copy`, phase 3).
pub fn shared(st: &AppState) -> Result<Vec<SharedProject>, String> {
    cloud_share::shared_projects(&st.db).map_err(core)
}

/// Shares the project with the workspace, from this computer: the workspace opens here first if it isn't, the project's
/// rows go up (`POST /workspaces/{ws}/projects`), and its changes follow. Rows whose text looks secret stay here, refused
/// in the outbox. A refusal of Hersir Cloud (the key taken there: `409 exists`, a viewer: `403 role`) leaves the project
/// as it was.
pub fn share(st: &AppState, project_id: &str, workspace_id: &str) -> Result<(), String> {
    if !cloud_share::open_workspaces(&st.db).map_err(core)?.iter().any(|w| w.id == workspace_id) {
        open(st, workspace_id)?;
    }
    let signed = crate::cloud::signed(st)?;
    let start = cloud_share::share_begin(&st.db, project_id, workspace_id).map_err(core)?;
    let held = start.held;
    let body = NewSharedProject { project_id: project_id.to_string(), key: start.key, sharing_version: sharing_version(), rows: start.rows };
    match signed.api.share_project(workspace_id, &body) {
        Ok(seq) => {
            let _ = cloud_share::share_done(&st.db, workspace_id, seq);
        }
        Err(e) => {
            if let Err(undo) = cloud_share::share_undo(&st.db, project_id) {
                eprintln!("hersir: taking back a share Hersir Cloud refused failed: {undo}");
            }
            return Err(match e {
                CloudError::Exists(m) => m,
                e => crate::cloud::refused(st, e),
            });
        }
    }
    workspaces_changed(st);
    if held > 0 {
        outbox_changed(st);
    }
    rang(st, Some(workspace_id));
    Ok(())
}

/// Stops sharing the project (`DELETE /workspaces/{ws}/projects/{project_id}`): it stays here as it is, and what still
/// waited for it goes. One shared from another computer stops there.
pub fn unshare(st: &AppState, project_id: &str) -> Result<(), String> {
    let Some(p) = cloud_share::shared_with(&st.db, project_id).map_err(core)? else { return Err(NOT_SHARED.into()) };
    if p.mode != "host" {
        return Err(NOT_HERE.into());
    }
    let signed = crate::cloud::signed(st)?;
    match signed.api.unshare_project(&p.workspace_id, project_id) {
        Ok(()) => {}
        Err(e) if api::is(&e, "not_found") || api::is(&e, "not_member") => {}
        Err(e) => return Err(crate::cloud::refused(st, e)),
    }
    cloud_share::unshare(&st.db, project_id).map_err(core)?;
    workspaces_changed(st);
    outbox_changed(st);
    Ok(())
}

// ---- the outbox ----

/// What hasn't gone to Hersir Cloud: changes waiting and refused ones, with why.
pub fn outbox_items(st: &AppState) -> Result<Vec<OutboxItem>, String> {
    cloud_share::outbox(&st.db).map_err(core)
}

/// Try again: the refused change waits to be sent again (an added row as it is now), and the sender is rung.
pub fn retry(st: &AppState, id: &str) -> Result<(), String> {
    cloud_share::retry(&st.db, id).map_err(core)?;
    outbox_changed(st);
    rang(st, None);
    Ok(())
}

/// Drop: the change is never sent.
pub fn drop_item(st: &AppState, id: &str) -> Result<(), String> {
    cloud_share::drop_change(&st.db, id).map_err(core)?;
    outbox_changed(st);
    Ok(())
}

/// Sends what waits, in order, workspace by workspace: how many changes Hersir Cloud took or refused. Signed out, or
/// nothing open: nothing goes. Hersir Cloud out of reach, a server error or `426 update_hersir`: the rest waits for the
/// next try and the error comes back. A refusal of the whole call (`403 role`, `not_member`, `422`) refuses that page's
/// changes with its message.
pub fn send_now(st: &AppState) -> Result<usize, String> {
    let _one = lock(&teams(st).sending);
    let waiting = cloud_share::workspaces_waiting(&st.db).map_err(core)?;
    if waiting.is_empty() {
        return Ok(0);
    }
    let Ok(signed) = crate::cloud::signed(st) else { return Ok(0) };
    let version = sharing_version();
    let mut done = 0;
    let mut failure = None;
    'workspaces: for ws in waiting {
        loop {
            let page = cloud_share::waiting(&st.db, &ws, PAGE).map_err(core)?;
            if page.is_empty() {
                break;
            }
            // the secret check, before anything leaves
            let mut out = Vec::with_capacity(page.len());
            for ch in page {
                if ch.cols.as_ref().is_some_and(cloud_share::cols_look_secret) {
                    let r = Refusal { error: cloud_share::LOOKS_SECRET.into(), message: cloud_share::secret_sentence(&ch.tbl).into() };
                    cloud_share::refuse(&st.db, &ch.id, &r).map_err(core)?;
                    done += 1;
                } else {
                    out.push(ch);
                }
            }
            if out.is_empty() {
                continue;
            }
            let body = ChangesIn {
                device_id: st.db.device_id().to_string(),
                sharing_version: version,
                changes: out.iter().map(|c| ChangeOut {
                    id: c.id.clone(), tbl: c.tbl.clone(), row_id: c.row_id.clone(), op: c.op.clone(), cols: c.cols.clone(),
                    base_version: c.base_version,
                }).collect(),
            };
            match signed.api.send_changes(&ws, &body) {
                Ok(answer) => {
                    let taken: Vec<String> = answer.accepted.iter().map(|a| a.id.clone()).collect();
                    cloud_share::sent(&st.db, &taken, ids::now_ms()).map_err(core)?;
                    for r in &answer.refused {
                        cloud_share::refuse(&st.db, &r.id, &Refusal { error: r.error.clone(), message: r.message.clone() }).map_err(core)?;
                    }
                    let answered = taken.len() + answer.refused.len();
                    done += answered;
                    if let Some(seq) = answer.accepted.iter().map(|a| a.seq).max() {
                        let _ = cloud_share::set_last_seq(&st.db, &ws, seq);
                    }
                    // an answer that names none of them: the rest waits for the next try, never a loop
                    if answered == 0 {
                        continue 'workspaces;
                    }
                }
                Err(e) if call_refused(&e) => {
                    let r = Refusal { error: e.code().unwrap_or("refused").to_string(), message: e.to_string() };
                    for c in &out {
                        cloud_share::refuse(&st.db, &c.id, &r).map_err(core)?;
                    }
                    done += out.len();
                }
                Err(e) => {
                    failure = Some(crate::cloud::refused(st, e));
                    break 'workspaces;
                }
            }
        }
    }
    let _ = cloud_share::prune_sent(&st.db, ids::now_ms() - cloud_share::KEEP_SENT_MS);
    if done > 0 {
        outbox_changed(st);
    }
    match failure {
        Some(f) => Err(f),
        None => Ok(done),
    }
}

/// A refusal of the whole call that sending again won't change: a role, a removed member, a body it doesn't take.
fn call_refused(e: &CloudError) -> bool {
    matches!(e.status(), Some(403 | 404 | 409 | 410 | 422)) && !matches!(e, CloudError::SignedOut(_) | CloudError::Removed(_))
}

/// Reads the workspace's feed after the last change seen here (`GET /workspaces/{ws}/changes`). In phase 2 only this
/// computer writes, so what comes is its own changes with their numbers: the place in the feed moves on. Away too long
/// (`410 too_old`): the place moves to where a hosted project's rows are now.
pub fn pull(st: &AppState, workspace_id: &str) -> Result<(), String> {
    let Some(w) = cloud_share::open_workspaces(&st.db).map_err(core)?.into_iter().find(|w| w.id == workspace_id) else { return Ok(()) };
    let signed = crate::cloud::signed(st)?;
    let mut after = w.last_seq;
    loop {
        match signed.api.changes(workspace_id, after, PAGE) {
            Ok(feed) => {
                let last = feed.changes.last().map(|c| c.seq).unwrap_or(feed.last_seq).max(after);
                cloud_share::set_last_seq(&st.db, workspace_id, last).map_err(core)?;
                if feed.changes.len() < PAGE || last <= after {
                    return Ok(());
                }
                after = last;
            }
            Err(e) if api::is(&e, "too_old") => {
                let hosted = cloud_share::shared_projects(&st.db).map_err(core)?.into_iter()
                    .find(|p| p.workspace_id == workspace_id);
                if let Some(p) = hosted {
                    let rows = signed.api.project_rows(workspace_id, &p.project_id).map_err(|e| crate::cloud::refused(st, e))?;
                    cloud_share::set_last_seq(&st.db, workspace_id, rows.seq).map_err(core)?;
                }
                return Ok(());
            }
            Err(e) if api::is(&e, "not_member") => {
                removed(st, workspace_id);
                return Ok(());
            }
            Err(e) => return Err(crate::cloud::refused(st, e)),
        }
    }
}

// ---- the sender's thread ----

/// The ring: the workspace's feed moved (`ws.changed`), or the doorbell joined its channel again (None: every open
/// workspace). The sender sends and reads the feed at once.
pub fn rang(st: &AppState, workspace_id: Option<&str>) {
    lock(&teams(st).wake).rang.push(workspace_id.map(str::to_string));
    teams(st).woken.notify_all();
}

/// Starts the sender, unless it runs.
pub fn start(st: &AppState) {
    let mut thread = lock(&teams(st).thread);
    if thread.as_ref().is_some_and(|t| !t.is_finished()) {
        return;
    }
    lock(&teams(st).wake).stop = false;
    let st2 = st.clone();
    *thread = std::thread::Builder::new().name("hersir-cloud-outbox".into()).spawn(move || run(&st2)).ok();
}

/// Stops it, and waits for its thread (a send on its way ends first).
pub fn stop(st: &AppState) {
    lock(&teams(st).wake).stop = true;
    teams(st).woken.notify_all();
    if let Some(t) = lock(&teams(st).thread).take() {
        let _ = t.join();
    }
}

fn run(st: &AppState) {
    let mut seen_seq = st.db.change_seq();
    let mut last_try: Option<Instant> = None;
    let mut failed = false;
    loop {
        let rang: Vec<Option<String>> = {
            let t = teams(st);
            let mut wake = lock(&t.wake);
            if wake.stop {
                return;
            }
            if wake.rang.is_empty() {
                wake = t.woken.wait_timeout(wake, TICK).map(|(g, _)| g).unwrap_or_else(|p| p.into_inner().0);
            }
            if wake.stop {
                return;
            }
            std::mem::take(&mut wake.rang)
        };
        let open = match cloud_share::open_workspaces(&st.db) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("hersir: reading the workspaces open here failed: {e}");
                continue;
            }
        };
        if open.is_empty() {
            continue;
        }
        let seq = st.db.change_seq();
        let wrote = seq != seen_seq;
        seen_seq = seq;
        let due = last_try.is_none_or(|t| t.elapsed() >= EVERY);
        if !(!rang.is_empty() || due || (wrote && !failed)) {
            continue;
        }
        last_try = Some(Instant::now());
        failed = match send_now(st) {
            Ok(_) => false,
            Err(e) => {
                eprintln!("hersir: sending shared projects' changes to Hersir Cloud failed, so they wait: {e}");
                true
            }
        };
        let mut pulled: Vec<String> = Vec::new();
        for ws in rang {
            let all: Vec<String> = match ws {
                Some(id) => vec![id],
                None => open.iter().map(|w| w.id.clone()).collect(),
            };
            for id in all.into_iter().filter(|id| open.iter().any(|w| &w.id == id)) {
                if pulled.contains(&id) {
                    continue;
                }
                if let Err(e) = pull(st, &id) {
                    eprintln!("hersir: reading a workspace's changes failed: {e}");
                }
                pulled.push(id);
            }
        }
    }
}

// ---- the commands (research 5.3: `src/api.ts` names them) ----

type R<T> = Result<T, String>;

async fn off<T: Send + 'static>(st: &AppState, f: impl FnOnce(&AppState) -> R<T> + Send + 'static) -> R<T> {
    let st = st.clone();
    tauri::async_runtime::spawn_blocking(move || f(&st)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn workspaces(st: tauri::State<'_, AppState>) -> R<Vec<Workspace>> {
    off(&st, list).await
}

#[tauri::command]
pub async fn workspace_open(st: tauri::State<'_, AppState>, workspace_id: String) -> R<()> {
    off(&st, move |st| open(st, &workspace_id)).await
}

#[tauri::command]
pub async fn workspace_close(st: tauri::State<'_, AppState>, workspace_id: String) -> R<()> {
    off(&st, move |st| close(st, &workspace_id)).await
}

#[tauri::command]
pub async fn share_project(st: tauri::State<'_, AppState>, project_id: String, workspace_id: String) -> R<()> {
    off(&st, move |st| share(st, &project_id, &workspace_id)).await
}

#[tauri::command]
pub async fn unshare_project(st: tauri::State<'_, AppState>, project_id: String) -> R<()> {
    off(&st, move |st| unshare(st, &project_id)).await
}

#[tauri::command]
pub async fn shared_projects(st: tauri::State<'_, AppState>) -> R<Vec<SharedProject>> {
    off(&st, shared).await
}

#[tauri::command]
pub async fn outbox(st: tauri::State<'_, AppState>) -> R<Vec<OutboxItem>> {
    off(&st, outbox_items).await
}

#[tauri::command]
pub async fn outbox_retry(st: tauri::State<'_, AppState>, id: String) -> R<()> {
    off(&st, move |st| retry(st, &id)).await
}

#[tauri::command]
pub async fn outbox_drop(st: tauri::State<'_, AppState>, id: String) -> R<()> {
    off(&st, move |st| drop_item(st, &id)).await
}
