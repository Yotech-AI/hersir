//! Hersir's own log (GA-281, `logs`): the page's commands (GA-282), and the panic hook's self-test.
use std::fs;

use tauri::{AppHandle, Runtime};

use crate::AppState;
use crate::logs::{LogsInfo, current, dismiss, folder, info};

/// Settings' log row and the notice after an unexpected end: the logs folder, this start's log and the previous start
/// that ended unexpectedly, until it is dismissed. File work: off the main thread.
#[tauri::command]
pub async fn get_logs_info(st: tauri::State<'_, AppState>) -> Result<LogsInfo, String> {
    let dir = st.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || info(&dir, current())).await.map_err(|e| e.to_string())
}

/// Opens the logs folder (`folder`) in the system's file manager, made first if it went missing.
#[tauri::command]
pub async fn open_logs_folder<Rt: Runtime>(app: AppHandle<Rt>, st: tauri::State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = folder(&st.data_dir);
    let _ = fs::create_dir_all(&dir);
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| format!("Couldn't open {}: {e}", dir.display()))
}

/// Dismisses the unexpected end (`dismiss`): `get_logs_info` says none from now on, also after a restart.
#[tauri::command]
pub async fn dismiss_unexpected_end(st: tauri::State<'_, AppState>) -> Result<(), String> {
    let dir = st.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || dismiss(&dir)).await.map_err(|e| e.to_string())?
}

/// Whether the self-test panic may run: only in a self-test run (`selftest` is HERSIR_SELFTEST being set).
pub fn panic_command(selftest: bool) -> Result<(), String> {
    if selftest { Ok(()) } else { Err("only in a self-test run".into()) }
}

/// The message of the self-test panic.
pub const SELFTEST_PANIC: &str = "the self-test panic (selftest_panic), on the main thread as asked";

/// The panic hook's self-test (QA): panics on the main thread a moment after this returns, so the log gets a `panic:`
/// line with its place and a backtrace, and Hersir most likely ends there, as after a real crash (`running.json` stays,
/// so the next start reports an unexpected end). Refused outside a self-test run (HERSIR_SELFTEST), as `selftest_paste`.
#[tauri::command]
pub async fn selftest_panic(app: AppHandle) -> Result<(), String> {
    panic_command(gizai_agents::env::var("HERSIR_SELFTEST").is_some())?;
    app.run_on_main_thread(|| panic!("{SELFTEST_PANIC}")).map_err(|e| e.to_string())
}
