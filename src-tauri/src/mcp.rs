//! Gizai's MCP server for chat turns, on a user-only local socket: a unix socket on Linux and macOS, a named pipe on
//! Windows. Claude Code starts the `hersir-mcp` shim, which connects here and sends the turn's token as its first line;
//! with a valid token the connection gets the Gizai tools, acting as the token's agent. No TCP port, no web server.
//!
//! The unix socket is 0600, in a folder of the user's (0700 when Gizai makes it), and serves only processes of the same
//! user. The named pipe is kept to the user just as much: Gizai makes its first instance, so if another program already
//! holds the name Gizai refuses to start the tools rather than share it; its DACL allows the user running Gizai (their
//! SID) and no one else, with nothing inherited; remote clients are refused; and each client's process must run as that
//! same user.
//!
//! GA-266: the user's other programs are the user's agents too, and any of them could read a turn's token (the
//! shim's environment, the turn's MCP config). So a token whose scope names a run (a chat answer, a board check, the
//! Chief's look at a question) works only for a process in that run's own tree (`Turns`): its Claude Code and what that
//! starts, the shim among them. See `gizai_agents::os::Tree::contains` for what each system lets Gizai check.
//!
//! GA-404: the same socket serves Hersir's client API (`client`, contract C1) beside MCP: a hello line that names a
//! `protocol` (a client app's, with that app's own key) goes there; one without is MCP's, exactly as before. Nothing of
//! MCP reaches what the client API serves: a turn's token, or Claude Desktop's, is refused there.
use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use gizai_agents::os::Tree;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
#[cfg(windows)]
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
#[cfg(unix)]
use tokio::net::{UnixListener, UnixStream};

use crate::AppState;
use crate::tools::GizaiTools;

// Where the socket is (the named pipe on Windows), per data folder: in gizai-mcp since GA-404, so `hersir-tui` finds it
// the same way.
#[cfg(unix)]
pub use gizai_mcp::socket_path_in;
pub use gizai_mcp::socket_path;

/// The `hersir-mcp` shim (`hersir-mcp.exe` on Windows): `$HERSIR_MCP_BIN` (or `$GIZAI_MCP_BIN`, its name before
/// 0.17.0), else next to Hersir's own program, where install.sh and install.ps1 put it.
pub fn shim_bin() -> Option<PathBuf> {
    if let Some(p) = gizai_agents::os::hersir_var("MCP_BIN").map(PathBuf::from) {
        return Some(p).filter(|p| p.is_file());
    }
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(format!("hersir-mcp{}", std::env::consts::EXE_SUFFIX))).filter(|p| p.is_file())
}

/// Binds the socket and serves connections until the app ends. A socket file left by an earlier Gizai is
/// replaced; any other file in the way is an error (never deleted).
#[cfg(unix)]
pub fn start(st: &AppState) -> std::io::Result<tokio::task::JoinHandle<()>> {
    let path = st.mcp_socket.clone();
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent)?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        }
        // A folder someone else made (e.g. in /tmp) could swap the socket: refuse it.
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid has no preconditions.
        if std::fs::metadata(parent)?.uid() != unsafe { libc::getuid() } {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, format!("{} belongs to another user", parent.display())));
        }
    }
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_socket() {
            std::fs::remove_file(&path)?;
        } else {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, format!("{} exists and is not a socket", path.display())));
        }
    }
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    let st = st.clone();
    Ok(tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                // e.g. too many open files: don't spin
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let st = st.clone();
            tokio::spawn(async move { connection(st, stream).await });
        }
    }))
}

/// Windows: makes the named pipe and serves connections until the app ends. If another program already made a pipe by
/// this name, it is an error (Gizai doesn't share the name), like a file in the socket's way.
#[cfg(windows)]
pub fn start(st: &AppState) -> std::io::Result<tokio::task::JoinHandle<()>> {
    let me = Arc::new(gizai_mcp::pipe::User::current()?);
    let only_me = gizai_mcp::pipe::OnlyUser::new(&me)?;
    let name = st.mcp_socket.clone();
    let mut server = pipe_instance(&name, &only_me, true).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => std::io::Error::new(e.kind(), format!("{} is taken by another program ({e})", name.display())),
        _ => e,
    })?;
    let st = st.clone();
    Ok(tokio::spawn(async move {
        loop {
            let connected = server.connect().await;
            // The next instance is made before this one is handed on: the name is never free for another program.
            let next = loop {
                match pipe_instance(&name, &only_me, false) {
                    Ok(next) => break next,
                    // e.g. out of resources: don't spin
                    Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                }
            };
            let pipe = std::mem::replace(&mut server, next);
            if connected.is_ok() {
                tokio::spawn(pipe_connection(st.clone(), pipe, me.clone()));
            } else {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }))
}

/// One instance of the pipe, with the DACL that lets only the user in; `first` claims the name, and fails if a pipe by
/// that name exists already. Remote clients are refused.
#[cfg(windows)]
fn pipe_instance(name: &Path, only_me: &gizai_mcp::pipe::OnlyUser, first: bool) -> std::io::Result<NamedPipeServer> {
    let mut attrs = only_me.attributes();
    // SAFETY: `attrs` is a valid SECURITY_ATTRIBUTES whose descriptor `only_me` keeps alive; Windows copies it.
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(name, (&raw mut attrs).cast())
    }
}

/// Removes the socket file (when Gizai quits).
#[cfg(unix)]
pub fn remove_socket(st: &AppState) {
    if std::fs::symlink_metadata(&st.mcp_socket).is_ok_and(|m| m.file_type().is_socket()) {
        let _ = std::fs::remove_file(&st.mcp_socket);
    }
}

/// Windows: nothing to remove; the pipe goes when Gizai's last instance of it closes.
#[cfg(windows)]
pub fn remove_socket(_st: &AppState) {}

async fn refuse<W: AsyncWrite + Unpin>(mut w: W, why: &str) {
    let _ = w.write_all(format!("{}\n", serde_json::json!({"error": why})).as_bytes()).await;
    let _ = w.shutdown().await;
}

#[cfg(unix)]
async fn connection(st: AppState, stream: UnixStream) {
    // Only processes of the same user (the directory is 0700 too).
    // SAFETY: getuid has no preconditions.
    let me = unsafe { libc::getuid() };
    let cred = stream.peer_cred().ok();
    let same_user = cred.is_some_and(|c| c.uid() == me);
    // GA-266: the process that connected, as the kernel has it (SO_PEERCRED on Linux, LOCAL_PEEREPID on macOS)
    let peer = cred.and_then(|c| c.pid()).and_then(|p| u32::try_from(p).ok());
    let (r, w) = stream.into_split();
    serve_turn(st, r, w, same_user, peer).await
}

#[cfg(windows)]
async fn pipe_connection(st: AppState, pipe: NamedPipeServer, me: Arc<gizai_mcp::pipe::User>) {
    // Only processes of the same user (the pipe's DACL lets no one else open it in the first place).
    // SAFETY: the handle is open while `pipe` lives.
    let client = unsafe { gizai_mcp::pipe::client_user(pipe.as_raw_handle()) };
    let same_user = client.is_ok_and(|u| u == *me);
    // GA-266: the process that opened the pipe (GetNamedPipeClientProcessId)
    // SAFETY: the handle is open while `pipe` lives.
    let peer = unsafe { gizai_mcp::pipe::client_pid(pipe.as_raw_handle()) }.ok();
    let (r, w) = tokio::io::split(pipe);
    serve_turn(st, r, w, same_user, peer).await
}

/// GA-266: the process trees of the turns whose token is out, by the run its scope names (`{"run": …}`): a chat answer,
/// a board check, the Chief's look at a question. A turn is expected (`expect_turn`) before its token goes out, gets
/// its tree once its Claude Code runs (`bind_turn`), and is gone when it has ended (`end_turn`). A token whose run isn't
/// here works for no one.
#[derive(Default)]
pub struct Turns {
    /// Run → its tree; None while its Claude Code is starting.
    trees: Mutex<HashMap<String, Option<Tree>>>,
    /// Wakes the connections waiting for a tree (`admits`).
    changed: tokio::sync::Notify,
}

/// How long a connection waits for its turn's tree: Claude Code starts the shim only after Gizai started Claude Code, so
/// this is only ever a moment.
const TREE_WAIT: Duration = Duration::from_secs(10);

impl Turns {
    fn set(&self, run: &str, tree: Option<Tree>) {
        self.trees.lock().unwrap().insert(run.to_string(), tree);
        self.changed.notify_waiters();
    }

    /// Whether the process `peer` (None: the system didn't say) may use the token of `run`'s turn: it is in that turn's
    /// tree. Waits while the turn's Claude Code is still starting.
    async fn admits(&self, run: &str, peer: Option<u32>) -> bool {
        let Some(pid) = peer else { return false };
        let until = tokio::time::Instant::now() + TREE_WAIT;
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            // from here on a change wakes it, also one made before it waits
            changed.as_mut().enable();
            let tree = match self.trees.lock().unwrap().get(run) {
                None => return false,
                Some(t) => t.clone(),
            };
            if let Some(tree) = tree {
                return tree.contains(pid);
            }
            if tokio::time::timeout_at(until, changed).await.is_err() {
                return false;
            }
        }
    }
}

/// GA-266: the turn of `run` is about to give its token out: from now on the token works only for a process in the
/// turn's tree, which `bind_turn` gives once its Claude Code runs; until then a connection with it waits.
pub fn expect_turn(st: &AppState, run: &str) {
    st.chat.turns.set(run, None);
}

/// GA-266: the turn of `run` runs in `tree` (its Claude Code's: `StopHandle::tree`).
pub fn bind_turn(st: &AppState, run: &str, tree: Tree) {
    st.chat.turns.set(run, Some(tree));
}

/// GA-266: the turn of `run` has ended, or never started: its token works for no one any more (it is revoked as well).
/// On Windows this lets go of the turn's job.
pub fn end_turn(st: &AppState, run: &str) {
    st.chat.turns.trees.lock().unwrap().remove(run);
    st.chat.turns.changed.notify_waiters();
}

/// One connection, the same on every system: the hello line with the turn's token, then the tools as its agent (or, for
/// Claude Desktop's lasting token, as you: GA-338). `peer`: the process at the other end, when the system says.
/// GA-404: a hello that names a protocol is the client API's (`client`, contract C1).
async fn serve_turn<R, W>(st: AppState, r: R, w: W, same_user: bool, peer: Option<u32>)
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    if !same_user {
        return refuse(w, "this socket is for the user running Hersir").await;
    }
    let mut reader = BufReader::new(r);
    let mut hello = String::new();
    match tokio::time::timeout(Duration::from_secs(10), reader.read_line(&mut hello)).await {
        Ok(Ok(n)) if n > 0 => {}
        _ => return refuse(w, "expected a hello line with the turn's token").await,
    }
    // GA-404: a client app speaks Hersir's client API here; a hello without `protocol` is MCP, as before
    if let Some(hello) = crate::client::hello_of(&hello) {
        return crate::client::serve(st, reader, w, hello).await;
    }
    let Some(token) = gizai_mcp::parse_hello(&hello) else {
        return refuse(w, "expected a hello line with the turn's token").await;
    };
    let grant = match gizai_core::tokens::verify(&st.db, &token) {
        Ok(Some(g)) => g,
        _ => return refuse(w, NOT_VALID).await,
    };
    let thread = grant.scope.get("chat").and_then(|v| v.as_str()).map(str::to_string);
    let check = grant.scope.get("check").and_then(|v| v.as_str()).map(str::to_string);
    let run = grant.scope.get("run").and_then(|v| v.as_str()).map(str::to_string);
    // GA-408: the hook or the status line of a chat's CLI, with its session's key: one question or one report, one answer
    // line (`chat::hook_answer`), and never the tools. So they aren't held to the session's process tree: Claude Code starts
    // them in a session of their own. What such a hello can do is tell Hersir a tool the session used (which only makes its
    // calls wait for your OK) or its cost so far; a call it says you were asked about still has to come through the
    // session's own MCP connection, which is held to the tree below.
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&hello)
        && let Some(line) = crate::chat::hook_answer(&st, run.as_deref().filter(|_| thread.is_some()), &v)
    {
        let mut w = w;
        let _ = w.write_all(line.as_bytes()).await;
        let _ = w.shutdown().await;
        return;
    }
    // GA-266: a turn's token only from that turn's own processes (its Claude Code started the shim at the other end)
    if let Some(r) = &run && !st.chat.turns.admits(r, peer).await {
        return refuse(w, NOT_ITS_TURN).await;
    }
    let question = grant.scope.get("question").and_then(|v| v.as_str()).map(str::to_string);
    // GA-338: Claude Desktop's lasting token says `{"client": "claude-desktop"}`; GA-341: it gets the Chief's tools with the
    // Chief's rules (`GizaiTools::desktop`).
    let client = grant.scope.get("client").and_then(|v| v.as_str()).map(str::to_string);
    // GA-351: a Chief's turn that answers a message from Claude Desktop says `{"answers": "claude-desktop"}`: its calls get
    // Claude Desktop's limits (`GizaiTools::answers`).
    let answers = grant.scope.get(crate::tools::ANSWERS).and_then(|v| v.as_str()).map(str::to_string);
    let lasting = client.is_some();
    let db = st.db.clone();
    let tools = GizaiTools { st, actor: grant.actor_id, thread, check, run, question, client, answers };
    if lasting {
        // GA-338: Claude Desktop keeps its connection while it runs, for days, and Disconnect revokes its token meanwhile:
        // the token is checked again before each message, and once it is revoked the connection ends, refused as a new
        // one with that token would be.
        let refused = || match gizai_core::tokens::verify(&db, &token) {
            Ok(Some(_)) => None,
            _ => Some(NOT_VALID.to_string()),
        };
        let _ = gizai_mcp::serve_while(reader, w, &tools, refused).await;
    } else {
        let _ = gizai_mcp::serve(reader, w, &tools).await;
    }
}

/// Why a token is refused: revoked, expired or never made.
const NOT_VALID: &str = "this token is not valid: the chat turn has ended or it was never issued";

/// GA-266: why a turn's valid token is refused: the process that sent it isn't one of the turn's own, or the turn has
/// ended.
const NOT_ITS_TURN: &str = "this token works only for the turn it was made for: the program that sent it isn't part of that turn, or the turn has ended";
