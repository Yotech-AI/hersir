//! The window's `invoke_handler` (GA-373): its commands run here, or on the host it shows (`forward`, which says where
//! each goes and how).
//!
//! `tauri::ipc::Invoke` isn't stable across Tauri's minor versions, so Tauri is pinned to its minor version (Cargo.toml).
use serde_json::Value;
use tauri::ipc::{Invoke, InvokeBody, InvokeError};
use tauri::{AppHandle, Manager, Runtime};

use super::files;
use super::forward::{Opened, destination, forward, open_with, screenshot};
use crate::AppState;

/// The app's `invoke_handler`: `local` (`generate_handler!`'s) for this computer's workspace and the window's own
/// commands, else the command goes to the host the window shows and its answer comes back through `invoke.resolver`.
pub fn handler<R, F>(local: F) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static
where
    R: Runtime,
    F: Fn(Invoke<R>) -> bool + Send + Sync + 'static,
{
    move |invoke: Invoke<R>| {
        let st = invoke.message.webview().try_state::<AppState>().map(|s| s.inner().clone());
        let to = st.as_ref().and_then(|st| destination(st, invoke.message.command()));
        let (Some(st), Some(host)) = (st, to) else { return local(invoke) };
        let cmd = invoke.message.command().to_string();
        let args = match invoke.message.payload() {
            InvokeBody::Json(v) => v.clone(),
            // bytes (a channel's): nothing the window sends to a host
            InvokeBody::Raw(_) => {
                invoke.resolver.reject(format!("{cmd} can't be sent to another computer."));
                return true;
            }
        };
        match cmd.as_str() {
            // the host's file opens here, in this computer's app for it
            "open_file" => {
                let app = invoke.message.webview().app_handle().clone();
                invoke.resolver.respond_async(async move {
                    tauri::async_runtime::spawn_blocking(move || open_here(&st, &app, &host, &args))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|done| done)
                        .map_err(InvokeError::from)
                });
            }
            // the window gets the screenshot's bytes, as from its own host
            "screenshot_bytes" => {
                invoke.resolver.respond_async(async move {
                    tauri::async_runtime::spawn_blocking(move || screenshot(&st, &host, &args))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| bytes)
                        .map(tauri::ipc::Response::new)
                        .map_err(InvokeError::from)
                });
            }
            _ => {
                invoke.resolver.respond_async(async move {
                    tauri::async_runtime::spawn_blocking(move || forward(&st, &host, &cmd, &args))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|answer| answer)
                        .map_err(InvokeError::from)
                });
            }
        }
        true
    }
}

/// `open_file` on another host's workspace: the host sends the file (a blob), which opens here with this computer's app
/// for it, from `<data dir>/remote-files`, marked as downloaded (GA-380). A file of a type that can run is shown in its
/// folder instead, and the window gets `files::CAN_RUN`.
pub fn open_here<R: Runtime>(st: &AppState, app: &AppHandle<R>, host: &str, args: &Value) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let opener = app.opener();
    let opened = open_with(st, host, args, &|p| opener.open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string()),
                           &|p| opener.reveal_item_in_dir(p).map_err(|e| e.to_string()))?;
    match opened {
        Opened::Opened(_) => Ok(()),
        Opened::Shown(_) => Err(files::CAN_RUN.into()),
    }
}
