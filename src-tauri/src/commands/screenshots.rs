//! A card's Screenshots tab (GA-182, contract CS): its commands.
use gizai_core::screenshots::{self as core_shots, ScreenshotSet};
use tauri::State;

use crate::AppState;

/// The card's screenshot sets, newest run first (contract CS): every ended run of the card that got the Screenshots
/// section, with its pictures, what it left out, why it had no preview and its commit; also a run that saved none.
#[tauri::command]
pub async fn list_screenshots(st: State<'_, AppState>, task_id: String) -> Result<Vec<ScreenshotSet>, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core_shots::sets(&st.db, &task_id).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())?
}

/// One screenshot's bytes (PNG, JPEG or WebP), as an ArrayBuffer for a blob: URL: only a run's screenshot, by its id,
/// read from the blob store; any other file id is refused.
#[tauri::command]
pub async fn screenshot_bytes(st: State<'_, AppState>, file_id: String) -> Result<tauri::ipc::Response, String> {
    let st = st.inner().clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || core_shots::bytes(&st.db, &st.data_dir, &file_id).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}
