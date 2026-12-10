//! GA-440 QA: Hersir's engine without its app: `open`, `start`, `quit::waits` and `end` around a fake `App`, as Hersir's
//! window calls them (src-tauri/src/lib.rs). This program links no Tauri, GTK or WebKit, so CI runs it on a Linux without
//! them.
//!
//! - After `start` the socket serves the terminal's calls with the key it made, changes reach the app under the window's
//!   event names, and a card that comes to wait for you shows one notification.
//! - A headless test run leaves Claude Code's own memory alone; any other start brings it in.
//! - Quitting with a run at work stops it first, then asks the app to quit; a second request quits at once; SIGTERM quits
//!   the same way. After `end` the socket is gone, the terminals have ended, and the next start reports no unexpected end.
//! - After a crash the next start ends what the crashed Hersir left running, marks its run interrupted and reports it.
//!
//! Each case is a Hersir of its own in a child process (this same program, run again with QA_ENGINE_CASE set): the log, the
//! signals and what `quit` remembers are the whole process's. A child gets a home of its own, a file for a keychain, no
//! slice and addresses where nothing answers, so it never touches your Claude Code, your keychain or a server.
#![cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_core::model::TaskPatch;
use gizai_core::{memory, runs as core_runs, tasks, team};
use hersir_engine::notifications::Notice;
use hersir_engine::runs::{Note, STOPPED_BY_QUIT};
use hersir_engine::{App, AppState, logs, quit, runs, runtime, terminal, terminal_client};
use serde_json::{Value, json};

const CASE: &str = "QA_ENGINE_CASE";
const DIR: &str = "QA_ENGINE_DIR";
const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../gizai-agents/tests/fake-claude.sh");
/// How long a notification may take: the Inbox is looked at a few seconds after a change.
const SOON: Duration = Duration::from_secs(20);

// ---- the app, faked ----

#[derive(Default)]
struct Fake {
    told: Mutex<Vec<(String, Value)>>,
    shown: Mutex<Vec<Notice>>,
    away: AtomicBool,
    quits: Mutex<Vec<i32>>,
}

impl App for Fake {
    fn tell(&self, note: Note) {
        let (name, payload) = note.event();
        self.told.lock().unwrap().push((name.into_owned(), payload));
    }
    fn show(&self, notice: Notice) {
        self.shown.lock().unwrap().push(notice);
    }
    fn away(&self) -> bool {
        self.away.load(Ordering::SeqCst)
    }
    fn quit(&self, code: i32) {
        self.quits.lock().unwrap().push(code);
    }
}

impl Fake {
    fn quits(&self) -> Vec<i32> {
        self.quits.lock().unwrap().clone()
    }
}

// ---- a Hersir in this process ----

struct Hersir {
    st: AppState,
    fake: Arc<Fake>,
    app: Arc<dyn App>,
    dir: PathBuf,
}

fn data(dir: &Path) -> PathBuf {
    dir.join("data")
}

/// What the app does before `start`: the lock, the log, the data. The socket is in the test's own folder.
fn opened(dir: &Path) -> Hersir {
    let fake = Arc::new(Fake::default());
    let app: Arc<dyn App> = fake.clone();
    let lock = hersir_engine::take_data_dir(&data(dir)).unwrap();
    let again = hersir_engine::take_data_dir(&data(dir)).unwrap_err();
    assert!(again.starts_with("Hersir is already running with the data in "), "{again}");
    logs::start(&data(dir), false).unwrap();
    let mut st = hersir_engine::open(data(dir), app.clone(), lock).unwrap();
    st.mcp_socket = st.data_dir.join("mcp.sock");
    // whatever starts an agent here starts the fake
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_CLAUDE.to_string()).unwrap();
    Hersir { st, fake, app, dir: dir.to_path_buf() }
}

impl Hersir {
    fn start(&self, test_run: bool) {
        hersir_engine::start(&self.st, &self.app, test_run);
    }

    /// A run at work: the fake Claude Code, which hangs until it is stopped. The run's id and its process.
    fn run_at_work(&self) -> (String, i32) {
        let repo = self.dir.join("repo");
        repo_at(&repo);
        let task = hersir_engine::test_task(&self.st, repo.to_str().unwrap(), "backend");
        tasks::update(&self.st.db, &self.st.you_id, &task, TaskPatch { description_md: Some("FAKE_HANG".into()), ..Default::default() }).unwrap();
        let (run, _done) = runtime::handle().block_on(runs::start(&self.st, &task, None, Some(FAKE_CLAUDE.into()), "manual")).unwrap();
        let pid = until("the run's process", || core_runs::get(&self.st.db, &run).unwrap().pid);
        std::thread::sleep(Duration::from_millis(500)); // the fake reads its prompt, then hangs
        assert_eq!(runs::live(&self.st).len(), 1, "the run is at work");
        (run, pid as i32)
    }

    fn run(&self, id: &str) -> (String, Option<String>) {
        let r = core_runs::get(&self.st.db, id).unwrap();
        (r.status, r.error)
    }

    /// After `end`: no socket, and this log ends with its quit.
    fn ended(&self) {
        assert!(!self.st.mcp_socket.exists(), "the socket is gone");
        let log = std::fs::read_to_string(logs::current().unwrap()).unwrap();
        assert!(log.trim_end().ends_with(" quit"), "{log}");
        assert_eq!(logs::info(&self.st.data_dir, None).unexpected_end.map(|e| e.file), None);
        assert!(logs::previous_end(&self.st.data_dir).is_none(), "the next start has no unexpected end to report");
    }
}

fn repo_at(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"]] {
        assert!(Command::new("git").args(args).current_dir(repo).status().unwrap().success());
    }
}

fn until<T>(what: &str, mut ok: impl FnMut() -> Option<T>) -> T {
    let t0 = Instant::now();
    loop {
        if let Some(v) = ok() {
            return v;
        }
        assert!(t0.elapsed() < SOON, "{what}: not within {SOON:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// One line of the terminal app's to the socket, and Hersir's answer.
struct Terminal(BufReader<UnixStream>);

impl Terminal {
    fn say(&mut self, line: Value) -> Value {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).unwrap();
        let mut answer = String::new();
        self.0.read_line(&mut answer).unwrap();
        serde_json::from_str(&answer).unwrap_or_else(|e| panic!("{e}: {answer:?}"))
    }
}

fn docs_in_imported(st: &AppState) -> Vec<String> {
    memory::list(&st.db, &memory::Who::Person(st.you_id.clone())).unwrap().into_iter().map(|n| n.path).filter(|p| p.contains("/Imported/")).collect()
}

// ---- the cases, each in a child ----

/// Everything that starts with Hersir works, and `end` ends it. `test_run`: a headless test run, which leaves Claude
/// Code's memory alone.
fn starts_and_ends(dir: &Path, test_run: bool) {
    // a note Claude Code kept in this home for a folder of Hersir's own, the Chief's
    let chiefs = gizai_core::memory_import::project_folder(data(dir).join("lead").to_str().unwrap());
    let kept = Path::new(&std::env::var_os("HOME").unwrap()).join(".claude/projects").join(chiefs).join("memory");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("deploy.md"), "Deploy on Fridays, never.\n").unwrap();

    let h = opened(dir);
    h.st.clients.set_handler(Arc::new(|_, cmd, args| Ok(json!({ "ran": cmd, "with": args }))));
    assert!(!h.st.mcp_socket.exists(), "opening the data starts nothing yet");
    assert_eq!(h.st.terminal_keychain.get(&terminal_client::account(&h.st)).unwrap(), None);
    h.start(test_run);

    // the socket serves the terminal app with the key this first start made; a call runs what the app set
    let key = until("the terminal key", || h.st.terminal_keychain.get(&terminal_client::account(&h.st)).unwrap()
        .filter(|k| terminal_client::is_key(&h.st, k)));
    let mut tui = Terminal(BufReader::new(until("the socket", || UnixStream::connect(&h.st.mcp_socket).ok())));
    let welcome = tui.say(json!({ "token": key, "protocol": "hersir-client/1", "app": "hersir-tui 0.24.0" }));
    assert_eq!((&welcome["ok"], &welcome["version"], &welcome["you_id"]), (&json!(true), &json!(env!("CARGO_PKG_VERSION")), &json!(h.st.you_id)), "{welcome}");
    let answer = tui.say(json!({ "jsonrpc": "2.0", "id": 1, "method": "call", "params": { "cmd": "list_tasks", "args": { "filter": {} } } }));
    assert_eq!(answer["result"], json!({ "ran": "list_tasks", "with": { "filter": {} } }), "{answer}");

    // a change goes to the app as the window's event; the app says whether its window is away
    h.fake.told.lock().unwrap().clear();
    (h.st.notify)(Note::RowsChangedInWindow("clients"));
    assert!(h.fake.told.lock().unwrap().contains(&("rows-changed".into(), json!({ "table": "clients" }))));
    assert!(!(h.st.desktop.away)());
    h.fake.away.store(true, Ordering::SeqCst);
    assert!((h.st.desktop.away)());

    // a card that comes to wait for you notifies, once
    until("the first look at the Inbox", || (hersir_engine::notifications::inbox_count(&h.st) == 0).then_some(()));
    std::thread::sleep(Duration::from_millis(500));
    let repo = dir.join("repo");
    repo_at(&repo);
    let task = hersir_engine::test_task(&h.st, repo.to_str().unwrap(), "backend");
    let review = team::get(&h.st.db, &team::list(&h.st.db).unwrap()[0].id).unwrap().states.into_iter().find(|s| s.category == "review").unwrap().id;
    tasks::update(&h.st.db, &h.st.you_id, &task, TaskPatch { assignee_id: Some(h.st.you_id.clone()), ..Default::default() }).unwrap();
    tasks::move_to(&h.st.db, &h.st.you_id, &task, &review, "m").unwrap();
    (h.st.notify)(Note::RowsChanged("tasks"));
    let shown = until("the notification", || Some(h.fake.shown.lock().unwrap().clone()).filter(|s| !s.is_empty()));
    assert!(shown[0].title.ends_with("waits for your review"), "{shown:?}");
    assert_eq!(shown[0].route, format!("#/task/{task}"));

    // Claude Code's own memory: in with any other start, left alone by a headless test run
    if test_run {
        assert_eq!(docs_in_imported(&h.st), Vec::<String>::new());
    } else {
        let notes = until("Claude Code's note", || Some(docs_in_imported(&h.st)).filter(|n| !n.is_empty()));
        assert_eq!(notes.len(), 1, "each file once: {notes:?}");
    }
    assert_eq!(h.fake.shown.lock().unwrap().len(), 1, "one notification");
    // each thing once: the log's every-minute line has one thread
    #[cfg(target_os = "linux")]
    {
        let named = std::fs::read_dir("/proc/self/task").unwrap().flatten()
            .filter(|t| std::fs::read_to_string(t.path().join("comm")).is_ok_and(|c| c.trim() == "hersir-alive")).count();
        assert_eq!(named, 1, "hersir-alive threads");
    }

    // with nothing at work a quit doesn't wait, and the end ends the terminals too
    let shell = terminal::open(&h.st, repo.to_str().unwrap(), 80, 24, None).unwrap();
    assert!(h.st.terminals.list().iter().any(|t| t.id == shell.id && t.ended.is_none()));
    assert!(!quit::waits(&h.st, &h.app, 0));
    assert_eq!(h.fake.quits(), Vec::<i32>::new());
    hersir_engine::end(&h.st);
    assert!(h.st.terminals.list().is_empty(), "{:?}", h.st.terminals.list());
    h.ended();
}

/// Quitting with a run at work: it stops first, then the app is asked to quit, with the run recorded as stopped by it.
fn quits_with_a_run_at_work(dir: &Path) {
    let h = opened(dir);
    h.start(true);
    let (run, pid) = h.run_at_work();
    assert!(quit::waits(&h.st, &h.app, 0), "Hersir stays until the run has ended");
    until("the app is asked to quit", || (!h.fake.quits().is_empty()).then_some(()));
    assert_eq!(h.fake.quits(), [0]);
    assert_eq!(h.run(&run), ("cancelled".into(), Some(STOPPED_BY_QUIT.into())));
    assert!(!alive(pid), "the run's process ended before Hersir quits");
    assert!(!quit::waits(&h.st, &h.app, 0), "asked again, it quits");
    hersir_engine::end(&h.st);
    h.ended();
}

/// A second request while the run is still being stopped quits at once, and `end` ends the run.
fn quits_at_once_when_asked_twice(dir: &Path) {
    let h = opened(dir);
    h.start(true);
    let (run, pid) = h.run_at_work();
    assert!(quit::waits(&h.st, &h.app, 0));
    assert!(!quit::waits(&h.st, &h.app, 0), "the second request quits at once");
    hersir_engine::end(&h.st);
    until("the run's process has ended", || (!alive(pid)).then_some(()));
    until("the run is recorded", || (h.run(&run) == ("cancelled".into(), Some(STOPPED_BY_QUIT.into()))).then_some(()));
    h.ended();
}

/// SIGTERM (`kill`, logging out): the app is asked to quit, and a run that ends now was stopped because Hersir quit.
fn quits_on_a_signal(dir: &Path) {
    let h = opened(dir);
    h.start(true);
    let (run, _) = h.run_at_work();
    // SAFETY: a signal to this process, which `start` takes
    unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
    until("the app is asked to quit", || (!h.fake.quits().is_empty()).then_some(()));
    assert!(runs::is_closing(&h.st), "known at once, before the app's event loop has heard");
    // the app's event loop asks whether to wait, as for every quit
    assert!(quit::waits(&h.st, &h.app, 0));
    until("the app is asked again", || (h.fake.quits().len() == 2).then_some(()));
    assert_eq!(h.run(&run), ("cancelled".into(), Some(STOPPED_BY_QUIT.into())));
    assert!(!quit::waits(&h.st, &h.app, 0));
    hersir_engine::end(&h.st);
    h.ended();
}

/// Hersir ends abruptly with a run at work. The run's process goes on.
fn crashes(dir: &Path) {
    let h = opened(dir);
    h.start(true);
    let (run, pid) = h.run_at_work();
    std::fs::write(dir.join("crashed"), format!("{run} {pid}")).unwrap();
    // SAFETY: ends the process at once, as a crash does
    unsafe { libc::_exit(1) };
}

/// The start after `crashes`.
fn starts_after_a_crash(dir: &Path) {
    let noted = std::fs::read_to_string(dir.join("crashed")).unwrap();
    let (run, pid) = noted.split_once(' ').unwrap();
    let h = opened(dir);
    let end = logs::info(&h.st.data_dir, logs::current()).unexpected_end.expect("the unexpected end is reported");
    assert_ne!(Some(Path::new(&end.file)), logs::current());
    assert_eq!(h.run(run), ("failed".into(), Some("interrupted".into())));
    until("the crashed Hersir's run has ended", || (!alive(pid.parse().unwrap())).then_some(()));
    h.start(true);
    until("the socket", || UnixStream::connect(&h.st.mcp_socket).ok());
    hersir_engine::end(&h.st);
}

/// The case a child runs. Without QA_ENGINE_CASE (the test program's own run) it does nothing.
#[test]
fn child_case() {
    let Some(case) = std::env::var_os(CASE) else { return };
    let dir = PathBuf::from(std::env::var_os(DIR).unwrap());
    match case.to_str().unwrap() {
        "start" => starts_and_ends(&dir, false),
        "start-in-a-test-run" => starts_and_ends(&dir, true),
        "quit" => quits_with_a_run_at_work(&dir),
        "quit-twice" => quits_at_once_when_asked_twice(&dir),
        "signal" => quits_on_a_signal(&dir),
        "crash" => crashes(&dir),
        "after-a-crash" => starts_after_a_crash(&dir),
        other => panic!("no case {other}"),
    }
    // past the engine's own threads, which run as long as its program does
    std::process::exit(0);
}

// ---- the tests ----

/// A temp folder by its real path, with a home in it.
fn tempdir() -> tempfile::TempDir {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    std::fs::create_dir(tmp.path().join("home")).unwrap();
    tmp
}

/// Runs `case` in a child process on the data in `dir`.
fn child(case: &str, dir: &Path) -> Output {
    let home = dir.join("home");
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_case", "--nocapture", "--test-threads=1"])
        .env(CASE, case)
        .env(DIR, dir)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &home)
        .env("SHELL", "/bin/sh")
        .env("HERSIR_FAKE_KEYCHAIN", dir.join("keychain.json"))
        .env("HERSIR_RUNS_SLICE", "off")
        .env("HERSIR_SKIP_ONBOARDING", "1")
        .env("HERSIR_RELEASES_URL", "http://127.0.0.1:9")
        .env("HERSIR_WEB_URL", "http://127.0.0.1:9")
        .env("HERSIR_CLOUD_URL", "http://127.0.0.1:9")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("XDG_DATA_HOME")
        .output()
        .unwrap()
}

fn passes(case: &str, dir: &Path) {
    let out = child(case, dir);
    assert!(out.status.success(), "{case}: {}\n{}\n{}", out.status, String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn the_engine_starts_everything_around_a_fake_app_and_ends_it() {
    let tmp = tempdir();
    passes("start", tmp.path());
}

#[test]
fn a_headless_test_run_leaves_claude_codes_memory_alone() {
    let tmp = tempdir();
    passes("start-in-a-test-run", tmp.path());
}

#[test]
fn quitting_with_a_run_at_work_stops_it_first_and_the_next_start_reports_nothing() {
    let tmp = tempdir();
    passes("quit", tmp.path());
    // the data and its lock are free for the next one
    passes("quit-twice", tmp.path());
}

#[test]
fn a_signal_quits_as_the_app_does() {
    let tmp = tempdir();
    passes("signal", tmp.path());
}

#[test]
fn the_start_after_a_crash_recovers() {
    let tmp = tempdir();
    let out = child("crash", tmp.path());
    assert_eq!(out.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(tmp.path().join("crashed").exists(), "{}", String::from_utf8_lossy(&out.stderr));
    passes("after-a-crash", tmp.path());
}
