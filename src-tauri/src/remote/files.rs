//! Files between a host and its devices (GA-374; research 3.12, *Files in* and *Files out*, 3.15 and 5.8; PROTOCOL.md,
//! *Blobs*). A file goes through Hersir Cloud's relay as a blob, sealed with the session's blob key
//! (`gizai_cloud_client::blob`), so the server never sees its bytes.
//!
//! - **Files in** (a device's file on its host, up to 100 MB): the device uploads it as a blob, then asks the host to take
//!   it (`remote_take_upload { blobId, name, bytes, sha256, salt }`; `salt`, since GA-380, is the 32 random bytes in
//!   base64 that the blob's key was made with). The host downloads, opens and checks it into
//!   `<data dir>/remote-uploads/<upload id>/<name>` and answers `{ "path": "remote:<upload id>/<name>" }`. A device names
//!   files in `add_files`, `check_files` and `send_chat` by such paths only (`dispatch::check`); the host reads them from
//!   its uploads (`resolve`), so a file on a card or in the Chief's chat is added as if it was added on the host. Uploads
//!   are deleted after 24 hours (`sweep_uploads`: at start, every hour, and with each upload). A file over 100 MB is
//!   refused with "Files from another device can be up to 100 MB.".
//! - **Files out** (a host's file on a device): `open_file`, `remote_file` and `screenshot_bytes` are answered with a
//!   blob, `{ "t": "blob", "id", "blob_id", "bytes", "sha256", "mime", "name", "salt" }` (`bytes` and `sha256` are the
//!   file's own; `name` is beyond PROTOCOL.md's message, for the device's copy; `salt` as above), and so is an answer
//!   over the session's 1 MiB (`mime` `application/json`). `reply` makes the message.
//! - **The desktop as a device** (`forward`, GA-380): only `check_files` uploads this computer's files, the paths the
//!   window picked, dropped or pasted (`upload_checked`), and its answer's `ok` holds only the `remote:` paths that call
//!   sent (`own_check`): a host can't name a file of this computer there. `send_chat` and `add_files` carry only
//!   `remote:` paths (`only_uploaded`): a path on this computer is refused with "Add the file again: it wasn't
//!   uploaded.", and nothing is uploaded. A file the host opens is downloaded into
//!   `<data dir>/remote-files/<id>/<name>` (deleted after 24 hours too) with the system's mark for a downloaded file and
//!   without the right to run (`mark_downloaded`), and opened here, unless it is of a type that can run (`can_run`):
//!   that one is shown in its folder. A screenshot's bytes go to the window as they would on the host.
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::blob::{self, MAX_ANSWER, MAX_FILE, TOO_LARGE};
use gizai_cloud_client::noise::BLOB_SALT;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::{Caller, noise, now, pairing};
use crate::AppState;

/// Where a host keeps its devices' uploads: `<data dir>/remote-uploads/<upload id>/<name>`.
pub const UPLOADS: &str = "remote-uploads";
/// Where a device keeps the host's files it opened: `<data dir>/remote-files/<blob id>/<name>`.
pub const OPENED: &str = "remote-files";
/// A file from another device, as the host names it to that device.
pub const PREFIX: &str = "remote:";
/// How long an upload, or a host's file opened here, is kept.
pub const KEEP: Duration = Duration::from_secs(24 * 60 * 60);
/// The commands a host answers with a file (a blob).
pub const FILES_OUT: [&str; 3] = ["open_file", "remote_file", "screenshot_bytes"];
/// How long a device waits for its host to take an upload of up to 100 MB.
pub const TAKE_LIMIT: Duration = Duration::from_secs(30 * 60);
/// `send_chat` or `add_files` with a path on this computer, on another computer's workspace (GA-380): only
/// `check_files` uploads, so the window adds a file there first. Word for word.
pub const NOT_UPLOADED: &str = "Add the file again: it wasn't uploaded.";
/// A file from a host of a type that can run is shown in its folder instead of opened (GA-380). Word for word.
pub const CAN_RUN: &str = "This file can run programs, so Hersir shows it in its folder instead of opening it.";
/// The types of file that can run, on every system (GA-380): a host's file of one of these is never opened here.
pub const RUNNABLE: [&str; 21] = [
    "app", "command", "terminal", "tool", "workflow", "pkg", "sh", "exe", "bat", "cmd", "com", "ps1", "vbs", "js", "msi",
    "lnk", "scr", "hta", "desktop", "appimage", "run",
];

/// The uploads folder of a host.
pub fn uploads_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(UPLOADS)
}

/// A file name as a host keeps it: no folders, nothing a file system refuses (Windows' `<>:"|?*` included), at most
/// 200 characters; "file" when nothing is left.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .take(200).collect();
    // Windows drops a name's trailing dots and spaces
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." { "file".into() } else { cleaned }
}

/// A `remote:` path's upload id and name, when it is one a host makes: `remote:<UUID>/<safe name>`.
pub fn token_parts(path: &str) -> Option<(&str, &str)> {
    let (id, name) = path.strip_prefix(PREFIX)?.split_once('/')?;
    let uuid = id.len() == 36 && id.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() });
    (uuid && !name.is_empty() && safe_name(name) == name).then_some((id, name))
}

/// Whether `path` is a `remote:` path a host makes.
pub fn is_token(path: &str) -> bool {
    token_parts(path).is_some()
}

/// Where a `remote:` path's file is on this host.
pub fn local_path(data_dir: &Path, token: &str) -> Option<PathBuf> {
    token_parts(token).map(|(id, name)| uploads_dir(data_dir).join(id.to_ascii_lowercase()).join(name))
}

// ---- the host: files in ----

fn refused(message: impl Into<String>) -> (String, String) {
    (message.into(), "refused".into())
}

fn failed(message: impl Into<String>) -> (String, String) {
    (message.into(), "failed".into())
}

/// `remote_take_upload { blobId, name, bytes, sha256, salt }`: a device's file, uploaded as a blob in its session with
/// this host, kept in this host's uploads for 24 hours. Its key is made with the device's `salt` (GA-380); a blob id the
/// session had before is refused. Answers `{ "path": "remote:<upload id>/<name>" }`.
pub fn take_upload(st: &AppState, caller: &Caller, args: &Value) -> Result<Value, (String, String)> {
    let text = |k: &str| args.get(k).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    let blob_id = text("blobId").to_ascii_lowercase();
    let sha256 = text("sha256").to_ascii_lowercase();
    let Some(bytes) = args.get("bytes").and_then(Value::as_u64) else { return Err(failed("The file's size is missing.")) };
    if bytes > MAX_FILE {
        return Err(refused(TOO_LARGE));
    }
    if blob_id.is_empty() || blob_id.len() > 64 || !blob_id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err(failed("That file isn't one Hersir Cloud relayed."));
    }
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(failed("The file's SHA-256 is missing."));
    }
    let Some(salt) = blob::read_salt(&text("salt")) else { return Err(failed("The file's salt is missing.")) };
    let name = safe_name(&text("name"));
    let key = match noise::hosted_blob_key(st, &caller.device_id, &blob_id, &salt) {
        Some(Ok(key)) => key,
        Some(Err(e)) => return Err(failed(e.to_string())),
        None => return Err(failed(format!("The session with {} ended before its file arrived: add it again.", caller.name))),
    };
    let api = crate::cloud::signed(st).map_err(failed)?.api;
    let id = gizai_core::ids::new_id();
    let dir = uploads_dir(&st.data_dir).join(&id);
    let got = (|| -> Result<(), CloudError> {
        std::fs::create_dir_all(&dir)?;
        let part = dir.join(".incoming");
        let mut out = BufWriter::new(File::create(&part)?);
        blob::download(&api, &blob_id, &key, bytes, &sha256, MAX_FILE, &mut out)?;
        out.into_inner().map_err(|e| CloudError::Local(e.to_string()))?.sync_all()?;
        std::fs::rename(&part, dir.join(&name))?;
        Ok(())
    })();
    if let Err(e) = got {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(match e {
            CloudError::FileTooLarge(_) => refused(TOO_LARGE),
            e => failed(format!("{name} from {} didn't arrive: {}", caller.name, crate::cloud::refused(st, e))),
        });
    }
    sweep_uploads(&st.data_dir, now());
    Ok(json!({ "path": format!("{PREFIX}{id}/{name}") }))
}

/// The key of a device's command that names files: `files` for `send_chat` and `message_coordinator`, `paths` for `add_files` and `check_files`.
pub fn paths_key(cmd: &str) -> Option<&'static str> {
    match cmd {
        "send_chat" | "message_coordinator" => Some("files"),
        "add_files" | "check_files" => Some("paths"),
        _ => None,
    }
}

/// A device's `add_files`, `check_files` or `send_chat` with its `remote:` paths as this host's uploads (`dispatch::check`
/// refused every other path already).
pub fn resolve(st: &AppState, cmd: &str, args: &Value) -> Value {
    let Some(key) = paths_key(cmd) else { return args.clone() };
    let mut out = args.clone();
    if let Some(list) = out.get_mut(key).and_then(Value::as_array_mut) {
        for p in list.iter_mut() {
            if let Some(local) = p.as_str().and_then(|t| local_path(&st.data_dir, t)) {
                *p = Value::String(local.display().to_string());
            }
        }
    }
    out
}

/// `check_files`' answer for a device: the uploads it names by this host's paths, by their `remote:` paths again.
pub fn unresolve_check(st: &AppState, args: &Value, mut answer: Value) -> Value {
    let tokens: Vec<(String, String)> = args.get("paths").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str)
        .filter_map(|t| local_path(&st.data_dir, t).map(|p| (p.display().to_string(), t.to_string()))).collect()).unwrap_or_default();
    if let Some(ok) = answer.get_mut("ok").and_then(Value::as_array_mut) {
        for p in ok.iter_mut() {
            if let Some((_, t)) = tokens.iter().find(|(local, _)| Some(local.as_str()) == p.as_str()) {
                *p = Value::String(t.clone());
            }
        }
    }
    answer
}

/// When a folder of `remote-uploads` or `remote-files` was made (ms): its UUIDv7 name's time, else when it last changed.
fn made_at(entry: &std::fs::DirEntry) -> Option<i64> {
    let name = entry.file_name().to_string_lossy().into_owned();
    // a UUIDv7 (`ids::new_id`): its first 48 bits are its time in ms, and its 13th hex digit is the version, 7
    let hexes: String = name.chars().filter(|c| *c != '-').collect();
    if name.len() == 36 && hexes.len() == 32 && hexes.bytes().all(|b| b.is_ascii_hexdigit()) && hexes.as_bytes()[12] == b'7'
        && let Ok(ms) = i64::from_str_radix(&hexes[..12], 16)
    {
        return Some(ms);
    }
    let modified = entry.metadata().ok()?.modified().ok()?;
    modified.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as i64)
}

/// Deletes what is older than 24 hours in `dir` (each upload or opened file is a folder of its own): how many went.
fn sweep(dir: &Path, now_ms: i64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let keep = KEEP.as_millis() as i64;
    let mut gone = 0;
    for e in entries.flatten() {
        if made_at(&e).is_some_and(|t| now_ms - t >= keep) {
            let p = e.path();
            let done = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            match done {
                Ok(()) => gone += 1,
                Err(err) => eprintln!("hersir: removing {} failed: {err}", p.display()),
            }
        }
    }
    gone
}

/// Deletes the uploads of this host's devices, and the host files this computer opened as a device, that are older than
/// 24 hours (as at `now_ms`): how many went.
pub fn sweep_uploads(data_dir: &Path, now_ms: i64) -> usize {
    sweep(&uploads_dir(data_dir), now_ms) + sweep(&data_dir.join(OPENED), now_ms)
}

// ---- the host: files out ----

/// The file a device asks for (`open_file { id }`, `remote_file { fileId }`, `screenshot_bytes { fileId }`), without its
/// bytes: `{ "file": { id, name, mime, bytes, sha256 } }`, which `reply` sends as a blob. A screenshot must be a run's,
/// as on the host.
pub fn file_out(st: &AppState, cmd: &str, args: &Value) -> Result<Value, (String, String)> {
    let key = if cmd == "open_file" { "id" } else { "fileId" };
    let Some(id) = args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(failed(format!("command {cmd} missing required key {key}")));
    };
    let f = if cmd == "screenshot_bytes" {
        gizai_core::screenshots::shot(&st.db, id).map_err(|e| failed(e.to_string()))?
    } else {
        gizai_core::files::get(&st.db, id).map_err(|e| failed(e.to_string()))?
    };
    Ok(json!({ "file": { "id": f.id, "name": f.name, "mime": f.mime, "bytes": f.size_bytes, "sha256": f.sha256 } }))
}

/// The message that answers a device's call `id`: `ok` with the answer, `err` with the sentence and kind, or `blob` for
/// a file (`FILES_OUT`) and for an answer over the session's 1 MiB.
pub(crate) fn reply(st: &AppState, device_id: &str, id: &Value, cmd: &str, out: Result<Value, (String, String)>) -> Value {
    let me = crate::cloud::computer_name(st);
    let err = |message: String, kind: &str| json!({ "t": "err", "id": id, "message": message, "kind": kind });
    let v = match out {
        Ok(v) => v,
        Err((message, kind)) => return err(message, &kind),
    };
    if FILES_OUT.contains(&cmd) {
        let f = &v["file"];
        let (Some(sha), Some(len)) = (f["sha256"].as_str(), f["bytes"].as_u64()) else {
            return err(super::dispatch::files_out(&me), "failed");
        };
        let name = f["name"].as_str().unwrap_or("file").to_string();
        let mime = f["mime"].as_str().map(String::from);
        let path = gizai_core::files::blob_path(&st.data_dir, sha);
        let sent = File::open(&path).map_err(|e| format!("Couldn't read {name} on {me}: {e}"))
            .and_then(|mut src| send_blob(st, device_id, len, &mut src, MAX_FILE));
        return match sent {
            Ok(s) => json!({
                "t": "blob", "id": id, "blob_id": s.blob_id, "bytes": s.bytes, "sha256": s.sha256, "mime": mime, "name": name, "salt": s.salt,
            }),
            Err(e) => err(e, "failed"),
        };
    }
    let m = json!({ "t": "ok", "id": id, "v": v });
    if noise::fits(&m) {
        return m;
    }
    // too large for one message: the answer goes as a blob
    let Ok(json) = serde_json::to_vec(&v) else { return err(super::dispatch::too_large(&me), "failed") };
    if json.len() as u64 > MAX_ANSWER {
        return err(super::dispatch::too_large(&me), "failed");
    }
    match send_blob(st, device_id, json.len() as u64, &mut &json[..], MAX_ANSWER) {
        Ok(s) => json!({
            "t": "blob", "id": id, "blob_id": s.blob_id, "bytes": s.bytes, "sha256": s.sha256, "mime": "application/json", "salt": s.salt,
        }),
        Err(e) => err(e, "failed"),
    }
}

/// Sends `len` bytes from `src` to a device of this host as a blob, sealed with its session's key for that blob (a new
/// salt for each, GA-380).
fn send_blob(st: &AppState, device_id: &str, len: u64, src: &mut dyn Read, max: u64) -> Result<blob::Sent, String> {
    let api = crate::cloud::signed(st)?.api;
    let me = crate::cloud::computer_name(st);
    let key = |blob_id: &str, salt: &[u8; BLOB_SALT]| noise::hosted_blob_key(st, device_id, blob_id, salt).unwrap_or_else(|| Err(blob::session_ended()));
    blob::upload(&api, device_id, len, src, max, &key)
        .map_err(|e| match e {
            CloudError::FileTooLarge(_) => TOO_LARGE.to_string(),
            e => format!("{me} couldn't send it: {}", crate::cloud::refused(st, e)),
        })
}

// ---- the desktop as a device ----

/// A blob a host answered with: its id, the file's size, SHA-256, kind and name, and its key, from the session it came in.
pub struct BlobAnswer {
    pub blob_id: String,
    pub bytes: u64,
    pub sha256: String,
    pub mime: Option<String>,
    pub name: Option<String>,
    key: Zeroizing<[u8; 32]>,
}

impl std::fmt::Debug for BlobAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlobAnswer").field("blob_id", &self.blob_id).field("bytes", &self.bytes).field("mime", &self.mime)
            .field("name", &self.name).finish_non_exhaustive()
    }
}

impl BlobAnswer {
    /// A `blob` message, with the key of the session it came in (`Session::take_blob_key`), made with the message's
    /// `salt` (GA-380). None when the message isn't one this Hersir can read (no salt either); the key's refusal (a blob
    /// id the session had before) as it came.
    pub(crate) fn of(m: &Value, key: impl FnOnce(&str, &[u8; BLOB_SALT]) -> noise::BlobKey) -> Option<Result<BlobAnswer, CloudError>> {
        let blob_id = m.get("blob_id").and_then(Value::as_str)?.trim().to_ascii_lowercase();
        let bytes = m.get("bytes").and_then(Value::as_u64)?;
        let sha256 = m.get("sha256").and_then(Value::as_str)?.trim().to_ascii_lowercase();
        let salt = blob::read_salt(m.get("salt").and_then(Value::as_str)?)?;
        let text = |k: &str| m.get(k).and_then(Value::as_str).map(String::from);
        Some(key(&blob_id, &salt).map(|key| BlobAnswer { key, blob_id, bytes, sha256, mime: text("mime"), name: text("name") }))
    }

    /// Whether it is an answer's JSON rather than a file.
    pub fn is_json(&self) -> bool {
        self.mime.as_deref() == Some("application/json")
    }
}

/// Downloads a blob answer into memory: at most `max` bytes.
pub fn fetch(st: &AppState, b: &BlobAnswer, max: u64) -> Result<Vec<u8>, String> {
    let api = crate::cloud::signed(st)?.api;
    let mut out = Vec::new();
    blob::download(&api, &b.blob_id, &b.key, b.bytes, &b.sha256, max, &mut out).map_err(|e| crate::cloud::refused(st, e))?;
    Ok(out)
}

/// Downloads a blob answer that is a file of the host's into `<data dir>/remote-files/<id>/<its name>`: where it is.
/// It never may run, and it has the system's mark for a downloaded file (`mark_downloaded`, GA-380).
pub fn fetch_file(st: &AppState, b: &BlobAnswer) -> Result<PathBuf, String> {
    let api = crate::cloud::signed(st)?.api;
    let dir = st.data_dir.join(OPENED).join(gizai_core::ids::new_id());
    let path = dir.join(safe_name(b.name.as_deref().unwrap_or("file")));
    let got = (|| -> Result<(), CloudError> {
        std::fs::create_dir_all(&dir)?;
        let part = dir.join(".incoming");
        let mut out = BufWriter::new(File::create(&part)?);
        blob::download(&api, &b.blob_id, &b.key, b.bytes, &b.sha256, MAX_FILE, &mut out)?;
        out.into_inner().map_err(|e| CloudError::Local(e.to_string()))?.flush()?;
        mark_downloaded(&part)?;
        std::fs::rename(&part, &path)?;
        Ok(())
    })();
    if let Err(e) = got {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(crate::cloud::refused(st, e));
    }
    sweep_uploads(&st.data_dir, now());
    Ok(path)
}

/// Uploads one of this computer's files to the host `host_id`: its `remote:` path there. Refused before anything is
/// sent when it is over 100 MB (`TOO_LARGE`), a folder or can't be read. Tried once more when the session changed on
/// the way (its key is the session's).
pub fn upload(st: &AppState, host_id: &str, path: &Path) -> Result<String, String> {
    let name = safe_name(&path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let meta = std::fs::metadata(path).map_err(|_| format!("can't read {name}"))?;
    if !meta.is_file() {
        return Err(format!("{name} is a folder, not a file"));
    }
    if meta.len() > MAX_FILE {
        return Err(TOO_LARGE.into());
    }
    let host = pairing::host(st, host_id).map(|h| h.name).unwrap_or_else(|| "the other computer".into());
    let mut tries = 0;
    loop {
        tries += 1;
        noise::session_up(st, host_id)?;
        let session = noise::device_session_id(st, host_id);
        let api = crate::cloud::signed(st)?.api;
        let mut src = File::open(path).map_err(|_| format!("can't read {name}"))?;
        // a new salt for this file, and a blob id this session hasn't had (GA-380)
        let key = |blob_id: &str, salt: &[u8; BLOB_SALT]| noise::device_blob_key(st, host_id, blob_id, salt).unwrap_or_else(|| Err(blob::session_ended()));
        let sent = blob::upload(&api, host_id, meta.len(), &mut src, MAX_FILE, &key)
            .map_err(|e| match e {
                CloudError::FileTooLarge(_) => TOO_LARGE.to_string(),
                e => format!("{name} couldn't be sent to {host}: {}", crate::cloud::refused(st, e)),
            })?;
        let args = json!({ "blobId": sent.blob_id, "name": name, "bytes": sent.bytes, "sha256": sent.sha256, "salt": sent.salt });
        match noise::call(st, host_id, "remote_take_upload", &args, TAKE_LIMIT) {
            Ok(v) => {
                return v.get("path").and_then(Value::as_str).filter(|p| is_token(p)).map(String::from)
                    .ok_or_else(|| format!("{host} didn't take {name}: update Hersir on {host}."));
            }
            // a new session meanwhile: the host has another key, so the file goes again
            Err(_) if tries < 2 && noise::device_session_id(st, host_id) != session => continue,
            Err(e) => return Err(e),
        }
    }
}

/// The window's `check_files` for the host `host_id` (GA-380: the one command that uploads this computer's files, the
/// paths the window picked, dropped or pasted): each path of this computer uploaded and named by its `remote:` path
/// there, a `remote:` path as it is. The arguments to send, the `remote:` paths they name (all the answer's `ok` may
/// hold, `own_check`), and a sentence for each file that couldn't go.
pub fn upload_checked(st: &AppState, host_id: &str, args: &Value) -> (Value, Vec<String>, Vec<String>) {
    let list: Vec<String> = args.get("paths").and_then(Value::as_array)
        .map(|l| l.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    let mut sent = Vec::with_capacity(list.len());
    let mut failed = vec![];
    for p in list {
        if is_token(&p) {
            sent.push(p);
            continue;
        }
        let name = Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
        match upload(st, host_id, Path::new(&p)) {
            Ok(token) => sent.push(token),
            Err(e) if e == TOO_LARGE => failed.push(format!("{name}: {TOO_LARGE}")),
            Err(e) => failed.push(e),
        }
    }
    let mut out = args.clone();
    out["paths"] = json!(sent);
    (out, sent, failed)
}

/// `check_files`' answer from a host as the window gets it (GA-380): `ok` holds only the `remote:` paths the call sent
/// (`sent`), each once, in the host's order, so a host can't name a file of this computer there; `failed` has the files
/// that couldn't go from here (`failed`), then the host's sentences. Anything else in the host's answer is dropped.
pub fn own_check(answer: &Value, sent: &[String], failed: Vec<String>) -> Value {
    let mut ok: Vec<String> = vec![];
    for p in answer.get("ok").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if sent.iter().any(|s| s == p) && !ok.iter().any(|o| o == p) {
            ok.push(p.to_string());
        }
    }
    let mut all = failed;
    all.extend(answer.get("failed").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from));
    json!({ "ok": ok, "failed": all })
}

/// `send_chat`'s `files` and `add_files`' `paths` from the window for another computer (GA-380): only `remote:` paths,
/// which `check_files` made. Any other path (one of this computer's) is refused with `NOT_UPLOADED`, before anything is
/// uploaded or sent. No files (none, or null) are fine.
pub fn only_uploaded(cmd: &str, args: &Value) -> Result<(), String> {
    let Some(key) = paths_key(cmd) else { return Ok(()) };
    match args.get(key) {
        None | Some(Value::Null) => Ok(()),
        Some(Value::Array(list)) if list.iter().all(|p| p.as_str().is_some_and(is_token)) => Ok(()),
        Some(_) => Err(NOT_UPLOADED.into()),
    }
}

// ---- a host's file on this computer (GA-380) ----

/// Whether a file of this name can run programs when it is opened, on any system (`RUNNABLE`, ignoring case): a host's
/// file of such a type is shown in its folder instead (`CAN_RUN`).
pub fn can_run(name: &str) -> bool {
    // As Windows reads a name: without its trailing dots and spaces, and of the type after its last dot, even when that
    // dot is its first character (Windows runs a file named ".bat" as a batch file). Rust's `Path::extension` gives no
    // type for such a name, so it isn't used here.
    let name = name.trim_end_matches(['.', ' ']);
    name.rsplit_once('.').is_some_and(|(_, ext)| RUNNABLE.iter().any(|r| ext.eq_ignore_ascii_case(r)))
}

/// Marks a file from a host as the system marks a downloaded one, and takes away its right to run (GA-380): no execute
/// bits on macOS and Linux (read and write for this user only), macOS's `com.apple.quarantine` and Windows'
/// `Zone.Identifier` stream (the Internet zone). The execute bits must go; a mark the file system can't keep is left
/// out, with a line in Hersir's log.
pub fn mark_downloaded(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    if let Err(e) = system_mark(path) {
        eprintln!("hersir: marking {} as downloaded failed: {e}", path.display());
    }
    Ok(())
}

/// macOS's quarantine mark: `flags;time;agent;event`, flags 0081 (downloaded), the time in seconds in hex, no event id.
pub fn quarantine_value(unix_secs: u64) -> String {
    format!("0081;{unix_secs:08x};Hersir;")
}

/// Windows' mark of the web: the `Zone.Identifier` stream's text, the Internet zone (3).
pub const ZONE_IDENTIFIER: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";

#[cfg(target_os = "macos")]
const QUARANTINE: &[u8] = b"com.apple.quarantine\0";

#[cfg(target_os = "macos")]
fn c_path(path: &Path) -> std::io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| std::io::Error::other("the path has a NUL byte"))
}

#[cfg(target_os = "macos")]
fn system_mark(path: &Path) -> std::io::Result<()> {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let value = quarantine_value(secs);
    let p = c_path(path)?;
    // SAFETY: the path and the name end with NUL; the value is `value.len()` bytes; position 0 and no options.
    let r = unsafe { libc::setxattr(p.as_ptr(), QUARANTINE.as_ptr().cast(), value.as_ptr().cast(), value.len(), 0, 0) };
    if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

#[cfg(windows)]
fn zone_stream(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(":Zone.Identifier");
    PathBuf::from(s)
}

#[cfg(windows)]
fn system_mark(path: &Path) -> std::io::Result<()> {
    std::fs::write(zone_stream(path), ZONE_IDENTIFIER)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system_mark(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// The system's mark for a downloaded file on `path`, as `mark_downloaded` left it: the quarantine attribute's value on
/// macOS, the `Zone.Identifier` stream's text on Windows; None without one, and on other systems (for tests).
pub fn download_mark(path: &Path) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let p = c_path(path).ok()?;
        let mut buf = vec![0u8; 1024];
        // SAFETY: the path and the name end with NUL; `buf` has room for `buf.len()` bytes; position 0 and no options.
        let n = unsafe { libc::getxattr(p.as_ptr(), QUARANTINE.as_ptr().cast(), buf.as_mut_ptr().cast(), buf.len(), 0, 0) };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }
    #[cfg(windows)]
    {
        std::fs::read_to_string(zone_stream(path)).ok()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = path;
        None
    }
}
