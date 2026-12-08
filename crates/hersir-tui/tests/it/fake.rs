//! A fake Hersir for the tests: it speaks Hersir's client API (contract C1, `hersir-client/1`) on the socket of a data
//! folder of its own (a named pipe on Windows), so no test needs a running Hersir and none reaches yours.
//!
//! - The hello: its welcome (`Hello::Welcome`, with the terminal key `KEY` only), Hersir's refusal (`Hello::Refuse`),
//!   MCP's refusal as a Hersir before the client API answers (`Hello::Mcp`).
//! - `call`: the demo data's answers (at `support::NOW`), or one set by the test (`answer`, also per value of one argument as
//!   the demo has them: `{"$by": …, "$answers": {…}}`), or Hersir's refusal with its sentence and kind (`refuse`); a command
//!   may answer late (`delay`). Every call is kept (`calls`).
//! - `watch`: the events each connection asked for; `emit` sends an event to those that watch it, as Hersir does.
//! - `attach` and `detach`: `{}`, and after `attach` one `terminal-output`. `take` sends `terminal-taken`, as Hersir does
//!   when another place takes an attached terminal (GA-423).
//! - `drop_all` ends every connection (Hersir restarted); `quit` also stops listening (Hersir quit); `listen` again.
//!
//! The terminal key is in a file that stands in for the keychain (HERSIR_FAKE_KEYCHAIN, which a debug hersir-tui reads):
//! `keychain`, for this test program and the programs it runs.
use crate::support::NOW;
use hersir_tui::demo::DemoSource;
use hersir_tui::source::Source;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::runtime::Runtime;
use tokio::sync::{Notify, mpsc};

/// The terminal key the fake takes.
pub const KEY: &str = "fake-terminal-key";
/// The computer's name in its welcome.
pub const HOST: &str = "fake-pc";
/// You, in its welcome and `you_id`: the demo's.
pub const YOU: &str = "01a1b19a-2be2-73f2-bbd9-10196197322c";
/// Its version.
pub const VERSION: &str = "0.22.2";

/// Every event of contract C1.
pub const ALL_EVENTS: &[&str] = &[
    "rows-changed",
    "runs-changed",
    "run-events",
    "chat-changed",
    "chat-events",
    "backups-changed",
    "restore-changed",
    "update-changed",
    "terminals-changed",
];

/// How the fake answers a hello.
#[derive(Debug, Clone)]
pub enum Hello {
    /// `{"ok": true, …}` with this version and `min_client`, for the key `KEY`; another key gets Hersir's refusal.
    Welcome { version: String, min_client: String },
    /// `{"ok": false, "error": <sentence>}`, and it closes.
    Refuse(String),
    /// A Hersir before the client API reads the hello as MCP's and refuses it as one: `{"error"}`, no `ok`.
    Mcp,
    /// It ends the connection without an answer, as a Hersir that is quitting.
    Close,
}

impl Hello {
    pub fn welcome() -> Hello {
        Hello::Welcome { version: VERSION.into(), min_client: VERSION.into() }
    }
}

/// Hersir's sentence for a key that isn't the terminal key.
pub const NOT_THE_KEY: &str = "That isn't Hersir's terminal key: it may have made a new one.";

type Reader = Box<dyn AsyncRead + Unpin + Send>;
type Writer = Box<dyn AsyncWrite + Unpin + Send>;

struct Conn {
    id: u64,
    events: Vec<String>,
    out: mpsc::UnboundedSender<String>,
    close: Arc<Notify>,
}

#[derive(Default)]
struct Sets {
    answers: HashMap<String, Value>,
    refusals: HashMap<String, (String, String)>,
    delays: HashMap<String, Duration>,
    /// A run's whole log, by run id: `run_events` answers from it as Hersir does.
    run_logs: HashMap<String, Vec<Value>>,
}

struct State {
    hello: Mutex<Hello>,
    /// The terminal key it takes now (`KEY`; `set_key`, as Make a new key replaces it).
    key: Mutex<String>,
    hellos: Mutex<Vec<(Instant, Value)>>,
    requests: Mutex<Vec<Value>>,
    calls: Mutex<Vec<(String, Value)>>,
    watches: Mutex<Vec<Vec<String>>>,
    sets: Mutex<Sets>,
    conns: Mutex<Vec<Conn>>,
    next: AtomicU64,
    demo: DemoSource,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A fresh folder in the temp folder, removed when the test ends (`Folder`'s drop).
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(what: &str) -> Folder {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("htui-{what}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct FakeHersir {
    /// Its data folder.
    pub dir: PathBuf,
    state: Arc<State>,
    rt: Runtime,
    /// Stops the listening.
    stop: Option<Arc<Notify>>,
    _folder: Option<Folder>,
}

impl FakeHersir {
    /// A fake Hersir with a data folder of its own, listening, its key in this test program's keychain file.
    pub fn start() -> FakeHersir {
        let folder = Folder::new("data");
        let dir = folder.0.clone();
        keychain(&dir, Some(KEY));
        let mut fake = FakeHersir::at(&dir);
        fake._folder = Some(folder);
        fake.listen();
        fake
    }

    /// A fake Hersir on the data folder `dir` (which must exist before `listen`), not listening yet.
    pub fn at(dir: &Path) -> FakeHersir {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        // every answer the demo's, its chats too (GA-410 gave the demo chats and calls that wait for your Approve)
        let sets = Sets::default();
        let state = Arc::new(State {
            hello: Mutex::new(Hello::welcome()),
            key: Mutex::new(KEY.to_string()),
            hellos: Mutex::new(Vec::new()),
            requests: Mutex::new(Vec::new()),
            calls: Mutex::new(Vec::new()),
            watches: Mutex::new(Vec::new()),
            sets: Mutex::new(sets),
            conns: Mutex::new(Vec::new()),
            next: AtomicU64::new(1),
            demo: DemoSource::at(NOW),
        });
        FakeHersir { dir: dir.to_path_buf(), state, rt, stop: None, _folder: None }
    }

    /// Where it listens: the socket (or pipe) hersir-tui looks for.
    pub fn socket(&self) -> PathBuf {
        gizai_mcp::socket_path(&self.dir)
    }

    /// Listens on its socket (again).
    pub fn listen(&mut self) {
        assert!(self.stop.is_none(), "it listens already");
        let stop = Arc::new(Notify::new());
        let _rt = self.rt.enter();
        let accept = listener(&self.socket(), self.state.clone(), stop.clone());
        self.rt.spawn(accept);
        self.stop = Some(stop);
    }

    /// Hersir quits: no more listening, every connection ended.
    pub fn quit(&mut self) {
        let stop = self.stop.take();
        if let Some(stop) = &stop {
            stop.notify_one();
        }
        self.drop_all();
        if stop.is_some() {
            let gone = wait_until(Duration::from_secs(5), || !hersir_tui::client::answers(&self.socket()));
            assert!(gone, "the fake Hersir still answers after quitting");
        }
    }

    /// Ends every connection, as a restart of Hersir does.
    pub fn drop_all(&self) {
        for c in lock(&self.state.conns).iter() {
            c.close.notify_one();
        }
        assert!(wait_until(Duration::from_secs(5), || self.connections() == 0), "connections still open");
    }

    /// The terminal key it takes from now on, as Hersir's Make a new key does: the old one is refused.
    pub fn set_key(&self, key: &str) {
        *lock(&self.state.key) = key.to_string();
    }

    pub fn set_hello(&self, hello: Hello) {
        *lock(&self.state.hello) = hello;
    }

    /// `cmd` answers `answer` from now on.
    pub fn answer(&self, cmd: &str, answer: Value) {
        lock(&self.state.sets).answers.insert(cmd.into(), answer);
    }

    /// The run's whole log (`{seq, event}`, oldest first) from now on: `run_events` answers the events after its
    /// `afterSeq`, at most the last 500, as Hersir does (`runs::events_after`).
    pub fn run_log(&self, run_id: &str, events: Vec<Value>) {
        lock(&self.state.sets).run_logs.insert(run_id.into(), events);
    }

    /// `cmd` is refused with Hersir's sentence and kind from now on.
    pub fn refuse(&self, cmd: &str, sentence: &str, kind: &str) {
        lock(&self.state.sets).refusals.insert(cmd.into(), (sentence.into(), kind.into()));
    }

    /// `cmd` answers after `delay`.
    pub fn delay(&self, cmd: &str, delay: Duration) {
        lock(&self.state.sets).delays.insert(cmd.into(), delay);
    }

    /// The hellos it read, in order.
    pub fn hellos(&self) -> Vec<Value> {
        lock(&self.state.hellos).iter().map(|(_, h)| h.clone()).collect()
    }

    /// When it read each hello.
    pub fn hello_times(&self) -> Vec<Instant> {
        lock(&self.state.hellos).iter().map(|(t, _)| *t).collect()
    }

    /// Every JSON-RPC request it read after a welcome, as it came.
    pub fn requests(&self) -> Vec<Value> {
        lock(&self.state.requests).clone()
    }

    /// The commands called (`call`), in order, with their arguments.
    pub fn calls(&self) -> Vec<(String, Value)> {
        lock(&self.state.calls).clone()
    }

    /// The commands called, by name, from the `from`th call on.
    pub fn called_since(&self, from: usize) -> Vec<String> {
        lock(&self.state.calls).iter().skip(from).map(|(c, _)| c.clone()).collect()
    }

    /// Every `watch`'s events, in order.
    pub fn watches(&self) -> Vec<Vec<String>> {
        lock(&self.state.watches).clone()
    }

    /// The connections open after their welcome.
    pub fn connections(&self) -> usize {
        lock(&self.state.conns).len()
    }

    /// Sends the event to each connection that watches it, as Hersir does; how many got it.
    pub fn emit(&self, name: &str, payload: Value) -> usize {
        let line = format!("{}\n", json!({"jsonrpc": "2.0", "method": "event", "params": {"name": name, "payload": payload}}));
        let conns = lock(&self.state.conns);
        conns.iter().filter(|c| c.events.iter().any(|e| e == name)).filter(|c| c.out.send(line.clone()).is_ok()).count()
    }

    /// Another place took the terminal `id` (GA-423): `terminal-taken`, word for word as Hersir sends it, to every
    /// connection (the test's is the one that had it).
    pub fn take(&self, id: &str, by: &str) {
        self.send_raw(&json!({"jsonrpc": "2.0", "method": "terminal-taken", "params": {"id": id, "by": by}}).to_string());
    }

    /// Sends a line as is to every connection.
    pub fn send_raw(&self, line: &str) {
        for c in lock(&self.state.conns).iter() {
            let _ = c.out.send(format!("{line}\n"));
        }
    }

    /// The demo's list_tasks with the card `identifier` moved to the column `state_id` (of `category`).
    pub fn tasks_with_moved(identifier: &str, state_id: &str, category: &str) -> Value {
        let mut tasks = DemoSource::at(NOW).call("list_tasks", json!({})).unwrap();
        let task = tasks.as_array_mut().unwrap().iter_mut().find(|t| t["identifier"] == identifier).expect("a demo card");
        task["stateId"] = json!(state_id);
        task["stateCategory"] = json!(category);
        tasks
    }
}

impl Drop for FakeHersir {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.notify_one();
        }
        for c in lock(&self.state.conns).iter() {
            c.close.notify_one();
        }
    }
}

/// Whether `done` holds within `within`, asked every 10 ms.
pub fn wait_until(within: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + within;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Binds the socket now (in the runtime's context), and accepts until `stop`.
#[cfg(unix)]
fn listener(socket: &Path, state: Arc<State>, stop: Arc<Notify>) -> impl std::future::Future<Output = ()> + Send + 'static {
    let _ = std::fs::remove_file(socket);
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    let listener = tokio::net::UnixListener::bind(socket).unwrap_or_else(|e| panic!("the fake Hersir can't listen on {}: {e}", socket.display()));
    let socket = socket.to_path_buf();
    async move {
        loop {
            tokio::select! {
                accepted = listener.accept() => if let Ok((stream, _)) = accepted {
                    let (r, w) = stream.into_split();
                    tokio::spawn(serve(Box::new(r), Box::new(w), state.clone()));
                },
                _ = stop.notified() => break,
            }
        }
        drop(listener);
        let _ = std::fs::remove_file(&socket);
    }
}

/// Windows: the named pipe, one instance per connection, as Hersir serves it.
#[cfg(windows)]
fn listener(socket: &Path, state: Arc<State>, stop: Arc<Notify>) -> impl std::future::Future<Output = ()> + Send + 'static {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = socket.as_os_str().to_os_string();
    let first = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)
        .unwrap_or_else(|e| panic!("the fake Hersir can't listen on {}: {e}", socket.display()));
    async move {
        let mut server = first;
        loop {
            tokio::select! {
                connected = server.connect() => {
                    if connected.is_err() {
                        break;
                    }
                    let Ok(next) = ServerOptions::new().create(&name) else { break };
                    let pipe = std::mem::replace(&mut server, next);
                    let (r, w) = tokio::io::split(pipe);
                    tokio::spawn(serve(Box::new(r), Box::new(w), state.clone()));
                },
                _ = stop.notified() => break,
            }
        }
    }
}

/// One connection: the hello and its answer, then JSON-RPC until either side ends it.
async fn serve(r: Reader, mut w: Writer, state: Arc<State>) {
    let mut r = BufReader::new(r);
    let mut line = String::new();
    if r.read_line(&mut line).await.unwrap_or(0) == 0 {
        // `client::answers` only knocks
        return;
    }
    let Ok(hello) = serde_json::from_str::<Value>(line.trim()) else { return };
    lock(&state.hellos).push((Instant::now(), hello.clone()));
    let mode = lock(&state.hello).clone();
    let (answer, welcome) = match mode {
        Hello::Close => {
            let _ = w.shutdown().await;
            return;
        }
        Hello::Mcp => (json!({"error": "That isn't Hersir's key."}), false),
        Hello::Refuse(sentence) => (json!({"ok": false, "error": sentence}), false),
        Hello::Welcome { .. } if hello["protocol"] != "hersir-client/1" => (json!({"ok": false, "error": "Hersir doesn't speak that."}), false),
        Hello::Welcome { .. } if hello["token"] != json!(*lock(&state.key)) =>(json!({"ok": false, "error": NOT_THE_KEY}), false),
        Hello::Welcome { version, min_client } => {
            (json!({"ok": true, "version": version, "host": HOST, "you_id": YOU, "min_client": min_client}), true)
        }
    };
    if w.write_all(format!("{answer}\n").as_bytes()).await.is_err() || w.flush().await.is_err() || !welcome {
        let _ = w.shutdown().await;
        return;
    }
    let id = state.next.fetch_add(1, Ordering::SeqCst);
    let (out, mut lines) = mpsc::unbounded_channel::<String>();
    let close = Arc::new(Notify::new());
    lock(&state.conns).push(Conn { id, events: Vec::new(), out: out.clone(), close: close.clone() });
    let writer = tokio::spawn(async move {
        while let Some(l) = lines.recv().await {
            if w.write_all(l.as_bytes()).await.is_err() || w.flush().await.is_err() {
                break;
            }
        }
        let _ = w.shutdown().await;
    });
    loop {
        line.clear();
        tokio::select! {
            read = r.read_line(&mut line) => match read {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            },
            _ = close.notified() => break,
        }
        let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else { continue };
        handle(&state, id, &msg, &out);
    }
    lock(&state.conns).retain(|c| c.id != id);
    drop(out);
    writer.abort();
    let _ = writer.await;
}

fn reply(id: &Value, answer: Result<Value, (String, String)>) -> String {
    let msg = match answer {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((message, kind)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": 1, "message": message, "data": {"kind": kind}}}),
    };
    format!("{msg}\n")
}

/// One JSON-RPC request.
fn handle(state: &Arc<State>, conn: u64, msg: &Value, out: &mpsc::UnboundedSender<String>) {
    lock(&state.requests).push(msg.clone());
    let id = &msg["id"];
    let params = &msg["params"];
    match msg["method"].as_str().unwrap_or_default() {
        "call" => {
            let cmd = params["cmd"].as_str().unwrap_or_default().to_string();
            let args = params["args"].clone();
            lock(&state.calls).push((cmd.clone(), args.clone()));
            let (answer, delay) = {
                let sets = lock(&state.sets);
                let answer = if let Some(refusal) = sets.refusals.get(&cmd) {
                    Err(refusal.clone())
                } else if let Some(answer) = sets.answers.get(&cmd) {
                    // an answer per value of one argument, in the demo's format: {"$by": "threadId", "$answers": {…}}
                    match answer.get("$by").and_then(Value::as_str) {
                        Some(by) => {
                            let key = args.get(by).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
                            Ok(answer["$answers"].get(&key).cloned().unwrap_or(Value::Array(Vec::new())))
                        }
                        None => Ok(answer.clone()),
                    }
                } else if cmd == "run_events"
                    && let Some(log) = sets.run_logs.get(args["runId"].as_str().unwrap_or_default())
                {
                    Ok(Value::Array(crate::runs::events_after(log, args["afterSeq"].as_u64())))
                } else {
                    state.demo.call(&cmd, args).map_err(|e| (e.0, "unknown".to_string()))
                };
                (answer, sets.delays.get(&cmd).copied())
            };
            let line = reply(id, answer);
            match delay {
                Some(d) => {
                    let out = out.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(d).await;
                        let _ = out.send(line);
                    });
                }
                None => {
                    let _ = out.send(line);
                }
            }
        }
        "watch" => {
            let events: Vec<String> =
                params["events"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
            lock(&state.watches).push(events.clone());
            if let Some(c) = lock(&state.conns).iter_mut().find(|c| c.id == conn) {
                c.events = events;
            }
            let _ = out.send(reply(id, Ok(json!({}))));
        }
        "attach" => {
            let terminal = params["id"].clone();
            let _ = out.send(reply(id, Ok(json!({}))));
            let output = json!({"jsonrpc": "2.0", "method": "terminal-output", "params": {"id": terminal, "seq": 1, "data": "aGVsbG8="}});
            let _ = out.send(format!("{output}\n"));
        }
        "detach" => {
            let _ = out.send(reply(id, Ok(json!({}))));
        }
        _ => {
            let _ = out.send(reply(id, Err(("Hersir doesn't know that.".into(), "unknown".into()))));
        }
    }
}

/// This test program's keychain file (HERSIR_FAKE_KEYCHAIN, set once, before the first `hersir::open`): the terminal
/// key for the data folder `dir`, or none. Written whole each time, as a new file put in place.
pub fn keychain(dir: &Path, key: Option<&str>) -> PathBuf {
    static FILE: OnceLock<(PathBuf, Mutex<Map<String, Value>>)> = OnceLock::new();
    let (file, keys) = FILE.get_or_init(|| {
        let file = std::env::temp_dir().join(format!("htui-keychain-{}.json", std::process::id()));
        // SAFETY: set once, before any test reads it (each reads it after this returns), to the same value for all.
        unsafe { std::env::set_var("HERSIR_FAKE_KEYCHAIN", &file) };
        (file, Mutex::new(Map::new()))
    });
    let mut keys = lock(keys);
    let account = gizai_mcp::paths::terminal_key_account(dir);
    match key {
        Some(k) => keys.insert(account, json!(k)),
        None => keys.remove(&account),
    };
    write_keys(file, &keys);
    file.clone()
}

fn write_keys(file: &Path, keys: &Map<String, Value>) {
    static N: AtomicU64 = AtomicU64::new(0);
    let tmp = file.with_extension(format!("{}.tmp", N.fetch_add(1, Ordering::SeqCst)));
    std::fs::write(&tmp, serde_json::to_string(keys).unwrap()).unwrap();
    std::fs::rename(&tmp, file).unwrap();
}

