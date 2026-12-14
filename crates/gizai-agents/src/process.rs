//! Runs an agent's CLI (`claude`, `codex`, `gemini`, …) as a child in its own process group (a Job Object on Windows,
//! see `os::Tree`), streams its events, enforces the caps, ends it when it doesn't exit once the agent is done (GA-221)
//! and stops it.
//! Gizai's own markers come among the CLI's events (`StreamEvent::other`): `cap_exceeded:tools` and `cap_exceeded:time`
//! at a cap, `ended_after_result` when the CLI stayed quiet for `Caps::after_result` after the agent's result,
//! `oom_kill:<n>` when Linux ended a process in the run at the memory limit (`oom_kill:<n> per_run` at the run's own),
//! `leftover:<pid> <name>` for each process ended that the run left in its scope, and last `exit:<code>`.
//! Signals only ever go to that process group (never pid 0 or 1), so nothing else on the machine is touched; in the
//! slice of the agent runs (Linux), also to what the run left running in its own scope (GA-211).
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

use crate::AgentError;
use crate::chat_stream::ChatEvent;
use crate::claude::ClaudeArgs;
use crate::cli;
use crate::os::{self, End, Tree};
use crate::run_memory::{Leftover, OomKill, OomWatch, Scope, Slice};
use crate::stream::RunEvent;

/// A program to start for one run or chat turn.
#[derive(Debug, Clone, Default)]
pub struct Exec {
    pub bin: PathBuf,
    pub args: Vec<String>,
    /// Set on top of Gizai's own environment (another account's config folder, a PATH): the CLI's lines in Settings →
    /// Coding CLIs, and what Hersir sets for the run. GA-266: of Gizai's own environment the program doesn't get the
    /// variables with a secret's name, except its CLI's own (`run_env::left_out`, by `kind`) and those set here.
    pub env: Vec<(String, String)>,
    /// Written to stdin, which is then closed. Linux caps one argument at 128 KiB, so prompts go here when the CLI
    /// reads them there.
    pub stdin: String,
    /// Linux: the slice of Gizai's agent runs (GA-202) to start it in, in a scope of its own (`Slice::command`), so the
    /// memory limit for agent runs covers it and what it starts. None: outside it, as before.
    pub slice: Option<Slice>,
    /// GA-266: the CLI it starts, which decides the keys of Gizai's environment it keeps (`run_env::own`). None: it
    /// keeps none (only what `env` sets).
    pub kind: Option<cli::Kind>,
    /// GA-266: the run's MCP config file (`--mcp-config`), with its servers' secrets and a chat turn's token. Claude
    /// Code reads it as it starts, so it is deleted once the CLI's init line is in (`StreamEvent::is_init`), and in any
    /// case when the run ends or doesn't start.
    pub mcp_config: Option<PathBuf>,
    /// HT-15: an account that is the command you type (`claude2`): `spawn_exec` starts that command with `args` through
    /// your shell (`typed::Typed::wrap`), and `bin` is left unused. None: `bin` itself, as before.
    pub typed: Option<crate::typed::Typed>,
}

/// GA-266: a file the CLI reads only as it starts (its MCP config), deleted by `delete`, else when this is dropped.
struct ReadAtStart(Option<PathBuf>);

impl ReadAtStart {
    fn delete(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl Drop for ReadAtStart {
    fn drop(&mut self) {
        self.delete();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Caps {
    pub max_time: Duration,
    /// Tool calls, each one counted (a message can make several).
    pub max_tool_calls: u32,
    /// GA-221: how long the CLI may stay quiet once the agent is done (`StreamEvent::is_result`) before Gizai ends it as
    /// Stop does, with an `ENDED_AFTER_RESULT` marker. Something the agent left running in the background (a server, a
    /// watcher) can keep a CLI from exiting. `AFTER_RESULT` for task runs and chat turns.
    pub after_result: Duration,
}

/// `Caps::after_result` for task runs and chat turns.
pub const AFTER_RESULT: Duration = Duration::from_secs(3 * 60);

/// The marker for a CLI Gizai ended because it stayed quiet for `Caps::after_result` once the agent was done (GA-221).
/// Before the run's `LEFTOVER` markers and its `exit:`.
pub const ENDED_AFTER_RESULT: &str = "ended_after_result";

#[derive(Clone)]
pub struct StopHandle {
    notify: Arc<Notify>,
    /// The run's process group (its leader is the `claude` Gizai started); on Windows its job, which stays open while
    /// a clone of this handle lives.
    tree: Tree,
    /// Linux, in the slice of the agent runs: the run's scope (GA-211).
    scope: Option<Scope>,
    /// GA-369: why the run is being ended, for Hersir's log: the first of Stop and the caps.
    why: Arc<std::sync::OnceLock<&'static str>>,
}

/// Why Hersir ended a run's process group, as its log says (GA-369, `signal_log`).
const WHY_STOPPED: &str = "its run was stopped (Stop, or Hersir quitting)";
const WHY_TOOL_CAP: &str = "its run reached its tool-call limit (Settings → Runs)";
const WHY_TIME_CAP: &str = "its run reached its time limit (Settings → Runs)";
const WHY_AFTER_RESULT: &str = "its agent was done, and the run's CLI stayed quiet after its result (GA-221)";
const WHY_ENDED: &str = "its run's CLI had ended, and it still ran in the run's process group";

impl StopHandle {
    /// SIGINT to the run's process group, SIGTERM after 5 s, SIGKILL after 10 s. On Windows the run's job ends at once
    /// (Windows has no signal Gizai can send a CLI, see `os::End`).
    pub fn stop(&self) {
        let _ = self.why.set(WHY_STOPPED);
        self.notify.notify_one();
    }

    /// SIGKILL to the run's process group at once (on Windows its job ends), and in the slice to everything in the run's
    /// scope (GA-211): Gizai is exiting and can't wait for a stop.
    pub fn kill(&self) {
        let why = "Hersir is exiting at once, and its run still ran";
        self.tree.end_for(End::Kill, why);
        if let Some(s) = &self.scope {
            s.kill_for(why);
        }
    }

    /// The run's process tree: its process group, on Windows its job (GA-266: a chat turn's token works only for
    /// processes in it, `Tree::contains`). On Windows a clone keeps the job open: drop it once the run has ended.
    pub fn tree(&self) -> Tree {
        self.tree.clone()
    }
}

/// The marker for a process Linux ended in a run at a memory limit, followed by how many it ended in that run so far:
/// `oom_kill:1` at the limit of all agent runs together (GA-202), `oom_kill:1 per_run` at the run's own limit, Memory
/// per run (GA-277, `PER_RUN`).
pub const OOM_KILL: &str = "oom_kill:";

/// What follows the count of an `OOM_KILL` marker when the run's own limit ended the process (GA-277).
pub const PER_RUN: &str = " per_run";

/// The count and the limit an `OOM_KILL` marker gives.
pub fn oom_kill(raw: &str) -> Option<OomKill> {
    let rest = raw.strip_prefix(OOM_KILL)?;
    let (count, own_limit) = match rest.strip_suffix(PER_RUN) {
        Some(count) => (count, true),
        None => (rest, false),
    };
    Some(OomKill { count: count.parse().ok()?, own_limit })
}

/// The marker for a process the run left running in its scope outside its process group, which Gizai ended at the
/// run's end (GA-211, `Scope::end_leftovers`), followed by its pid and name: `leftover:12345 chromium`. One per process,
/// before `exit:`.
pub const LEFTOVER: &str = "leftover:";

/// The process a `LEFTOVER` marker names.
pub fn leftover(raw: &str) -> Option<Leftover> {
    let (pid, name) = raw.strip_prefix(LEFTOVER)?.split_once(' ')?;
    Some(Leftover { pid: pid.parse().ok()?, name: name.to_string() })
}

/// The events a run's stdout turns into: task runs read `RunEvent`s, chat turns `ChatEvent`s.
pub trait StreamEvent: Clone + Send + 'static {
    fn parse(line: &str) -> Vec<Self>;
    /// An assistant message that calls a tool (counted against the turn cap).
    fn is_tool_call(&self) -> bool;
    /// The agent is done (GA-221): a `Result` (Claude Code's result line, or what `cli::Parser` makes of another CLI's
    /// end), or a text whose HERSIR_RESULT line `outcome::parse` accepts, as Claude Code may hold its result line back
    /// while something the run started still runs in the background. From then on `Caps::after_result` counts; a tool
    /// call after it means the agent went on.
    fn is_result(&self) -> bool;
    /// The CLI's init line (GA-266): Claude Code's `system`/`init`, which lists its MCP servers once it has started them
    /// (Codex's `thread.started`). By then the CLI has read its MCP config.
    fn is_init(&self) -> bool;
    /// Gizai's own markers: `cap_exceeded:tools`, `cap_exceeded:time`, `exit:<code>`, `ended_after_result` when Gizai
    /// ended a CLI that stayed quiet for `Caps::after_result` once the agent was done (`ENDED_AFTER_RESULT`),
    /// `oom_kill:<n>` when Linux ended a process in the run at the memory limit for agent runs (the n-th in this run,
    /// `OOM_KILL`; `oom_kill:<n> per_run` at the run's own limit, Memory per run), and `leftover:<pid> <name>` for each
    /// process Gizai ended that the run left running in its scope (`LEFTOVER`).
    fn other(raw: String) -> Self;
}

impl StreamEvent for RunEvent {
    fn parse(line: &str) -> Vec<Self> { crate::stream::parse_line(line) }
    fn is_tool_call(&self) -> bool { matches!(self, RunEvent::ToolUse { .. }) }
    fn is_result(&self) -> bool {
        matches!(self, RunEvent::Result { .. }) || matches!(self, RunEvent::Text { text } if crate::outcome::parse(text).is_some())
    }
    fn is_init(&self) -> bool { matches!(self, RunEvent::Init { .. }) }
    fn other(raw: String) -> Self { RunEvent::Other { raw_type: raw } }
}

impl StreamEvent for ChatEvent {
    fn parse(line: &str) -> Vec<Self> { crate::chat_stream::parse_line(line) }
    fn is_tool_call(&self) -> bool { matches!(self, ChatEvent::ToolUse { .. }) }
    fn is_result(&self) -> bool {
        matches!(self, ChatEvent::Result { .. }) || matches!(self, ChatEvent::Text { text } if crate::outcome::parse(text).is_some())
    }
    fn is_init(&self) -> bool { matches!(self, ChatEvent::Init { .. }) }
    fn other(raw: String) -> Self { ChatEvent::Other { raw_type: raw } }
}

/// GA-221: whether the agent is done after `evs`, when it was `done` before them: a result says it is, a tool call after
/// it that it went on.
fn done_after<E: StreamEvent>(done: bool, evs: &[E]) -> bool {
    evs.iter().fold(done, |d, e| if e.is_tool_call() { false } else if e.is_result() { true } else { d })
}

/// GA-221: resolves once the agent is done and its CLI has been quiet for `after`. `quiet` says since when it has been
/// quiet while the agent is done (each line starts that again), None while it isn't; the reader drops it when the output
/// ends, and as it stood then it holds: no line can come any more.
async fn quiet_after_result(mut quiet: tokio::sync::watch::Receiver<Option<Instant>>, after: Duration) {
    loop {
        let since = *quiet.borrow_and_update();
        let open = match since {
            Some(t) => tokio::select! {
                _ = sleep_after(t, after) => return,
                r = quiet.changed() => r.is_ok(),
            },
            None => quiet.changed().await.is_ok(),
        };
        if !open {
            match since {
                Some(t) => return sleep_after(t, after).await,
                None => return std::future::pending().await,
            }
        }
    }
}

/// Until `after` has passed since `t`; for ever when that is too far off to tell.
async fn sleep_after(t: Instant, after: Duration) {
    match t.checked_add(after) {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Ends the run's process group as Stop does: SIGINT, SIGTERM after 5 s, SIGKILL after 10 s; on Windows its job at once
/// (see `os::End`). Hersir's log names each signal with `why` (GA-369). Returns how the CLI exited.
async fn end_group(tree: &Tree, child: &mut tokio::process::Child, why: &str) -> std::io::Result<std::process::ExitStatus> {
    tree.end_for(End::Interrupt, why);
    match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
        Ok(s) => s,
        Err(_) => {
            tree.end_for(End::Terminate, &format!("{why}; it was still there 5 s after SIGINT"));
            match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
                Ok(s) => s,
                Err(_) => { tree.end_for(End::Kill, &format!("{why}; it was still there 10 s after SIGINT")); child.wait().await }
            }
        }
    }
}

/// Reads a run's output line by line; `finish` gives the events still due when the output ends.
pub trait LineParser<E>: Send + 'static {
    fn line(&mut self, line: &str) -> Vec<E>;
    fn finish(&mut self) -> Vec<E> {
        vec![]
    }
}

/// Claude Code's stream-json, one line at a time (task runs and chat turns).
pub struct ClaudeLines;

impl<E: StreamEvent> LineParser<E> for ClaudeLines {
    fn line(&mut self, line: &str) -> Vec<E> { E::parse(line) }
}

impl LineParser<RunEvent> for cli::Parser {
    fn line(&mut self, line: &str) -> Vec<RunEvent> { cli::Parser::line(self, line) }
    fn finish(&mut self) -> Vec<RunEvent> { cli::Parser::finish(self) }
}

pub struct RunHandle<E = RunEvent> {
    pub pid: u32,
    /// Closed after the final `other("exit:<code>")` event.
    pub events: mpsc::Receiver<E>,
    pub stop: StopHandle,
}

/// For a run a previous Gizai left behind: ends (SIGTERM) the process group led by `pid`, but only when `pid` still
/// leads its own group and still works in `expected_cwd` (the run's worktree), so a reused pid can never hit anything
/// else. Linux reads that in /proc, macOS asks the kernel (`getpgid`, `proc_pidinfo`). Returns whether it signalled.
/// Windows: always false, as nothing is left there: the previous Gizai's Job Objects ended its agents when it exited.
pub fn end_orphan_group(pid: u32, expected_cwd: &Path) -> bool {
    end_orphan(pid, expected_cwd, false)
}

/// As `end_orphan_group`, for a group whose leader may have changed folder inside the worktree: a run's preview (GA-182),
/// whose Preview command may start with `cd web && …`. `pid` must work in `worktree` or in a folder inside it.
pub fn end_orphan_group_within(pid: u32, worktree: &Path) -> bool {
    end_orphan(pid, worktree, true)
}

fn end_orphan(pid: u32, expected_cwd: &Path, or_inside: bool) -> bool {
    if pid <= 1 {
        return false;
    }
    #[cfg(unix)]
    {
        let Some(cwd) = group_leader_cwd(pid) else { return false };
        match (cwd.canonicalize(), expected_cwd.canonicalize()) {
            (Ok(a), Ok(b)) if a == b || (or_inside && a.starts_with(&b)) => {}
            _ => return false,
        }
        let why = if or_inside { "a previous Hersir left this run's preview running (it crashed or was killed)" }
                  else { "a previous Hersir left this run running (it crashed or was killed)" };
        Tree::led_by(pid).end_for(End::Terminate, why);
        true
    }
    #[cfg(windows)]
    {
        let _ = (expected_cwd, or_inside);
        false
    }
}

/// The folder `pid` works in, when it leads its own process group: from /proc/<pid>/stat and /proc/<pid>/cwd.
#[cfg(target_os = "linux")]
fn group_leader_cwd(pid: u32) -> Option<PathBuf> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // After "pid (comm) " come: state, ppid, pgrp, …
    let close = stat.rfind(')')?;
    let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
    if fields.get(2).and_then(|p| p.parse::<u32>().ok()) != Some(pid) {
        return None;
    }
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

/// macOS, which has no /proc: the folder `pid` works in, when it leads its own process group (getpgid), from the
/// kernel's proc_pidinfo (PROC_PIDVNODEPATHINFO).
#[cfg(target_os = "macos")]
fn group_leader_cwd(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let pid = libc::pid_t::try_from(pid).ok()?;
    // SAFETY: plain syscalls; proc_pidinfo writes at most `size` bytes into `info`, a plain C struct.
    let info = unsafe {
        if libc::getpgid(pid) != pid {
            return None;
        }
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        if libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&raw mut info).cast(), size) != size {
            return None;
        }
        info
    };
    // a C string in a char[MAXPATHLEN], which libc declares as [[c_char; 32]; 32]
    let path: Vec<u8> = info.pvi_cdir.vip_path.iter().flatten().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    (!path.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(&path)))
}

/// Claude Code. Must be called inside a Tokio runtime.
pub fn spawn<E: StreamEvent>(args: &ClaudeArgs, cwd: &Path, log_path: &Path, caps: Caps) -> Result<RunHandle<E>, AgentError> {
    spawn_exec(&args.exec(), cwd, log_path, caps, ClaudeLines)
}

/// Any CLI, its output read by `parser`. Must be called inside a Tokio runtime. With `exec.slice` it starts in a scope
/// of its own in that slice (with the slice's limit per run, if it has one), the events get an `OOM_KILL` marker each
/// time Linux ends a process in it at a limit, and at its end what it left in its scope ends too, each process with a
/// `LEFTOVER` marker. GA-266: it gets Gizai's environment without the variables with a secret's name, but for its
/// CLI's own and those `exec.env` sets (`run_env::left_out`); its MCP config (`exec.mcp_config`) is deleted once its
/// init line is in, and in any case when it has ended, or now when it can't be started.
pub fn spawn_exec<E: StreamEvent, P: LineParser<E>>(exec: &Exec, cwd: &Path, log_path: &Path, caps: Caps, mut parser: P)
    -> Result<RunHandle<E>, AgentError> {
    // HT-15: an account that is the command you type starts through your shell
    let wrapped = exec.typed.as_ref().map(|t| t.wrap(exec.clone()));
    let exec = wrapped.as_ref().unwrap_or(exec);
    let config = Arc::new(std::sync::Mutex::new(ReadAtStart(exec.mcp_config.clone())));
    let stderr = std::fs::File::create(log_path.with_extension("stderr.log"))?;
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(log_path)?;
    // found on the PATH the CLI gets; a CLI that can't be found starts as before, so it fails the usual way
    let path = exec.env.iter().rev().find(|(k, _)| k == "PATH").map(|(_, v)| std::ffi::OsString::from(v));
    let scoped = exec.slice.as_ref().and_then(|s| Some((s.scoped_for(exec.bin.as_os_str(), path.as_deref())?, s)));
    let (mut cmd, slice, scope) = match scoped {
        Some(((c, scope), s)) => (tokio::process::Command::from(c), Some(s), Some(scope)),
        None => (os::tokio_command(&exec.bin), None, None),
    };
    for name in crate::run_env::left_out_now(exec.kind, &exec.env) {
        cmd.env_remove(name);
    }
    cmd.args(&exec.args)
        .envs(exec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(cwd)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(stderr)
        .kill_on_drop(false);
    // GA-369: at low CPU priority, as all agents' work
    let (mut child, tree) = os::spawn_agents_tree_tokio(&mut cmd).map_err(|e| AgentError::Spawn(format!("{}: {e}", exec.bin.display())))?;
    let pid = child.id().ok_or_else(|| AgentError::Spawn("the process exited at once".into()))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    // The prompt goes in on stdin, then stdin closes so the CLI starts.
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let prompt = exec.stdin.clone().into_bytes();
    tokio::spawn(async move {
        let _ = stdin.write_all(&prompt).await;
        let _ = stdin.shutdown().await;
    });

    let (tx, rx) = mpsc::channel::<E>(512);
    let stop = Arc::new(Notify::new());
    let why: Arc<std::sync::OnceLock<&'static str>> = Arc::default();
    // GA-221: since when the CLI has been quiet while the agent is done, from the reader to the waiter.
    let (quiet, quiet_rx) = tokio::sync::watch::channel::<Option<Instant>>(None);

    // Linux, in the slice: each process Linux ends in the run's scope at a memory limit, as it happens, and which.
    let watch = slice.map(|s| {
        let tx = tx.clone();
        OomWatch::start_by_limit(s, pid, move |k| {
            let own = if k.own_limit { PER_RUN } else { "" };
            let _ = tx.blocking_send(E::other(format!("{OOM_KILL}{}{own}", k.count)));
        })
    });

    // Reader: log every line, forward its events, count tool-calling turns, and tell the waiter when the agent is done
    // and since when the CLI has been quiet (GA-221).
    let mut reader = {
        let tx = tx.clone();
        let stop = stop.clone();
        let why = why.clone();
        let config = config.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            let mut calls = 0u32;
            let mut capped = false;
            let mut done = false;
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = writeln!(log, "{line}");
                let evs = parser.line(&line);
                // GA-266: the CLI has read its MCP config by its init line, so it goes before the run hears of that line.
                if evs.iter().any(E::is_init) && let Ok(mut c) = config.lock() {
                    c.delete();
                }
                calls += evs.iter().filter(|e| E::is_tool_call(e)).count() as u32;
                let was = done;
                done = done_after(done, &evs);
                for e in evs {
                    let _ = tx.send(e).await;
                }
                // While the agent is done, each line starts the quiet time again.
                if done || was {
                    quiet.send_replace(done.then(Instant::now));
                }
                if calls > caps.max_tool_calls && !capped {
                    capped = true;
                    let _ = tx.send(E::other("cap_exceeded:tools".into())).await;
                    let _ = why.set(WHY_TOOL_CAP);
                    stop.notify_one();
                }
            }
            // What is still due when the output ends is no line from the CLI: it only says whether the agent is done.
            let evs = parser.finish();
            let was = done;
            done = done_after(done, &evs);
            for e in evs {
                let _ = tx.send(e).await;
            }
            if done != was {
                quiet.send_replace(done.then(Instant::now));
            }
        })
    };

    let reader_abort = reader.abort_handle();

    // Timer: the time cap.
    let timer = {
        let tx = tx.clone();
        let stop = stop.clone();
        let why = why.clone();
        tokio::spawn(async move {
            tokio::time::sleep(caps.max_time).await;
            let _ = tx.send(E::other("cap_exceeded:time".into())).await;
            let _ = why.set(WHY_TIME_CAP);
            stop.notify_one();
        })
    };

    // Waiter: owns the child (so its pid can't be reused while we may still signal it), escalates on stop, ends the run
    // the same way when its CLI stays quiet once the agent is done (GA-221), cleans up whatever the run left in its
    // group, then in its scope, then reports the exit and closes the channel.
    // On Windows every step ends the run's job at once (see `os::End`).
    {
        let stop = stop.clone();
        let tree = tree.clone();
        let scope = scope.clone();
        let why = why.clone();
        tokio::spawn(async move {
            let status = tokio::select! {
                s = child.wait() => s,
                _ = stop.notified() => end_group(&tree, &mut child, why.get().copied().unwrap_or(WHY_STOPPED)).await,
                _ = quiet_after_result(quiet_rx, caps.after_result) => {
                    // The agent is done: the time cap doesn't stop this run as well.
                    timer.abort();
                    let _ = tx.send(E::other(ENDED_AFTER_RESULT.into())).await;
                    end_group(&tree, &mut child, WHY_AFTER_RESULT).await
                }
            };
            // GA-266: the CLI has ended: its MCP config goes now if its init line never came.
            if let Ok(mut c) = config.lock() {
                c.delete();
            }
            // The last look at the run's scope, while what the run left in it may still be there.
            let watched = watch.map(|w| tokio::task::spawn_blocking(move || w.finish()));
            timer.abort();
            // Background processes the agent started (a dev server, a watcher) would outlive the run
            // and keep stdout open; end them with the run. One that ignores SIGTERM gets SIGKILL after 3 s.
            tree.end_for(End::Terminate, WHY_ENDED);
            let ended = tokio::time::timeout(Duration::from_secs(3), async {
                let _ = (&mut reader).await;
                while tree.alive() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }).await;
            if ended.is_err() {
                tree.end_for(End::Kill, &format!("{WHY_ENDED}; it was still there 3 s after SIGTERM"));
                reader_abort.abort(); // a dropped JoinHandle doesn't stop the task; it would keep the channel open
            }
            let code = match status {
                Ok(s) => match s.code() {
                    Some(c) => c.to_string(),
                    #[cfg(unix)]
                    None => {
                        use std::os::unix::process::ExitStatusExt;
                        format!("signal-{}", s.signal().unwrap_or(0))
                    }
                    // Windows has no signals: every exit has a code (1 when Gizai ended the job)
                    #[cfg(not(unix))]
                    None => "unknown".to_string(),
                },
                Err(e) => format!("unknown ({e})"),
            };
            if let Some(w) = watched {
                let _ = w.await;
            }
            // GA-211: then what the run left in its scope outside its group (a browser started detached, `setsid`),
            // which would outlive it there: SIGTERM, SIGKILL 3 s later. The run hears of each process.
            if let Some(scope) = scope {
                let left = tokio::task::spawn_blocking(move || scope.end_leftovers_for(Some(pid), "its run had ended, and it still ran in the run's scope"))
                    .await.unwrap_or_default();
                for l in left {
                    let _ = tx.send(E::other(format!("{LEFTOVER}{} {}", l.pid, l.name))).await;
                }
            }
            let _ = tx.send(E::other(format!("exit:{code}"))).await;
        });
    }

    Ok(RunHandle { pid, events: rx, stop: StopHandle { notify: stop, tree, scope, why } })
}
