//! The docs server for a browser (GA-362, `docs_server`): the window's command that starts it.
use crate::AppState;
use crate::docs_server::{start, token};

/// Starts the docs server the first time (127.0.0.1, the first free port of `PORTS`), and gives its address with the
/// key, `http://127.0.0.1:<port>/t/<key>`: a project's page is at `<address>/p/<project id>/`. It runs until Hersir quits.
#[tauri::command]
pub async fn docs_serve(st: tauri::State<'_, AppState>) -> Result<String, String> {
    let port = start(st.inner().clone())?;
    Ok(format!("http://127.0.0.1:{port}/t/{}", token()?))
}
