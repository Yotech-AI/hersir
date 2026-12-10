//! A project's Docs page in Hersir's window (GA-362, `devdocs`): its commands.
use gizai_docs::index::{CommitPatches, Index, SourceFile};

use crate::AppState;
use crate::devdocs::{docs_project, index_of, patches_of, source_of};

/// The Docs page in Hersir's window (src/docs): the project's index, as the docs server gives a browser index.json.
#[tauri::command]
pub async fn docs_index(st: tauri::State<'_, AppState>, project_id: String) -> Result<Index, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || index_of(&st, &docs_project(&st, &project_id)?)).await.map_err(|e| e.to_string())?
}

/// A file's lines for the Docs page in Hersir's window; none for a file the Reference doesn't read.
#[tauri::command]
pub async fn docs_source(st: tauri::State<'_, AppState>, project_id: String, path: String) -> Result<SourceFile, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let project = docs_project(&st, &project_id)?;
        Ok(source_of(&project, &path).unwrap_or(SourceFile { path, lines: vec![] }))
    }).await.map_err(|e| e.to_string())?
}

/// A commit's changed lines for the Docs page in Hersir's window.
#[tauri::command]
pub async fn docs_commit(st: tauri::State<'_, AppState>, project_id: String, hash: String) -> Result<CommitPatches, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || patches_of(&docs_project(&st, &project_id)?, &hash)).await.map_err(|e| e.to_string())?
}
