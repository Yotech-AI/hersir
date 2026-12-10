//! Hersir Cloud (GA-359, `cloud`): its commands (research 5.4: `src/api.ts` names them).
use super::{R, off};
use crate::AppState;
use crate::cloud::{
    CloudBackup, CloudComputer, CloudStatus, RecoveryShown, SIGN_IN_TIMEOUT, SettingsChange, account_url, back_up_now, cancel_sign_in, computers,
    confirm_recovery, enter_recovery, list_backups, make_key, new_recovery, refresh, remove_computer, save_settings, set_name, sign_in, sign_out,
    start_restore,
};

/// The status, after asking Hersir Cloud for the plan and the key.
#[tauri::command]
pub async fn cloud_status(st: tauri::State<'_, AppState>) -> R<CloudStatus> {
    off(&st, |st| Ok(refresh(st))).await
}

/// Opens the browser to sign in and waits for it, up to 10 minutes.
#[tauri::command]
pub async fn cloud_sign_in<Rt: tauri::Runtime>(app: tauri::AppHandle<Rt>, st: tauri::State<'_, AppState>) -> R<CloudStatus> {
    use tauri_plugin_opener::OpenerExt;
    off(&st, move |st| {
        sign_in(st, |url| app.opener().open_url(url, None::<&str>).map_err(|e| format!("Couldn't open your browser: {e}")), SIGN_IN_TIMEOUT)
    })
    .await
}

/// Memory only.
#[tauri::command]
pub async fn cloud_cancel_sign_in(st: tauri::State<'_, AppState>) -> R<()> {
    cancel_sign_in(&st);
    Ok(())
}

#[tauri::command]
pub async fn cloud_sign_out(st: tauri::State<'_, AppState>) -> R<CloudStatus> {
    off(&st, sign_out).await
}

#[tauri::command]
pub async fn cloud_make_key(st: tauri::State<'_, AppState>) -> R<RecoveryShown> {
    off(&st, make_key).await
}

#[tauri::command]
pub async fn cloud_confirm_recovery(st: tauri::State<'_, AppState>, last_group: String) -> R<CloudStatus> {
    off(&st, move |st| confirm_recovery(st, &last_group)).await
}

#[tauri::command]
pub async fn cloud_enter_recovery(st: tauri::State<'_, AppState>, code: String) -> R<CloudStatus> {
    off(&st, move |st| enter_recovery(st, &code)).await
}

#[tauri::command]
pub async fn cloud_new_recovery(st: tauri::State<'_, AppState>) -> R<RecoveryShown> {
    off(&st, new_recovery).await
}

#[tauri::command]
pub async fn cloud_save_settings(st: tauri::State<'_, AppState>, s: SettingsChange) -> R<CloudStatus> {
    off(&st, move |st| save_settings(st, s)).await
}

/// GA-386: *This computer's name*'s Save (`set_name`).
#[tauri::command]
pub async fn cloud_set_name(st: tauri::State<'_, AppState>, name: String) -> R<CloudStatus> {
    off(&st, move |st| set_name(st, &name)).await
}

#[tauri::command]
pub async fn cloud_back_up_now(st: tauri::State<'_, AppState>) -> R<CloudStatus> {
    off(&st, back_up_now).await
}

#[tauri::command]
pub async fn cloud_list_backups(st: tauri::State<'_, AppState>) -> R<Vec<CloudBackup>> {
    off(&st, list_backups).await
}

#[tauri::command]
pub async fn cloud_start_restore(st: tauri::State<'_, AppState>, name: String) -> R<gizai_core::restore::RestoreStatus> {
    off(&st, move |st| start_restore(st, &name)).await
}

#[tauri::command]
pub async fn cloud_computers(st: tauri::State<'_, AppState>) -> R<Vec<CloudComputer>> {
    off(&st, computers).await
}

#[tauri::command]
pub async fn cloud_remove_computer(st: tauri::State<'_, AppState>, id: String, lost: bool) -> R<Vec<CloudComputer>> {
    off(&st, move |st| remove_computer(st, &id, lost)).await
}

/// Opens the account page in the browser.
#[tauri::command]
pub async fn cloud_open_account<Rt: tauri::Runtime>(app: tauri::AppHandle<Rt>, st: tauri::State<'_, AppState>) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let url = account_url(&st);
    app.opener().open_url(url, None::<&str>).map_err(|e| format!("Couldn't open your browser: {e}"))
}
