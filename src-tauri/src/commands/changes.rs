//! A card's Changes tab: the window's commands for `changes`.
use tauri::State;

use crate::AppState;
use crate::changes::{CardChanges, FileDiff, file_of_card, of_card, of_run};

/// A card's changed files with their counts: its worktree (uncommitted changes included) against its merge base with
/// main, else its branch, else the range saved at its merge, else its merge commit on main, else the pull request's
/// diff. Each file's texts and hunks come from `card_file_diff`.
#[tauri::command]
pub async fn card_changes(st: State<'_, AppState>, task_id: String) -> Result<CardChanges, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || of_card(&st, &task_id)).await.map_err(|e| e.to_string())?
}

/// One changed file: its text at `from` and at `to` (None: the worktree as it is on disk), and git's hunks between them.
/// An empty `from` is the pull request's diff (source "pull"): this file's part of it.
#[tauri::command]
pub async fn card_file_diff(st: State<'_, AppState>, task_id: String, path: String, old_path: Option<String>,
                            from: String, to: Option<String>) -> Result<FileDiff, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || file_of_card(&st, &task_id, &path, old_path.as_deref(), &from, to.as_deref()))
        .await.map_err(|e| e.to_string())?
}

/// The changes one run committed: from the commit it started at to the one it ended at.
#[tauri::command]
pub async fn run_changes(st: State<'_, AppState>, run_id: String) -> Result<CardChanges, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || of_run(&st, &run_id)).await.map_err(|e| e.to_string())?
}
