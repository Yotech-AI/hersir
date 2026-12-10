//! GA-421 QA: each forwarded call measured (`noise::call_measured`, `forward::measure_line`, at debug level through
//! `logs::debug`), and the fake relay's delay (`FakeCloud::set_relay_delay`). Two Hersirs in one test, paired through the
//! fake Hersir Cloud's relay as in remote_files_flow_test.rs: "PC" the host, "MacBook" the device whose window shows PC.
//!
//! - The log line: the command, the answer's size, "as a blob" for an answer over 1 MiB with the time its blob's id came,
//!   the time from sending to the answer, and "refused after … ms" for a refusal.
//! - `RUST_LOG` asks for debug lines with `debug` or `trace`, alone or among its parts; a debug build always writes them.
//! - Over a slow relay each `client-m` waits the delay, a call's and its answer's each: a call takes at least twice the
//!   delay, and its measure says so. An answer in many parts still arrives (a part out of order would end the session),
//!   one over 1 MiB comes as a blob and is measured as one, and a delay of zero is at once again.
//! - The line in the log file itself is in tests/logs_start_test.rs (`logs::start` changes process-wide state).
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_lib::cloud::{self, Config};
use gizai_lib::logs;
use gizai_lib::remote::{self, RemoteChange, dispatch, forward, noise};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};
use tauri::test::MockRuntime;

struct Hersir {
    st: AppState,
    id: String,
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

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

fn hersir(f: &FakeCloud, name: &str) -> Hersir {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    st.notify = std::sync::Arc::new(|_| {});
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    Hersir { st, id, app: None, dir }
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

/// PC hosting MacBook, paired with the full scope, and MacBook's window on PC.
fn paired(f: &FakeCloud) -> (Hersir, Hersir) {
    let mut pc = hersir(f, "PC");
    let mac = hersir(f, "MacBook");
    let app = tauri::test::mock_builder().manage(pc.st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    pc.st.remote.set_handler(dispatch::handler(dispatch::tauri_runner(app.handle().clone())));
    pc.app = Some(app);
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    start(&pc, f);
    start(&mac, f);
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").unwrap();
    joining.join().unwrap().expect("MacBook paired");
    until("MacBook shows PC connected", 30, || (host_state(&mac, &pc.id) == "connected").then_some(()));
    forward::select(&mac.st, &pc.id).unwrap();
    // one call, so the session is up before anything is measured
    forward::forward(&mac.st, &pc.id, "list_labels", &json!({})).unwrap();
    (pc, mac)
}

/// A card of PC's with `description`, in a project with a git repository: its id.
fn pc_card(pc: &Hersir, description: &str) -> String {
    let repo = pc.dir.path().join("repo");
    if !repo.join(".git").exists() {
        std::fs::create_dir_all(&repo).unwrap();
        for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
            assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
        }
    }
    let repo = PathBuf::from(repo);
    let task = gizai_lib::test_task(&pc.st, repo.to_str().unwrap(), "backend");
    gizai_core::tasks::update(&pc.st.db, &pc.st.you_id, &task, gizai_core::model::TaskPatch { description_md: Some(description.into()), ..Default::default() }).unwrap();
    task
}

/// Text that deflate can't shrink much (hex of a simple generator), `len` characters.
fn noisy(len: usize) -> String {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut s = String::with_capacity(len + 16);
    while s.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push_str(&format!("{x:016x}"));
    }
    s.truncate(len);
    s
}

fn measured(mac: &Hersir, pc: &Hersir, cmd: &str, args: Value) -> (Result<Value, String>, noise::Measure) {
    noise::call_measured(&mac.st, &pc.id, cmd, &args, forward::FORWARD_LIMIT, true)
}

#[test]
fn the_log_line_names_the_command_its_size_blob_or_not_and_its_time() {
    let ms = Duration::from_millis;
    let small = noise::Measure { bytes: 5310, blob: false, answered: ms(180), total: ms(182) };
    assert_eq!(forward::measure_line("get_team", &small, true), "forwarded get_team: 5310 bytes in 182 ms");
    let big = noise::Measure { bytes: 2_483_117, blob: true, answered: ms(610), total: ms(1840) };
    assert_eq!(forward::measure_line("list_tasks", &big, true), "forwarded list_tasks: 2483117 bytes as a blob in 1840 ms (its blob after 610 ms)");
    let refused = noise::Measure { answered: ms(95), total: ms(95), ..Default::default() };
    assert_eq!(forward::measure_line("get_task", &refused, false), "forwarded get_task: refused after 95 ms");
    // a refusal says nothing of a size or a blob, also when the host had named one
    assert_eq!(forward::measure_line("open_file", &big, false), "forwarded open_file: refused after 1840 ms");
}

#[test]
fn rust_log_asks_for_debug_lines_with_debug_or_trace_alone_or_among_its_parts() {
    for v in ["debug", "DEBUG", "trace", "Trace", "warn,hersir=debug", "gizai_lib=trace", " debug ", "info,debug", "a=info, b = debug"] {
        assert!(logs::debug_level(v), "{v:?} asks for debug lines");
    }
    for v in ["", "info", "warn", "error", "off", "hersir=info", "debugger", "debug_info", "warn,hersir=info"] {
        assert!(!logs::debug_level(v), "{v:?} doesn't ask for debug lines");
    }
    // the tests are a debug build: its debug lines are written, whatever RUST_LOG says
    assert!(cfg!(debug_assertions));
    assert!(logs::debug_on());
}

#[test]
fn over_a_slow_relay_a_forwarded_call_waits_the_delay_twice_and_its_measure_has_its_size_and_time() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    let small = pc_card(&pc, "short");

    let delay = gizai_cloud_client::pusher::POLL * 5;
    f.set_relay_delay(delay);
    let (out, m) = measured(&mac, &pc, "get_task", json!({ "id": small }));
    let card = out.unwrap();
    assert_eq!(card["descriptionMd"], "short");
    // the call to PC and its answer back each wait the delay
    assert!(m.answered >= delay * 2, "{m:?}");
    assert!(m.total >= m.answered, "{m:?}");
    assert!(!m.blob, "{m:?}");
    assert_eq!(m.bytes, serde_json::to_vec(&card).unwrap().len() as u64, "the size is the answer's JSON");
    // not asked to count it: no size for an answer that came in the session
    let (out, m) = noise::call_measured(&mac.st, &pc.id, "get_task", &json!({ "id": small }), forward::FORWARD_LIMIT, false);
    assert!(out.is_ok());
    assert_eq!(m.bytes, 0, "{m:?}");
    assert!(m.answered >= delay * 2, "{m:?}");
    // the window's own way (forward, which writes the line at debug level) answers as before
    let started = Instant::now();
    assert_eq!(forward::forward(&mac.st, &pc.id, "get_task", &json!({ "id": small })).unwrap(), card);
    assert!(started.elapsed() >= delay * 2);

    // a refusal is measured too: no size, no blob
    let (out, m) = measured(&mac, &pc, "get_task", json!({ "id": "no-such-card" }));
    assert!(out.is_err(), "{out:?}");
    assert_eq!((m.bytes, m.blob), (0, false), "{m:?}");
    assert!(m.total >= delay * 2, "{m:?}");

    // no delay: at once again
    f.set_relay_delay(Duration::ZERO);
    let (out, m) = measured(&mac, &pc, "get_task", json!({ "id": small }));
    assert!(out.is_ok());
    // each side sends only between two polls of at most `POLL`, so the call can wait one on MacBook's side and its
    // answer one on PC's: a call without delay takes up to about two of them. `delay` is five, for a busy computer too
    assert!(m.answered < delay, "{m:?}");
}

#[test]
fn a_delayed_answer_in_many_parts_arrives_in_order_and_one_over_1_mib_is_measured_as_a_blob() {
    let f = FakeCloud::start().unwrap();
    let (pc, mac) = paired(&f);
    // about 600 KB that deflate can't shrink much: many parts of at most 49,152 bytes, each delayed
    let medium_text = noisy(600_000);
    let medium = pc_card(&pc, &medium_text);
    let long = noisy(1_300_000);
    let big = pc_card(&pc, &long);
    let blobs_before = f.relay_blobs().len();

    f.set_relay_delay(Duration::from_millis(100));
    let (out, m) = measured(&mac, &pc, "get_task", json!({ "id": medium }));
    let card = out.expect("the parts came in order: the session read them");
    assert_eq!(card["descriptionMd"].as_str(), Some(medium_text.as_str()));
    assert!(!m.blob, "under 1 MiB stays in the session: {m:?}");
    assert!(m.bytes > 600_000, "{m:?}");
    assert_eq!(f.relay_blobs().len(), blobs_before);
    // the session still works after it
    assert!(measured(&mac, &pc, "list_labels", json!({})).0.is_ok());

    let (out, m) = measured(&mac, &pc, "get_task", json!({ "id": big }));
    let card = out.expect("the blob's answer");
    assert_eq!(card["descriptionMd"].as_str().map(str::len), Some(long.len()));
    assert!(m.blob, "over 1 MiB comes as a blob: {m:?}");
    assert!(m.bytes > 1 << 20, "{m:?}");
    assert!(m.answered >= Duration::from_millis(200), "the blob's id came over the slow relay: {m:?}");
    assert!(m.total >= m.answered, "the download comes after its id: {m:?}");
    assert_eq!(f.relay_blobs().len(), blobs_before + 1);
    assert_eq!(forward::measure_line("get_task", &m, true),
               format!("forwarded get_task: {} bytes as a blob in {} ms (its blob after {} ms)", m.bytes, m.total.as_millis(), m.answered.as_millis()));
}
