//! The Editor (`editor`) and a person's card (`hand`): their commands.
use gizai_agents::behind::FolderMain;
use gizai_agents::editor::{DirEntry, EditorApp, FolderGit, OpenedFile, SearchResult};
use gizai_agents::worktree::Commit;
use gizai_core::editor::EditorFolder;
use tauri::State;

use super::{R, off};
use crate::AppState;
use crate::editor::{apps, create, delete, fetch, files, folders, git, list, main, open_in, read, rename, search, update, versions, write};
use crate::hand::HandCard;

// ---- the commands, word for word as contract C2 names them ----

#[tauri::command]
pub async fn editor_folders(st: State<'_, AppState>) -> R<Vec<EditorFolder>> {
    off(&st, folders).await
}

#[tauri::command]
pub async fn editor_list(st: State<'_, AppState>, folder: String, dir: String) -> R<Vec<DirEntry>> {
    off(&st, move |st| list(st, &folder, &dir)).await
}

#[tauri::command]
pub async fn editor_read(st: State<'_, AppState>, folder: String, path: String) -> R<OpenedFile> {
    off(&st, move |st| read(st, &folder, &path)).await
}

#[tauri::command]
pub async fn editor_write(st: State<'_, AppState>, folder: String, path: String, text: String, version: String) -> R<String> {
    off(&st, move |st| write(st, &folder, &path, &text, &version)).await
}

#[tauri::command]
pub async fn editor_create(st: State<'_, AppState>, folder: String, path: String, dir: bool) -> R<()> {
    off(&st, move |st| create(st, &folder, &path, dir)).await
}

#[tauri::command]
pub async fn editor_rename(st: State<'_, AppState>, folder: String, from: String, to: String) -> R<()> {
    off(&st, move |st| rename(st, &folder, &from, &to)).await
}

#[tauri::command]
pub async fn editor_delete(st: State<'_, AppState>, folder: String, path: String) -> R<()> {
    off(&st, move |st| delete(st, &folder, &path)).await
}

#[tauri::command]
pub async fn editor_files(st: State<'_, AppState>, folder: String) -> R<Vec<String>> {
    off(&st, move |st| files(st, &folder)).await
}

#[tauri::command]
pub async fn editor_search(st: State<'_, AppState>, folder: String, query: String, case_sensitive: bool, whole_word: bool, regex: bool)
    -> R<SearchResult> {
    off(&st, move |st| search(st, &folder, &query, case_sensitive, whole_word, regex)).await
}

#[tauri::command]
pub async fn editor_git(st: State<'_, AppState>, folder: String) -> R<FolderGit> {
    off(&st, move |st| git(st, &folder)).await
}

#[tauri::command]
pub async fn editor_versions(st: State<'_, AppState>, folder: String, paths: Vec<String>) -> R<Vec<String>> {
    off(&st, move |st| versions(st, &folder, &paths)).await
}

#[tauri::command]
pub async fn editor_apps(st: State<'_, AppState>) -> R<Vec<EditorApp>> {
    off(&st, |st| Ok(apps(st))).await
}

#[tauri::command]
pub async fn open_in_app(st: State<'_, AppState>, app: String, folder: String, path: Option<String>, line: Option<u32>) -> R<()> {
    off(&st, move |st| open_in(st, &app, &folder, path.as_deref(), line)).await
}

// ---- contract C3's commands (GA-110) ----

#[tauri::command]
pub async fn editor_main(st: State<'_, AppState>, folder: String) -> R<FolderMain> {
    off(&st, move |st| main(st, &folder)).await
}

#[tauri::command]
pub async fn editor_fetch(st: State<'_, AppState>, folder: String) -> R<FolderMain> {
    off(&st, move |st| fetch(st, &folder)).await
}

#[tauri::command]
pub async fn editor_update(st: State<'_, AppState>, folder: String) -> R<String> {
    update(&st, &folder).await
}

// ---- a person's card, word for word as contract C4 names them (GA-111; the work is in `hand`) ----

#[tauri::command]
pub async fn start_by_hand(st: State<'_, AppState>, task_id: String) -> R<HandCard> {
    crate::hand::start(&st, &task_id).await
}

#[tauri::command]
pub async fn hand_card(st: State<'_, AppState>, task_id: String) -> R<HandCard> {
    crate::hand::card(&st, &task_id).await
}

#[tauri::command]
pub async fn hand_commit(st: State<'_, AppState>, task_id: String, message: String) -> R<Commit> {
    crate::hand::commit(&st, &task_id, &message).await
}

#[tauri::command]
pub async fn hand_push(st: State<'_, AppState>, task_id: String) -> R<String> {
    crate::hand::push(&st, &task_id).await
}

#[tauri::command]
pub async fn hand_over(st: State<'_, AppState>, task_id: String) -> R<String> {
    crate::hand::over(&st, &task_id).await
}
