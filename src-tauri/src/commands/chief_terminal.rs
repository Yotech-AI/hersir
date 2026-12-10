//! The Chief in a terminal (GA-407, `chief_terminal`): its commands.
use tauri::State;

use super::R;
use crate::AppState;
use crate::chief_terminal::{ChiefThread, Opened, list, open_named, thread_named};

// ---- the commands, word for word as contract C2 names them: on `LOCAL` only (`remote::dispatch`) ----

/// Starts the CLI and its terminal (finding the CLI can start your login shell): off the main thread. GA-431: the session
/// `name` (null, missing or "": the default).
#[tauri::command]
pub async fn chief_terminal_open(st: State<'_, AppState>, cols: u16, rows: u16, runs_on: Option<String>, fresh: Option<bool>,
                                 name: Option<String>) -> R<Opened> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || open_named(&st, cols, rows, runs_on.as_deref(), fresh.unwrap_or(false), name.as_deref()))
        .await.map_err(|e| e.to_string())?
}

/// Off the main thread: it may make the chat. GA-431: the session `name`'s (null, missing or "": the default).
#[tauri::command]
pub async fn chief_terminal_thread(st: State<'_, AppState>, name: Option<String>) -> R<ChiefThread> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || thread_named(&st, name.as_deref())).await.map_err(|e| e.to_string())?
}

/// GA-431: the sessions that run (`list`). Off the main thread: a session found ended is ended in Hersir first (`tidy`).
#[tauri::command]
pub async fn chief_terminal_list(st: State<'_, AppState>) -> R<Vec<ChiefThread>> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list(&st)).await.map_err(|e| e.to_string())
}
