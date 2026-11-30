//! Files between a host and its devices (GA-374; research 3.12, *Files in* and *Files out*, 3.15 and 5.8; PROTOCOL.md,
//! *Blobs*). A file goes through Hersir Cloud's relay as a blob, sealed with the session's blob key
//! (`gizai_cloud_client::blob`), so the server never sees its bytes.
//!
//! - **Files in** (a device's file on its host, up to 100 MB): the device uploads it as a blob, then asks the host to take
//!   it (`remote_take_upload { blobId, name, bytes, sha256 }`). The host downloads, opens and checks it into
//!   `<data dir>/remote-uploads/<upload id>/<name>` and answers `{ "path": "remote:<upload id>/<name>" }`. A device names
//!   files in `add_files`, `check_files` and `send_chat` by such paths only (`dispatch::check`); the host reads them from
//!   its uploads (`resolve`), so a file on a card or in the Chief's chat is added as if it was added on the host. Uploads
//!   are deleted after 24 hours (`sweep_uploads`: at start, every hour, and with each upload). A file over 100 MB is
//!   refused with "Files from another device can be up to 100 MB.".
//! - **Files out** (a host's file on a device): `open_file`, `remote_file` and `screenshot_bytes` are answered with a
//!   blob, `{ "t": "blob", "id", "blob_id", "bytes", "sha256", "mime", "name" }` (`bytes` and `sha256` are the file's
//!   own; `name` is beyond PROTOCOL.md's message, for the device's copy), and so is an answer over the session's 1 MiB
//!   (`mime` `application/json`). `reply` makes the message.
//! - **The desktop as a device** (`forward`): the window's own paths are uploaded before `add_files`, `check_files` and
//!   `send_chat` go to the host (`upload_paths`), so its file picker, drops and pasted images work as on the host; a file
//!   the host opens is downloaded into `<data dir>/remote-files/<blob id>/<name>` and opened here (deleted after 24 hours
//!   too), and a screenshot's bytes go to the window as they would on the host.
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::blob::{self, MAX_ANSWER, MAX_FILE, TOO_LARGE};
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

/// `remote_take_upload { blobId, name, bytes, sha256 }`: a device's file, uploaded as a blob in its session with this
/// host, kept in this host's uploads for 24 hours. Answers `{ "path": "remote:<upload id>/<name>" }`.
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
    let name = safe_name(&text("name"));
    let key = noise::hosted_blob_key(st, &caller.device_id, &blob_id)
        .ok_or_else(|| failed(format!("The session with {} ended before its file arrived: add it again.", caller.name)))?;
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

/// The key of a device's command that names files: `files` for `send_chat`, `paths` for `add_files` and `check_files`.
pub fn paths_key(cmd: &str) -> Option<&'static str> {
    match cmd {
        "send_chat" => Some("files"),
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
                Err(err) => eprintln!("gizai: removing {} failed: {err}", p.display()),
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
            Ok(s) => json!({ "t": "blob", "id": id, "blob_id": s.blob_id, "bytes": s.bytes, "sha256": s.sha256, "mime": mime, "name": name }),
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
        Ok(s) => json!({ "t": "blob", "id": id, "blob_id": s.blob_id, "bytes": s.bytes, "sha256": s.sha256, "mime": "application/json" }),
        Err(e) => err(e, "failed"),
    }
}

/// Sends `len` bytes from `src` to a device of this host as a blob, sealed with its session's key.
fn send_blob(st: &AppState, device_id: &str, len: u64, src: &mut dyn Read, max: u64) -> Result<blob::Sent, String> {
    let api = crate::cloud::signed(st)?.api;
    let me = crate::cloud::computer_name(st);
    blob::upload(&api, device_id, len, src, max, &|blob_id| noise::hosted_blob_key(st, device_id, blob_id))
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
    /// A `blob` message, with the key of the session it came in (`Session::blob_key`).
    pub(crate) fn of(m: &Value, key: impl FnOnce(&str) -> Zeroizing<[u8; 32]>) -> Option<BlobAnswer> {
        let blob_id = m.get("blob_id").and_then(Value::as_str)?.trim().to_ascii_lowercase();
        let bytes = m.get("bytes").and_then(Value::as_u64)?;
        let sha256 = m.get("sha256").and_then(Value::as_str)?.trim().to_ascii_lowercase();
        let text = |k: &str| m.get(k).and_then(Value::as_str).map(String::from);
        Some(BlobAnswer { key: key(&blob_id), blob_id, bytes, sha256, mime: text("mime"), name: text("name") })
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

/// Downloads a blob answer that is a file of the host's into `<data dir>/remote-files/<blob id>/<its name>`: where it is.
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
        let sent = blob::upload(&api, host_id, meta.len(), &mut src, MAX_FILE, &|blob_id| noise::device_blob_key(st, host_id, blob_id))
            .map_err(|e| match e {
                CloudError::FileTooLarge(_) => TOO_LARGE.to_string(),
                e => format!("{name} couldn't be sent to {host}: {}", crate::cloud::refused(st, e)),
            })?;
        let args = json!({ "blobId": sent.blob_id, "name": name, "bytes": sent.bytes, "sha256": sent.sha256 });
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

/// The window's `add_files`, `check_files` or `send_chat` for the host `host_id`, with this computer's paths uploaded
/// first and named by their `remote:` paths: the arguments to send, and a sentence for each file that couldn't go
/// (`add_files` and `check_files` add the others; `send_chat` sends nothing then, as a message with a file that can't be
/// added isn't sent on a host either).
pub fn upload_paths(st: &AppState, host_id: &str, cmd: &str, args: &Value) -> Result<(Value, Vec<String>), String> {
    let Some(key) = paths_key(cmd) else { return Ok((args.clone(), vec![])) };
    let Some(list) = args.get(key).and_then(Value::as_array) else { return Ok((args.clone(), vec![])) };
    let mut paths = Vec::with_capacity(list.len());
    let mut failed = vec![];
    for p in list.iter().filter_map(Value::as_str) {
        if is_token(p) {
            paths.push(Value::String(p.to_string()));
            continue;
        }
        let name = Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string());
        match upload(st, host_id, Path::new(p)) {
            Ok(token) => paths.push(Value::String(token)),
            Err(e) if cmd == "send_chat" => {
                return Err(if e == TOO_LARGE { e } else { format!("{e}: remove it from the message and send again") });
            }
            Err(e) if e == TOO_LARGE => failed.push(format!("{name}: {TOO_LARGE}")),
            Err(e) => failed.push(e),
        }
    }
    let mut out = args.clone();
    out[key] = Value::Array(paths);
    Ok((out, failed))
}

/// `add_files`' and `check_files`' answer from the host, with the files that couldn't go from here among its `failed`.
pub fn with_failed(mut answer: Value, failed: Vec<String>) -> Value {
    if failed.is_empty() {
        return answer;
    }
    let mut all: Vec<Value> = failed.into_iter().map(Value::String).collect();
    if let Some(theirs) = answer.get("failed").and_then(Value::as_array) {
        all.extend(theirs.iter().cloned());
    }
    answer["failed"] = Value::Array(all);
    answer
}
