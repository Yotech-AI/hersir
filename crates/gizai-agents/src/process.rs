//! Runs an agent's CLI (`claude`, `codex`, …) as a child in its own process group (a Job Object on Windows,
//! see `os::Tree`), streams its events, enforces the caps, ends it when it doesn't exit once the agent is done (GA-221)
//! and stops it.
//! Gizai's own markers come among the CLI's events (`StreamEvent::other`): `cap_exceeded:tools` and `cap_exceeded:time`
//! at a cap, `ended_after_result` when the CLI stayed quiet for `Caps::after_result` after the agent's result,
//! `oom_kill:<n>` when Linux ended a process in the run at the memory limit (`oom_kill:<n> per_run` at the run's own),
//! `leftover:<pid> <name>` for each process ended that the run left in its scope, and last `exit:<code>`.
//! Signals only ever go to that process group (never pid 0 or 1), so nothing else on the machine is touched; in the
//! slice of the agent runs (Linux), also to what the run left running in its own scope (GA-211).
//! HT-16: a run that asks (`Exec::answers`) keeps its stdin open until its result line, for the answers to its
//! questions (`Answers::answer`). HT-63: and for your messages written into its answer (`Answers::say`), a little longer when
//! one of them hasn't been taken in by then (`ECHO_WAIT`).
//! HT-100: what a run reads and writes is its CLI's wire (`wire::Wire`): `spawn_exec` writes the wire's `open` lines, after each
//! line of output what the wire's `Out` says, and on Stop its `stop` lines before the signals; `Answers` asks it for the line
//! of an answer and of a message. Claude Code's stream is `wires::claude::ClaudeWire` (`ClaudeLines`).
//! HT-187: a chat answer's Claude Code may stay after its turn for a background job (`spawn_kept`): while a job runs, stdin stays
//! open and it isn't ended for being quiet, and each turn has its own time and tool calls (`Pace`).
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

use crate::AgentError;
use crate::chat_stream::{ChatEvent, Jobs};
use crate::claude::ClaudeArgs;
use crate::cli;
use crate::os::{self, End, Tree};
use crate::run_memory::{Leftover, OomKill, OomWatch, Scope, Slice};
use crate::stream::RunEvent;
use crate::wire::{Out, Wire};
use crate::wires::claude::ClaudeWire;

/// A program to start for one run or chat turn.
#[derive(Debug, Clone, Default)]
pub struct Exec {
    pub bin: PathBuf,
    pub args: Vec<String>,
    /// Set on top of Gizai's own environment (another account's config folder, a PATH): the CLI's lines in Settings →
    /// Coding CLIs, and what Hersir sets for the run. GA-266: of Gizai's own environment the program doesn't get the
    /// variables with a secret's name, except its CLI's own (`run_env::left_out`, by `kind`) and those set here.
    pub env: Vec<(String, String)>,
    /// Written to stdin, which is then closed (HT-16: with `answers`, once the CLI's result line is in). Linux caps one
    /// argument at 128 KiB, so prompts go here when the CLI reads them there.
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
    /// HT-16: the CLI asks before a tool may run (Claude Code's `--permission-prompt-tool stdio`, `ClaudeArgs::permission_prompt`)
    /// and reads the answers on stdin: after `stdin` it stays open for them (`RunHandle::answers`) until the CLI's result
    /// line, and then closes, so the CLI ends (or when its output ends first). False: stdin closes once `stdin` is written.
    pub answers: bool,
}

/// HT-16: the reply to a question whether a tool may run (`RunEvent::PermissionAsk`, `ChatEvent::PermissionAsk`).
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// The tool runs, with the input it asked for. `updated_permissions`: for Always allow, the question's own
    /// `suggestions` as the CLI gave them, so it asks no more for what they cover; empty for a plain Allow.
    Allow { updated_permissions: Vec<Value> },
    /// The tool doesn't run: its call fails with `message`, which the model reads.
    Deny { message: String },
}

/// HT-16: the line that answers a Claude Code question (`wires::claude::answer_line`).
pub use crate::wires::claude::answer_line;

/// What goes to a run's stdin after its prompt (HT-16).
enum ToStdin {
    Line(String),
    Close,
}

/// HT-16: answers a run's questions whether a tool may run, on its stdin. Every clone answers the same run; a run that
/// doesn't ask (`Exec::answers` off) takes no answer. HT-63: it also writes your messages into the run's answer (`say`).
/// HT-100: the lines come from the run's wire (`Wire::answer`, `Wire::say`).
#[derive(Clone, Default)]
pub struct Answers {
    /// To the task that writes the run's stdin; None when the run doesn't ask (and its wire writes nothing).
    tx: Option<mpsc::UnboundedSender<ToStdin>>,
    /// The ids of the questions that wait for their answer.
    open: Arc<std::sync::Mutex<HashSet<String>>>,
    /// HT-63: the user lines written during the answer, and whether stdin is closed.
    said: Arc<std::sync::Mutex<Said>>,
    /// HT-100: the run's wire, which writes the lines; None for a run that takes none.
    wire: Option<Arc<dyn Writes>>,
}

/// HT-100: the part of a run's wire `Answers` asks for its lines, whatever events the run reads. The reader feeds the same
/// wire the CLI's lines, under the same lock (`Shared`), and never holds it while it takes another.
trait Writes: Send + Sync {
    fn answer(&self, request_id: &str, answer: Answer) -> Option<String>;
    fn say(&self, uuid: &str, text: &str) -> Option<String>;
    fn stop_job(&self, id: &str) -> Option<String>;
}

/// A run's wire, shared by its reader, its waiter (Stop) and its `Answers`.
struct Shared<W, E>(Arc<std::sync::Mutex<W>>, std::marker::PhantomData<fn() -> E>);

impl<W, E> Shared<W, E> {
    fn lock(&self) -> std::sync::MutexGuard<'_, W> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<E: 'static, W: Wire<E>> Writes for Shared<W, E> {
    fn answer(&self, request_id: &str, answer: Answer) -> Option<String> {
        self.lock().answer(request_id, answer)
    }

    fn say(&self, uuid: &str, text: &str) -> Option<String> {
        self.lock().say(uuid, text)
    }

    fn stop_job(&self, id: &str) -> Option<String> {
        self.lock().stop_job(id)
    }
}

/// HT-63: how long stdin stays open after a result line while a user line written during the answer (`Answers::say`) waits for
/// its echo: Claude Code may take it in a turn of its own right after that result. Without the echo by then, stdin closes and
/// the line counts as not taken in (`Answers::taken`).
pub const ECHO_WAIT: Duration = Duration::from_secs(3);

/// HT-63: the user lines a run was given during its answer (`Answers::say`).
#[derive(Default)]
struct Said {
    /// stdin is closed, or closes: no line goes in any more.
    closed: bool,
    /// HT-187: the answer is over and its CLI stays for a background job: no line goes in with `say` until the next answer.
    resting: bool,
    /// The lines written that the CLI hasn't echoed yet: their uuid and text.
    waiting: Vec<(String, String)>,
    /// The uuids of the lines the CLI echoed, so took in.
    taken: Vec<String>,
}

impl Answers {
    /// Replies to the run's question `request_id` (a `PermissionAsk` the run's events gave): `Allow` lets its tool run,
    /// `Deny` makes the tool's call fail with the message. Each question takes one answer. An error when the run
    /// doesn't ask, when no question of that id waits (answered already, unknown, or the run's turn is over) or when the
    /// run has ended.
    pub fn answer(&self, request_id: &str, answer: Answer) -> Result<(), AgentError> {
        let Some(tx) = &self.tx else { return Err(AgentError::Answer("this run doesn't ask before a tool runs".into())) };
        let not_waiting = || AgentError::Answer(format!("no question {request_id} waits for an answer in this run"));
        if !self.open.lock().is_ok_and(|mut o| o.remove(request_id)) {
            return Err(not_waiting());
        }
        // HT-100: the run's wire writes the line (Claude Code: `wires::claude::answer_line`)
        let line = self.wire.as_ref().and_then(|w| w.answer(request_id, answer)).ok_or_else(not_waiting)?;
        tx.send(ToStdin::Line(line)).map_err(|_| AgentError::Answer("the run has ended".into()))
    }

    /// The ids of the questions that wait for their answer.
    pub fn waiting(&self) -> Vec<String> {
        self.open.lock().map(|o| o.iter().cloned().collect()).unwrap_or_default()
    }

    /// A question the run's events give: it waits for its answer from now on.
    fn asked(&self, request_id: &str) {
        if self.tx.is_some() && let Ok(mut o) = self.open.lock() {
            o.insert(request_id.to_string());
        }
    }

    /// HT-100: lines the run's wire writes on its own (`Out::write`, `Wire::stop`), when stdin is open; else they go nowhere.
    fn write(&self, lines: Vec<String>) {
        if let Some(tx) = &self.tx {
            for line in lines {
                let _ = tx.send(ToStdin::Line(line));
            }
        }
    }

    /// The CLI's result line came, or its output ended: no question waits any more, and stdin closes. HT-63: no user line
    /// goes in after this (`say`).
    fn close(&self) {
        if let Some(tx) = &self.tx {
            if let Ok(mut o) = self.open.lock() {
                o.clear();
            }
            // under the lines' lock, so no line `say` writes can come after the close
            let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
            said.closed = true;
            let _ = tx.send(ToStdin::Close);
        }
    }

    /// HT-63: writes your message `text` on the run's stdin while its answer is under way, as a user line with `uuid` (the
    /// message's id), which Claude Code takes in at its next step and echoes (`ClaudeArgs::replay_user_messages`, `taken`). An
    /// error when the run reads no stdin (it doesn't ask), or its stdin is closed: its answer is done, or it has ended.
    pub fn say(&self, uuid: &str, text: &str) -> Result<(), AgentError> {
        self.say_line(uuid, text, false)
    }

    /// HT-187: `say` for the message the next answer of a CLI that stayed after its last one (`rest`) is to answer.
    pub fn say_next(&self, uuid: &str, text: &str) -> Result<(), AgentError> {
        self.say_line(uuid, text, true)
    }

    fn say_line(&self, uuid: &str, text: &str, next: bool) -> Result<(), AgentError> {
        let Some(tx) = &self.tx else { return Err(AgentError::Answer("this run takes no messages while it answers".into())) };
        let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        if said.closed || (said.resting && !next) {
            return Err(AgentError::Answer("the answer is done: it takes no more messages".into()));
        }
        // HT-100: the run's wire writes the line (Claude Code: `claude::user_line`); one that takes none leaves it in the queue
        let Some(line) = self.wire.as_ref().and_then(|w| w.say(uuid, text)) else {
            return Err(AgentError::Answer("this run takes no messages while it answers".into()));
        };
        tx.send(ToStdin::Line(line)).map_err(|_| AgentError::Answer("the run has ended".into()))?;
        said.waiting.push((uuid.to_string(), text.to_string()));
        Ok(())
    }

    /// HT-63: the uuids of the lines written with `say` that the CLI echoed, so took in, in the order it did.
    pub fn taken(&self) -> Vec<String> {
        self.said.lock().map(|s| s.taken.clone()).unwrap_or_default()
    }

    /// HT-63: the CLI echoed a user line (`StreamEvent::replayed`): the line written with that uuid, else (an echo without it, or
    /// with a uuid of the CLI's own) the first with that text, is taken in. The prompt's own echo matches none. HT-187: whether
    /// it was one of those lines.
    fn echoed(&self, uuid: Option<&str>, text: &str) -> bool {
        let Ok(mut s) = self.said.lock() else { return false };
        let at = uuid.and_then(|u| s.waiting.iter().position(|(id, _)| id == u))
            .or_else(|| s.waiting.iter().position(|(_, t)| t == text));
        if let Some(i) = at {
            let (id, _) = s.waiting.remove(i);
            s.taken.push(id);
        }
        at.is_some()
    }

    /// HT-63: whether a line written with `say` waits for its echo.
    pub fn lines_waiting(&self) -> bool {
        self.said.lock().is_ok_and(|s| !s.waiting.is_empty())
    }

    /// HT-187: the answer is over while its CLI stays for a background job: no line goes in with `say` any more, until
    /// `go_on`. False, and lines still go in, when one waits for its echo.
    pub fn rest(&self) -> bool {
        let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        said.resting = said.waiting.is_empty();
        said.resting
    }

    /// HT-187: `rest`, also when a line waits for its echo.
    pub fn rest_anyway(&self) {
        self.said.lock().unwrap_or_else(|e| e.into_inner()).resting = true;
    }

    /// HT-187: the next answer of this CLI is under way: lines go in again.
    pub fn go_on(&self) {
        self.said.lock().unwrap_or_else(|e| e.into_inner()).resting = false;
    }

    /// HT-187: whether a line can still go in: its CLI reads stdin, which isn't closed.
    pub fn reads(&self) -> bool {
        self.tx.is_some() && !self.said.lock().unwrap_or_else(|e| e.into_inner()).closed
    }

    /// HT-187: nothing more goes in: stdin closes, so a CLI that has nothing left to do ends.
    pub fn finish(&self) {
        self.close();
    }

    /// HT-187: asks the CLI to stop its background job `id`, without touching its answer or its other jobs. An error when its
    /// stdin is closed, or it is a CLI that can't.
    pub fn stop_job(&self, id: &str) -> Result<(), AgentError> {
        let cant = || AgentError::Answer("this run's background jobs can't be stopped one by one".into());
        let tx = self.tx.as_ref().ok_or_else(cant)?;
        let said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        if said.closed {
            return Err(AgentError::Answer("the run takes no more lines".into()));
        }
        let line = self.wire.as_ref().and_then(|w| w.stop_job(id)).ok_or_else(cant)?;
        tx.send(ToStdin::Line(line)).map_err(|_| AgentError::Answer("the run has ended".into()))
    }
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

/// HT-187: the limits of the answer a process gives, with what it used of them. A process gives one answer, whose time counts
/// from its start; one that stays for a background job (`spawn_kept`) may give more, each from zero (`begin`), and while it
/// only waits for the job no time counts.
#[derive(Clone)]
pub struct Pace {
    caps: Arc<std::sync::Mutex<Caps>>,
    /// The answer's tool calls so far.
    calls: Arc<std::sync::atomic::AtomicU32>,
    clock: Arc<tokio::sync::watch::Sender<Clock>>,
}

/// The time an answer used up to `since`, from when it counts again; None: it doesn't count now.
#[derive(Clone, Copy)]
struct Clock {
    used: Duration,
    since: Option<Instant>,
}

impl Pace {
    fn new(caps: Caps) -> Pace {
        let clock = Clock { used: Duration::ZERO, since: Some(Instant::now()) };
        Pace { caps: Arc::new(std::sync::Mutex::new(caps)), calls: Arc::default(), clock: Arc::new(tokio::sync::watch::Sender::new(clock)) }
    }

    /// A next answer of this process starts now, with these limits: its time and its tool calls count from zero.
    pub fn begin(&self, caps: Caps) {
        *self.caps.lock().unwrap_or_else(|e| e.into_inner()) = caps;
        self.calls.store(0, std::sync::atomic::Ordering::Relaxed);
        self.clock.send_replace(Clock { used: Duration::ZERO, since: Some(Instant::now()) });
    }

    fn caps(&self) -> Caps {
        *self.caps.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `n` more tool calls: whether the answer is past its limit.
    fn called(&self, n: u32) -> bool {
        self.calls.fetch_add(n, std::sync::atomic::Ordering::Relaxed).saturating_add(n) > self.caps().max_tool_calls
    }

    /// Time counts again.
    fn go_on(&self) {
        self.clock.send_if_modified(|c| {
            let stood = c.since.is_none();
            c.since.get_or_insert_with(Instant::now);
            stood
        });
    }

    /// The process only waits for a background job: no time counts until `go_on`. The reader says so as the turn ends; whoever
    /// reads the events does too, as `begin` may have come after that.
    pub fn rest(&self) {
        self.clock.send_if_modified(|c| match c.since.take() {
            Some(t) => { c.used += t.elapsed(); true }
            None => false,
        });
    }

    /// Resolves once the answer has used its time.
    async fn time_is_up(&self) {
        let mut clock = self.clock.subscribe();
        loop {
            let Clock { used, since } = *clock.borrow_and_update();
            let left = self.caps().max_time.saturating_sub(used);
            tokio::select! {
                _ = async { match since { Some(t) => sleep_after(t, left).await, None => std::future::pending().await } } => return,
                _ = clock.changed() => {}
            }
        }
    }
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
        self.stop_for(WHY_STOPPED);
    }

    /// HT-187: `stop`, with why in Hersir's log.
    pub fn stop_for(&self, why: &'static str) {
        let _ = self.why.set(why);
        self.notify.notify_one();
    }

    /// HT-187: SIGTERM to the run's process group at once (on Windows its job ends): Hersir is exiting, and what runs is only a
    /// background job, which its CLI ends with itself. `kill` follows for one that is still there a moment later.
    pub fn terminate(&self) {
        self.tree.end_for(End::Terminate, "Hersir is exiting, and only a background job of its run still ran");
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
    /// HT-16: the CLI's own result line (`Result`; not a text with a HERSIR_RESULT line): a run that asks has its stdin
    /// closed after it (`Exec::answers`).
    fn is_result_line(&self) -> bool;
    /// HT-16: a question whether a tool may run (`PermissionAsk`): its request id and the input the tool asked for.
    fn permission_ask(&self) -> Option<(&str, &Value)>;
    /// HT-63: the CLI's echo of a user line it took in from stdin (`ChatEvent::Replayed`): the line's uuid, if it gave one,
    /// and its text. None for every other event, and for runs that read no such echo.
    fn replayed(&self) -> Option<(Option<&str>, &str)> {
        None
    }
    /// HT-187: what the event says of the run's background jobs goes in `jobs`. Nothing for the events of a run that doesn't
    /// stay for them.
    fn track(&self, _jobs: &mut Jobs) {}
    /// HT-187: a next turn starts in a process whose last one was over (`ChatEvent::TurnStart`).
    fn turn_starts(&self) -> bool {
        false
    }
    /// HT-187: the turn's last message is in (`ChatEvent::TurnEnd`), before its result line or without one.
    fn turn_ends(&self) -> bool {
        false
    }
}

impl StreamEvent for RunEvent {
    fn parse(line: &str) -> Vec<Self> { crate::stream::parse_line(line) }
    fn is_tool_call(&self) -> bool { matches!(self, RunEvent::ToolUse { .. }) }
    fn is_result(&self) -> bool {
        matches!(self, RunEvent::Result { .. }) || matches!(self, RunEvent::Text { text } if crate::outcome::parse(text).is_some())
    }
    fn is_init(&self) -> bool { matches!(self, RunEvent::Init { .. }) }
    fn other(raw: String) -> Self { RunEvent::Other { raw_type: raw } }
    fn is_result_line(&self) -> bool { matches!(self, RunEvent::Result { .. }) }
    fn permission_ask(&self) -> Option<(&str, &Value)> {
        match self {
            RunEvent::PermissionAsk { request_id, input, .. } => Some((request_id, input)),
            _ => None,
        }
    }
}

impl StreamEvent for ChatEvent {
    fn track(&self, jobs: &mut Jobs) {
        jobs.see(self, 0);
    }
    fn turn_starts(&self) -> bool { matches!(self, ChatEvent::TurnStart) }
    fn turn_ends(&self) -> bool { matches!(self, ChatEvent::TurnEnd) }
    fn replayed(&self) -> Option<(Option<&str>, &str)> {
        match self {
            ChatEvent::Replayed { uuid, text } => Some((uuid.as_deref(), text)),
            _ => None,
        }
    }
    fn parse(line: &str) -> Vec<Self> { crate::chat_stream::parse_line(line) }
    fn is_tool_call(&self) -> bool { matches!(self, ChatEvent::ToolUse { .. }) }
    fn is_result(&self) -> bool {
        matches!(self, ChatEvent::Result { .. }) || matches!(self, ChatEvent::Text { text } if crate::outcome::parse(text).is_some())
    }
    fn is_init(&self) -> bool { matches!(self, ChatEvent::Init { .. }) }
    fn other(raw: String) -> Self { ChatEvent::Other { raw_type: raw } }
    fn is_result_line(&self) -> bool { matches!(self, ChatEvent::Result { .. }) }
    fn permission_ask(&self) -> Option<(&str, &Value)> {
        match self {
            ChatEvent::PermissionAsk { request_id, input, .. } => Some((request_id, input)),
            _ => None,
        }
    }
}

/// GA-221: whether the agent is done after `evs`, when it was `done` before them: a result says it is, a tool call after
/// it that it went on.
fn done_after<E: StreamEvent>(done: bool, evs: &[E]) -> bool {
    evs.iter().fold(done, |d, e| if e.is_tool_call() { false } else if e.is_result() { true } else { d })
}

/// HT-187: `done_after` for a process that stays for background jobs: its turns say where they end and start. What a subagent in
/// the background does between them is no turn.
fn over_after<E: StreamEvent>(over: bool, evs: &[E]) -> bool {
    evs.iter().fold(over, |o, e| if e.turn_starts() { false } else { o || e.turn_ends() || e.is_result_line() })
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

/// Claude Code's stream-json, one line at a time (task runs and chat turns). HT-100: its wire (`wires::claude::ClaudeWire`),
/// a fresh one each time it is named, as the plain value it was before.
#[allow(non_upper_case_globals)]
pub const ClaudeLines: ClaudeWire = ClaudeWire::new();

pub struct RunHandle<E = RunEvent> {
    pub pid: u32,
    /// Closed after the final `other("exit:<code>")` event.
    pub events: mpsc::Receiver<E>,
    pub stop: StopHandle,
    /// HT-16: answers the run's questions whether a tool may run (`PermissionAsk` events), when it asks (`Exec::answers`).
    pub answers: Answers,
    /// HT-187: the limits of its answer: for a process that stays for a background job, each next one begins here.
    pub pace: Pace,
}

impl<E> RunHandle<E> {
    /// HT-16: replies to the run's question `request_id` (`Answers::answer`).
    pub fn answer(&self, request_id: &str, answer: Answer) -> Result<(), AgentError> {
        self.answers.answer(request_id, answer)
    }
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
    spawn_exec(&args.exec(), cwd, log_path, caps, ClaudeWire::new())
}

/// Any CLI, talked to through its `wire` (HT-100): after `exec.stdin` its `open` lines go in, after each line of its output
/// what the wire's `Out` says (lines to write, stdin to close), and on Stop (or a cap) its `stop` lines before the signals.
/// stdin stays open after that when the run asks (`Exec::answers`) or the wire wrote `open` lines (it talks), until the
/// CLI's result line or an `Out` that closes it; else it closes once `exec.stdin` is in. Must be called inside a Tokio
/// runtime. With `exec.slice` it starts in a scope of its own in that slice (with the slice's limit per run, if it has
/// one), the events get an `OOM_KILL` marker each
/// time Linux ends a process in it at a limit, and at its end what it left in its scope ends too, each process with a
/// `LEFTOVER` marker. GA-266: it gets Gizai's environment without the variables with a secret's name, but for its
/// CLI's own and those `exec.env` sets (`run_env::left_out`); its MCP config (`exec.mcp_config`) is deleted once its
/// init line is in, and in any case when it has ended, or now when it can't be started.
pub fn spawn_exec<E: StreamEvent, W: Wire<E>>(exec: &Exec, cwd: &Path, log_path: &Path, caps: Caps, wire: W)
    -> Result<RunHandle<E>, AgentError> {
    spawn_with(exec, cwd, log_path, caps, wire, false)
}

/// HT-187: `spawn_exec` for a chat answer whose CLI may stay after its turn for a background job (Claude Code's Bash in the
/// background), and give more answers meanwhile. Until a first job runs all is as with `spawn_exec`. From then on stdin stays
/// open after a result line until `Answers::finish`, the CLI isn't ended for being quiet (`Caps::after_result`) while a job
/// runs, and each turn has its own time and tool calls (`Pace`).
pub fn spawn_kept<E: StreamEvent, W: Wire<E>>(exec: &Exec, cwd: &Path, log_path: &Path, caps: Caps, wire: W)
    -> Result<RunHandle<E>, AgentError> {
    spawn_with(exec, cwd, log_path, caps, wire, true)
}

fn spawn_with<E: StreamEvent, W: Wire<E>>(exec: &Exec, cwd: &Path, log_path: &Path, caps: Caps, mut wire: W, keep: bool)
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
    // The prompt goes in on stdin, then stdin closes so the CLI starts. HT-16: a run that asks keeps it open for the
    // answers to its questions until its result line (the reader closes it then), so its CLI ends after that. HT-100: the
    // wire's first lines follow the prompt, and a wire that has such lines talks, so stdin stays open for it too.
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let prompt = exec.stdin.clone().into_bytes();
    let first = wire.open();
    let wire = Arc::new(std::sync::Mutex::new(wire));
    let (answers, mut to_stdin) = if exec.answers || !first.is_empty() {
        let (tx, rx) = mpsc::unbounded_channel();
        let writes: Arc<dyn Writes> = Arc::new(Shared::<W, E>(wire.clone(), std::marker::PhantomData));
        (Answers { tx: Some(tx), open: Arc::default(), said: Arc::default(), wire: Some(writes) }, Some(rx))
    } else {
        (Answers::default(), None)
    };
    tokio::spawn(async move {
        let _ = stdin.write_all(&prompt).await;
        for line in &first {
            let _ = stdin.write_all(line.as_bytes()).await;
        }
        if let Some(rx) = &mut to_stdin {
            let _ = stdin.flush().await;
            while let Some(ToStdin::Line(line)) = rx.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
        }
        let _ = stdin.shutdown().await;
    });

    let (tx, rx) = mpsc::channel::<E>(512);
    let stop = Arc::new(Notify::new());
    let why: Arc<std::sync::OnceLock<&'static str>> = Arc::default();
    // GA-221: since when the CLI has been quiet while the agent is done, from the reader to the waiter.
    let (quiet, quiet_rx) = tokio::sync::watch::channel::<Option<Instant>>(None);
    let pace = Pace::new(caps);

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
        let answers = answers.clone();
        let wire = wire.clone();
        let pace = pace.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            // HT-187: the CLI's background jobs, for one that may stay for them (`keep`)
            let mut jobs = Jobs::default();
            let mut capped = false;
            let mut done = false;
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = writeln!(log, "{line}");
                // HT-100: the wire's lock only while it reads the line, never with another lock taken
                let Out { events: evs, write, close } = wire.lock().unwrap_or_else(|e| e.into_inner()).line(&line);
                // GA-266: the CLI has read its MCP config by its init line, so it goes before the run hears of that line.
                if evs.iter().any(E::is_init) && let Ok(mut c) = config.lock() {
                    c.delete();
                }
                // HT-16: a question waits for its answer before the run hears of it; after the result line stdin closes.
                for (id, _) in evs.iter().filter_map(E::permission_ask) {
                    answers.asked(id);
                }
                if keep {
                    evs.iter().for_each(|e| e.track(&mut jobs));
                }
                // HT-187: once a job ran, the process may take more turns, and the one who reads the events closes stdin
                let kept = jobs.ever();
                // HT-63: a user line written during the answer that the CLI echoed is taken in
                let mut took = false;
                for (uuid, text) in evs.iter().filter_map(E::replayed) {
                    took |= answers.echoed(uuid, text);
                }
                // HT-100: what the wire writes after this line (the next request of its conversation, say), before stdin may
                // close below
                answers.write(write);
                if close {
                    answers.close();
                }
                if evs.iter().any(E::is_result_line) && !kept {
                    if answers.lines_waiting() {
                        // HT-63: Claude Code may take a line written late in a turn of its own after this result: stdin stays
                        // open for it, so that turn's questions can be answered too, and closes at the next result line, or
                        // after `ECHO_WAIT` when that line still waits.
                        let answers = answers.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(ECHO_WAIT).await;
                            if answers.lines_waiting() {
                                answers.close();
                            }
                        });
                    } else {
                        answers.close();
                    }
                }
                let was = done;
                if kept {
                    // HT-187: a turn starts: the message the CLI takes in after its last one, or a job that ended and woke it.
                    // Time counts from here (`Pace::begin` says when it is a next answer's) until the turn is over. Then no time
                    // counts: it waits for a job, or, without one, ends or is ended for being quiet.
                    if evs.iter().any(E::turn_starts) || (took && done) {
                        pace.go_on();
                    }
                    done = over_after(done && !took, &evs);
                    if done {
                        pace.rest();
                    }
                } else {
                    done = done_after(done, &evs);
                }
                // HT-187: what a subagent in the background calls between two turns counts for neither
                let calls = if kept && done && was { 0 } else { evs.iter().filter(|e| E::is_tool_call(e)).count() as u32 };
                for e in evs {
                    let _ = tx.send(e).await;
                }
                // While the agent is done, each line starts the quiet time again. HT-187: not while a background job runs.
                if done || was {
                    quiet.send_replace((done && !jobs.any()).then(Instant::now));
                }
                if calls > 0 && pace.called(calls) && !capped {
                    capped = true;
                    let _ = tx.send(E::other("cap_exceeded:tools".into())).await;
                    let _ = why.set(WHY_TOOL_CAP);
                    stop.notify_one();
                }
            }
            // HT-16: no answer can come in any more.
            answers.close();
            // What is still due when the output ends is no line from the CLI: it only says whether the agent is done.
            let evs = wire.lock().unwrap_or_else(|e| e.into_inner()).finish();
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
        let pace = pace.clone();
        tokio::spawn(async move {
            pace.time_is_up().await;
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
        let answers = answers.clone();
        tokio::spawn(async move {
            let status = tokio::select! {
                s = child.wait() => s,
                _ = stop.notified() => {
                    // HT-100: the wire's own way to stop the turn goes first (none for Claude Code), then the signals as before
                    let last = wire.lock().unwrap_or_else(|e| e.into_inner()).stop();
                    answers.write(last);
                    end_group(&tree, &mut child, why.get().copied().unwrap_or(WHY_STOPPED)).await
                }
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
            // HT-16: and no answer can reach it any more, also when its reader is cut off below.
            answers.close();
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

    Ok(RunHandle { pid, events: rx, stop: StopHandle { notify: stop, tree, scope, why }, answers, pace })
}
