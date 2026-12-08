//! The client of Hersir's client API (contract C1, `hersir-client/1`) on the socket Hersir's MCP server listens on: a
//! user-only unix socket on Linux and macOS, a named pipe on Windows (only one that the user's own Hersir serves).
//!
//! - `Client::connect` sends the hello (`{"token", "protocol", "app"}`) and reads Hersir's one-line answer: its welcome
//!   (`Welcome`), or why not (`HelloError`), including a hersir-tui older than the welcome's `min_client` and a Hersir
//!   from before the client API (it reads the hello as MCP's and answers without `ok`).
//! - Then JSON-RPC 2.0, one object per line both ways. `call`, `watch`, `attach` and `detach` block the calling thread
//!   until their answer (any number of threads at once, each answer found by its id); what Hersir sends by itself (its
//!   events, a terminal's output) and the connection's end go to the `notes` function given to `connect`, as a `Note`,
//!   from the connection's own thread. It must not call the client back there; it hands the note on.
//!
//! The I/O runs on one tokio thread for every connection (`runtime`): a named pipe needs overlapped I/O, since two
//! threads' blocking reads and writes on one pipe handle wait for each other.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self as std_mpsc, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::runtime::Runtime;
use tokio::sync::{Notify, mpsc};

/// The protocol, as the hello names it.
pub const PROTOCOL: &str = gizai_mcp::CLIENT_PROTOCOL;

/// This program's name and version, as the hello's `app` says it: "hersir-tui 0.22.2".
pub fn app() -> String {
    format!("hersir-tui {}", env!("CARGO_PKG_VERSION"))
}

/// How long Hersir may take to answer the hello.
pub const HELLO_WAIT: Duration = Duration::from_secs(10);

/// How long a call may take before hersir-tui stops waiting for its answer.
pub const CALL_WAIT: Duration = Duration::from_secs(30);

/// Hersir's welcome: `{"ok": true, "version", "host", "you_id", "min_client"}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Welcome {
    /// Hersir's version.
    pub version: String,
    /// This computer's name, as Hersir shows it.
    pub host: String,
    /// The user's person id.
    pub you_id: String,
    /// The oldest hersir-tui this Hersir serves.
    pub min_client: String,
}

/// Why there is no connection after the hello.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelloError {
    /// Nothing answers on the socket (Hersir isn't running, or is just starting or quitting), or the connection ended
    /// before Hersir answered: what the system said.
    Unreachable(String),
    /// Hersir refused the hello with its sentence (`{"ok": false, "error"}`): a key that isn't the terminal key, or one
    /// that was replaced.
    Refused(String),
    /// This hersir-tui is older than the oldest Hersir serves: Hersir's version.
    TooOld { hersir: String },
    /// A Hersir from before the client API: it read the hello as MCP's and refused it as one (an answer without `ok`).
    NoClientApi,
}

impl fmt::Display for HelloError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HelloError::Unreachable(why) => write!(f, "Hersir doesn't answer: {why}"),
            HelloError::Refused(sentence) => f.write_str(sentence),
            HelloError::TooOld { hersir } => {
                write!(f, "Update Hersir: hersir-tui {} is older than Hersir {hersir} serves.", env!("CARGO_PKG_VERSION"))
            }
            HelloError::NoClientApi => f.write_str("This Hersir has no terminal API yet: update Hersir."),
        }
    }
}

/// Why a call has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// Hersir's answer: its sentence, and its kind (`unknown`, `host_only`, `refused` or `failed`).
    Hersir { message: String, kind: String },
    /// The connection ended before the answer came.
    Lost,
    /// No answer within this long.
    NoAnswer(Duration),
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallError::Hersir { message, .. } => f.write_str(message),
            CallError::Lost => f.write_str("The connection to Hersir ended."),
            CallError::NoAnswer(d) => write!(f, "Hersir didn't answer within {} seconds.", d.as_secs()),
        }
    }
}

/// What Hersir sends by itself, and the connection's end.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// One of the events `watch` asked for, with the window's payload.
    Event { name: String, payload: Value },
    /// An attached terminal's output (`attach`): its id, the output's number (rising from 1) and the bytes in base64.
    Output { id: String, seq: u64, data: String },
    /// GA-423: another place took an attached terminal (`terminal-taken`): its id, and the place ("window",
    /// "hersir-tui"). No more of its output comes.
    Taken { id: String, by: String },
    /// The connection ended (Hersir quit, restarted or ended it, or `close`): every call waiting gets `CallError::Lost`.
    /// It comes once, last.
    Closed,
}

type Notes = Arc<dyn Fn(Note) + Send + Sync>;
type Reader = Box<dyn AsyncRead + Unpin + Send>;
type Writer = Box<dyn AsyncWrite + Unpin + Send>;
type Waiting = std_mpsc::Sender<Result<Value, CallError>>;

/// The one tokio thread every connection's I/O runs on.
fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("hersir-client")
            .enable_all()
            .build()
            .expect("hersir-tui can't start its connection's thread")
    })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the client and its connection's thread share.
struct Shared {
    /// The calls waiting for their answer, by id.
    waiting: Mutex<HashMap<u64, Waiting>>,
    open: AtomicBool,
    /// Ends the connection (`close`, or a write that failed).
    stop: Notify,
}

impl Shared {
    /// The connection ended: every call waiting gets `Lost` (its sender goes).
    fn ended(&self) {
        self.open.store(false, Ordering::SeqCst);
        lock(&self.waiting).clear();
    }
}

/// A connection to Hersir's client API, after its welcome.
pub struct Client {
    pub welcome: Welcome,
    /// Lines to write, in order.
    out: mpsc::UnboundedSender<String>,
    shared: Arc<Shared>,
    next: AtomicU64,
    /// How long a call waits for its answer.
    wait: Duration,
}

impl Client {
    /// Connects to the socket (`gizai_mcp::socket_path`), says hello with the terminal key, and reads Hersir's answer.
    /// `notes` gets Hersir's events and the connection's end (`Note`), from the connection's thread.
    pub fn connect(socket: &Path, key: &str, notes: impl Fn(Note) + Send + Sync + 'static) -> Result<Client, HelloError> {
        let hello = json!({"token": key, "protocol": PROTOCOL, "app": app()});
        runtime().block_on(connect(socket.to_path_buf(), hello, Arc::new(notes)))
    }

    /// The connection is open (no `Note::Closed` yet).
    pub fn is_open(&self) -> bool {
        self.shared.open.load(Ordering::SeqCst)
    }

    /// How long each call waits for its answer from now on (`CALL_WAIT` at first).
    pub fn set_wait(&mut self, wait: Duration) {
        self.wait = wait;
    }

    /// One of Hersir's commands by its name, with the arguments the window's `invoke` sends (camelCase): its answer as the
    /// window gets it. `open_file` and `screenshot_bytes` answer `{"path", "mime"}`.
    pub fn call(&self, cmd: &str, args: Value) -> Result<Value, CallError> {
        self.request("call", json!({"cmd": cmd, "args": args}))
    }

    /// Hersir's events to send from now on (`Note::Event`), in place of the ones asked before; none stops them.
    pub fn watch(&self, events: &[&str]) -> Result<(), CallError> {
        self.request("watch", json!({"events": events})).map(drop)
    }

    /// A terminal's output from now on (`Note::Output`), first what it kept. Its input, size and flow control are the
    /// calls `terminal_input`, `terminal_resize` and `terminal_ack`. GA-423: it takes the terminal from the place that
    /// had it (the window, another hersir-tui); when another place takes it from here, `Note::Taken` comes.
    pub fn attach(&self, terminal_id: &str) -> Result<(), CallError> {
        self.request("attach", json!({"id": terminal_id})).map(drop)
    }

    /// No more of a terminal's output; while this connection has it, Hersir frees it at once (GA-423).
    pub fn detach(&self, terminal_id: &str) -> Result<(), CallError> {
        self.request("detach", json!({"id": terminal_id})).map(drop)
    }

    /// One of Hersir's commands whose answer nobody waits for: a terminal's typed keys, its size, an acknowledgement
    /// (`terminal_input`, `terminal_resize`, `terminal_ack`). A JSON-RPC notification (no id, so Hersir sends no answer),
    /// written at once after the lines before it; Hersir runs these one after the other in the order they came. The
    /// calling thread never waits. Lost when the connection is.
    pub fn send(&self, cmd: &str, args: Value) -> Result<(), CallError> {
        if !self.is_open() {
            return Err(CallError::Lost);
        }
        let line = format!("{}\n", json!({"jsonrpc": "2.0", "method": "call", "params": {"cmd": cmd, "args": args}}));
        self.out.send(line).map_err(|_| CallError::Lost)
    }

    /// Ends the connection: `Note::Closed` follows.
    pub fn close(&self) {
        self.shared.stop.notify_one();
    }

    /// A JSON-RPC request, and its answer: its `result`, or its `error` (`CallError::Hersir`).
    pub fn request(&self, method: &str, params: Value) -> Result<Value, CallError> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = std_mpsc::channel();
        lock(&self.shared.waiting).insert(id, tx);
        // after the insert: `ended` sets this before it clears the waiting calls, so a call is either cleared or sees it
        if !self.is_open() {
            lock(&self.shared.waiting).remove(&id);
            return Err(CallError::Lost);
        }
        let line = format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        if self.out.send(line).is_err() {
            lock(&self.shared.waiting).remove(&id);
            return Err(CallError::Lost);
        }
        match rx.recv_timeout(self.wait) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                lock(&self.shared.waiting).remove(&id);
                Err(CallError::NoAnswer(self.wait))
            }
            Err(RecvTimeoutError::Disconnected) => Err(CallError::Lost),
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.close();
    }
}

/// Whether something answers on the socket now: it accepts a connection (no hello is sent; Hersir drops it).
pub fn answers(socket: &Path) -> bool {
    let socket = socket.to_path_buf();
    runtime().block_on(async move { matches!(tokio::time::timeout(Duration::from_secs(2), open(&socket)).await, Ok(Ok(_))) })
}

/// Whether version `a` is older than `b`: their first three numbers (`0.22.2`), as Hersir compares them.
pub fn older(a: &str, b: &str) -> bool {
    version(a) < version(b)
}

fn version(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(|c: char| !c.is_ascii_digit()).split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
}

/// Hersir's sentence for a hersir-tui it doesn't serve: "Update hersir-tui: Hersir 0.23.0 works with hersir-tui 0.23.0
/// and newer." Its version, when the sentence is that one.
fn too_old_in(sentence: &str) -> Option<String> {
    let rest = sentence.strip_prefix("Update hersir-tui:")?;
    let rest = rest.trim_start().strip_prefix("Hersir ")?;
    rest.split_whitespace().next().map(str::to_string)
}

/// What Hersir's answer to the hello means.
fn welcome_of(line: &str) -> Result<Welcome, HelloError> {
    let Ok(answer) = serde_json::from_str::<Value>(line.trim()) else {
        return Err(HelloError::Unreachable("its answer to the hello isn't JSON".into()));
    };
    match answer.get("ok").and_then(Value::as_bool) {
        Some(true) => {
            let welcome: Welcome = serde_json::from_value(answer).unwrap_or_default();
            if !welcome.min_client.is_empty() && older(env!("CARGO_PKG_VERSION"), &welcome.min_client) {
                return Err(HelloError::TooOld { hersir: welcome.version });
            }
            Ok(welcome)
        }
        Some(false) => {
            let sentence = answer.get("error").and_then(Value::as_str).unwrap_or("Hersir refused hersir-tui.").to_string();
            Err(match too_old_in(&sentence) {
                Some(hersir) => HelloError::TooOld { hersir },
                None => HelloError::Refused(sentence),
            })
        }
        // MCP's refusal, `{"error"}`: a Hersir before the client API
        None => Err(HelloError::NoClientApi),
    }
}

async fn connect(socket: PathBuf, hello: Value, notes: Notes) -> Result<Client, HelloError> {
    let unreachable = |e: io::Error| HelloError::Unreachable(e.to_string());
    let (reader, mut writer) = open(&socket).await.map_err(unreachable)?;
    writer.write_all(format!("{hello}\n").as_bytes()).await.map_err(unreachable)?;
    writer.flush().await.map_err(unreachable)?;
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    match tokio::time::timeout(HELLO_WAIT, reader.read_line(&mut line)).await {
        Err(_) => return Err(HelloError::Unreachable(format!("no answer to the hello within {} seconds", HELLO_WAIT.as_secs()))),
        Ok(Err(e)) => return Err(unreachable(e)),
        Ok(Ok(0)) => return Err(HelloError::Unreachable("it ended the connection without an answer".into())),
        Ok(Ok(_)) => {}
    }
    let welcome = welcome_of(&line)?;
    let shared = Arc::new(Shared { waiting: Mutex::new(HashMap::new()), open: AtomicBool::new(true), stop: Notify::new() });
    let (out, lines) = mpsc::unbounded_channel();
    tokio::spawn(write_lines(writer, lines, shared.clone()));
    tokio::spawn(read_lines(reader, shared.clone(), notes));
    Ok(Client { welcome, out, shared, next: AtomicU64::new(1), wait: CALL_WAIT })
}

/// Writes the client's lines in order, until the client goes or a write fails (which ends the connection).
async fn write_lines(mut writer: Writer, mut lines: mpsc::UnboundedReceiver<String>, shared: Arc<Shared>) {
    while let Some(line) = lines.recv().await {
        if writer.write_all(line.as_bytes()).await.is_err() || writer.flush().await.is_err() {
            shared.stop.notify_one();
            return;
        }
    }
    let _ = writer.shutdown().await;
}

/// Reads Hersir's lines until the connection ends: answers go to their call, the rest to `notes`; then `Note::Closed`.
async fn read_lines(mut reader: BufReader<Reader>, shared: Arc<Shared>, notes: Notes) {
    let mut line = String::new();
    loop {
        line.clear();
        tokio::select! {
            read = reader.read_line(&mut line) => match read {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            },
            _ = shared.stop.notified() => break,
        }
        let Ok(msg) = serde_json::from_str::<Value>(line.trim()) else { continue };
        match msg.get("method").and_then(Value::as_str) {
            None => answered(&shared, &msg),
            Some(method) => {
                if let Some(note) = note_of(method, msg.get("params").unwrap_or(&Value::Null)) {
                    notes(note);
                }
            }
        }
    }
    shared.ended();
    notes(Note::Closed);
}

/// An answer: to the call waiting for its id.
fn answered(shared: &Shared, msg: &Value) {
    let Some(id) = msg.get("id").and_then(Value::as_u64) else { return };
    let answer = match msg.get("error") {
        Some(e) => Err(CallError::Hersir {
            message: e.get("message").and_then(Value::as_str).unwrap_or("Hersir refused this.").to_string(),
            kind: e.pointer("/data/kind").and_then(Value::as_str).unwrap_or("failed").to_string(),
        }),
        None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
    };
    if let Some(call) = lock(&shared.waiting).remove(&id) {
        let _ = call.send(answer);
    }
}

/// A message Hersir sends by itself, as a note; None for one this client doesn't know.
fn note_of(method: &str, params: &Value) -> Option<Note> {
    let text = |k: &str| params.get(k).and_then(Value::as_str).map(str::to_string);
    match method {
        "event" => Some(Note::Event { name: text("name")?, payload: params.get("payload").cloned().unwrap_or(Value::Null) }),
        "terminal-output" => Some(Note::Output { id: text("id")?, seq: params.get("seq").and_then(Value::as_u64)?, data: text("data")? }),
        "terminal-taken" => Some(Note::Taken { id: text("id")?, by: text("by")? }),
        _ => None,
    }
}

/// The socket's two ends.
#[cfg(unix)]
async fn open(socket: &Path) -> io::Result<(Reader, Writer)> {
    let stream = tokio::net::UnixStream::connect(socket).await?;
    let (r, w) = stream.into_split();
    Ok((Box::new(r), Box::new(w)))
}

/// The named pipe's two ends, when the user's own Hersir serves it: another program could have made a pipe by this name
/// before Hersir started, and the key goes only to our own user (as hersir-mcp does).
#[cfg(windows)]
async fn open(socket: &Path) -> io::Result<(Reader, Writer)> {
    use std::os::windows::io::AsRawHandle;
    use std::time::Instant;
    use tokio::net::windows::named_pipe::ClientOptions;
    /// Every instance of the pipe is busy (Hersir is letting another connection in).
    const ERROR_PIPE_BUSY: i32 = 231;
    let deadline = Instant::now() + Duration::from_secs(5);
    let pipe = loop {
        match ClientOptions::new().open(socket) {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(50)).await
            }
            Err(e) => return Err(e),
        }
    };
    // SAFETY: the handle is open while `pipe` lives.
    let server = unsafe { gizai_mcp::pipe::server_user(pipe.as_raw_handle()) };
    let ours = match (server, gizai_mcp::pipe::User::current()) {
        (Ok(server), Ok(me)) => server == me,
        _ => false,
    };
    if !ours {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "another user's program holds Hersir's pipe"));
    }
    let (r, w) = tokio::io::split(pipe);
    Ok((Box::new(r), Box::new(w)))
}
