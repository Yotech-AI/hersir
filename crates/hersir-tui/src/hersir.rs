//! The real `Source`: the Hersir that runs on this computer, through its client API (`client`, contract C1). One database,
//! live; the window and any number of hersir-tui can be open at once.
//!
//! - **Finding it** (`open`): the data folder is `gizai_mcp::data_dir()` (HERSIR_DATA_DIR overrides it, as for Hersir);
//!   the socket and the key are where C1 says (`gizai_mcp::socket_path`, `key`).
//! - **Starting it** when its socket doesn't answer: `hersir --background` (`start`), "Starting Hersir…", then its socket
//!   and a hello it accepts within 30 seconds (its first start makes the key a moment after its socket answers). Never a
//!   second Hersir: while the data folder's lock is held, Hersir runs (or is starting), and hersir-tui waits a moment
//!   for its socket, then says so and stops.
//! - **Live**: it watches Hersir's events (`live::WATCH`) and hands them to the app (`Live`), from its own thread.
//! - **A lost connection** (Hersir quit, restarted or updated, or replaced the terminal key): "Reconnecting…" in the status
//!   bar, and it tries again, waiting longer each time (at most 5 seconds); once back it watches again and tells the app
//!   (`Live::Back`), which loads everything again. It never starts Hersir again by itself: you may have quit it on purpose.
//! - **A refused call** gives Hersir's sentence to the status line (`Source::take_notice`); hersir-tui goes on.
//!
//! hersir-tui never stops Hersir: `q` only closes hersir-tui.
use crate::client::{CallError, Client, HelloError, Note};
use crate::key::{self, KeyError};
use crate::live::{Live, WATCH};
use crate::source::{Answer, Connection, Pending, Source, SourceError};
use crate::start;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// How long Hersir may take to start, from `hersir --background` to its socket answering.
pub const START_WAIT: Duration = Duration::from_secs(30);

/// How long hersir-tui waits for the socket of a Hersir that holds its lock (it may be starting) before it gives up.
pub const LOCKED_WAIT: Duration = Duration::from_secs(10);

/// The first wait before connecting again, doubled at each try, up to `RETRY_MAX`.
pub const RETRY_FIRST: Duration = Duration::from_millis(250);
pub const RETRY_MAX: Duration = Duration::from_secs(5);

/// What a call says while there is no connection.
pub const NOT_CONNECTED: &str = "Hersir isn't connected: hersir-tui is reconnecting.";

/// Why a debug build doesn't go on without a data folder named (`debug_guard`).
pub const DEBUG_NEEDS_DATA_DIR: &str = "This hersir-tui is a debug build: it only uses a test Hersir's data, never your own. Set \
HERSIR_DATA_DIR to a test Hersir's data folder, or run hersir-tui --demo to see the board with sample data.";

/// A debug build (`cargo run`, `cargo test`) only uses a test Hersir's data, named by HERSIR_DATA_DIR (or GIZAI_DATA_DIR):
/// it never reaches the Hersir you use, nor starts a debug build of Hersir (`target/debug/hersir`, beside it) on your own
/// data. Why not, when it would; None in a release build, or with the folder named.
pub fn debug_guard() -> Option<&'static str> {
    let named = ["HERSIR_DATA_DIR", "GIZAI_DATA_DIR"].iter().any(|v| std::env::var_os(v).is_some_and(|d| !d.is_empty()));
    (cfg!(debug_assertions) && !named).then_some(DEBUG_NEEDS_DATA_DIR)
}

/// Why hersir-tui can't go on, as the sentence to print; it exits with code 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop(pub String);

/// How `open` reaches Hersir.
pub struct Options {
    /// The data folder (`gizai_mcp::data_dir()`), absolute: a Hersir started here runs in the home folder.
    pub data_dir: PathBuf,
    /// Start Hersir when it doesn't run (`hersir --background`); else say so and stop.
    pub start: bool,
}

impl Options {
    /// The data folder as Hersir finds it, and Hersir started when it doesn't run.
    pub fn from_env() -> Options {
        let dir = gizai_mcp::data_dir();
        Options { data_dir: std::path::absolute(&dir).unwrap_or(dir), start: true }
    }
}

/// Connects to the Hersir on this computer (starting it when `options.start` and it doesn't run): its welcome, then its
/// events from now on to `tell` (from another thread). `say` shows what it waits for ("Starting Hersir…") before the
/// screen is hersir-tui's.
pub fn open(options: Options, say: &dyn Fn(&str), tell: impl Fn(Live) + Send + Sync + 'static) -> Result<HersirSource, Stop> {
    let data_dir = std::path::absolute(&options.data_dir).unwrap_or(options.data_dir);
    // the key first: without a keychain there is no use starting Hersir
    let mut key = read_key(&data_dir)?;
    // until when Hersir may still be starting (`START_WAIT` from now, its key included); None when it runs already
    let mut starting = None;
    if !crate::client::answers(&gizai_mcp::socket_path(&data_dir)) {
        let began = Instant::now();
        reach(&data_dir, options.start, say)?;
        starting = Some(began + START_WAIT);
        // Hersir makes the key at its first start
        if key.is_none() {
            key = read_key(&data_dir)?;
        }
    }
    // where Hersir listens, now that its data folder exists (its key is the folder's, symlinks resolved)
    let socket = gizai_mcp::socket_path(&data_dir);
    let (lost, lost_rx) = mpsc::channel();
    let inner = Arc::new(Inner {
        data_dir,
        socket,
        client: Mutex::new(None),
        generation: AtomicU64::new(0),
        state: Mutex::new(State::Reconnecting),
        notice: Mutex::new(None),
        tell: Box::new(tell),
        lost,
    });
    first_hello(&inner, key, starting)?;
    let weak = Arc::downgrade(&inner);
    std::thread::Builder::new()
        .name("hersir-reconnect".into())
        .spawn(move || keep_connected(weak, lost_rx))
        .map_err(|e| Stop(format!("hersir-tui can't start its reconnecting thread: {e}")))?;
    Ok(HersirSource { inner })
}

/// The terminal key in the keychain now; None while Hersir hasn't made it.
fn read_key(data_dir: &Path) -> Result<Option<String>, Stop> {
    match key::read(data_dir) {
        Ok(k) => Ok(Some(k)),
        Err(KeyError::Missing) => Ok(None),
        Err(e) => Err(Stop(e.to_string())),
    }
}

/// The first hello, and watching. A Hersir that is starting (until `starting`) may answer on its socket before its key
/// works: its first start makes the key on a task of its own, in the keychain first and then in its database, and a
/// start may replace a key it no longer knows. Until then the key is read again and the hello sent again, every
/// `KEY_EVERY`; past it, or with Hersir running already, the first answer is the last.
fn first_hello(inner: &Arc<Inner>, mut key: Option<String>, starting: Option<Instant>) -> Result<(), Stop> {
    let mut asked_for_api = false;
    loop {
        let why = match key.as_deref() {
            Some(key) => match inner.connect(key) {
                Ok(()) => return Ok(()),
                // not this key (yet), or not up after all: worth another try while Hersir starts
                Err(e @ (HelloError::Refused(_) | HelloError::Unreachable(_))) => sentence(e),
                Err(e) => return Err(Stop(sentence(e))),
            },
            None => {
                // a Hersir from before the client API never makes a key: say that, rather than to start it once
                if !asked_for_api {
                    asked_for_api = true;
                    if let Err(HelloError::NoClientApi) = Client::connect(&inner.socket, "", |_| {}) {
                        return Err(Stop(no_client_api()));
                    }
                }
                KeyError::Missing.to_string()
            }
        };
        if !starting.is_some_and(|deadline| Instant::now() + KEY_EVERY < deadline) {
            return Err(Stop(why));
        }
        std::thread::sleep(KEY_EVERY);
        key = read_key(&inner.data_dir)?;
    }
}

/// How often a starting Hersir's key is read again (`first_hello`).
const KEY_EVERY: Duration = Duration::from_millis(200);

/// The socket doesn't answer: wait for the Hersir that holds the lock, or start one.
fn reach(data_dir: &Path, may_start: bool, say: &dyn Fn(&str)) -> Result<(), Stop> {
    if start::lock_held(data_dir) {
        say("Waiting for Hersir…");
        if wait_for(data_dir, LOCKED_WAIT, None)? {
            return Ok(());
        }
        return Err(Stop(format!(
            "Hersir is running with the data in {}, but it doesn't answer on its socket. Quit Hersir and open it again.",
            data_dir.display()
        )));
    }
    if !may_start {
        return Err(Stop("Hersir isn't running: open Hersir, then try again.".into()));
    }
    let Some(program) = start::program() else {
        return Err(Stop("Hersir isn't running, and hersir-tui can't find it to start it: open Hersir, then try again.".into()));
    };
    say("Starting Hersir…");
    let mut child =
        start::start(&program, data_dir).map_err(|e| Stop(format!("hersir-tui couldn't start Hersir ({}): {e}", program.display())))?;
    let started = wait_for(data_dir, START_WAIT, Some(&mut child))?;
    // its exit is collected whenever it comes, so it never lingers as a zombie while hersir-tui runs
    let _ = std::thread::Builder::new().name("hersir-started".into()).spawn(move || child.wait());
    if started {
        Ok(())
    } else {
        Err(Stop(format!("Hersir didn't start within {} seconds. Open Hersir to see why.", START_WAIT.as_secs())))
    }
}

/// Whether the data folder's socket answers within `within` (its path asked each time: it depends on the folder, which a
/// first start makes). A Hersir we started that ends with an error meanwhile stops it at once.
fn wait_for(data_dir: &Path, within: Duration, mut child: Option<&mut std::process::Child>) -> Result<bool, Stop> {
    let deadline = Instant::now() + within;
    loop {
        if crate::client::answers(&gizai_mcp::socket_path(data_dir)) {
            return Ok(true);
        }
        if let Some(child) = child.as_deref_mut()
            && let Ok(Some(status)) = child.try_wait()
            && !status.success()
        {
            let code = status.code().map(|c| format!(" (exit code {c})")).unwrap_or_default();
            return Err(Stop(format!("Hersir stopped as it started{code}. Open Hersir to see why.")));
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The sentence for a hello that didn't work.
fn sentence(e: HelloError) -> String {
    match e {
        HelloError::NoClientApi => no_client_api(),
        HelloError::Unreachable(why) => format!("Hersir doesn't answer: {why}."),
        other => other.to_string(),
    }
}

/// A Hersir from before the client API, with its version when its program says it.
fn no_client_api() -> String {
    match start::program().and_then(|p| start::version_of(&p)) {
        Some(version) => format!("Hersir {version} has no terminal API yet: update Hersir."),
        None => HelloError::NoClientApi.to_string(),
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Connected { host: String },
    Reconnecting,
}

struct Inner {
    data_dir: PathBuf,
    socket: PathBuf,
    /// The connection calls use; None or closed while reconnecting.
    client: Mutex<Option<Arc<Client>>>,
    /// The number of the newest connection: the end of an older one is no news.
    generation: AtomicU64,
    state: Mutex<State>,
    /// Hersir's sentence for the last refused call, or why reconnecting doesn't work, for the status line.
    notice: Mutex<Option<String>>,
    tell: Box<dyn Fn(Live) + Send + Sync>,
    /// To the reconnecting thread: this connection (its generation) ended.
    lost: Sender<u64>,
}

impl Inner {
    /// Connects, says hello with `key` and watches: from then on calls use this connection.
    fn connect(self: &Arc<Self>, key: &str) -> Result<(), HelloError> {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let weak = Arc::downgrade(self);
        let client = Client::connect(&self.socket, key, move |note| {
            if let Some(inner) = weak.upgrade() {
                inner.note(generation, note);
            }
        })?;
        if let Err(e) = client.watch(WATCH) {
            client.close();
            return Err(HelloError::Unreachable(e.to_string()));
        }
        let host = client.welcome.host.clone();
        let client = Arc::new(client);
        *lock(&self.client) = Some(client.clone());
        // under the state's lock, as `note` sets Reconnecting: an end that came already isn't overwritten
        let mut state = lock(&self.state);
        if client.is_open() {
            *state = State::Connected { host };
        }
        Ok(())
    }

    /// From the connection's thread: its events go to the app; its end starts reconnecting.
    fn note(&self, generation: u64, note: Note) {
        match note {
            Note::Event { name, payload } => (self.tell)(Live::Event { name, payload }),
            // an attached terminal's output (the Chief's pane), its bytes in base64
            Note::Output { id, seq, data } => {
                use base64::Engine as _;
                if let Ok(data) = base64::engine::general_purpose::STANDARD.decode(data.as_bytes()) {
                    (self.tell)(Live::Output { id, seq, data });
                }
            }
            // GA-423: another place took an attached terminal (the window, another hersir-tui)
            Note::Taken { id, by } => (self.tell)(Live::Taken { id, by }),
            Note::Closed => {
                if generation != self.generation.load(Ordering::SeqCst) {
                    return;
                }
                *lock(&self.state) = State::Reconnecting;
                (self.tell)(Live::Lost);
                let _ = self.lost.send(generation);
            }
        }
    }

    /// One try at connecting again, with the key as the keychain has it now (Hersir may have made a new one).
    fn reconnect(self: &Arc<Self>) -> bool {
        let result = key::read(&self.data_dir).map_err(|e| e.to_string()).and_then(|key| match self.connect(&key) {
            Ok(()) => Ok(()),
            // not up yet: no news
            Err(HelloError::Unreachable(_)) => Err(String::new()),
            Err(e) => Err(sentence(e)),
        });
        match result {
            Ok(()) => {
                (self.tell)(Live::Back);
                true
            }
            Err(why) => {
                if !why.is_empty() {
                    *lock(&self.notice) = Some(why);
                    (self.tell)(Live::Lost);
                }
                false
            }
        }
    }
}

/// The reconnecting thread: each time the connection ends, it tries again, waiting longer each time (at most
/// `RETRY_MAX`), until it is back. It ends with the source.
fn keep_connected(inner: Weak<Inner>, lost: Receiver<u64>) {
    while let Ok(generation) = lost.recv() {
        match inner.upgrade() {
            Some(i) if i.generation.load(Ordering::SeqCst) != generation => continue,
            Some(_) => {}
            None => return,
        }
        let mut wait = RETRY_FIRST;
        loop {
            std::thread::sleep(wait);
            wait = (wait * 2).min(RETRY_MAX);
            let Some(i) = inner.upgrade() else { return };
            if i.reconnect() {
                break;
            }
        }
    }
}

/// The Hersir on this computer, as the views' `Source` (`open`).
pub struct HersirSource {
    inner: Arc<Inner>,
}

impl HersirSource {
    /// The connection now, for what the `Source` doesn't cover (the Chief's pane attaches to a terminal); None while
    /// reconnecting.
    pub fn client(&self) -> Option<Arc<Client>> {
        lock(&self.inner.client).clone().filter(|c| c.is_open())
    }

    /// The data folder it uses.
    pub fn data_dir(&self) -> &Path {
        &self.inner.data_dir
    }
}

impl Source for HersirSource {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        let Some(client) = self.client() else { return Err(SourceError(NOT_CONNECTED.into())) };
        client.call(cmd, args).map_err(|e| {
            if let CallError::Hersir { message, .. } = &e {
                *lock(&self.inner.notice) = Some(message.clone());
            }
            SourceError(e.to_string())
        })
    }

    fn start(&self, cmd: &str, args: Value) -> Pending {
        let Some(client) = self.client() else { return Pending::ready(Err(SourceError(NOT_CONNECTED.into()))) };
        let (tx, rx) = mpsc::channel();
        let name = cmd.to_string();
        let asking = std::thread::Builder::new().name("hersir-ask".into()).spawn(move || {
            let _ = tx.send(client.call(&name, args).map_err(|e| SourceError(e.to_string())));
        });
        match asking {
            Ok(_) => Pending::new(rx),
            Err(e) => Pending::ready(Err(SourceError(format!("hersir-tui can't start a thread: {e}")))),
        }
    }

    fn connection(&self) -> Connection {
        match &*lock(&self.inner.state) {
            State::Connected { host } if host.is_empty() => Connection { text: "Hersir".into(), problem: false },
            State::Connected { host } => Connection { text: format!("Hersir on {host}"), problem: false },
            State::Reconnecting => Connection { text: "Reconnecting…".into(), problem: true },
        }
    }

    fn take_notice(&self) -> Option<String> {
        lock(&self.inner.notice).take()
    }

    fn attach(&self, terminal_id: &str) -> Answer<()> {
        let Some(client) = self.client() else { return Err(SourceError(NOT_CONNECTED.into())) };
        client.attach(terminal_id).map_err(|e| SourceError(e.to_string()))
    }

    fn detach(&self, terminal_id: &str) -> Answer<()> {
        let Some(client) = self.client() else { return Ok(()) };
        client.detach(terminal_id).map_err(|e| SourceError(e.to_string()))
    }

    fn send(&self, cmd: &str, args: Value) {
        if let Some(client) = self.client() {
            let _ = client.send(cmd, args);
        }
    }
}
