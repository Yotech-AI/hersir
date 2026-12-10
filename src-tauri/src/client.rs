//! GA-404: Hersir's client API (contract C1, `hersir-client/1`) on the socket its MCP server listens on (`mcp`), beside
//! MCP: a client on this computer, the terminal app (`hersir-tui`), uses the Hersir that runs here, its board, runs,
//! chats and terminals, as the window does. One database, live; the window and the terminal can be open at once.
//!
//! - **The hello**, the client's first line: `{"token": <the terminal key>, "protocol": "hersir-client/1", "app":
//!   "hersir-tui <version>"}`. A hello without `protocol` is MCP, as before (`mcp::serve_turn`). Hersir answers one line,
//!   `{"ok": true, "version", "host", "you_id", "min_client"}`, or `{"ok": false, "error": <its sentence>}` and closes: a
//!   key that isn't the terminal key (a chat turn's, Claude Desktop's, one replaced), another protocol, or a hersir-tui
//!   older than `MIN_CLIENT`.
//! - **Then JSON-RPC 2.0**, one JSON object per line both ways, any number of calls at once:
//!   - `call` `{cmd, args}`: one of Hersir's commands by its name, with the arguments the window's `invoke` sends
//!     (camelCase); answered as the window gets it, or with `{"code": 1, "message": <Hersir's sentence>, "data": {"kind"}}`,
//!     kind `unknown`, `host_only`, `refused` or `failed`. The terminal is a caller named "Terminal" with scope "full"
//!     (`dispatch::terminal_handler`): every command of Remote's `ALLOWED` and of `LOCAL`; its writes go in `remote_log`.
//!     Calls run side by side and are answered as each ends, by their id; `terminal_input`, `terminal_resize` and
//!     `terminal_ack` run one after the other, in the order they came. `open_file` and `screenshot_bytes` answer
//!     `{"path", "mime"}`: the file Hersir keeps here, nothing copied.
//!   - `watch` `{events}`: answers `{}`; then Hersir's events with the window's payloads, as `{"method": "event",
//!     "params": {"name", "payload"}}`, through Remote's queues (`events::watch_local`): `run-events` and `chat-events`
//!     at most once per run or chat every 250 ms, in order, and no change before the runs' and chats' events that came
//!     first. A new `watch` replaces the list; an empty one stops them. `terminals-changed` lists each terminal's
//!     `attachedTo`: "window", "hersir-tui" or null (GA-423).
//!   - `attach` `{id}`: answers `{}`; then the terminal's output as `{"method": "terminal-output", "params": {"id",
//!     "seq", "data": <base64>}}`, `seq` rising from 1, first what the terminal kept. Its input, size and flow control
//!     are calls (`terminal_input`, `terminal_resize`, `terminal_ack`).
//!   - **One place at a time** (GA-423), the place that attached last, as the window's terminals: attaching here takes
//!     the terminal from the window or another client (`attachedTo` "hersir-tui", this API's `APP`), and the window's
//!     attach, or another client's, takes it from here. The connection that had it then gets `{"jsonrpc": "2.0",
//!     "method": "terminal-taken", "params": {"id": <the terminal's id>, "by": "window" | "hersir-tui"}}` and no more
//!     `terminal-output` for it. A Chief's session `chief_terminal_open` starts is "hersir-tui" from the start, so the
//!     window doesn't take it before this `attach` comes (`Terminals::open_for`; null when none came within 10 s).
//!   - **Letting go:** `detach` `{id}` answers `{}`; while this connection still has the terminal it is freed at once
//!     (`attachedTo` null, `terminals-changed`), also when the terminal prints nothing; so is every terminal a
//!     connection still has when it ends. A `detach`, or an end, of a connection that no longer has the terminal
//!     changes nothing: the place that took it keeps it.
//! - The key is checked again before each message: once it is replaced (`terminal_client::new_key`, which also ends
//!   every connection at once, and the one that asked for it right after its answer), a message is refused (`refused`)
//!   and the connection ends. A client that stops reading doesn't keep its connection open: its end stops the write.
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Notify, Semaphore, mpsc, watch};

use crate::AppState;
use crate::remote::events;
use crate::terminal_client;

/// The protocol (C1), as the client's hello names it.
pub const PROTOCOL: &str = gizai_mcp::CLIENT_PROTOCOL;

/// The client app Hersir knows by name (the hello's `app`: "hersir-tui 0.23.0")…
pub const APP: &str = "hersir-tui";

/// …and the oldest of it this Hersir serves (the welcome's `min_client`): an older one is refused at its hello.
pub const MIN_CLIENT: &str = "0.22.2";

/// The code of a call's error (C1); its kind is in `data.kind`.
pub const CALL_ERROR: i64 = 1;

/// How many calls of one connection run at once; more wait for one to end.
const CALLS_AT_ONCE: usize = 16;

/// Messages waiting to go to one client: one that leaves this many unread is cut off.
const QUEUED_MAX: usize = 10_000;

/// How long what is still queued for a client may take to go out once its connection ends.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// A key's use is kept at most this often per connection (`terminal_client::used`).
const TOUCH_EVERY: Duration = Duration::from_secs(60);

// ---- the sentences ----

/// A hello whose key isn't the terminal key: none, another key (a chat turn's, Claude Desktop's), or one replaced.
pub const NOT_THE_KEY: &str = "That isn't this Hersir's terminal key, or it was replaced by a new one.";

/// A message after the key was replaced: it is refused, and the connection ends.
pub const REPLACED: &str = "The terminal key was replaced: connect again with the new one.";

/// A hello that names another protocol (a newer client's).
pub fn other_protocol() -> String {
    format!("Hersir {} speaks {PROTOCOL} only: update Hersir to use this client.", env!("CARGO_PKG_VERSION"))
}

/// A hello from a hersir-tui older than `MIN_CLIENT`.
pub fn too_old() -> String {
    format!("Update hersir-tui: Hersir {} works with hersir-tui {MIN_CLIENT} and newer.", env!("CARGO_PKG_VERSION"))
}

/// A command this Hersir doesn't know (a newer terminal app). Its kind is `unknown`.
pub const TERMINAL_UNKNOWN: &str = "Update Hersir to do this from the terminal.";

/// What Hersir runs for a terminal's call: its answer, or the refusal's sentence and kind.
pub type TerminalHandler = Arc<dyn Fn(&AppState, &str, &Value) -> Result<Value, (String, String)> + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- the connections ----

/// The client API's connections, and what runs their calls (`AppState::clients`).
#[derive(Default)]
pub struct Clients {
    /// What runs a call (`dispatch::terminal_handler`, set by the app before the engine starts; a test sets its own). None: every
    /// call is refused as unknown.
    handler: Mutex<Option<TerminalHandler>>,
    /// The next connection's number.
    next: AtomicU64,
    /// The open connections: what ends each one (`end_all`).
    open: Mutex<HashMap<u64, Arc<watch::Sender<bool>>>>,
    /// The connections whose own `terminal_client_new_key` runs now: `end_all` leaves them, so that they get its answer;
    /// each ends right after it (`Conn::call`).
    sparing: Mutex<HashSet<u64>>,
}

impl Clients {
    /// What runs the terminal's calls.
    pub fn set_handler(&self, handler: TerminalHandler) {
        *lock(&self.handler) = Some(handler);
    }

    fn handler(&self) -> Option<TerminalHandler> {
        lock(&self.handler).clone()
    }

    /// Ends every open connection now (the terminal key was replaced): each client reads its end, and connects again
    /// with the new key. A connection that asked for the new key itself ends once it has its answer.
    pub fn end_all(&self) {
        let sparing = lock(&self.sparing).clone();
        for (id, end) in lock(&self.open).iter() {
            if !sparing.contains(id) {
                let _ = end.send(true);
            }
        }
    }

    /// How many connections are open now.
    pub fn open(&self) -> usize {
        lock(&self.open).len()
    }
}

/// The client API's hello, when `line` is one: a JSON object with `protocol`. Any other line is MCP's (`mcp`).
pub(crate) fn hello_of(line: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    v.get("protocol").is_some().then_some(v)
}

/// The answer to a client's hello: its key and the welcome, or why it is refused.
fn welcome(st: &AppState, hello: &Value) -> Result<(String, Value), String> {
    if hello.get("protocol").and_then(Value::as_str) != Some(PROTOCOL) {
        return Err(other_protocol());
    }
    let Some(key) = hello.get("token").and_then(Value::as_str).filter(|k| !k.is_empty()) else { return Err(NOT_THE_KEY.into()) };
    if !terminal_client::is_key(st, key) {
        return Err(NOT_THE_KEY.into());
    }
    let app = hello.get("app").and_then(Value::as_str).unwrap_or_default().trim();
    if let Some(version) = app.strip_prefix(APP).and_then(|rest| rest.strip_prefix(' '))
        && crate::remote::version(version) < crate::remote::version(MIN_CLIENT)
    {
        return Err(too_old());
    }
    let welcome = json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "host": crate::cloud::computer_name(st),
        "you_id": st.you_id,
        "min_client": MIN_CLIENT,
    });
    Ok((key.to_string(), welcome))
}

/// One connection whose hello named a protocol (`hello_of`), after that line: the welcome or the refusal, then the
/// client's messages until either side ends it.
pub(crate) async fn serve<R, W>(st: AppState, reader: R, mut w: W, hello: Value)
where
    R: AsyncBufRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let key = match welcome(&st, &hello) {
        Ok((key, line)) => {
            if w.write_all(format!("{line}\n").as_bytes()).await.is_err() || w.flush().await.is_err() {
                return;
            }
            key
        }
        Err(why) => {
            let _ = w.write_all(format!("{}\n", json!({"ok": false, "error": why})).as_bytes()).await;
            let _ = w.flush().await;
            let _ = w.shutdown().await;
            return;
        }
    };
    connection(st, key, reader, w).await
}

/// A connection after its welcome.
struct Conn {
    st: AppState,
    id: u64,
    /// The terminal key it said hello with, checked again before each message.
    key: String,
    out: Out,
    end: Arc<watch::Sender<bool>>,
    /// Told when an event waits for it (`events::watch_local`).
    wake: Arc<Notify>,
    /// The terminals it attached to: each one's id → its last attach here (`detach`, a new attach, another place's or
    /// the connection's end turns it off).
    attached: Mutex<HashMap<String, Arc<Following>>>,
    calls: Arc<Semaphore>,
    /// `terminal_input`, `terminal_resize` and `terminal_ack`, in the order they came (`lane`).
    lane: mpsc::UnboundedSender<(Option<Value>, String, Value)>,
    /// When the key's use was kept last (`touch`).
    touched: Mutex<Option<Instant>>,
}

/// One attach of a connection to a terminal (`Conn::attach`), while the terminal's output comes here.
#[derive(Default)]
struct Following {
    /// Still this connection's: not detached, replaced by its own next attach, taken by another place, or ended. Held
    /// while one of its messages is queued, so `terminal-taken` is the last of them.
    on: Mutex<bool>,
    /// Hersir's number for this attach (`terminal::attach_to`), to let go of it (`terminal::detach`).
    attachment: AtomicU64,
    /// This connection attaches again: when that takes the terminal from this attach, the client hears nothing.
    replaced: AtomicBool,
}

impl Following {
    fn new() -> Following {
        Following { on: Mutex::new(true), ..Following::default() }
    }

    /// Turns it off; whether it was on.
    fn off(&self) -> bool {
        std::mem::replace(&mut *lock(&self.on), false)
    }
}

/// What goes to the client: one line per message, written in order by the connection's own task.
#[derive(Clone)]
struct Out {
    tx: mpsc::UnboundedSender<String>,
    queued: Arc<AtomicUsize>,
    end: Arc<watch::Sender<bool>>,
}

impl Out {
    /// Queues `msg` for the client; false once the connection has ended. A client that leaves `QUEUED_MAX` messages
    /// unread is cut off.
    fn send(&self, msg: &Value) -> bool {
        if *self.end.borrow() {
            return false;
        }
        if self.queued.fetch_add(1, Ordering::SeqCst) >= QUEUED_MAX {
            let _ = self.end.send(true);
            return false;
        }
        self.tx.send(format!("{msg}\n")).is_ok()
    }
}

async fn connection<R, W>(st: AppState, key: String, reader: R, mut w: W)
where
    R: AsyncBufRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let id = st.clients.next.fetch_add(1, Ordering::SeqCst);
    let (end_tx, mut end_rx) = watch::channel(false);
    let end = Arc::new(end_tx);
    lock(&st.clients.open).insert(id, end.clone());
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let out = Out { tx, queued: Arc::new(AtomicUsize::new(0)), end: end.clone() };
    let (lane_tx, lane_rx) = mpsc::unbounded_channel();
    let conn = Arc::new(Conn {
        st: st.clone(), id, key, out: out.clone(), end: end.clone(), wake: Arc::new(Notify::new()), attached: Mutex::default(),
        calls: Arc::new(Semaphore::new(CALLS_AT_ONCE)), lane: lane_tx, touched: Mutex::default(),
    });
    conn.touch();
    tokio::spawn(pump(conn.clone()));
    tokio::spawn(lane(conn.clone(), lane_rx));
    let mut lines = reader.lines();
    // the end came while a line was being written: it may be cut off, so nothing more goes out after it
    let mut cut = false;
    loop {
        if *end_rx.borrow_and_update() {
            break;
        }
        tokio::select! {
            biased;
            changed = end_rx.changed() => {
                if changed.is_err() {
                    break;
                }
            }
            line = rx.recv() => {
                let Some(line) = line else { break };
                out.queued.fetch_sub(1, Ordering::SeqCst);
                // a client that stops reading (a hersir-tui suspended with Ctrl+Z) doesn't hold its connection open:
                // its end (a new key, too much unread) stops the write
                let written = tokio::select! {
                    biased;
                    r = async { w.write_all(line.as_bytes()).await?; w.flush().await } => r.is_ok(),
                    _ = end_rx.changed() => {
                        cut = true;
                        false
                    }
                };
                if !written {
                    break;
                }
            }
            line = lines.next_line() => match line {
                Ok(Some(line)) => conn.message(&line),
                _ => break,
            },
        }
    }
    // it has ended: its tasks stop, it watches nothing, and the terminals it followed go on without it; those it still
    // has are freed at once (GA-423), those another place took stay with that place
    let _ = end.send(true);
    lock(&st.clients.open).remove(&id);
    events::unwatch_local(&st.remote, id);
    let attached: Vec<(String, Arc<Following>)> = lock(&conn.attached).drain().collect();
    for (tid, following) in attached {
        if following.off() {
            crate::terminal::detach(&st, &tid, following.attachment.load(Ordering::SeqCst));
        }
    }
    // what is still queued (a refusal's answer, the new key's status) goes out first, for a moment at most
    let last_words = async {
        while !cut && let Ok(line) = rx.try_recv() {
            if w.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
        let _ = w.flush().await;
        let _ = w.shutdown().await;
    };
    let _ = tokio::time::timeout(LAST_WORDS, last_words).await;
}

/// A call's answer: its value, or its error with the sentence and kind (C1).
fn answer_of(id: Value, r: Result<Value, (String, String)>) -> Value {
    match r {
        Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
        Err((message, kind)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": CALL_ERROR, "message": message, "data": {"kind": kind}}}),
    }
}

/// JSON-RPC's own error: a line that isn't JSON, a method this API doesn't have, its params missing.
fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The terminal's id in `attach`'s and `detach`'s params (`terminal_attach`'s args).
fn terminal_id(params: &Value) -> Option<String> {
    params.get("id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

impl Conn {
    /// Answers `id` (none for a notification: it gets no answer).
    fn answer(&self, id: Option<Value>, r: Result<Value, (String, String)>) {
        if let Some(id) = id {
            self.out.send(&answer_of(id, r));
        }
    }

    fn refuse(&self, id: Option<Value>, code: i64, message: &str) {
        if let Some(id) = id {
            self.out.send(&rpc_error(id, code, message));
        }
    }

    /// The key was used now: kept, at most once a minute per connection (`terminal_client::used`).
    fn touch(&self) {
        {
            let mut touched = lock(&self.touched);
            if touched.is_some_and(|t| t.elapsed() < TOUCH_EVERY) {
                return;
            }
            *touched = Some(Instant::now());
        }
        let (st, key) = (self.st.clone(), self.key.clone());
        tokio::task::spawn_blocking(move || terminal_client::used(&st, &key));
    }

    /// One message from the client.
    fn message(self: &Arc<Self>, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            self.out.send(&rpc_error(Value::Null, -32700, "parse error"));
            return;
        };
        let id = msg.get("id").cloned();
        // the key, again before each message: once it is replaced, the message is refused and the connection ends
        if !terminal_client::is_key(&self.st, &self.key) {
            self.answer(id, Err((REPLACED.into(), "refused".into())));
            let _ = self.end.send(true);
            return;
        }
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match msg.get("method").and_then(Value::as_str) {
            Some("call") => self.call(id, &params),
            Some("watch") => {
                let events: Vec<String> = params.get("events").and_then(Value::as_array)
                    .map(|list| list.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
                events::watch_local(&self.st.remote, self.id, &events, self.wake.clone());
                self.answer(id, Ok(json!({})));
            }
            Some("attach") => match terminal_id(&params) {
                Some(tid) => self.answer(id, self.attach(&tid).map(|_| json!({}))),
                None => self.refuse(id, -32602, "attach needs params.id, a terminal's id"),
            },
            Some("detach") => match terminal_id(&params) {
                Some(tid) => {
                    self.detach(&tid);
                    self.answer(id, Ok(json!({})));
                }
                None => self.refuse(id, -32602, "detach needs params.id, a terminal's id"),
            },
            Some(other) => self.refuse(id, -32601, &format!("method not found: {other}")),
            None => self.refuse(id, -32600, "invalid request"),
        }
    }

    /// `call`: the command through `dispatch::terminal_handler`, side by side with the others; the terminal's input,
    /// size and acknowledgements in the order they came (`lane`), and its output by the connection itself (`attach`).
    fn call(self: &Arc<Self>, id: Option<Value>, params: &Value) {
        let Some(cmd) = params.get("cmd").and_then(Value::as_str).map(String::from) else {
            return self.refuse(id, -32602, "call needs params.cmd, a command's name");
        };
        let args = match params.get("args") {
            Some(a) if !a.is_null() => a.clone(),
            _ => json!({}),
        };
        self.touch();
        match cmd.as_str() {
            // the window's way to a terminal's output, here as `attach`: it answers what the window's does (null)
            "terminal_attach" => match terminal_id(&args) {
                Some(tid) => self.answer(id, self.attach(&tid).map(|_| Value::Null)),
                None => self.answer(id, Err(("command terminal_attach missing required key id".into(), "failed".into()))),
            },
            "terminal_input" | "terminal_resize" | "terminal_ack" => {
                let _ = self.lane.send((id, cmd, args));
            }
            // the key this connection said hello with is replaced: it gets the answer, then ends as the others did
            "terminal_client_new_key" => {
                let conn = self.clone();
                tokio::spawn(async move {
                    let Ok(_one) = conn.calls.clone().acquire_owned().await else { return };
                    lock(&conn.st.clients.sparing).insert(conn.id);
                    let r = conn.run(cmd, args).await;
                    lock(&conn.st.clients.sparing).remove(&conn.id);
                    let replaced = r.is_ok();
                    conn.answer(id, r);
                    if replaced {
                        let _ = conn.end.send(true);
                    }
                });
            }
            _ => {
                let conn = self.clone();
                tokio::spawn(async move {
                    let Ok(_one) = conn.calls.clone().acquire_owned().await else { return };
                    let r = conn.run(cmd, args).await;
                    conn.answer(id, r);
                });
            }
        }
    }

    /// Runs `cmd` as the terminal (`dispatch::terminal_handler`) on a thread that may wait.
    async fn run(&self, cmd: String, args: Value) -> Result<Value, (String, String)> {
        let Some(handler) = self.st.clients.handler() else {
            return Err((TERMINAL_UNKNOWN.into(), "unknown".into()));
        };
        let st = self.st.clone();
        tokio::task::spawn_blocking(move || handler(&st, &cmd, &args)).await.unwrap_or_else(|e| Err((e.to_string(), "failed".into())))
    }

    /// `attach`: the terminal `tid`'s output to this client from now on, first what it kept, as `terminal-output` with
    /// `seq` rising from 1. It takes the terminal from the place that had it (the window, another client, or this
    /// client's own attach before), as "hersir-tui" (GA-423); when another place takes it from here, the client gets
    /// `terminal-taken` and nothing more of it.
    fn attach(&self, tid: &str) -> Result<(), (String, String)> {
        let following = Arc::new(Following::new());
        let (out, id, mine) = (self.out.clone(), tid.to_string(), following.clone());
        let mut seq: u64 = 0;
        let listener: gizai_agents::terminal::Output = Box::new(move |bytes| {
            let on = lock(&mine.on);
            // detached, replaced, taken, or the connection ended: the terminal stops sending here
            if !*on {
                return false;
            }
            seq += 1;
            let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
            out.send(&json!({"jsonrpc": "2.0", "method": "terminal-output", "params": {"id": id, "seq": seq, "data": data}}))
        });
        let (out, id, mine) = (self.out.clone(), tid.to_string(), following.clone());
        let taken: gizai_agents::terminal::Taken = Box::new(move |by| {
            let mut on = lock(&mine.on);
            // it let go of it here already, or this connection attached again: nothing to say
            if !std::mem::replace(&mut *on, false) || mine.replaced.load(Ordering::SeqCst) {
                return;
            }
            out.send(&json!({"jsonrpc": "2.0", "method": "terminal-taken", "params": {"id": id, "by": by.name()}}));
        });
        // this connection's attach before keeps the terminal until this one takes it (so it is never free meanwhile, for
        // the window to take back), and then says nothing: the client still has it
        let before = lock(&self.attached).get(tid).cloned();
        if let Some(before) = &before {
            before.replaced.store(true, Ordering::SeqCst);
        }
        match crate::terminal::attach_to(&self.st, tid, gizai_agents::terminal::Place::HersirTui, listener, taken) {
            Ok(attachment) => {
                following.attachment.store(attachment, Ordering::SeqCst);
                lock(&self.attached).insert(tid.to_string(), following);
                if let Some(before) = before {
                    before.off();
                }
                Ok(())
            }
            Err(e) => {
                if let Some(before) = before {
                    before.replaced.store(false, Ordering::SeqCst);
                }
                Err((e, "failed".into()))
            }
        }
    }

    /// `detach`: no more of the terminal `tid`'s output here. The terminal goes on; while this connection still has it,
    /// it is freed at once (`attachedTo` null, GA-423). One another place took since stays with that place.
    fn detach(&self, tid: &str) {
        let Some(following) = lock(&self.attached).remove(tid) else { return };
        if following.off() {
            crate::terminal::detach(&self.st, tid, following.attachment.load(Ordering::SeqCst));
        }
    }
}

/// The events the connection watches, as they become due (`events::take_local`): at once, or when a batch is due.
async fn pump(conn: Arc<Conn>) {
    let mut end = conn.end.subscribe();
    let mut next: Option<Instant> = None;
    loop {
        if *end.borrow_and_update() {
            return;
        }
        let batch = async {
            match next {
                Some(at) => tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            _ = end.changed() => return,
            _ = conn.wake.notified() => {}
            _ = batch => {}
        }
        let (due, later) = events::take_local(&conn.st.remote, conn.id);
        for (name, payload) in due {
            if !conn.out.send(&json!({"jsonrpc": "2.0", "method": "event", "params": {"name": name, "payload": payload}})) {
                return;
            }
        }
        next = later;
    }
}

/// `terminal_input`, `terminal_resize` and `terminal_ack`, one after the other in the order they came, as the window's
/// run on its main thread (GA-191): typed keys, sizes and acknowledgements reach the terminal in that order.
async fn lane(conn: Arc<Conn>, mut jobs: mpsc::UnboundedReceiver<(Option<Value>, String, Value)>) {
    let mut end = conn.end.subscribe();
    loop {
        if *end.borrow_and_update() {
            return;
        }
        let job = tokio::select! {
            job = jobs.recv() => job,
            _ = end.changed() => None,
        };
        let Some((id, cmd, args)) = job else { return };
        let r = conn.run(cmd, args).await;
        conn.answer(id, r);
    }
}
