//! Measures the Board and Chat pages' reads on another computer's workspace (GA-421): two Hersirs in this one process,
//! paired through the fake Hersir Cloud's relay as in the remote tests, "PC" the host on a big workspace that
//! `prep_perf` made, "MacBook" the device whose window shows PC. Each relayed message takes `--delay` ms (the fake relay's
//! `set_relay_delay`), as over Hersir Cloud's relay.
//!
//! For each page it sends the reads the page's data hooks make when it opens, all at once as the window does, each as a
//! forwarded call (`noise::call_measured`), and prints per read its command, its answer's size, whether it came as a blob
//! and its time, and the time until the page has all its data (the slowest read), the median of `--times` opens.
//!
//! ```text
//! cargo run -p gizai-core --example prep_perf -- <dir>/data crates/gizai-agents/tests/fake-claude.sh
//! cargo run -p gizai --example remote_perf -- <dir> [--delay <ms>] [--times <n>]
//! ```
//! `<dir>` is PC's: its data in `<dir>/data`, as `prep_perf` made it. Its runs and chats start nothing (prep_perf pauses
//! the agents), and nothing is written to it but what a Hersir writes when it starts and pairs.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_lib::cloud::{self, Config};
use gizai_lib::remote::{self, RemoteChange, dispatch, forward, noise};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};
use tauri::test::MockRuntime;

struct Hersir {
    st: AppState,
    id: String,
    _app: Option<tauri::App<MockRuntime>>,
    _dir: Option<tempfile::TempDir>,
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

/// A Hersir on `dir` (its data in `dir/data`), named `name`, signed in to the fake.
fn hersir(f: &FakeCloud, dir: &std::path::Path, name: &str) -> (AppState, String) {
    let mut st = gizai_lib::test_state(dir);
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    st.notify = Arc::new(|_| {});
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    (st, id)
}

fn start(st: &AppState, id: &str, f: &FakeCloud) {
    remote::start(st);
    until("the doorbell connects", 30, || (st.remote.connected() && f.online(id)).then_some(()));
}

fn host_state(mac: &AppState, id: &str) -> String {
    remote::host_list(mac).into_iter().find(|x| x.id == id).map(|x| x.state).unwrap_or_default()
}

/// One read's measure: its command, size, blob or not, time.
struct Read {
    cmd: &'static str,
    bytes: u64,
    blob: bool,
    ms: u128,
    ok: bool,
}

/// Opens a page: its reads all at once, as forwarded calls; each read's measure, and the time until all answered.
fn open(mac: &AppState, pc: &str, reads: &[(&'static str, Value)]) -> (Vec<Read>, u128) {
    let started = Instant::now();
    let threads: Vec<_> = reads.iter().cloned().map(|(cmd, args)| {
        let st = mac.clone();
        let pc = pc.to_string();
        std::thread::spawn(move || {
            let (out, m) = noise::call_measured(&st, &pc, cmd, &args, forward::FORWARD_LIMIT, true);
            if let Err(e) = &out {
                eprintln!("{cmd}: {e}");
            }
            Read { cmd, bytes: m.bytes, blob: m.blob, ms: m.total.as_millis(), ok: out.is_ok() }
        })
    }).collect();
    let out = threads.into_iter().map(|t| t.join().unwrap()).collect();
    (out, started.elapsed().as_millis())
}

fn median(mut v: Vec<u128>) -> u128 {
    v.sort_unstable();
    v[v.len() / 2]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut pc_dir: Option<PathBuf> = None;
    let mut delay = 100u64;
    let mut times = 5usize;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--delay" => delay = args.next().and_then(|v| v.parse().ok()).expect("--delay <ms>"),
            "--times" => times = args.next().and_then(|v| v.parse().ok()).expect("--times <n>"),
            _ => pc_dir = Some(PathBuf::from(a)),
        }
    }
    let pc_dir = pc_dir.expect("usage: remote_perf <PC's dir, its data in <dir>/data> [--delay <ms>] [--times <n>]");
    assert!(pc_dir.join("data").join("gizai.db").exists(), "no {}: run prep_perf on <dir>/data first", pc_dir.join("data").display());

    let f = FakeCloud::start().unwrap();
    let (pc_st, pc_id) = hersir(&f, &pc_dir, "PC");
    let app = tauri::test::mock_builder().manage(pc_st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    pc_st.remote.set_handler(dispatch::handler(dispatch::tauri_runner(app.handle().clone())));
    let pc = Hersir { st: pc_st, id: pc_id, _app: Some(app), _dir: None };
    let mac_dir = tempfile::tempdir().unwrap();
    let (mac_st, mac_id) = hersir(&f, mac_dir.path(), "MacBook");
    let mac = Hersir { st: mac_st, id: mac_id, _app: None, _dir: Some(mac_dir) };

    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    start(&pc.st, &pc.id, &f);
    start(&mac.st, &mac.id, &f);
    let p = remote::pairing::start(&pc.st).unwrap();
    let st = mac.st.clone();
    let code = p.code.clone();
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "full").unwrap();
    joining.join().unwrap().expect("MacBook paired");
    until("MacBook shows PC connected", 30, || (host_state(&mac.st, &pc.id) == "connected").then_some(()));
    forward::select(&mac.st, &pc.id).unwrap();

    f.set_relay_delay(Duration::from_millis(delay));
    // one call, so the session is up and the watch is sent before the first page; as the window forwards it, so its line
    // is in the log at debug level (on stderr here)
    let warm = Instant::now();
    forward::forward(&mac.st, &pc.id, "list_labels", &json!({})).unwrap();
    println!("relay delay {delay} ms a message: one small call (list_labels) {} ms", warm.elapsed().as_millis());

    // the chat the Chat page opens: the newest
    let threads = noise::call(&mac.st, &pc.id, "list_chat_threads", &json!({ "limit": 30 }), forward::FORWARD_LIMIT).unwrap();
    let thread = threads.as_array().and_then(|t| t.first()).and_then(|t| t.get("id")).and_then(Value::as_str).unwrap_or_default().to_string();

    // the reads the pages' data hooks make when they open (TasksPage on the board; ChatPage and usePins), and the chat's
    // messages (useChat, GA-420's) shown apart
    let board: Vec<(&'static str, Value)> = vec![
        ("get_team", json!({ "id": null })),
        ("list_projects", json!(null)),
        ("list_users", json!(null)),
        ("list_tasks", json!({ "filter": {} })),
        ("list_teams", json!(null)),
    ];
    let chat: Vec<(&'static str, Value)> = vec![
        ("chat_agent", json!(null)),
        ("list_chat_threads", json!({ "limit": 30 })),
        ("pinned_chats", json!(null)),
    ];
    let messages: Vec<(&'static str, Value)> = vec![("chat_messages", json!({ "threadId": thread }))];
    for (name, reads) in [("Board", &board), ("Chat", &chat), ("Chat's messages (GA-420)", &messages)] {
        let mut walls = Vec::new();
        let mut per: Vec<Vec<u128>> = vec![Vec::new(); reads.len()];
        let mut last = Vec::new();
        for _ in 0..times {
            let (rs, wall) = open(&mac.st, &pc.id, reads);
            walls.push(wall);
            for (i, r) in rs.iter().enumerate() {
                per[i].push(r.ms);
            }
            last = rs;
        }
        println!("\n{name}: all its data after {} ms (median of {times})", median(walls));
        for (i, r) in last.iter().enumerate() {
            println!("  {:<18} {:>9} bytes{} {:>6} ms{}", r.cmd, r.bytes, if r.blob { " as a blob" } else { "          " },
                     median(per[i].clone()), if r.ok { "" } else { " (refused)" });
        }
    }
}
