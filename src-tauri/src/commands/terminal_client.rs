//! The terminal key (GA-404, `terminal_client`): its commands.
use tauri::State;

use super::{R, off};
use crate::AppState;
use crate::terminal_client::{TerminalClientStatus, new_key, status};

// ---- the commands (on `dispatch::LOCAL` and `HOST_ONLY`) ----

/// The terminal key's fingerprint, when it was made and when it was last used; never the key.
#[tauri::command]
pub async fn terminal_client_status(st: State<'_, AppState>) -> R<TerminalClientStatus> {
    off(&st, status).await
}

/// A new terminal key in place of the old one, which stops working at once; answers its status, never the key.
#[tauri::command]
pub async fn terminal_client_new_key(st: State<'_, AppState>) -> R<TerminalClientStatus> {
    off(&st, new_key).await
}
