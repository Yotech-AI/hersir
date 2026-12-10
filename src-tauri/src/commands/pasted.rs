//! An image pasted into the Chief Chat's text box (GA-304, `pasted`): the command that reads the clipboard.
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::AppState;
use crate::pasted::{failed, save_png};

/// What the clipboard plugin passes on (as text) when the clipboard holds no image: arboard's `ContentNotAvailable`,
/// for a clipboard with only text on it, or with nothing.
const NO_IMAGE: &str = "The clipboard contents were not available in the requested format or the clipboard is empty.";

/// The clipboard's image, saved as a PNG under `<data dir>/pasted/` (`save_png`): its path, or None when the clipboard
/// holds no image (only text, or nothing). Read off the main thread: on Linux the clipboard libraries can deadlock there.
#[tauri::command]
pub async fn paste_clipboard_image<Rt: Runtime>(app: AppHandle<Rt>, st: State<'_, AppState>) -> Result<Option<String>, String> {
    let dir = st.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let image = match app.clipboard().read_image() {
            Ok(image) => image,
            Err(e) if e.to_string() == NO_IMAGE => return Ok(None),
            Err(e) => return Err(failed(e)),
        };
        save_png(&dir, image.rgba(), image.width(), image.height(), gizai_core::ids::now_ms()).map(|p| Some(p.display().to_string()))
    })
    .await
    .map_err(failed)?
}
