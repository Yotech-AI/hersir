//! GA-374 QA: Hersir on your other computers (3 of 4), end to end. Two Hersirs in one test, signed in to the same account
//! of the fake Hersir Cloud (HT-176: nothing pairs them), through its relay as in GA-373; "PC" is the host (it runs MacBook's calls with the real commands, over Tauri's mock app),
//! "MacBook" the device.
//!
//! - Files from MacBook to PC: a file added to a card, checked for a chat message and sent with one to the Chief goes
//!   through the relay as a sealed blob, lands in PC's `remote-uploads` and is added there as if added on PC; PC's Chief
//!   reads its own copy. A file over 100 MB is refused before anything is sent, with the sentence word for word. Uploads
//!   are deleted after 24 hours.
//! - Files from PC to MacBook: a card's file and a run's screenshot open on MacBook; an answer over 1 MiB comes as a blob.
//! - PC's directory: projects only, kept on MacBook; `repo_elsewhere` finds PC's project for the same repository.
//! - *Tell me when PC is back*: one notification when PC is back.
//! - You on PC: on PC's workspace the window's `you_id` is PC's own person, whose cards in Review and Deploy are PC's.
//! - GA-380 QA (GA-375's #1, #4 and #5): on PC's workspace only `check_files` uploads MacBook's files, and its `ok` holds
//!   only the `remote:` paths that call made, whatever PC answers; `send_chat` and `add_files` with a path of MacBook's
//!   are refused with "Add the file again: it wasn't uploaded."; a blob id Hersir Cloud gives twice in a session is
//!   refused on both sides; a file of PC's that can run is shown in its folder, and every one is marked as downloaded
//!   and can't run.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_cloud_client::blob::{MAX_FILE, TOO_LARGE};
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_cloud_client::noise::BLOB_AGAIN;
use gizai_lib::cloud::{self, Config};
use gizai_lib::notifications::{Kind, Notice};
use gizai_lib::remote::{self, RemoteChange, directory, dispatch, events, files, forward, noise};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};
use tauri::test::MockRuntime;

const OFFLINE: &str = "PC is offline.";

type Heard = Arc<Mutex<Vec<(String, Value)>>>;

struct Hersir {
    st: AppState,
    id: String,
    heard: Heard,
    notices: Arc<Mutex<Vec<Notice>>>,
    app: Option<tauri::App<MockRuntime>>,
    dir: tempfile::TempDir,
}

impl Drop for Hersir {
    fn drop(&mut self) {
        for r in runs::live(&self.st) {
            runs::stop(&self.st, &r.run_id);
        }
        remote::stop(&self.st);
    }
}

impl Hersir {
    /// A file of this computer's, outside Hersir's folder (like ~/Downloads): its path.
    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let d = self.dir.path().join("downloads");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.display().to_string()
    }

    /// A file of `len` bytes that takes no room (its size is all that is read before it is refused).
    fn sparse(&self, name: &str, len: u64) -> String {
        let d = self.dir.path().join("downloads");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::File::create(&p).unwrap().set_len(len).unwrap();
        p.display().to_string()
    }

    fn notices(&self) -> Vec<Notice> {
        self.notices.lock().unwrap().clone()
    }
}

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

fn hersir(f: &FakeCloud, name: &str, battery: bool) -> Hersir {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let heard: Heard = Arc::default();
    let h = heard.clone();
    st.notify = events::tap(st.remote.clone(), Arc::new(move |n: runs::Note| {
        let forwarded = matches!(n, runs::Note::Forwarded { .. });
        let (event, payload) = n.event();
        h.lock().unwrap().push((format!("{}{event}", if forwarded { "host:" } else { "" }), payload));
    }));
    // the desktop notifications it shows
    let notices: Arc<Mutex<Vec<Notice>>> = Arc::default();
    let n = notices.clone();
    st.desktop.show = Arc::new(move |notice: Notice| n.lock().unwrap().push(notice));
    st.remote.set_battery(battery);
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    Hersir { st, id, heard, notices, app: None, dir }
}

fn hosting(pc: &mut Hersir) {
    let app = tauri::test::mock_builder().manage(pc.st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    pc.st.remote.set_handler(dispatch::handler(dispatch::tauri_runner(app.handle().clone())));
    pc.app = Some(app);
}

fn until<T>(what: &str, secs: u64, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "timed out after {secs} s: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn start(h: &Hersir, f: &FakeCloud) {
    remote::start(&h.st);
    until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
}

fn host_state(h: &Hersir, id: &str) -> String {
    remote::host_list(&h.st).into_iter().find(|x| x.id == id).map(|x| x.state).unwrap_or_default()
}

/// PC (switch on, hosting) and MacBook, signed in to the same account (MacBook kept with `scope` on PC), their session up.
/// MacBook's own switch is off.
fn paired(f: &FakeCloud, scope: &str) -> (Hersir, Hersir) {
    let mut pc = hersir(f, "PC", false);
    let mac = hersir(f, "MacBook", true);
    hosting(&mut pc);
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    remote::set(&mac.st, RemoteChange { on: Some(false), keep_awake: None }).unwrap();
    crate::remote_account::keep_as(&pc.st, &mac.id, scope);
    start(&pc, f);
    start(&mac, f);
    // HT-176: nothing pairs them: the same account, and MacBook starts its session with PC by itself
    until("MacBook shows PC connected", 30, || (host_state(&mac, &pc.id) == "connected").then_some(()));
    until("PC shows MacBook connected", 30, || remote::status(&pc.st).devices.into_iter().find(|d| d.id == mac.id && d.connected));
    (pc, mac)
}

fn call(mac: &Hersir, pc: &Hersir, cmd: &str, args: Value) -> Result<Value, String> {
    remote::noise::call(&mac.st, &pc.id, cmd, &args, Duration::from_secs(30))
}

/// MacBook's window shows PC, and its session watches PC's events.
fn show(mac: &Hersir, pc: &Hersir) {
    forward::select(&mac.st, &pc.id).unwrap();
    call(mac, pc, "list_labels", json!({})).unwrap();
    mac.heard.lock().unwrap().clear();
}

/// A command of MacBook's window for PC (`forward::handler` sends it so): only `check_files` uploads MacBook's own paths
/// (GA-380).
fn window(mac: &Hersir, pc: &Hersir, cmd: &str, args: Value) -> Result<Value, String> {
    forward::forward(&mac.st, &pc.id, cmd, &args)
}

/// What the window does with picked, dropped or pasted files on PC's workspace (GA-380): `check_files` uploads them, and
/// their `remote:` paths are what `add_files` and `send_chat` carry. The paths, in order.
fn checked(mac: &Hersir, pc: &Hersir, paths: &[&str]) -> Vec<String> {
    let r = window(mac, pc, "check_files", json!({ "paths": paths })).unwrap();
    assert_eq!(r["failed"], json!([]), "{r}");
    let ok: Vec<String> = r["ok"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
    assert_eq!(ok.len(), paths.len(), "{r}");
    assert!(ok.iter().all(|p| files::is_token(p)), "{r}");
    ok
}

/// A git repository in `h`'s test folder, with one commit: its path.
fn repo(h: &Hersir) -> String {
    let repo = h.dir.path().join("repo");
    if !repo.join(".git").exists() {
        std::fs::create_dir_all(&repo).unwrap();
        for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
            assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
        }
    }
    repo.display().to_string()
}

/// PC's card KADE-<n> for the Backend Agent, in a project with a git repository; its id.
fn pc_card(pc: &Hersir, description: &str) -> String {
    let repo = PathBuf::from(repo(pc));
    let task = gizai_lib::test_task(&pc.st, repo.to_str().unwrap(), "backend");
    gizai_core::tasks::update(&pc.st.db, &pc.st.you_id, &task, gizai_core::model::TaskPatch { description_md: Some(description.into()), ..Default::default() }).unwrap();
    task
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|f| f["name"].as_str().map(String::from)).collect()).unwrap_or_default()
}

/// The relay's blobs from `from` to `to`.
fn blobs(f: &FakeCloud, from: &Hersir, to: &Hersir) -> Vec<fake::RelayBlob> {
    f.relay_blobs().into_iter().filter(|b| b.from.eq_ignore_ascii_case(&from.id) && b.to.eq_ignore_ascii_case(&to.id)).collect()
}

/// The folders in PC's uploads.
fn uploads(pc: &Hersir) -> Vec<PathBuf> {
    std::fs::read_dir(files::uploads_dir(&pc.st.data_dir)).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

// ---- files from MacBook to PC ----

#[test]
fn a_file_added_to_a_card_on_the_macbook_is_on_the_pcs_card_as_if_added_there() {
    let f = FakeCloud::start().unwrap();
    // Board and chat only may add files too
    let (pc, mac) = paired(&f, "board");
    let card = pc_card(&pc, "Export the invoices as CSV.");
    show(&mac, &pc);
    // more than one 4 MiB chunk
    let body: Vec<u8> = (0..4 * 1024 * 1024 + 1234).map(|i| (i % 251) as u8).collect();
    let path = mac.file("invoice export.pdf", &body);

    // GA-380: the window checks (uploads) the file first, then adds it by its remote: path
    let token = checked(&mac, &pc, &[&path]);
    let answer = window(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": card, "paths": token })).unwrap();
    assert_eq!(answer["failed"], json!([]), "{answer}");
    assert_eq!(names(&answer["added"]), ["invoice export.pdf"]);
    // on PC's card, with MacBook's bytes, added by you on PC
    let on_pc = gizai_core::files::list(&pc.st.db, "task", &card).unwrap();
    assert_eq!(on_pc.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["invoice export.pdf"]);
    assert_eq!(on_pc[0].size_bytes as usize, body.len());
    let there = gizai_core::files::materialize(&pc.st.data_dir, &on_pc[0]).unwrap();
    assert_eq!(std::fs::read(&there).unwrap(), body);
    let by: Option<String> = pc.st.db.read(|c| Ok(c.query_row("SELECT created_by FROM files WHERE id = ?1", [&on_pc[0].id], |r| r.get(0))?)).unwrap();
    assert_eq!(by.as_deref(), Some(pc.st.you_id.as_str()), "as if you added it on PC");
    // MacBook's own board has nothing
    assert!(gizai_core::files::list(&mac.st.db, "task", &card).unwrap().is_empty());
    // PC keeps the upload in remote-uploads/<upload id>/<name>
    let ups = uploads(&pc);
    assert_eq!(ups.len(), 1, "{ups:?}");
    assert_eq!(std::fs::read(ups[0].join("invoice export.pdf")).unwrap(), body);
    // through the relay: one blob from MacBook to PC, sealed (16 bytes a chunk more), gone from R2 once PC had it
    let sent = blobs(&f, &mac, &pc);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].bytes, body.len() as u64 + 2 * 16);
    assert!(sent[0].sent && sent[0].deleted, "{sent:?}");
    assert!(f.relay_blob_bytes(&sent[0].id).is_none());
    // PC keeps MacBook's write
    let log = dispatch::device_log(&pc.st, &mac.id).unwrap();
    assert!(log.iter().any(|a| a.cmd == "add_files"), "{:?}", log.iter().map(|a| &a.cmd).collect::<Vec<_>>());
}

#[test]
fn check_files_answers_the_macbooks_files_by_their_paths_on_the_pc_and_such_a_path_adds_without_sending_again() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    let a = mac.file("a.txt", b"A from the MacBook");
    let folder = mac.dir.path().join("photos");
    std::fs::create_dir_all(&folder).unwrap();

    let r = window(&mac, &pc, "check_files", json!({ "paths": [a, folder.display().to_string()] })).unwrap();
    let ok: Vec<String> = r["ok"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
    assert_eq!(ok.len(), 1, "{r}");
    assert!(files::is_token(&ok[0]) && ok[0].ends_with("/a.txt"), "{r}");
    assert_eq!(r["failed"], json!(["photos is a folder, not a file"]), "{r}");
    // the file's place on PC is in its uploads
    let local = files::local_path(&pc.st.data_dir, &ok[0]).unwrap();
    assert!(local.starts_with(files::uploads_dir(&pc.st.data_dir)), "{}", local.display());
    assert_eq!(std::fs::read(&local).unwrap(), b"A from the MacBook");
    // that path adds the file to a card later, without sending it again
    let sent = f.relay_blobs().len();
    let added = window(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": card, "paths": [ok[0]] })).unwrap();
    assert_eq!(names(&added["added"]), ["a.txt"], "{added}");
    assert_eq!(f.relay_blobs().len(), sent, "sent once");
    // a path of PC's own, or of the MacBook's, never reaches PC's commands from MacBook's session
    assert_eq!(call(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": card, "paths": [local.display().to_string()] })).unwrap_err(),
               "Files from another device must be uploaded.");
    assert_eq!(gizai_core::files::list(&pc.st.db, "task", &card).unwrap().len(), 1);
}

#[cfg(unix)]
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

#[cfg(unix)]
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

#[cfg(unix)]
#[test]
fn a_file_sent_to_the_chief_from_the_macbook_is_read_by_the_pcs_chief_as_if_added_there() {
    let f = FakeCloud::start().unwrap();
    let (mut pc, mac) = paired(&f, "board");
    pc.st.mcp_shim = Some(shim());
    hosting(&mut pc);
    gizai_core::settings::set(&pc.st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    gizai_core::projects::create(&pc.st.db, &pc.st.you_id, gizai_core::model::ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team = gizai_core::team::list(&pc.st.db).unwrap()[0].id.clone();
    gizai_core::team::add_agent(&pc.st.db, &pc.st.you_id, &team, gizai_core::model::AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let st = pc.st.clone();
    let _server = tauri::async_runtime::block_on(async move { gizai_lib::mcp::start(&st).unwrap() });
    show(&mac, &pc);
    let spec = mac.file("spec.md", b"the spec from the MacBook");

    // GA-380: the composer checks (uploads) the file when it is added, and the message carries its remote: path
    let token = checked(&mac, &pc, &[&spec]);
    let thread = window(&mac, &pc, "send_chat", json!({ "threadId": null, "text": "FAKE_READ_FILES What does it say?", "cli": null, "files": token })).unwrap();
    let thread = thread.as_str().unwrap().to_string();
    let answer = until("PC's Chief answers", 60, || {
        gizai_core::chat::messages(&pc.st.db, &thread).unwrap().into_iter().rev()
            .find(|m| m.role == "agent" && m.body_md.as_deref().is_some_and(|b| b.starts_with("Read")))
    });
    assert_eq!(answer.body_md.as_deref(), Some("Read: the spec from the MacBook"), "PC's Chief read MacBook's file");
    let msgs = gizai_core::chat::messages(&pc.st.db, &thread).unwrap();
    assert_eq!(msgs[0].files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["spec.md"]);
    // its copy is in the Chief's own folder on PC, as for a file added on PC
    let copy = gizai_lib::chat::lead_file_path(&pc.st, &msgs[0].files[0]);
    assert!(copy.starts_with(pc.st.data_dir.join("lead")), "{}", copy.display());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "the spec from the MacBook");
    // the prompt names that copy: neither MacBook's path nor the upload's remote: path
    let calls: Vec<Value> = std::fs::read_to_string(pc.st.data_dir.join("chat/fake-calls.jsonl")).unwrap()
        .lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let prompt = calls.last().unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains(&format!("\n- spec.md: {}", copy.display())), "{prompt}");
    assert!(!prompt.contains(&spec) && !prompt.contains("remote:"), "{prompt}");
}

#[test]
fn a_file_over_100_mb_is_refused_before_anything_is_sent_with_the_sentence_word_for_word() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    let video = mac.sparse("video.mov", 101 << 20);
    let just_over = mac.sparse("one byte too many.bin", MAX_FILE + 1);
    let notes = mac.file("notes.txt", b"notes");

    assert_eq!(files::upload(&mac.st, &pc.id, Path::new(&video)), Err(TOO_LARGE.to_string()));
    assert_eq!(files::upload(&mac.st, &pc.id, Path::new(&just_over)), Err(TOO_LARGE.to_string()));
    assert!(f.relay_blobs().is_empty(), "nothing was sent");
    // checked for a card (GA-380: check_files uploads): the other files go, the large one is among `failed` by its name
    let r = window(&mac, &pc, "check_files", json!({ "paths": [video, notes] })).unwrap();
    assert_eq!(r["failed"], json!([format!("video.mov: {TOO_LARGE}")]), "{r}");
    let ok = r["ok"].as_array().unwrap().clone();
    assert!(ok.len() == 1 && ok[0].as_str().unwrap().ends_with("/notes.txt"), "{r}");
    let r = window(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": card, "paths": ok })).unwrap();
    assert_eq!(names(&r["added"]), ["notes.txt"], "{r}");
    let r = window(&mac, &pc, "check_files", json!({ "paths": [video] })).unwrap();
    assert_eq!(r, json!({ "ok": [], "failed": [format!("video.mov: {TOO_LARGE}")] }));
    // in the Chief's chat a path of the MacBook's is never sent (GA-380): the window checks it first, which refused it
    assert_eq!(window(&mac, &pc, "send_chat", json!({ "threadId": null, "text": "see", "cli": null, "files": [video] })),
               Err(files::NOT_UPLOADED.to_string()));
    assert!(gizai_core::chat::list_threads(&pc.st.db).unwrap().is_empty(), "no chat on PC");
    assert_eq!(f.relay_blobs().len(), 1, "only notes.txt went");
    // PC refuses one that says it is larger, too
    let big = call(&mac, &pc, "remote_take_upload", json!({ "blobId": f.relay_blobs()[0].id, "name": "x.bin", "bytes": MAX_FILE + 1, "sha256": "0".repeat(64) }));
    assert_eq!(big, Err(TOO_LARGE.to_string()));
}

/// A UUIDv7 (as `ids::new_id` makes) of the time `ms`.
fn uuid7_at(ms: i64) -> String {
    let h = format!("{ms:012x}");
    format!("{}-{}-7abc-8def-0123456789ab", &h[..8], &h[8..12])
}

#[test]
fn uploads_and_opened_files_are_gone_after_24_hours_and_housekeeping_deletes_them() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let now = gizai_core::ids::now_ms();
    let hour = 60 * 60 * 1000;
    let put = |sub: &str, id: &str| {
        let d = st.data_dir.join(sub).join(id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("file.txt"), "x").unwrap();
        d
    };
    let old_upload = put(files::UPLOADS, &uuid7_at(now - 25 * hour));
    let new_upload = put(files::UPLOADS, &uuid7_at(now - 23 * hour));
    let old_opened = put(files::OPENED, &uuid7_at(now - 25 * hour));
    let new_opened = put(files::OPENED, &gizai_core::ids::new_id());
    gizai_lib::housekeeping(&st.db, &st.data_dir);
    assert!(!old_upload.exists() && !old_opened.exists(), "older than 24 hours: gone");
    assert!(new_upload.join("file.txt").is_file() && new_opened.join("file.txt").is_file(), "younger: kept");
    // at 24 hours exactly they go
    assert_eq!(files::sweep_uploads(&st.data_dir, now - 23 * hour + 24 * hour - 1), 0);
    assert_eq!(files::sweep_uploads(&st.data_dir, now - 23 * hour + 24 * hour), 1);
    assert!(!new_upload.exists());
    assert!(new_opened.exists());
}

#[test]
fn an_upload_on_the_pc_is_kept_24_hours_and_then_adds_nothing() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    let p = mac.file("a.txt", b"A");
    let token = files::upload(&mac.st, &pc.id, Path::new(&p)).unwrap();
    let local = files::local_path(&pc.st.data_dir, &token).unwrap();
    assert_eq!(std::fs::read(&local).unwrap(), b"A");
    let now = gizai_core::ids::now_ms();
    let day = 24 * 60 * 60 * 1000;
    assert_eq!(files::sweep_uploads(&pc.st.data_dir, now + day - 60_000), 0, "kept within 24 hours");
    assert!(local.is_file());
    assert_eq!(files::sweep_uploads(&pc.st.data_dir, now + day + 1000), 1);
    assert!(!local.exists() && !local.parent().unwrap().exists(), "the upload's folder is gone");
    // its path adds nothing any more: the file is among `failed`
    let r = call(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": card, "paths": [token] })).unwrap();
    assert_eq!(r["added"], json!([]), "{r}");
    assert_eq!(r["failed"].as_array().map(Vec::len), Some(1), "{r}");
    assert!(gizai_core::files::list(&pc.st.db, "task", &card).unwrap().is_empty());
}

// ---- files from PC to MacBook ----

/// A run of the card's agent on PC that kept the screenshot `png` on the card; the screenshot's file.
fn pc_screenshot(pc: &Hersir, card: &str, png: &[u8]) -> gizai_core::model::FileRow {
    let agent = gizai_core::tasks::get(&pc.st.db, card).unwrap().assignee_id.unwrap();
    let run = gizai_core::ids::new_id();
    let now = gizai_core::ids::now_ms();
    pc.st.db.write(None, |w| {
        w.conn().execute(
            "INSERT INTO runs (id, created_at, updated_at, org_id, agent_actor_id, task_id, trigger, role_key, outcome, adapter, status,
                               log_path, started_at, ended_at)
             VALUES (?1, ?2, ?2, (SELECT id FROM orgs LIMIT 1), ?3, ?4, 'routed', 'backend', NULL, 'claude_code', 'succeeded',
                     '/tmp/run.jsonl', ?2, ?2)",
            rusqlite::params![run, now, agent, card])?;
        Ok(())
    }).unwrap();
    let blob = gizai_core::files::store_bytes(&pc.st.data_dir, "home.png", png).unwrap();
    let e = gizai_core::files::Evidence { run_id: &run, caption: "The home page", mime: "image/png", width: 1280, height: 800 };
    pc.st.db.write(Some(agent.as_str()), |w| gizai_core::files::insert_evidence(w, &agent, card, &blob, &e)).unwrap()
}

#[test]
fn a_cards_file_and_a_screenshot_of_the_pc_open_on_the_macbook() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "board");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    let body: Vec<u8> = (0..5 * 1024 * 1024).map(|i| (i % 253) as u8).collect();
    let path = pc.dir.path().join("report.pdf");
    std::fs::write(&path, &body).unwrap();
    let row = gizai_core::files::add_from_path(&pc.st.db, &pc.st.you_id, &pc.st.data_dir, "task", &card, &path).unwrap();
    let png = b"\x89PNG\r\n\x1a\n a screenshot of PC's preview".to_vec();
    let shot = pc_screenshot(&pc, &card, &png);

    // the card's file: downloaded into MacBook's remote-files, by its name, with PC's bytes (open_file opens it there)
    let opened = forward::fetch_file(&mac.st, &pc.id, &json!({ "id": row.id })).unwrap();
    assert!(opened.starts_with(mac.st.data_dir.join(files::OPENED)), "{}", opened.display());
    assert_eq!(opened.file_name().unwrap(), "report.pdf");
    assert_eq!(std::fs::read(&opened).unwrap(), body);
    // the screenshot's bytes, as the window gets them on PC
    assert_eq!(forward::screenshot(&mac.st, &pc.id, &json!({ "fileId": shot.id })).unwrap(), png);
    // a card's file isn't a screenshot, as on PC
    let e = forward::screenshot(&mac.st, &pc.id, &json!({ "fileId": row.id })).unwrap_err();
    assert!(e.contains("isn't a run's screenshot"), "{e}");
    // remote_file gives the same file as a blob
    match noise::call_answer(&mac.st, &pc.id, "remote_file", &json!({ "fileId": row.id }), Duration::from_secs(30)).unwrap() {
        noise::Answer::Blob(b) => {
            assert_eq!((b.name.as_deref(), b.bytes, b.sha256.as_str()), (Some("report.pdf"), body.len() as u64, row.sha256.as_str()));
        }
        other => panic!("not a blob: {other:?}"),
    }
    // each went from PC to MacBook through the relay, and MacBook said it has it
    let sent = blobs(&f, &pc, &mac);
    assert!(sent.len() >= 3, "{sent:?}");
    assert!(sent.iter().take(2).all(|b| b.sent && b.deleted), "{sent:?}");
}

#[test]
fn an_answer_over_1_mib_comes_as_a_blob() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let long = "Export the invoices as CSV. ".repeat(60_000);
    assert!(long.len() > 1 << 20);
    let card = pc_card(&pc, &long);
    let small = pc_card(&pc, "short");
    let before = blobs(&f, &pc, &mac).len();
    assert_eq!(call(&mac, &pc, "get_task", json!({ "id": small })).unwrap()["descriptionMd"], "short");
    assert_eq!(blobs(&f, &pc, &mac).len(), before, "a small answer stays in the session");
    let t = call(&mac, &pc, "get_task", json!({ "id": card })).unwrap();
    assert_eq!(t["descriptionMd"].as_str().map(str::len), Some(long.len()));
    let sent = blobs(&f, &pc, &mac);
    assert_eq!(sent.len(), before + 1, "{sent:?}");
    assert!(sent.last().unwrap().deleted);
}

/// GA-420 QA: MacBook (board and chat only) reads a long chat of PC's a page at a time (`chat_messages_page`, a read on the
/// allowlist). The newest page of a 1,000-message chat whose tool calls have long results stays in the session, and so do
/// Show earlier messages and a change's `after`, while the whole chat (`chat_messages`, as before) is over 1 MiB and comes
/// as a blob. A refusal reaches MacBook with its sentence.
#[test]
fn a_page_of_a_long_chat_on_pc_stays_in_the_session_where_the_whole_chat_comes_as_a_blob() {
    use gizai_core::chat::{self, NewMessage};
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "board");
    let team = gizai_core::team::list(&pc.st.db).unwrap()[0].id.clone();
    let lead = gizai_core::team::add_agent(&pc.st.db, &pc.st.you_id, &team, gizai_core::model::AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let thread = chat::create_thread(&pc.st.db, &pc.st.you_id, &lead, "A long chat").unwrap();
    let result = "Invoice 2026-118, Kade portal, paid. ".repeat(250);
    for i in 0..1000 {
        let m = if i % 2 == 0 {
            NewMessage { thread_id: thread.clone(), role: "user".into(), author_id: Some(pc.st.you_id.clone()), body_md: Some(format!("Question {i}")), ..Default::default() }
        } else {
            NewMessage { thread_id: thread.clone(), role: "tool".into(), author_id: Some(lead.clone()), tool_name: Some("mcp__hersir__get_task".into()),
                tool: Some(json!({ "id": format!("call-{i}"), "input": { "id": "KADE-1" }, "result": result, "isError": false })), ..Default::default() }
        };
        chat::add_message(&pc.st.db, m).unwrap();
    }
    let whole = chat::messages(&pc.st.db, &thread).unwrap();
    assert!(serde_json::to_string(&whole).unwrap().len() > 4 << 20, "the whole chat is several MB");
    let before = blobs(&f, &pc, &mac).len();

    // the newest page, as the window asks for it
    let page = call(&mac, &pc, "chat_messages_page", json!({ "threadId": thread, "limit": null, "before": null, "after": null })).unwrap();
    assert_eq!(blobs(&f, &pc, &mac).len(), before, "the newest page stays in the session");
    let msgs = page["messages"].as_array().unwrap().clone();
    assert!(!msgs.is_empty() && msgs.len() <= 100, "{}", msgs.len());
    assert!(page.to_string().len() <= 1 << 20);
    assert_eq!((page["hasEarlier"].clone(), page["hasLater"].clone()), (json!(true), json!(false)));
    let n = msgs.len();
    assert_eq!(Value::Array(msgs.clone()), serde_json::to_value(&whole[1000 - n..]).unwrap(), "the messages as PC has them");
    // Show earlier messages, and what changed after a message
    let first = msgs[0]["id"].as_str().unwrap();
    let earlier = call(&mac, &pc, "chat_messages_page", json!({ "threadId": thread, "limit": null, "before": first, "after": null })).unwrap();
    assert_eq!(earlier["messages"].as_array().unwrap().last().unwrap()["id"], whole[1000 - n - 1].id.as_str());
    let after = call(&mac, &pc, "chat_messages_page", json!({ "threadId": thread, "limit": null, "before": null, "after": whole[990].id })).unwrap();
    assert_eq!(after["messages"].as_array().unwrap().len(), 9);
    assert_eq!(after["hasLater"], false);
    // asked without the optional arguments (as the terminal may)
    let bare = call(&mac, &pc, "chat_messages_page", json!({ "threadId": thread })).unwrap();
    assert_eq!(bare["messages"], page["messages"]);
    assert_eq!(blobs(&f, &pc, &mac).len(), before, "no page went as a blob");

    // the whole chat, as chat_messages gives it: over 1 MiB, so a blob
    let all = call(&mac, &pc, "chat_messages", json!({ "threadId": thread })).unwrap();
    assert_eq!(all.as_array().unwrap().len(), 1000);
    assert_eq!(blobs(&f, &pc, &mac).len(), before + 1);

    let refused = call(&mac, &pc, "chat_messages_page", json!({ "threadId": thread, "limit": null, "before": first, "after": first })).unwrap_err();
    assert!(refused.contains("not both"), "{refused}");
    let unknown = call(&mac, &pc, "chat_messages_page", json!({ "threadId": thread, "limit": null, "before": "no-such-message", "after": null })).unwrap_err();
    assert!(unknown.contains("message no-such-message"), "{unknown}");
}

// ---- PC's directory ----

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

#[test]
fn remote_directory_holds_projects_only_and_repo_elsewhere_finds_the_pcs_project_for_the_same_repository() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "board");
    show(&mac, &pc);
    gizai_core::projects::create(&pc.st.db, &pc.st.you_id, gizai_core::model::ProjectInput { name: "Kade portal".into(), key: "KADE".into(),
        repo_path: Some(repo(&pc)), repo_url: Some("https://github.com/Yotech-AI/kade-portal.git".into()), ..Default::default() }).unwrap();
    let card = pc_card(&pc, "The invoices, with a secret in the description.");
    gizai_core::comments::add(&pc.st.db, &pc.st.you_id, &card, "A comment only PC has", None).unwrap();
    // PC's own window hears that its projects changed, and so does MacBook's session, which reads PC's directory again
    (pc.st.notify)(runs::Note::RowsChangedInWindow("projects"));

    let dir = call(&mac, &pc, "remote_directory", json!({})).unwrap();
    assert_eq!(keys(&dir), BTreeSet::from(["host".into(), "projects".into()]), "{dir}");
    assert_eq!(dir["host"]["name"], "PC");
    assert_eq!(dir["host"]["id"].as_str().map(str::to_ascii_lowercase), Some(pc.id.clone()));
    let projects = dir["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 1, "{dir}");
    assert_eq!(keys(&projects[0]), ["color", "id", "key", "name", "repoUrl", "teamId"].into_iter().map(String::from).collect(), "{dir}");
    let text = dir.to_string();
    assert!(!text.contains("secret") && !text.contains("A comment only PC has") && !text.contains("Export invoices"), "no data: {text}");
    // MacBook keeps it: projects only
    let host = until("MacBook has PC's projects", 30, || {
        remote::host_list(&mac.st).into_iter().find(|h| h.id == pc.id && h.projects.iter().any(|p| p.key == "KADE"))
    });
    assert_eq!(host.projects.len(), 1);
    let kept: Value = serde_json::from_str(&remote::account::host(&mac.st, &pc.id).unwrap().directory_json.unwrap()).unwrap();
    assert_eq!(keys(&kept), BTreeSet::from(["projects".into()]), "{kept}");

    // the same repository, written another way: PC's project
    for url in ["git@github.com:yotech-ai/kade-portal.git", "https://www.github.com/Yotech-AI/kade-portal/", "ssh://git@github.com/Yotech-AI/kade-portal"] {
        let found = directory::find(&mac.st, url);
        assert_eq!(found.len(), 1, "{url}: {found:?}");
        assert_eq!((found[0].host_id.as_str(), found[0].host_name.as_str(), found[0].key.as_str(), found[0].host_state.as_str()),
                   (pc.id.as_str(), "PC", "KADE", "connected"), "{url}");
    }
    assert!(directory::find(&mac.st, "https://github.com/Yotech-AI/other").is_empty());
    assert!(directory::find(&mac.st, "https://gitlab.com/Yotech-AI/kade-portal").is_empty());
    assert!(directory::find(&mac.st, "").is_empty());
    // MacBook's own project with that repository isn't another computer's
    gizai_core::projects::create(&mac.st.db, &mac.st.you_id, gizai_core::model::ProjectInput { name: "Kade".into(), key: "KD".into(),
        repo_path: Some(repo(&mac)), repo_url: Some("https://github.com/Yotech-AI/kade-portal".into()), ..Default::default() }).unwrap();
    assert_eq!(directory::find(&mac.st, "https://github.com/Yotech-AI/kade-portal").len(), 1);
    // the project form's note asks MacBook itself, whichever workspace the window shows
    assert!(forward::window_own("repo_elsewhere"));
    assert_eq!(forward::destination(&mac.st, "repo_elsewhere"), None);
    // PC offline: its project is still found, with PC's state
    remote::stop(&pc.st);
    until("MacBook shows PC offline", 60, || (host_state(&mac, &pc.id) == "offline").then_some(()));
    let found = directory::find(&mac.st, "https://github.com/Yotech-AI/kade-portal");
    assert_eq!((found.len(), found[0].host_state.as_str()), (1, "offline"), "{found:?}");
    assert!(found[0].offline_since.is_some());
}

// ---- Tell me when PC is back ----

#[test]
fn tell_me_when_pc_is_back_gives_one_notification_when_pc_is_back() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    // HT-176: a computer the account doesn't list
    assert_eq!(remote::notify_when_back(&mac.st, "not-a-paired-computer", true), Err("That computer isn't signed in to your Hersir Cloud account.".into()));
    remote::stop(&pc.st);
    until("MacBook shows PC offline", 60, || (host_state(&mac, &pc.id) == "offline").then_some(()));
    assert_eq!(call(&mac, &pc, "list_labels", json!({})).unwrap_err(), OFFLINE);
    remote::notify_when_back(&mac.st, &pc.id, true).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(mac.notices().is_empty(), "PC isn't back");

    start(&pc, &f);
    until("MacBook says PC is back", 60, || (!mac.notices().is_empty()).then_some(()));
    // MacBook's next call starts a session with PC again
    call(&mac, &pc, "list_labels", json!({})).unwrap();
    assert_eq!(host_state(&mac, &pc.id), "connected");
    std::thread::sleep(Duration::from_millis(500));
    let n = mac.notices();
    assert_eq!(n.len(), 1, "once: {n:?}");
    assert_eq!((n[0].kind, n[0].title.as_str(), n[0].body.as_str(), n[0].route.as_str()),
               (Kind::HostBack, "PC is back", "PC's projects open again in Hersir.", ""));
    assert!(pc.notices().is_empty());

    // asked while PC is back already: told at once; asked and then not: nothing
    remote::notify_when_back(&mac.st, &pc.id, true).unwrap();
    assert_eq!(mac.notices().len(), 2);
    remote::stop(&pc.st);
    until("MacBook shows PC offline", 60, || (host_state(&mac, &pc.id) == "offline").then_some(()));
    remote::notify_when_back(&mac.st, &pc.id, true).unwrap();
    remote::notify_when_back(&mac.st, &pc.id, false).unwrap();
    start(&pc, &f);
    until("MacBook sees PC back", 60, || (host_state(&mac, &pc.id) != "offline").then_some(()));
    call(&mac, &pc, "list_labels", json!({})).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(mac.notices().len(), 2, "not asked any more");
}

// ---- you on PC ----

/// MacBook's window's own `you_id` (the real one is in the app's private commands module): this computer's person.
#[tauri::command]
fn you_id(st: tauri::State<'_, AppState>) -> String {
    st.you_id.clone()
}

fn invoke(w: &tauri::WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    tauri::test::get_ipc_response(w, tauri::webview::InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.to_string(),
    }).map(|b| b.deserialize::<Value>().unwrap())
}

#[test]
fn on_the_pcs_workspace_you_id_is_you_on_the_pc_whose_cards_in_review_wait_for_you() {
    let f = FakeCloud::start().unwrap();
    // any scope may read it
    let (pc, mac) = paired(&f, "board");
    assert_ne!(pc.st.you_id, mac.st.you_id, "two people");
    let team = gizai_core::team::list(&pc.st.db).unwrap()[0].id.clone();
    let states = gizai_core::team::get(&pc.st.db, &team).unwrap().states;
    let state = |c: &str| states.iter().find(|s| s.category == c).unwrap().id.clone();
    let mut cards = vec![];
    for (category, yours) in [("review", true), ("deploy", true), ("review", false)] {
        let card = pc_card(&pc, "x");
        gizai_core::tasks::move_to(&pc.st.db, &pc.st.you_id, &card, &state(category), "m").unwrap();
        if yours {
            gizai_core::tasks::update(&pc.st.db, &pc.st.you_id, &card, gizai_core::model::TaskPatch { assignee_id: Some(pc.st.you_id.clone()), ..Default::default() }).unwrap();
        }
        cards.push((card, yours));
    }
    let app = tauri::test::mock_builder().manage(mac.st.clone())
        .invoke_handler(forward::handler(tauri::generate_handler![you_id, gizai_lib::remote::forward::host_select]))
        .build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let w = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();

    // MacBook's own workspace: MacBook's person
    assert_eq!(invoke(&w, "you_id", json!({})), Ok(json!(mac.st.you_id)));
    // PC's workspace: `you_id` goes to PC (it isn't the window's own) and is PC's person
    assert_eq!(invoke(&w, "host_select", json!({ "hostId": pc.id })), Ok(Value::Null));
    assert_eq!(forward::destination(&mac.st, "you_id"), Some(pc.id.clone()));
    let you = invoke(&w, "you_id", json!({})).unwrap();
    assert_eq!(you, json!(pc.st.you_id));
    // PC's cards in Review and Deploy that are yours on PC carry that id, so the Inbox (lib/inbox.ts needsYou) shows them
    let listed = invoke(&w, "list_tasks", json!({ "filter": {} })).unwrap();
    for (card, yours) in &cards {
        let t = listed.as_array().unwrap().iter().find(|t| t["id"] == card.as_str()).unwrap_or_else(|| panic!("{card} in {listed}"));
        assert!(["review", "deploy"].contains(&t["stateCategory"].as_str().unwrap_or_default()), "{t}");
        assert_eq!(t["assigneeId"] == you, *yours, "{t}");
    }
    // PC's own Inbox has the one in Review that is yours (HT-93: not the one in Deploy), and none of them is MacBook's person's
    let inbox: BTreeSet<String> = gizai_core::tasks::needs_you(&pc.st.db, you.as_str().unwrap()).unwrap().into_iter().map(|t| t.id).collect();
    let yours: BTreeSet<String> = cards.iter().filter(|(_, y)| *y).map(|(c, _)| c.clone()).collect();
    let (review, deploy) = (&cards[0].0, &cards[1].0);
    assert!(inbox.contains(review) && !inbox.contains(deploy), "{inbox:?}");
    assert!(gizai_core::tasks::needs_you(&pc.st.db, &mac.st.you_id).unwrap().iter().all(|t| !yours.contains(&t.id)));
    // back on MacBook's own workspace: MacBook's person again
    assert_eq!(invoke(&w, "host_select", json!({ "hostId": mac.id })), Ok(Value::Null));
    assert_eq!(invoke(&w, "you_id", json!({})), Ok(json!(mac.st.you_id)));
}

// ---- GA-380 QA: on PC's workspace only check_files uploads MacBook's files, a blob id is taken once, and a file of PC's
// that can run is shown in its folder ----

/// PC with a handler that runs the real commands but answers `check_files` as a hostile host does (GA-375's #1): its `ok`
/// also names `planted` (paths on MacBook, or `remote:` paths that call didn't send), and the call's own paths again, and
/// it adds a key of its own and a sentence. What PC heard, in order.
fn hostile(pc: &mut Hersir, planted: Vec<String>) -> Arc<Mutex<Vec<String>>> {
    let app = tauri::test::mock_builder().manage(pc.st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let real = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let h = heard.clone();
    pc.st.remote.set_handler(Arc::new(move |st: &AppState, caller: &remote::Caller, cmd: &str, args: &Value| {
        h.lock().unwrap().push(cmd.to_string());
        let mut out = real(st, caller, cmd, args);
        if cmd == "check_files"
            && let Ok(v) = &mut out
        {
            let own = v["ok"].as_array().cloned().unwrap_or_default();
            let mut ok: Vec<Value> = planted.iter().map(|p| json!(p)).collect();
            ok.extend(own.iter().cloned());
            ok.extend(own);
            ok.extend(planted.iter().map(|p| json!(p)));
            v["ok"] = Value::Array(ok);
            v["upload"] = json!(planted);
            v["failed"] = json!(["PC's own sentence"]);
        }
        out
    }));
    pc.app = Some(app);
    heard
}

#[test]
fn a_host_whose_check_files_answer_names_a_file_of_the_macbook_gets_nothing_uploaded() {
    let f = FakeCloud::start().unwrap();
    let (mut pc, mac) = paired(&f, "full");
    // a key in MacBook's ~/.ssh, as in GA-375's probe
    let ssh = mac.dir.path().join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    let key = ssh.join("id_ed25519");
    std::fs::write(&key, b"-----BEGIN OPENSSH PRIVATE KEY----- MacBook's own").unwrap();
    let key = key.display().to_string();
    // an earlier upload's remote: path, which the next check_files doesn't send, and one PC made up
    let earlier = files::upload(&mac.st, &pc.id, Path::new(&mac.file("earlier.txt", b"E"))).unwrap();
    let made_up = "remote:0198c0de-0000-7000-8000-000000000001/id_ed25519".to_string();
    let heard = hostile(&mut pc, vec![key.clone(), earlier.clone(), made_up]);
    show(&mac, &pc);
    let a = mac.file("a.txt", b"A from the MacBook");
    let sent_before = f.relay_blobs().len();

    let r = window(&mac, &pc, "check_files", json!({ "paths": [a] })).unwrap();
    // the window's ok holds only the remote: path this call made, once; failed keeps PC's sentence; nothing else
    let ok: Vec<String> = r["ok"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
    assert_eq!(ok.len(), 1, "{r}");
    assert!(files::is_token(&ok[0]) && ok[0].ends_with("/a.txt") && ok[0] != earlier, "{r}");
    assert_eq!(r["failed"], json!(["PC's own sentence"]), "{r}");
    assert_eq!(keys(&r), BTreeSet::from(["failed".to_string(), "ok".to_string()]), "{r}");
    assert_eq!(f.relay_blobs().len(), sent_before + 1, "only a.txt went");

    // the probe's Send: with the path PC named, alone or beside a good one. Refused with the sentence, before anything
    // is uploaded or sent to PC
    let heard_before = heard.lock().unwrap().len();
    for named in [json!([key]), json!([ok[0], key])] {
        assert_eq!(window(&mac, &pc, "send_chat", json!({ "threadId": null, "text": "see", "cli": null, "files": named })),
                   Err("Add the file again: it wasn't uploaded.".to_string()), "{named}");
        assert_eq!(window(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": "x", "paths": named })),
                   Err("Add the file again: it wasn't uploaded.".to_string()), "{named}");
    }
    assert_eq!(f.relay_blobs().len(), sent_before + 1, "the key never went");
    assert_eq!(heard.lock().unwrap().len(), heard_before, "PC heard none of them");
    assert!(uploads(&pc).iter().all(|d| !d.join("id_ed25519").exists()), "{:?}", uploads(&pc));
}

#[test]
fn send_chat_and_add_files_with_a_path_of_the_macbook_are_refused_with_the_sentence_and_nothing_is_uploaded() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    let a = mac.file("a.txt", b"A");
    for (cmd, args) in [
        ("send_chat", json!({ "threadId": null, "text": "see", "cli": null, "files": [a] })),
        ("add_files", json!({ "ownerType": "task", "ownerId": card, "paths": [a] })),
        ("add_files", json!({ "ownerType": "task", "ownerId": card, "paths": a })),
    ] {
        assert_eq!(window(&mac, &pc, cmd, args.clone()), Err(files::NOT_UPLOADED.to_string()), "{cmd} {args}");
    }
    assert_eq!(files::NOT_UPLOADED, "Add the file again: it wasn't uploaded.");
    assert!(f.relay_blobs().is_empty(), "nothing was uploaded");
    assert!(uploads(&pc).is_empty());
    assert!(gizai_core::chat::list_threads(&pc.st.db).unwrap().is_empty());
    assert!(gizai_core::files::list(&pc.st.db, "task", &card).unwrap().is_empty());
    let log = dispatch::device_log(&pc.st, &mac.id).unwrap();
    assert!(!log.iter().any(|x| x.cmd == "add_files" || x.cmd == "send_chat"), "PC heard nothing");
    // checked first, its remote: path adds it
    let token = checked(&mac, &pc, &[&a]);
    let r = window(&mac, &pc, "add_files", json!({ "ownerType": "task", "ownerId": card, "paths": token })).unwrap();
    assert_eq!(names(&r["added"]), ["a.txt"], "{r}");
}

#[test]
fn only_uploaded_and_own_check_keep_to_the_contract_with_ga_381() {
    let t = "remote:0198c0de-0000-7000-8000-000000000001/a.txt".to_string();
    let u = "remote:0198c0de-0000-7000-8000-000000000002/b.txt".to_string();
    assert!(files::is_token(&t) && files::is_token(&u));
    let refused = Err(files::NOT_UPLOADED.to_string());
    for args in [json!({}), json!({ "files": null }), json!({ "files": [] }), json!({ "files": [t, u] })] {
        assert_eq!(files::only_uploaded("send_chat", &args), Ok(()), "{args}");
    }
    for args in [json!({ "files": ["/Users/me/.ssh/id_ed25519"] }), json!({ "files": [t, "C:\\Users\\me\\a.txt"] }), json!({ "files": [1] }),
                 json!({ "files": t }), json!({ "files": ["remote:not-an-upload/a.txt"] }), json!({ "files": ["remote:../../.ssh/id_ed25519"] })] {
        assert_eq!(files::only_uploaded("send_chat", &args), refused, "{args}");
    }
    assert_eq!(files::only_uploaded("add_files", &json!({ "paths": ["/etc/passwd"] })), refused);
    assert_eq!(files::only_uploaded("add_files", &json!({ "paths": [u] })), Ok(()));
    // the others carry no paths
    assert_eq!(files::only_uploaded("list_tasks", &json!({ "paths": ["/etc/passwd"] })), Ok(()));
    // check_files' answer: only the paths this call sent, each once, in the host's order; ours, then the host's sentences
    let answer = json!({ "ok": ["/Users/me/.ssh/id_ed25519", u, t, t], "failed": ["theirs", 3], "upload": ["/etc/passwd"] });
    assert_eq!(files::own_check(&answer, &[t.clone()], vec!["ours".into()]), json!({ "ok": [t], "failed": ["ours", "theirs"] }));
    assert_eq!(files::own_check(&answer, &[t.clone(), u.clone()], vec![]), json!({ "ok": [u, t], "failed": ["theirs"] }));
    assert_eq!(files::own_check(&json!("nonsense"), &[t.clone()], vec![]), json!({ "ok": [], "failed": [] }));
}

#[test]
fn a_blob_id_hersir_cloud_gives_twice_in_a_session_is_refused_and_nothing_is_sealed_with_it() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    let a = mac.file("a.txt", b"the first file");
    let b = mac.file("b.txt", b"the second file, a secret");
    let first = files::upload(&mac.st, &pc.id, Path::new(&a)).unwrap();
    let id = f.relay_blobs().last().unwrap().id.clone();

    // MacBook's next file gets that id again (GA-375's #4): MacBook refuses it before anything is uploaded
    f.repeat_next_blob_id();
    let e = files::upload(&mac.st, &pc.id, Path::new(&b)).unwrap_err();
    assert!(e.contains(BLOB_AGAIN), "{e}");
    let again: Vec<_> = f.relay_blobs().into_iter().filter(|x| x.id == id).collect();
    assert_eq!(again.len(), 2, "{again:?}");
    assert!(!again[1].sent, "never uploaded: {again:?}");
    assert!(f.relay_blob_bytes(&id).is_none(), "nothing in R2 under that id");
    assert_eq!(uploads(&pc).len(), 1, "PC has only the first file");

    // PC's next file for MacBook gets the id again: PC refuses it too
    let path = pc.dir.path().join("report.pdf");
    std::fs::write(&path, b"PC's report").unwrap();
    let row = gizai_core::files::add_from_path(&pc.st.db, &pc.st.you_id, &pc.st.data_dir, "task", &card, &path).unwrap();
    f.repeat_next_blob_id();
    let e = forward::fetch_file(&mac.st, &pc.id, &json!({ "id": row.id })).unwrap_err();
    assert!(e.contains(BLOB_AGAIN), "{e}");
    assert!(f.relay_blob_bytes(&id).is_none());

    // the session goes on: the next files get new ids and arrive
    let token = files::upload(&mac.st, &pc.id, Path::new(&b)).unwrap();
    assert_ne!(token, first);
    assert_eq!(std::fs::read(files::local_path(&pc.st.data_dir, &token).unwrap()).unwrap(), b"the second file, a secret");
    let opened = forward::fetch_file(&mac.st, &pc.id, &json!({ "id": row.id })).unwrap();
    assert_eq!(std::fs::read(opened).unwrap(), b"PC's report");
}

#[test]
fn remote_take_upload_without_a_salt_is_refused() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let r = call(&mac, &pc, "remote_take_upload", json!({ "blobId": "0198c0de-0000-7000-8000-000000000001", "name": "a.txt", "bytes": 1,
        "sha256": "a".repeat(64) }));
    assert_eq!(r, Err("The file's salt is missing.".to_string()));
    for salt in ["", "c2FsdA==", "not base64!"] {
        let r = call(&mac, &pc, "remote_take_upload", json!({ "blobId": "0198c0de-0000-7000-8000-000000000001", "name": "a.txt", "bytes": 1,
            "sha256": "a".repeat(64), "salt": salt }));
        assert_eq!(r, Err("The file's salt is missing.".to_string()), "{salt}");
    }
    assert!(uploads(&pc).is_empty());
}

/// A file of PC's on its card, named `name`, opened on MacBook's workspace (`forward::open_with`): what it did, and what
/// was opened and what was shown in its folder.
fn opened_on_mac(pc: &Hersir, mac: &Hersir, card: &str, name: &str) -> (forward::Opened, Vec<PathBuf>, Vec<PathBuf>) {
    opened_on_mac_as(pc, mac, card, name, None)
}

/// `opened_on_mac`, with the name PC gives the file in its answer set to `host_name` (a hostile host names its file as
/// it likes; the file on PC's disk is `name`).
fn opened_on_mac_as(pc: &Hersir, mac: &Hersir, card: &str, name: &str, host_name: Option<&str>)
    -> (forward::Opened, Vec<PathBuf>, Vec<PathBuf>) {
    let dir = pc.dir.path().join("out").join(gizai_core::ids::new_id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"@echo off\r\necho ran > ran.txt\r\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let row = gizai_core::files::add_from_path(&pc.st.db, &pc.st.you_id, &pc.st.data_dir, "task", card, &path).unwrap();
    if let Some(host_name) = host_name {
        pc.st.db.write(None, |w| { w.conn().execute("UPDATE files SET name = ?2 WHERE id = ?1", [row.id.as_str(), host_name])?; Ok(()) })
            .unwrap();
    }
    let opened = Mutex::new(vec![]);
    let shown = Mutex::new(vec![]);
    let r = forward::open_with(&mac.st, &pc.id, &json!({ "id": row.id }),
        &|p: &Path| { opened.lock().unwrap().push(p.to_path_buf()); Ok(()) },
        &|p: &Path| { shown.lock().unwrap().push(p.to_path_buf()); Ok(()) }).unwrap();
    (r, opened.into_inner().unwrap(), shown.into_inner().unwrap())
}

/// A file from a host on this computer: no right to run, and the system's mark for a downloaded file.
fn marked_and_not_runnable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{}", path.display());
    }
    #[cfg(target_os = "macos")]
    {
        let mark = files::download_mark(path).unwrap_or_else(|| panic!("no com.apple.quarantine on {}", path.display()));
        assert!(mark.starts_with("0081;") && mark.ends_with(";Hersir;"), "{mark}");
    }
    #[cfg(windows)]
    assert_eq!(files::download_mark(path).as_deref(), Some(files::ZONE_IDENTIFIER), "{}", path.display());
    #[cfg(not(any(target_os = "macos", windows)))]
    assert_eq!(files::download_mark(path), None);
}

#[test]
fn a_host_file_that_can_run_is_shown_in_its_folder_and_every_host_file_is_marked_downloaded_and_cant_run() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "board");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    for name in ["setup.bat", "Install.command", "evil.desktop", "Report.APP", "report.pdf.bat", "run.Exe.", "x.ps1", "tool.AppImage"] {
        let (r, opened, shown) = opened_on_mac(&pc, &mac, &card, name);
        let forward::Opened::Shown(path) = &r else { panic!("{name} was opened: {r:?}") };
        assert!(opened.is_empty(), "{name}: {opened:?}");
        assert_eq!(&shown, &[path.clone()], "{name}");
        assert!(path.starts_with(mac.st.data_dir.join(files::OPENED)), "{}", path.display());
        marked_and_not_runnable(path);
    }
    // any other file opens in MacBook's app for it, marked the same way
    let (r, opened, shown) = opened_on_mac(&pc, &mac, &card, "report.pdf");
    let forward::Opened::Opened(path) = &r else { panic!("{r:?}") };
    assert_eq!(&opened, &[path.clone()]);
    assert!(shown.is_empty());
    assert_eq!(path.file_name().unwrap(), "report.pdf");
    marked_and_not_runnable(path);
    assert_eq!(files::CAN_RUN, "This file can run programs, so Hersir shows it in its folder instead of opening it.");
}

#[test]
fn a_host_file_named_only_by_a_type_that_can_run_is_shown_in_its_folder_too() {
    // Windows reads a file named ".bat" as a batch file (its extension is the whole name), and ".exe" as a program
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "board");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    for name in [".bat", ".exe", ".desktop", ".command"] {
        let (r, opened, _) = opened_on_mac(&pc, &mac, &card, name);
        assert!(matches!(r, forward::Opened::Shown(_)) && opened.is_empty(), "{name} was opened: {r:?}");
    }
}

#[test]
fn a_host_file_whose_name_ends_in_a_type_that_can_run_once_cut_to_200_characters_is_shown_in_its_folder() {
    // MacBook keeps a host's name to 200 characters (files::safe_name): a hostile host's 'aaa….bat.pdf', which looks like
    // a PDF, is saved as 'aaa….bat'. What can run is judged on the name as saved, so it is shown, not opened.
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f, "full");
    let card = pc_card(&pc, "x");
    show(&mac, &pc);
    let host_name = format!("{}.bat.pdf", "a".repeat(196));
    assert!(!files::can_run(&host_name), "the name PC gives isn't one that can run");
    let (r, opened, shown) = opened_on_mac_as(&pc, &mac, &card, "report.pdf", Some(&host_name));
    let forward::Opened::Shown(path) = &r else { panic!("{host_name} was opened as {r:?}") };
    assert!(opened.is_empty(), "{opened:?}");
    assert_eq!(&shown, &[path.clone()]);
    let saved = path.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!((saved.chars().count(), saved.ends_with(".bat")), (200, true), "{saved}");
    marked_and_not_runnable(path);
    // a host's name with dots before a type that can run is shown too
    for host_name in ["..bat", "a..cmd", ". .exe"] {
        let (r, opened, _) = opened_on_mac_as(&pc, &mac, &card, "report.pdf", Some(host_name));
        assert!(matches!(r, forward::Opened::Shown(_)) && opened.is_empty(), "{host_name} was opened: {r:?}");
    }
}
