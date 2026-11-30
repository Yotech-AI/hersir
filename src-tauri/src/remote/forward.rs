//! The desktop as a device (GA-373; research 3.11, 3.12 and 5.8): the window shows one workspace at a time, this
//! computer's own or a host's (`host_select`). The app's `invoke_handler` is the closure `handler` makes:
//!
//! - **this computer's workspace, and the window's own commands** (`window_own`: the app and its window, Use from other
//!   devices and the hosts, the computers of Hersir Cloud): `generate_handler!`'s handler, as before;
//! - **another host's workspace**: the command and its payload, as the window sent them, go to that host in the session
//!   (`noise::call`), and its answer or refusal comes back through `invoke.resolver`. A host that is off refuses at once
//!   ("PC is offline."), and nothing is queued.
//!
//! The host's events come back the same way (`events`): the window hears them under their own names, and none of this
//! computer's own meanwhile (`hides`). `window_own` is the same list as the window's own `WINDOW_OWN` (`src/api.ts`),
//! which keeps those commands running here while a host can't be reached.
//!
//! Files (GA-374, `files`): this computer's paths in `add_files`, `check_files` and `send_chat` are uploaded to the host
//! first and sent as their `remote:` paths there (a file that can't go is among `add_files`' and `check_files`' `failed`,
//! and stops `send_chat`); `paste_clipboard_image` reads this computer's clipboard (`RUNS_HERE`), as its path is uploaded
//! with the message; `open_file` downloads the host's file and opens it here; `screenshot_bytes` gives the window the
//! host's screenshot as it would on the host.
//!
//! `tauri::ipc::Invoke` isn't stable across Tauri's minor versions, so Tauri is pinned to its minor version (Cargo.toml).
use std::time::Duration;

use serde_json::{Value, json};
use tauri::ipc::{Invoke, InvokeBody, InvokeError};
use tauri::{AppHandle, Manager, Runtime};

use super::noise::Answer;
use super::{events, files, lock, noise, pairing};
use crate::AppState;
use crate::runs::Note;

/// How long the window waits for a host's answer to a forwarded command: a host that goes meanwhile fails it sooner
/// ("PC went offline before it answered."), after at most `noise::PROBE_EVERY` and `noise::PROBE_LIMIT`.
pub const FORWARD_LIMIT: Duration = Duration::from_secs(10 * 60);

/// The window's own commands, which run on this computer whichever workspace it shows: the app and its window (research
/// 3.12, "on the MacBook these run on the MacBook itself"), Use from other devices and the hosts, the repository note, and
/// the account's computers and page of Hersir Cloud. The same as `WINDOW_OWN` in `src/api.ts`.
pub fn window_own(cmd: &str) -> bool {
    const EXACT: [&str; 13] = [
        "app_info", "exit_app", "set_unsaved_edits", "close_answer", "glass_support", "onboarding_pending", "finish_onboarding",
        "skip_onboarding", "dismiss_unexpected_end", "hosts", "repo_elsewhere", "cloud_computers", "cloud_open_account",
    ];
    const PREFIX: [&str; 4] = ["selftest_", "tour_", "remote_", "host_"];
    EXACT.contains(&cmd) || PREFIX.iter().any(|p| cmd.starts_with(p))
}

/// Commands of the workspace that run on this computer for the host it shows: `paste_clipboard_image` reads this
/// computer's clipboard into a file here, which `send_chat` uploads with the message (GA-374).
pub const RUNS_HERE: [&str; 1] = ["paste_clipboard_image"];

/// The host the window shows, when it is another computer that is still paired with this one; None: this computer.
pub fn shown(st: &AppState) -> Option<String> {
    let shown = lock(&st.remote.live).shown.clone()?;
    pairing::host(st, &shown).map(|h| h.host_id)
}

/// Where the window's command `cmd` runs: None here, else the host it goes to.
pub fn destination(st: &AppState, cmd: &str) -> Option<String> {
    if window_own(cmd) || RUNS_HERE.contains(&cmd) { None } else { shown(st) }
}

/// Whether the window doesn't get `note` now: one of this computer's own eight events while the window shows another
/// host, whose events take their place.
pub fn hides(st: &AppState, note: &Note) -> bool {
    events::is_own_event(note) && shown(st).is_some()
}

/// `host_select`: the window's workspace, this computer's (its own id) or a paired host's. From then on the window's
/// commands go to that host and its events come to the window; a host that is online gets a session at once. A host
/// that can't be reached may be chosen too (its offline page shows, and its commands are refused at once).
pub fn select(st: &AppState, host_id: &str) -> Result<(), String> {
    let id = host_id.trim().to_ascii_lowercase();
    let me = st.db.device_id().to_ascii_lowercase();
    let shown = if id.is_empty() || id == me {
        None
    } else if pairing::host(st, &id).is_some() {
        Some(id)
    } else {
        return Err("That computer isn't paired with this one.".into());
    };
    super::set_last_host(st, shown.as_deref())?;
    {
        let mut live = lock(&st.remote.live);
        live.shown = shown.clone();
        events::rewatch(&mut live, &st.db.device_id().to_string());
    }
    if let Some(h) = &shown {
        noise::connect(st, h, true);
    }
    Ok(())
}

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

/// A command of the window for the host it shows: this computer's files uploaded first (`files::upload_paths`), then the
/// command, at most `FORWARD_LIMIT`.
pub fn forward(st: &AppState, host: &str, cmd: &str, args: &Value) -> Result<Value, String> {
    let Some(key) = files::paths_key(cmd) else { return noise::call(st, host, cmd, args, FORWARD_LIMIT) };
    let (args, failed) = files::upload_paths(st, host, cmd, args)?;
    let left = args.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    if left == 0 && !failed.is_empty() {
        // none of the files could go: nothing to ask the host
        return Ok(match cmd {
            "add_files" => json!({ "added": [], "failed": failed }),
            _ => json!({ "ok": [], "failed": failed }),
        });
    }
    noise::call(st, host, cmd, &args, FORWARD_LIMIT).map(|answer| files::with_failed(answer, failed))
}

/// `open_file` on another host's workspace: the host sends the file (a blob), which opens here with this computer's app
/// for it, from `<data dir>/remote-files`.
pub fn open_here<R: Runtime>(st: &AppState, app: &AppHandle<R>, host: &str, args: &Value) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = fetch_file(st, host, args)?;
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// `open_file`'s file from the host the window shows, downloaded into `<data dir>/remote-files`: where it is.
pub fn fetch_file(st: &AppState, host: &str, args: &Value) -> Result<std::path::PathBuf, String> {
    match noise::call_answer(st, host, "open_file", args, FORWARD_LIMIT)? {
        Answer::Blob(b) if !b.is_json() => files::fetch_file(st, &b),
        _ => Err(not_a_file(st, host)),
    }
}

/// `screenshot_bytes` on another host's workspace: the screenshot's bytes, which the host sends as a blob.
pub fn screenshot(st: &AppState, host: &str, args: &Value) -> Result<Vec<u8>, String> {
    match noise::call_answer(st, host, "screenshot_bytes", args, FORWARD_LIMIT)? {
        Answer::Blob(b) if !b.is_json() => files::fetch(st, &b, gizai_cloud_client::blob::MAX_FILE),
        _ => Err(not_a_file(st, host)),
    }
}

/// An older host answered without the file.
fn not_a_file(st: &AppState, host: &str) -> String {
    let name = pairing::host(st, host).map(|h| h.name).unwrap_or_else(|| "the other computer".into());
    format!("Update Hersir on {name} to open its files here.")
}

/// `host_select`: the window shows this host's workspace from now on (research 5.8's `hostSelect(hostId)`).
#[tauri::command]
pub async fn host_select(st: tauri::State<'_, AppState>, host_id: String) -> Result<(), String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || select(&st, &host_id)).await.map_err(|e| e.to_string())?
}
