//! Hersir on your other computers (GA-325, `remote`): its commands (research 5.8).
use super::{R, off};
use crate::AppState;
use crate::remote::{
    Host, Pairing, RemoteChange, RemoteStatus, changed, dispatch, host_list, noise, notify_when_back, pairing, set, status,
};

#[tauri::command]
pub async fn remote_status(st: tauri::State<'_, AppState>) -> R<RemoteStatus> {
    off(&st, |st| Ok(status(st))).await
}

/// `remote_set`: the window sends `invoke("remote_set", { s: { on?, keepAwake? } })` (research 5.8's `remoteSet(s)`).
#[tauri::command]
pub async fn remote_set(st: tauri::State<'_, AppState>, s: RemoteChange) -> R<RemoteStatus> {
    off(&st, move |st| set(st, s)).await
}

#[tauri::command]
pub async fn remote_pair_start(st: tauri::State<'_, AppState>) -> R<Pairing> {
    off(&st, pairing::start).await
}

#[tauri::command]
pub async fn remote_pair_answer(st: tauri::State<'_, AppState>, pairing_id: String, add: bool, scope: String) -> R<RemoteStatus> {
    off(&st, move |st| pairing::answer(st, &pairing_id, add, &scope)).await
}

#[tauri::command]
pub async fn remote_pair_cancel(st: tauri::State<'_, AppState>, pairing_id: String) -> R<()> {
    off(&st, move |st| pairing::cancel(st, &pairing_id)).await
}

#[tauri::command]
pub async fn remote_remove_device(st: tauri::State<'_, AppState>, id: String) -> R<RemoteStatus> {
    off(&st, move |st| pairing::remove_device(st, &id)).await
}

/// `remote_device_log`: what a device did on this host in the last 30 days (`remote_log`), newest first, at most 50.
#[tauri::command]
pub async fn remote_device_log(st: tauri::State<'_, AppState>, id: String) -> R<Vec<dispatch::RemoteAction>> {
    off(&st, move |st| dispatch::device_log(st, &id)).await
}

#[tauri::command]
pub async fn remote_disconnect_all(st: tauri::State<'_, AppState>) -> R<()> {
    off(&st, |st| {
        noise::end_all_hosted(st, "quit");
        changed(st);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn hosts(st: tauri::State<'_, AppState>) -> R<Vec<Host>> {
    off(&st, |st| Ok(host_list(st))).await
}

/// `host_pair`: the `HP-` code a host shows; `host_id` (beyond 5.8's contract, optional) is the computer *Add a
/// computer* paired with, for its name in a refusal before the host is known.
#[tauri::command]
pub async fn host_pair(st: tauri::State<'_, AppState>, code: String, host_id: Option<String>) -> R<Vec<Host>> {
    off(&st, move |st| pairing::pair(st, &code, host_id.as_deref())).await
}

#[tauri::command]
pub async fn host_check_again(st: tauri::State<'_, AppState>, host_id: String) -> R<Host> {
    off(&st, move |st| noise::check_again(st, &host_id)).await
}

/// `host_notify_when_back`: *Tell me when PC is back* on a host's offline page (research 3.11, A2).
#[tauri::command]
pub async fn host_notify_when_back(st: tauri::State<'_, AppState>, host_id: String, on: bool) -> R<()> {
    off(&st, move |st| notify_when_back(st, &host_id, on)).await
}

/// A host's directory (GA-374, `remote::directory`).
pub mod directory {
    use crate::AppState;
    use crate::remote::directory::{RepoElsewhere, find};

    /// `repo_elsewhere`: the window's own (the project form's note under *Folder*), whichever workspace it shows.
    #[tauri::command]
    pub async fn repo_elsewhere(st: tauri::State<'_, AppState>, repo_url: String) -> Result<Vec<RepoElsewhere>, String> {
        let st = st.inner().clone();
        tauri::async_runtime::spawn_blocking(move || Ok(find(&st, &repo_url))).await.map_err(|e| e.to_string())?
    }
}

/// The workspace the window shows (GA-373, `remote::forward`).
pub mod forward {
    use crate::AppState;
    use crate::remote::forward::select;

    /// `host_select`: the window shows this host's workspace from now on (research 5.8's `hostSelect(hostId)`).
    #[tauri::command]
    pub async fn host_select(st: tauri::State<'_, AppState>, host_id: String) -> Result<(), String> {
        let st = st.inner().clone();
        tauri::async_runtime::spawn_blocking(move || select(&st, &host_id)).await.map_err(|e| e.to_string())?
    }
}
