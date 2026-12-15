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
//! Files (GA-374, `files`; GA-380): only `check_files` uploads this computer's files, the paths the window picked, dropped
//! or pasted, and sends them as their `remote:` paths there (a file that can't go is among its `failed`); its answer's
//! `ok` holds only the `remote:` paths that call sent, whatever the host answered. `send_chat` and `add_files` carry only
//! `remote:` paths: a path on this computer is refused with "Add the file again: it wasn't uploaded.", and nothing is
//! uploaded. `paste_clipboard_image` reads this computer's clipboard (`RUNS_HERE`) into a file that `check_files`
//! uploads; `open_file` downloads the host's file, marked as downloaded, and opens it here, or shows it in its folder when
//! it is of a type that can run; `screenshot_bytes` gives the window the host's screenshot as it would on the host.
//!
//! Each forwarded call is in Hersir's log at debug level (GA-421, `logs::debug`): its command, its answer's size, whether
//! it came as a blob, and the time from sending it to its answer (`measure_line`).
//!
//! `tauri::ipc::Invoke` isn't stable across Tauri's minor versions, so Tauri is pinned to its minor version (Cargo.toml).
use std::time::{Duration, Instant};

use serde_json::Value;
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

/// A command of the window for the host it shows, at most `FORWARD_LIMIT` (GA-380): `check_files` uploads the window's
/// files first (`files::upload_checked`) and answers only with the `remote:` paths it sent (`files::own_check`);
/// `send_chat` and `add_files` go only with `remote:` paths (`files::only_uploaded`); the others go as they are.
pub fn forward(st: &AppState, host: &str, cmd: &str, args: &Value) -> Result<Value, String> {
    match cmd {
        "check_files" => {
            let (args, sent, failed) = files::upload_checked(st, host, args);
            if sent.is_empty() && !failed.is_empty() {
                // none of the files could go: nothing to ask the host
                return Ok(files::own_check(&Value::Null, &sent, failed));
            }
            call_logged(st, host, cmd, &args).map(|answer| files::own_check(&answer, &sent, failed))
        }
        "send_chat" | "message_coordinator" | "add_files" => {
            files::only_uploaded(cmd, args)?;
            call_logged(st, host, cmd, args)
        }
        _ => call_logged(st, host, cmd, args),
    }
}

/// `noise::call` with `FORWARD_LIMIT`, and a line about it in the log at debug level (`measure_line`).
fn call_logged(st: &AppState, host: &str, cmd: &str, args: &Value) -> Result<Value, String> {
    let debug = crate::logs::debug_on();
    let (out, m) = noise::call_measured(st, host, cmd, args, FORWARD_LIMIT, debug);
    if debug {
        crate::logs::debug(&measure_line(cmd, &m, out.is_ok()));
    }
    out
}

/// A forwarded call in the log (GA-421): "forwarded list_tasks: 2483117 bytes as a blob in 1840 ms (its blob after 610
/// ms)", "forwarded get_team: 5310 bytes in 182 ms", "forwarded get_task: refused after 95 ms".
pub fn measure_line(cmd: &str, m: &noise::Measure, ok: bool) -> String {
    let ms = |d: Duration| d.as_millis();
    match (ok, m.blob) {
        (false, _) => format!("forwarded {cmd}: refused after {} ms", ms(m.total)),
        (true, true) => format!("forwarded {cmd}: {} bytes as a blob in {} ms (its blob after {} ms)", m.bytes, ms(m.total), ms(m.answered)),
        (true, false) => format!("forwarded {cmd}: {} bytes in {} ms", m.bytes, ms(m.total)),
    }
}

/// `noise::call_answer` for a file (`open_file`, `screenshot_bytes`), then `get` with its blob, with a line about it in
/// the log at debug level.
fn file_logged<T>(st: &AppState, host: &str, cmd: &str, args: &Value, get: impl FnOnce(&files::BlobAnswer) -> Result<T, String>) -> Result<T, String> {
    let started = Instant::now();
    let answer = noise::call_answer(st, host, cmd, args, FORWARD_LIMIT);
    let mut m = noise::Measure { answered: started.elapsed(), ..noise::Measure::default() };
    let out = match answer {
        Ok(Answer::Blob(b)) if !b.is_json() => {
            m.blob = true;
            m.bytes = b.bytes;
            get(&b)
        }
        Ok(_) => Err(not_a_file(st, host)),
        Err(e) => Err(e),
    };
    m.total = started.elapsed();
    crate::logs::debug(&measure_line(cmd, &m, out.is_ok()));
    out
}

/// What `open_here` did with a host's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// It opened in this computer's app for it.
    Opened(std::path::PathBuf),
    /// It is of a type that can run (`files::can_run`), so it is shown in its folder (GA-380).
    Shown(std::path::PathBuf),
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

/// `open_here` with what opens a file (`open`) and what shows it in its folder (`reveal`): a host's file that can run is
/// only ever shown (GA-380). What it did, with where the file is.
pub fn open_with(st: &AppState, host: &str, args: &Value, open: &dyn Fn(&std::path::Path) -> Result<(), String>,
                 reveal: &dyn Fn(&std::path::Path) -> Result<(), String>) -> Result<Opened, String> {
    let path = fetch_file(st, host, args)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if files::can_run(&name) {
        reveal(&path)?;
        return Ok(Opened::Shown(path));
    }
    open(&path)?;
    Ok(Opened::Opened(path))
}

/// `open_file`'s file from the host the window shows, downloaded into `<data dir>/remote-files`: where it is.
pub fn fetch_file(st: &AppState, host: &str, args: &Value) -> Result<std::path::PathBuf, String> {
    file_logged(st, host, "open_file", args, |b| files::fetch_file(st, b))
}

/// `screenshot_bytes` on another host's workspace: the screenshot's bytes, which the host sends as a blob.
pub fn screenshot(st: &AppState, host: &str, args: &Value) -> Result<Vec<u8>, String> {
    file_logged(st, host, "screenshot_bytes", args, |b| files::fetch(st, b, gizai_cloud_client::blob::MAX_FILE))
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
