//! Runs agents for tasks on their coding CLI (Claude Code, Codex, others): start (worktree, prompt, process), follow the stream, finish with
//! the gates, stop, and the queue that starts the cards of Auto columns. Usable without a Tauri app (tests): everything the
//! UI needs to hear goes through `AppState::notify`.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gizai_agents::cli::{self as agent_cli, Kind, RunFolder, TaskRun};
use gizai_agents::prepare::{self as prep, Prepare};
use gizai_agents::process::{self, Caps, StopHandle, StreamEvent};
use gizai_agents::prompt::{self, BaseInfo, RunLimits, TaskContext};
use gizai_agents::stream::RunEvent;
use gizai_agents::{claude_settings, outcome, redact, worktree};
use gizai_core::model::{Outcome, Project, Refusal, Task, TaskPatch};
use gizai_core::{builds_on, comments, housekeeping, ids, projects, runs as core_runs, settings, tasks, team, workflow};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;

/// Per-run limits Gizai enforces itself (Claude Code has no turn cap in print mode); Settings → Runs changes them.
pub const DEFAULT_MAX_RUN_MINUTES: u64 = 90;
pub const DEFAULT_MAX_RUN_TOOL_CALLS: u32 = 200;
/// The same per answer of the Chief (a chat answer, a board check, its look at an agent's question), which is short
/// work; Settings → Runs changes them too (Minutes and Tool calls per chat answer).
pub const DEFAULT_MAX_CHAT_MINUTES: u64 = 15;
pub const DEFAULT_MAX_CHAT_TOOL_CALLS: u32 = 60;
pub const DEFAULT_MAX_CONCURRENT: u32 = 3;
const BUFFER: usize = 500;
/// Why a run or chat answer ended when Hersir quit (logging out and SIGTERM included), and the note a chat shows. Runs
/// saved before the rename (GA-232) say "Stopped because Gizai quit.", which the board check reads the same way.
pub const STOPPED_BY_QUIT: &str = "Stopped because Hersir quit.";

/// What the UI hears about.
pub enum Note {
    RowsChanged(&'static str),
    /// GA-344: rows you changed in the window (a Tauri command, `commands::changed`): the same `rows-changed` as
    /// `RowsChanged`, but the desktop notifications don't look at the Inbox again for it, as they never did for your own
    /// change in the window.
    RowsChangedInWindow(&'static str),
    RunsChanged,
    /// A run's events since its last message, in `seq` order: at most one message every 50 ms per run (`stream`).
    RunEvents { run_id: String, events: Vec<SeqEvent> },
    /// What happened in a chat turn since its last message (text written, a tool called, a message saved): at most one
    /// message every 50 ms per chat, pieces of text one after the other joined (`stream`).
    ChatEvents { thread_id: String, events: Vec<crate::chat::ChatUiEvent> },
    /// A chat turn started or ended.
    ChatChanged,
    /// The release check or an update moved on (see `update`).
    UpdateChanged,
    /// The Editor's Update of a folder ended (see `editor`): the `editor-updated` event.
    EditorUpdated(gizai_agents::behind::EditorUpdated),
    /// A terminal opened, was renamed or closed, its shell ended or its busy program changed (see `terminal`): the
    /// `terminals-changed` event, with every open terminal.
    TerminalsChanged(Vec<gizai_agents::terminal::TerminalSession>),
    /// A snapshot started, took a step, ended or failed, or the backup settings changed (see `backups`): the
    /// `backups-changed` event, with the status.
    BackupsChanged(gizai_core::backups::BackupStatus),
    /// A restore started, took a step, was ready, failed or was cancelled, or its result was dismissed (see `restore`):
    /// the `restore-changed` event, with the status.
    RestoreChanged(gizai_core::restore::RestoreStatus),
    /// Hersir Cloud's account, plan or key changed, a cloud backup or a restore's download started, took a step or
    /// ended, or Cloud Backup's settings changed (see `cloud`): the `cloud-changed` event, with the status.
    CloudChanged(crate::cloud::CloudStatus),
    /// Use from other devices on this computer changed: its switch, its devices, their sessions, a pairing (see
    /// `remote`): the `remote-changed` event, with the status.
    RemoteChanged(crate::remote::RemoteStatus),
    /// The hosts this computer uses changed: paired, online, connected, offline, removed (see `remote`): the
    /// `hosts-changed` event.
    HostsChanged(Vec<crate::remote::Host>),
    /// GA-373: an event of the host the window shows (one of `remote::events::FORWARDED`), under its own name, as that
    /// host sent it. Never sent on to this computer's own devices.
    Forwarded { name: String, payload: serde_json::Value },
    /// HT-136: the account's workspaces, one opened or closed here, a project shared or no longer, a role (see
    /// `workspaces`): the `workspaces-changed` event, without a payload.
    WorkspacesChanged,
    /// HT-136: what waits to go to Hersir Cloud changed: sent, refused, tried again or dropped (see `workspaces`): the
    /// `outbox-changed` event, with the outbox's items.
    OutboxChanged(Vec<gizai_core::cloud_share::OutboxItem>),
    /// HT-140: a shared card was taken or released here, another computer holds one, a run's claim was renewed, released or
    /// lost (see `claims`): the `claims-changed` event, with the card's id (null: several).
    ClaimsChanged(Option<String>),
    /// HT-171: you were removed from a workspace (see `workspaces::removed`): the `workspace-removed` event, with its name
    /// (TC06's "You were removed from Yotech").
    WorkspaceRemoved(String),
}

impl Note {
    /// The window's event for this note: its name and payload, as the window's `listen` gets them.
    pub fn event(&self) -> (std::borrow::Cow<'static, str>, serde_json::Value) {
        use serde_json::{Value, json, to_value};
        let value = |v: Result<Value, serde_json::Error>| v.unwrap_or(Value::Null);
        match self {
            Note::RowsChanged(table) | Note::RowsChangedInWindow(table) => ("rows-changed".into(), json!({ "table": table })),
            Note::RunsChanged => ("runs-changed".into(), Value::Null),
            Note::RunEvents { run_id, events } => ("run-events".into(), json!({ "runId": run_id, "events": events })),
            // each event names its chat too, as the page's ChatEvent has it
            Note::ChatEvents { thread_id, events } => {
                let events: Vec<Value> = events.iter().map(|event| {
                    let mut v = to_value(event).unwrap_or_default();
                    v["threadId"] = Value::String(thread_id.clone());
                    v
                }).collect();
                ("chat-events".into(), json!({ "threadId": thread_id, "events": events }))
            }
            Note::ChatChanged => ("chat-changed".into(), Value::Null),
            Note::UpdateChanged => ("update-changed".into(), Value::Null),
            Note::EditorUpdated(ended) => ("editor-updated".into(), value(to_value(ended))),
            Note::TerminalsChanged(list) => ("terminals-changed".into(), value(to_value(list))),
            Note::BackupsChanged(status) => ("backups-changed".into(), value(to_value(status))),
            Note::RestoreChanged(status) => ("restore-changed".into(), value(to_value(status))),
            Note::CloudChanged(status) => ("cloud-changed".into(), value(to_value(status))),
            Note::RemoteChanged(status) => ("remote-changed".into(), value(to_value(status))),
            Note::HostsChanged(hosts) => ("hosts-changed".into(), value(to_value(hosts))),
            Note::Forwarded { name, payload } => (name.clone().into(), payload.clone()),
            Note::WorkspacesChanged => ("workspaces-changed".into(), Value::Null),
            Note::OutboxChanged(items) => ("outbox-changed".into(), value(to_value(items))),
            Note::ClaimsChanged(task_id) => ("claims-changed".into(), value(to_value(task_id))),
            Note::WorkspaceRemoved(name) => ("workspace-removed".into(), json!({ "name": name })),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeqEvent {
    pub seq: u64,
    pub event: RunEvent,
}

struct Live {
    task_id: String,
    agent_id: String,
    stop: StopHandle,
    events: Vec<SeqEvent>,
    next_seq: u64,
    /// HT-19: the agent's name, for its questions under Waiting for you.
    agent_name: String,
    /// HT-19: answers the run's questions (a Claude Code run asks before a tool its settings don't allow).
    answers: process::Answers,
    /// HT-19: its questions that wait for your answer, the oldest first.
    asks: Vec<Ask>,
}

/// HT-19: a question of a live run whether a tool may run, as it waits for your answer (`RunEvent::PermissionAsk`).
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub request_id: String,
    pub tool: String,
    pub input: Value,
    /// Claude Code's own suggestions for Always allow, as it gave them.
    pub suggestions: Vec<Value>,
    /// When it came (ms).
    pub since: i64,
}

impl Ask {
    /// The command a Bash question asks to run (HT-108: or Codex's `Shell`, `wires::codex::SHELL`); None for another tool.
    pub fn command(&self) -> Option<String> {
        (self.tool == "Bash" || self.tool == gizai_agents::wires::codex::SHELL)
            .then(|| self.input.get("command").and_then(Value::as_str).map(|c| c.trim().to_string()))
            .flatten().filter(|c| !c.is_empty())
    }

    /// What it asks in one line: the command, else the tool and what it is for (`Write /w/src/a.rs`,
    /// `WebFetch https://docs.rs`), else the tool and its input (cut at 300 characters).
    pub fn what(&self) -> String {
        if let Some(c) = self.command() {
            return c;
        }
        let field = ["file_path", "notebook_path", "path", "url", "query", "pattern"].iter()
            .find_map(|k| self.input.get(*k).and_then(Value::as_str)).map(str::trim).filter(|s| !s.is_empty());
        let detail = match field {
            Some(f) => f.to_string(),
            None if self.input.as_object().is_some_and(|o| o.is_empty()) || self.input.is_null() => String::new(),
            None => self.input.to_string(),
        };
        let line = if detail.is_empty() { self.tool.clone() } else { format!("{} {detail}", self.tool) };
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() > 300 { line.chars().take(299).collect::<String>() + "…" } else { line }
    }

    /// The head of its block under Waiting for you: "Backend Agent asks to run a command", "QA Agent asks to use Write".
    pub fn title(&self, agent: &str) -> String {
        if self.command().is_some() { format!("{agent} asks to run a command") } else { format!("{agent} asks to use {}", self.tool) }
    }
}

/// HT-19: a live run's question that waits for your answer, with its run, card and agent (`waiting::entries`).
#[derive(Debug, Clone)]
pub struct OpenAsk {
    pub run_id: String,
    pub task_id: String,
    pub agent_name: String,
    pub ask: Ask,
}

#[derive(Default)]
pub struct RunManager {
    live: Mutex<HashMap<String, Live>>,
    /// Each Claude Code CLI's model list (by CLI id), asked once and kept for a while.
    models: Mutex<HashMap<String, (Instant, Vec<gizai_agents::models::ModelOption>)>>,
    stopped: Mutex<HashSet<String>>,
    /// Set while Gizai quits: no new runs start.
    closing: AtomicBool,
    /// Cards whose run is starting (claimed, their worktree being made and prepared): one start at a time per card. With
    /// the agent whose run it will be ("" until the start has chosen it), counted with the live runs against the run
    /// limits (`under_way`); None for a person's start by hand (GA-111), which isn't a run.
    starting: std::sync::Arc<Mutex<HashMap<String, Option<String>>>>,
    /// Agents that stopped taking cards from the queue (`pull`) after a start that couldn't work or a run
    /// that failed, with why (the first failure's). It is asked before every start, and only the failure that paused the
    /// agent holds its card: a card started just before goes back to waiting when it fails the same way, so one missing
    /// login holds one card, not the whole queue. The pause ends when a person starts the agent (Run or Continue), edits
    /// it or sets it active on the Team page, or when Gizai starts again.
    pull_paused: Mutex<HashMap<String, String>>,
    /// One pull of the queue at a time: two runs ending together don't give an agent more cards than it may work on.
    pulling: tokio::sync::Mutex<()>,
    /// Since when the start check has been waiting for memory, and why (GA-202, `run_memory::wait_reason`).
    pub(crate) memory_wait: Mutex<Option<(i64, String)>>,
    /// Since when the start check has held cards the queue would start because this computer is busy, and why (GA-369,
    /// `run_cpu::busy_reason`).
    pub(crate) busy_wait: Mutex<Option<(i64, String)>>,
    /// The cards whose activity said so in this busy spell (`run_cpu::note_waiting`), each once.
    pub(crate) busy_noted: Mutex<HashSet<String>>,
    /// The runs' previews (GA-182): each run's block of ports, and its preview's tree while it runs.
    pub(crate) previews: crate::screenshots::Previews,
    /// GA-221: how long a run's or a chat answer's CLI may stay quiet once the agent is done before Gizai ends it
    /// (`Caps::after_result`). None: `process::AFTER_RESULT`; a test shortens it (`set_after_result`).
    after_result: Mutex<Option<Duration>>,
}

impl RunManager {
    /// The CLIs changed: ask for model lists again.
    pub fn forget_models(&self) {
        self.models.lock().unwrap().clear();
    }

    /// GA-221: `Caps::after_result` for the runs and chat answers that start from now on.
    pub fn after_result(&self) -> Duration {
        self.after_result.lock().unwrap().unwrap_or(process::AFTER_RESULT)
    }

    /// Tests: another wait than `process::AFTER_RESULT` for the runs and chat answers that start from now on.
    pub fn set_after_result(&self, wait: Duration) {
        *self.after_result.lock().unwrap() = Some(wait);
    }
}

/// Why the agent's pull is paused, if it is (see `RunManager::pull_paused`).
pub fn pull_paused(st: &AppState, agent_id: &str) -> Option<String> {
    st.runs.pull_paused.lock().unwrap().get(agent_id).cloned()
}

/// Every agent whose pull is paused, with why (the board check).
pub fn pull_paused_all(st: &AppState) -> HashMap<String, String> {
    st.runs.pull_paused.lock().unwrap().clone()
}

/// A person started, edited or reactivated the agent: it takes cards from the queue again.
pub fn resume_pull(st: &AppState, agent_id: &str) {
    st.runs.pull_paused.lock().unwrap().remove(agent_id);
}

/// Pauses the agent's pull. True when this paused it; false when an earlier failure already had (its reason stays).
fn pause_pull(st: &AppState, agent_id: &str, why: &str) -> bool {
    pause_pull_logged(st, agent_id, why, why)
}

/// `pause_pull`, with Hersir's log saying why in `logged`'s words rather than `why`'s: a worktree that couldn't be
/// prepared names a failed setup command there rather than shows its text, which `why` keeps (GA-281).
fn pause_pull_logged(st: &AppState, agent_id: &str, why: &str, logged: &str) -> bool {
    let mut paused = st.runs.pull_paused.lock().unwrap();
    if paused.contains_key(agent_id) {
        return false;
    }
    paused.insert(agent_id.to_string(), why.to_string());
    // after the lock is let go, so nothing in the line can poison it
    drop(paused);
    // Hersir's log gets the first line, without what looks like a secret (GA-281): further lines can be a failed
    // command's output, which stays on the card.
    eprintln!("hersir: agent {agent_id} stops taking cards until you start or edit it: {}", redact::hidden(redact::first_line(logged)));
    true
}

/// GA-212: why a run on the card waits for its project's Test runs at once (project settings), if it does: the card is in
/// a Testing column, and as many of the project's other cards in a Testing column have a run live or still starting.
fn test_runs_full(st: &AppState, task_id: &str) -> Option<String> {
    // The cards still starting first, then the live ones: a run is live before its card stops starting, so a start that
    // goes live meanwhile is in one of the two.
    let mut under_way = starting(st);
    under_way.extend(live(st).into_iter().map(|l| l.task_id));
    match workflow::test_runs_full(&st.db, task_id, &under_way) {
        Ok(full) => full.map(|f| f.message()),
        Err(e) => {
            eprintln!("hersir: checking Test runs at once for card {task_id} failed: {e}");
            None
        }
    }
}

/// Whether the queue may start another card for the agent now: Gizai isn't quitting, agents aren't
/// paused in Settings and the agent's pull isn't paused. Asked again before each start.
fn takes_cards(st: &AppState, agent_id: &str) -> bool {
    !is_closing(st) && !settings::get::<bool>(&st.db, "agents_paused").ok().flatten().unwrap_or(false) && pull_paused(st, agent_id).is_none()
}

/// Set to 1 for Hersir to start with its agents paused (Settings → Agents), at every start with it: a test Hersir on
/// real repositories, whose Chief chats but whose agents take no card until you resume them.
pub const PAUSE_ENV: &str = "HERSIR_PAUSE_AGENTS";

pub(crate) fn pause_at_start(db: &gizai_core::db::Db) {
    if gizai_agents::env::var(PAUSE_ENV).is_some_and(|v| v.trim() == "1")
        && let Err(e) = settings::set(db, "agents_paused", &true)
    {
        eprintln!("hersir: pausing the agents ({PAUSE_ENV}=1) failed: {e}");
    }
}

/// Held while a card's run starts: the card is claimed (`RunManager::starting`).
pub(crate) struct Starting {
    cards: std::sync::Arc<Mutex<HashMap<String, Option<String>>>>,
    task_id: String,
}

impl Starting {
    /// Claims the card when nothing starts on it yet: for a run of `agent` (Some("") while the start still chooses it), or
    /// None for a person's start by hand.
    fn take(st: &AppState, task_id: &str, agent: Option<&str>) -> Option<Starting> {
        let cards = st.runs.starting.clone();
        let taken = {
            let mut claimed = cards.lock().unwrap();
            !claimed.contains_key(task_id) && claimed.insert(task_id.to_string(), agent.map(str::to_string)).is_none()
        };
        taken.then(|| Starting { cards, task_id: task_id.to_string() })
    }

    /// The agent whose run it is, once the start has chosen it.
    fn for_agent(&self, agent: &str) {
        if let Some(a) = self.cards.lock().unwrap().get_mut(&self.task_id) {
            *a = Some(agent.to_string());
        }
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        self.cards.lock().unwrap().remove(&self.task_id);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRun {
    pub run_id: String,
    pub task_id: String,
    pub agent_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub run_id: String,
    pub status: String,
    pub outcome: Option<String>,
    pub cost_usd_micros: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub claude_bin: Option<String>,
    /// Read-only.
    #[serde(default)]
    pub data_dir: String,
    pub max_concurrent_runs: u32,
    /// Memory for agent runs (GA-202), in GB: all agent runs together. Half of this computer's memory until someone sets
    /// it (`run_memory::default_gb`); 2 GB up to the computer's memory. None (left out) keeps what was saved.
    #[serde(default)]
    pub runs_memory_gb: Option<u32>,
    /// Memory per run (GA-277), in GB: one run at most, its agent and everything it starts. Half of Memory for agent runs
    /// until someone sets it, and it follows that (`run_memory::per_run_default_gb`); 2 GB up to Memory for agent runs.
    /// `get_settings` gives what a run gets now, never more than Memory for agent runs. None (left out), or the value
    /// `get_settings` gave (`runs_memory_per_run_shown_gb`), keeps what was saved (`run_memory::per_run_change`).
    #[serde(default)]
    pub runs_memory_per_run_gb: Option<u32>,
    /// Memory per run as `get_settings` gave it, which the page sends back as it came: a save whose Memory per run is
    /// still this value didn't change it, also when another save changed it since. None (an older page): compared with
    /// what `get_settings` gives now.
    #[serde(default)]
    pub runs_memory_per_run_shown_gb: Option<u32>,
    /// Read-only: this computer's memory in GB (0 when the system doesn't say), for the hint under it.
    #[serde(default)]
    pub computer_memory_gb: u32,
    /// Read-only: whether the system enforces Memory for agent runs (Linux with a systemd user session). Elsewhere Gizai
    /// only waits for free memory before it starts a run.
    #[serde(default)]
    pub runs_memory_enforced: bool,
    /// CPU for agents (GA-369), in cores: all agents' work together. All of this computer's cores but a quarter, at
    /// least 2 left free, until someone sets it (`run_cpu::default_cores`: 12 of 16); 1 up to the computer's cores. None
    /// (left out) keeps what was saved.
    #[serde(default)]
    pub runs_cpu_cores: Option<u32>,
    /// Read-only: this computer's cores (logical processors), for the hint under it.
    #[serde(default)]
    pub computer_cores: u32,
    /// Read-only: how the system holds CPU for agents (`run_cpu::cap_kind`): "slice" (Linux), "job" (Windows), or why
    /// there is no cap: "macos", "no_slice" (Linux without a systemd user session), "no_cpu" (the slice lacks the cpu
    /// controller).
    #[serde(default)]
    pub runs_cpu_cap: String,
    /// Read-only (GA-369): the controllers the agent runs' slice lacks: "cpu" (agents' CPU weight and cap) and "io"
    /// (their disk priority); and the one command that turns them on (`run_cpu::fix`), which needs sudo, for Run this
    /// for me. Empty and None when nothing is missing, and without the slice.
    #[serde(default)]
    pub runs_missing_controllers: Vec<String>,
    #[serde(default)]
    pub runs_controllers_fix: Option<String>,
    #[serde(default)]
    pub agents_paused: bool,
    /// HT-64: Hersir watches the boards: it wakes a project's Coordinator on what happens on its board (`board::tick_all`).
    /// True by default; false starts no board checks at all.
    #[serde(default = "default_watch_boards")]
    pub watch_boards: bool,
    /// Claude Code stops a run once it has spent this much; None = no limit.
    #[serde(default)]
    pub max_run_usd: Option<f64>,
    /// Gizai stops a run after this long…
    #[serde(default = "default_minutes")]
    pub max_run_minutes: u64,
    /// …or after this many tool calls.
    #[serde(default = "default_tool_calls")]
    pub max_run_tool_calls: u32,
    /// Gizai stops an answer of the Chief (a chat answer, a board check, its look at an agent's question) after this
    /// long…
    #[serde(default = "default_chat_minutes")]
    pub max_chat_minutes: u64,
    /// …or after this many tool calls.
    #[serde(default = "default_chat_tool_calls")]
    pub max_chat_tool_calls: u32,
    /// The GitHub CLI (gh) that opens and follows pull requests with your GitHub login; None = found when needed.
    #[serde(default)]
    pub gh_bin: Option<String>,
    /// How Open pull request and Push branch reach GitHub: "ssh" (your SSH keys, the default) or "https" (gh's login).
    #[serde(default = "default_push_over")]
    pub push_over: String,
    /// Desktop notifications, a switch per kind (Settings → Notifications); all on by default.
    #[serde(default)]
    pub notifications: crate::notifications::Switches,
    /// Settings → General → Editor folders (GA-107): the Editor may open every folder in these. `~/Herd` until you set
    /// your own (`gizai_core::editor::roots`).
    #[serde(default = "default_editor_roots")]
    pub editor_roots: Vec<String>,
    /// Settings → Runs → Screenshots (GA-182, contract CP): Screenshots per run, 12 (1–30). Each of these is
    /// always given by `get_settings`; None (left out) keeps what was saved.
    #[serde(default)]
    pub screenshots_per_run: Option<u32>,
    /// Largest screenshot in MB, 10 (1–50).
    #[serde(default)]
    pub screenshot_max_mb: Option<u32>,
    /// Keep per card: a card's newest sets, 3 (1–20).
    #[serde(default)]
    pub screenshots_keep_sets: Option<u32>,
    /// Delete a finished card's screenshots after this many days in Done or Cancelled, 30 (0–365; 0 keeps them).
    #[serde(default)]
    pub screenshots_keep_days: Option<u32>,
    /// Preview ports, 47100 to 47999 (1024–65535): at least ten for each run at once.
    #[serde(default)]
    pub preview_port_from: Option<u32>,
    #[serde(default)]
    pub preview_port_to: Option<u32>,
    /// HT-116: Settings → Data: an idle card's worktree (in no work column, untouched) goes after this many days, 14 (0–365;
    /// 0 keeps them). Always given by `get_settings`; None (left out) keeps what was saved.
    #[serde(default)]
    pub worktree_idle_days: Option<u32>,
    /// HT-116: Settings → Data: worktrees per project, 10 (1–100).
    #[serde(default)]
    pub worktree_cap: Option<u32>,
}

fn default_minutes() -> u64 { DEFAULT_MAX_RUN_MINUTES }
fn default_editor_roots() -> Vec<String> { gizai_core::editor::DEFAULT_ROOTS.map(String::from).to_vec() }
fn default_tool_calls() -> u32 { DEFAULT_MAX_RUN_TOOL_CALLS }
fn default_chat_minutes() -> u64 { DEFAULT_MAX_CHAT_MINUTES }
fn default_chat_tool_calls() -> u32 { DEFAULT_MAX_CHAT_TOOL_CALLS }
fn default_push_over() -> String { "ssh".into() }
fn default_watch_boards() -> bool { true }

/// HT-64: Settings → Runs → watch the boards (`Settings::watch_boards`), as saved; true until someone turns it off.
pub fn watch_boards(st: &AppState) -> bool {
    settings::get::<bool>(&st.db, WATCH_BOARDS).ok().flatten().unwrap_or(true)
}

/// The setting `watch_boards` is saved under.
const WATCH_BOARDS: &str = "watch_boards";

pub fn get_settings(st: &AppState) -> Settings {
    let shots = gizai_core::screenshots::limits(&st.db);
    let trees = gizai_core::worktrees::limits(&st.db);
    let per_run = crate::run_memory::per_run_gb(st);
    Settings {
        claude_bin: settings::get(&st.db, "claude_bin").ok().flatten(),
        data_dir: st.data_dir.display().to_string(),
        max_concurrent_runs: settings::get(&st.db, "max_concurrent_runs").ok().flatten().unwrap_or(DEFAULT_MAX_CONCURRENT),
        runs_memory_gb: Some(crate::run_memory::setting_gb(st)),
        runs_memory_per_run_gb: Some(per_run),
        runs_memory_per_run_shown_gb: Some(per_run),
        computer_memory_gb: crate::run_memory::computer_gb().unwrap_or(0),
        runs_memory_enforced: st.run_memory.enforced(),
        runs_cpu_cores: Some(crate::run_cpu::setting(st)),
        computer_cores: crate::run_cpu::computer_cores(),
        runs_cpu_cap: crate::run_cpu::cap_kind(st).to_string(),
        runs_missing_controllers: crate::run_cpu::missing(st),
        runs_controllers_fix: crate::run_cpu::fix(st),
        agents_paused: settings::get(&st.db, "agents_paused").ok().flatten().unwrap_or(false),
        watch_boards: watch_boards(st),
        max_run_usd: settings::get(&st.db, "max_run_usd").ok().flatten(),
        max_run_minutes: settings::get(&st.db, "max_run_minutes").ok().flatten().unwrap_or(DEFAULT_MAX_RUN_MINUTES),
        max_run_tool_calls: settings::get(&st.db, "max_run_tool_calls").ok().flatten().unwrap_or(DEFAULT_MAX_RUN_TOOL_CALLS),
        max_chat_minutes: settings::get(&st.db, "max_chat_minutes").ok().flatten().unwrap_or(DEFAULT_MAX_CHAT_MINUTES),
        max_chat_tool_calls: settings::get(&st.db, "max_chat_tool_calls").ok().flatten().unwrap_or(DEFAULT_MAX_CHAT_TOOL_CALLS),
        gh_bin: settings::get(&st.db, "gh_bin").ok().flatten(),
        push_over: crate::github::push_over_name(st),
        notifications: crate::notifications::switches(&st.db),
        editor_roots: gizai_core::editor::roots(&st.db),
        screenshots_per_run: Some(shots.per_run),
        screenshot_max_mb: Some(shots.max_mb),
        screenshots_keep_sets: Some(shots.keep_sets),
        screenshots_keep_days: Some(shots.keep_days),
        preview_port_from: Some(shots.port_from),
        preview_port_to: Some(shots.port_to),
        worktree_idle_days: Some(trees.idle_days),
        worktree_cap: Some(trees.cap),
    }
}

pub fn save_settings(st: &AppState, s: &Settings) -> Result<(), String> {
    if !(1..=20).contains(&s.max_concurrent_runs) {
        return Err("allow between 1 and 20 runs at once".into());
    }
    if let Some(gb) = s.runs_memory_gb {
        crate::run_memory::check(gb)?;
    }
    if let Some(cores) = s.runs_cpu_cores {
        crate::run_cpu::check(cores)?;
    }
    // GA-277: Memory per run, checked against Memory for agent runs as this save leaves it
    let runs_gb = s.runs_memory_gb.unwrap_or_else(|| crate::run_memory::setting_gb(st));
    let per_run = crate::run_memory::per_run_change(st, s.runs_memory_per_run_gb, s.runs_memory_per_run_shown_gb, runs_gb)?;
    if matches!(s.max_run_usd, Some(v) if v <= 0.0) {
        return Err("a spending limit must be more than $0".into());
    }
    if !(5..=480).contains(&s.max_run_minutes) {
        return Err("a run may last between 5 and 480 minutes".into());
    }
    if !(20..=2000).contains(&s.max_run_tool_calls) {
        return Err("a run may make between 20 and 2000 tool calls".into());
    }
    if !(5..=240).contains(&s.max_chat_minutes) {
        return Err("a chat answer may last between 5 and 240 minutes".into());
    }
    if !(20..=500).contains(&s.max_chat_tool_calls) {
        return Err("a chat answer may make between 20 and 500 tool calls".into());
    }
    if !crate::github::PUSH_OVER_NAMES.contains(&s.push_over.as_str()) {
        return Err("pushes go over ssh or https".into());
    }
    let editor_roots = gizai_core::editor::clean_roots(&s.editor_roots, &gizai_core::folders::Places::without_checkouts(&st.db)).map_err(|e| e.to_string())?;
    // Settings → Runs → Screenshots (GA-182): a value left out keeps what was saved; one outside its range is
    // refused with why, and nothing changes.
    let saved = gizai_core::screenshots::limits(&st.db);
    let shots = gizai_core::screenshots::Limits {
        per_run: s.screenshots_per_run.unwrap_or(saved.per_run), max_mb: s.screenshot_max_mb.unwrap_or(saved.max_mb),
        keep_sets: s.screenshots_keep_sets.unwrap_or(saved.keep_sets), keep_days: s.screenshots_keep_days.unwrap_or(saved.keep_days),
        port_from: s.preview_port_from.unwrap_or(saved.port_from), port_to: s.preview_port_to.unwrap_or(saved.port_to),
    };
    gizai_core::screenshots::check_limits(&shots, s.max_concurrent_runs)?;
    // HT-116: Settings → Data's two, the same way
    let saved_trees = gizai_core::worktrees::limits(&st.db);
    let trees = gizai_core::worktrees::Limits {
        idle_days: s.worktree_idle_days.unwrap_or(saved_trees.idle_days), cap: s.worktree_cap.unwrap_or(saved_trees.cap),
    };
    gizai_core::worktrees::check_limits(&trees)?;
    let bin = s.claude_bin.as_ref().map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    settings::set(&st.db, "claude_bin", &bin).map_err(|e| e.to_string())?;
    let gh = s.gh_bin.as_ref().map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    settings::set(&st.db, "gh_bin", &gh).map_err(|e| e.to_string())?;
    settings::set(&st.db, "max_concurrent_runs", &s.max_concurrent_runs).map_err(|e| e.to_string())?;
    settings::set(&st.db, "agents_paused", &s.agents_paused).map_err(|e| e.to_string())?;
    settings::set(&st.db, WATCH_BOARDS, &s.watch_boards).map_err(|e| e.to_string())?;
    settings::set(&st.db, "max_run_usd", &s.max_run_usd).map_err(|e| e.to_string())?;
    settings::set(&st.db, "max_run_minutes", &s.max_run_minutes).map_err(|e| e.to_string())?;
    settings::set(&st.db, "max_run_tool_calls", &s.max_run_tool_calls).map_err(|e| e.to_string())?;
    settings::set(&st.db, "max_chat_minutes", &s.max_chat_minutes).map_err(|e| e.to_string())?;
    settings::set(&st.db, "max_chat_tool_calls", &s.max_chat_tool_calls).map_err(|e| e.to_string())?;
    crate::github::save_push_over(st, &s.push_over)?;
    crate::notifications::save_switches(&st.db, &s.notifications)?;
    settings::set(&st.db, gizai_core::editor::ROOTS, &editor_roots).map_err(|e| e.to_string())?;
    gizai_core::screenshots::save_limits(&st.db, &shots, s.max_concurrent_runs).map_err(|e| e.to_string())?;
    gizai_core::worktrees::save_limits(&st.db, &trees).map_err(|e| e.to_string())?;
    if let Some(gb) = s.runs_memory_gb {
        crate::run_memory::save(st, gb)?;
    }
    crate::run_memory::save_per_run(st, per_run)?;
    if let Some(cores) = s.runs_cpu_cores {
        crate::run_cpu::save(st, cores)?;
    }
    Ok(())
}

/// Whether `p` is a program this system runs (`gizai_agents::os::executable`): a file with an execute bit on Linux and
/// macOS, an `.exe`, `.cmd`… file on Windows.
pub(crate) fn executable(p: &Path) -> bool {
    gizai_agents::os::executable(p)
}

/// The program at the path `p` (a saved Claude Code or gh), when this system runs it. On Windows a path without its
/// extension is tried with PATHEXT's (`…\claude` → `…\claude.exe`).
pub(crate) fn program_at(p: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        return gizai_agents::os::find_in(p, &std::env::var_os("PATH").unwrap_or_default());
    }
    executable(Path::new(p)).then(|| PathBuf::from(p))
}

/// Finds `claude` the way a login shell would, then in the usual install places. Saves what it finds.
pub fn detect_claude(st: &AppState) -> Option<String> {
    let found = find_claude();
    if let Some(p) = &found {
        let _ = settings::set(&st.db, "claude_bin", p);
    }
    found
}

/// `detect_claude` without saving: where `claude` is installed, if it is. Linux: the way a login shell finds it, then
/// the usual install places. macOS: on PATH (Gizai took your login shell's at start, `shell_path`), then the usual
/// places. Windows: on PATH (`claude.exe`, or npm's `claude.cmd`), then where the native installer and npm put it.
pub fn find_claude() -> Option<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    if cfg!(windows) {
        let home = gizai_core::clis::home();
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from).filter(|a| a.is_absolute());
        let usual = [(!home.is_empty()).then(|| Path::new(&home).join(".local").join("bin").join("claude.exe")),
                     appdata.map(|a| a.join("npm").join("claude.cmd"))];
        return gizai_agents::os::find_in("claude", &path)
            .or_else(|| usual.into_iter().flatten().find(|p| executable(p)))
            .map(|p| p.display().to_string());
    }
    if cfg!(target_os = "macos") {
        let home = gizai_core::clis::home();
        return gizai_agents::os::find_in("claude", &path).map(|p| p.display().to_string()).or_else(|| {
            [".local/bin/claude", ".claude/local/claude"].iter().map(|rel| format!("{home}/{rel}"))
                .chain(["/opt/homebrew/bin/claude".to_string(), "/usr/local/bin/claude".to_string()])
                .find(|p| executable(Path::new(p)))
        });
    }
    let from_shell = std::process::Command::new("bash").args(["-lc", "command -v claude"]).output().ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|p| !p.is_empty() && executable(Path::new(p)));
    let home = std::env::var("HOME").unwrap_or_default();
    from_shell.or_else(|| {
        [".local/bin/claude", ".claude/local/claude", ".local/share/mise/installs/claude/latest/claude", ".npm-global/bin/claude"]
            .iter().map(|rel| format!("{home}/{rel}"))
            .chain(["/usr/local/bin/claude".to_string(), "/usr/bin/claude".to_string()])
            .find(|p| executable(Path::new(p)))
    })
}

/// The saved Claude Code path, `~` expanded as for the other CLIs; detected only when none was ever saved (a saved path
/// that has gone missing is reported, never silently replaced by another binary).
pub(crate) fn claude_bin(st: &AppState, bin_override: Option<String>) -> Result<PathBuf, String> {
    let bin = match bin_override {
        Some(b) => Some(b),
        None => match settings::get::<String>(&st.db, "claude_bin").ok().flatten() {
            Some(saved) => Some(saved),
            None => detect_claude(st),
        },
    };
    bin.map(|b| gizai_core::clis::expand_home(b.trim(), &gizai_core::clis::home())).as_deref().and_then(program_at)
        .ok_or_else(|| "Claude Code not found: set its path in Settings".into())
}

/// How long Claude Code's model list is kept before it is asked again.
const MODELS_TTL: Duration = Duration::from_secs(30 * 60);

/// The models this user's Claude Code offers (its /model list), kept for half an hour; `refresh` asks again.
pub async fn models(st: &AppState, refresh: bool) -> Result<Vec<gizai_agents::models::ModelOption>, String> {
    models_for(st, None, refresh).await
}

/// The same for one Claude Code CLI (another account can offer other models); None = the built-in Claude Code. HT-102: a
/// Codex CLI's models, with each one's own effort levels, as its app server lists them (`kinds::codex::probe`). Other kinds of
/// CLI have no list Gizai can ask for: empty.
pub async fn models_for(st: &AppState, cli_id: Option<&str>, refresh: bool) -> Result<Vec<gizai_agents::models::ModelOption>, String> {
    let cli = crate::clis::of_agent(st, cli_id)?;
    let listed = Kind::parse(cli.kind.trim()).map(|k| gizai_agents::kinds::row(k).models);
    if !matches!(listed, Some(gizai_agents::kinds::Models::Initialize | gizai_agents::kinds::Models::List)) {
        return Ok(vec![]);
    }
    if !refresh {
        if let Some((at, list)) = st.runs.models.lock().unwrap().get(&cli.id) {
            if at.elapsed() < MODELS_TTL {
                return Ok(list.clone());
            }
        }
    }
    let launch = crate::clis::launch(st, &cli, None)?;
    let cwd = st.data_dir.clone();
    let list = if listed == Some(gizai_agents::kinds::Models::List) {
        let exec = gizai_agents::kinds::codex::app_server(&launch.spec, launch.typed.clone());
        let probe = tokio::task::spawn_blocking(move || gizai_agents::kinds::codex::probe(&exec, &cwd, gizai_agents::kinds::codex::PROBE_LIMIT))
            .await.map_err(|e| e.to_string())??;
        if !probe.v2 {
            return Err(gizai_agents::kinds::codex::old_line(probe.version.as_deref()));
        }
        probe.models
    } else {
        gizai_agents::models::fetch_models_typed(&launch.spec.bin, &cwd, &launch.spec.env, launch.typed.as_ref()).await
            .map_err(|e| e.to_string())?
    };
    st.runs.models.lock().unwrap().insert(cli.id.clone(), (Instant::now(), list.clone()));
    Ok(list)
}

/// An agent works on the card now: a live run, or a run still getting its worktree ready. (One lock at a time.)
/// HT-140: the live run on the card here, if one is.
pub(crate) fn live_run_on(st: &AppState, task_id: &str) -> Option<String> {
    st.runs.live.lock().unwrap().iter().find(|(_, l)| l.task_id == task_id).map(|(id, _)| id.clone())
}

/// HT-140: whether the run is live here.
pub(crate) fn is_live(st: &AppState, run_id: &str) -> bool {
    st.runs.live.lock().unwrap().contains_key(run_id)
}

pub fn working_on(st: &AppState, task_id: &str) -> bool {
    let starting = st.runs.starting.lock().unwrap().contains_key(task_id);
    starting || st.runs.live.lock().unwrap().values().any(|l| l.task_id == task_id)
}

/// The cards whose run is getting its worktree ready now (with `live`, the cards of `working_on`).
pub fn starting(st: &AppState) -> Vec<String> {
    st.runs.starting.lock().unwrap().keys().cloned().collect()
}

/// GA-225: saves project `id` from the app (the project form, the Chief's update_project). When `input` moves it to
/// another team, its cards are held while it moves, as a start by hand holds its card, so no run starts on one of them
/// meanwhile; a card with a run live or starting refuses the move, and nothing changes (`projects::update_with`). True
/// when it moved.
pub fn update_project(st: &AppState, actor: &str, id: &str, input: gizai_core::model::ProjectInput) -> gizai_core::Result<bool> {
    let moves = match input.team_id.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(to) => projects::get(&st.db, id)?.team_id.as_deref() != Some(to),
        None => false,
    };
    if !moves {
        projects::update(&st.db, actor, id, input)?;
        return Ok(false);
    }
    let cards = projects::card_ids(&st.db, id)?;
    let mut held = Vec::with_capacity(cards.len());
    let mut under_way = vec![];
    for card in &cards {
        match Starting::take(st, card, None) {
            Some(hold) => held.push(hold),
            None => under_way.push(card.clone()),
        }
    }
    under_way.extend(st.runs.live.lock().unwrap().values().filter(|l| cards.contains(&l.task_id)).map(|l| l.task_id.clone()));
    projects::update_with(&st.db, actor, id, input, &under_way)?;
    drop(held);
    Ok(true)
}

/// The cards with a run under way (GA-191): live, or starting (claimed for a run, its worktree being made ready), of
/// `agent` or of every agent, each card once, without `except`. What the run limits count: since cards start side by
/// side, a claimed card holds its place before its run is live. A person's start by hand isn't a run.
fn under_way(st: &AppState, agent: Option<&str>, except: Option<&str>) -> usize {
    let mut cards: HashSet<String> = st.runs.live.lock().unwrap().values()
        .filter(|l| agent.is_none_or(|a| l.agent_id == a)).map(|l| l.task_id.clone()).collect();
    let starting: Vec<String> = st.runs.starting.lock().unwrap().iter()
        .filter(|(_, by)| by.as_deref().is_some_and(|by| agent.is_none_or(|a| a == by))).map(|(t, _)| t.clone()).collect();
    cards.extend(starting);
    if let Some(e) = except {
        cards.remove(e);
    }
    cards.len()
}

/// HT-25: the cards whose run is starting (claimed, their worktree being made ready), with the agent whose run it will be
/// ("" until the start has chosen it). A person's start by hand isn't a run and is left out.
pub fn starting_runs(st: &AppState) -> Vec<(String, String)> {
    st.runs.starting.lock().unwrap().iter().filter_map(|(t, by)| by.as_ref().map(|by| (t.clone(), by.clone()))).collect()
}

pub fn live(st: &AppState) -> Vec<LiveRun> {
    st.runs.live.lock().unwrap().iter()
        .map(|(id, l)| LiveRun { run_id: id.clone(), task_id: l.task_id.clone(), agent_id: l.agent_id.clone() })
        .collect()
}

/// HT-30: the newest step of a live run, as its tool call: "Edit: src/checkout/Shipping.tsx", or the tool alone when it
/// named nothing. None for a run that isn't live, or took no step yet (among its last `BUFFER` events).
pub fn latest_step(st: &AppState, run_id: &str) -> Option<String> {
    let live = st.runs.live.lock().unwrap();
    live.get(run_id)?.events.iter().rev().find_map(|e| match &e.event {
        RunEvent::ToolUse { name, summary } if summary.trim().is_empty() => Some(name.clone()),
        RunEvent::ToolUse { name, summary } => Some(format!("{name}: {}", summary.trim())),
        _ => None,
    })
}

/// The run's events: from memory while it is live (its last `BUFFER`), else re-read from its log. When housekeeping
/// removed the log (the run ended more than 30 days ago), a note says so.
pub fn events_for(st: &AppState, run_id: &str) -> Vec<SeqEvent> {
    let live = st.runs.live.lock().unwrap().get(run_id).map(|l| l.events.clone());
    live.unwrap_or_else(|| logged_events(st, run_id))
}

/// The window's `run_events` (GA-191): the run's events numbered after `after_seq` (all of them for None), at most the
/// last `BUFFER`, so a page that has a run's events up to a number asks only for the rest.
pub fn events_after(st: &AppState, run_id: &str, after_seq: Option<u64>) -> Vec<SeqEvent> {
    let mut events = events_for(st, run_id);
    if let Some(a) = after_seq {
        events.retain(|e| e.seq > a);
    }
    let cut = events.len().saturating_sub(BUFFER);
    events.split_off(cut)
}

/// A run's events as its log has them (a run that isn't live), numbered from 0.
fn logged_events(st: &AppState, run_id: &str) -> Vec<SeqEvent> {
    let Ok(run) = core_runs::get(&st.db, run_id) else { return vec![] };
    let events = match std::fs::read_to_string(&run.log_path) {
        // The limits Claude Code reported are for the Usage page, not the Run panel.
        Ok(text) => agent_cli::parse_log(&text).into_iter().filter(|e| !matches!(e, RunEvent::Limits { .. })).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
            && run.ended_at.unwrap_or(run.created_at) < ids::now_ms() - housekeeping::KEEP_LOGS_MS => {
            vec![RunEvent::Note { text: format!("Hersir keeps run logs for {} days, so this run's output is gone. Its summary, cost and commits stay.",
                                                housekeeping::KEEP_LOG_DAYS) }]
        }
        Err(_) => vec![],
    };
    events.into_iter().enumerate().map(|(i, event)| SeqEvent { seq: i as u64, event }).collect()
}

pub fn stop(st: &AppState, run_id: &str) {
    st.runs.stopped.lock().unwrap().insert(run_id.to_string());
    if let Some(l) = st.runs.live.lock().unwrap().get(run_id) {
        l.stop.stop();
    }
}

/// Which agent Run starts when none is picked: the card's agent assignee, else the first agent on its column
/// (`workflow::run_agent`). Without either, the message says to put an agent on the column.
fn choose_agent(st: &AppState, task_id: &str) -> Result<(String, String), String> {
    let t = tasks::get(&st.db, task_id).map_err(|e| e.to_string())?;
    if t.hold.is_some() {
        return Err(format!("{} is on hold: clear the hold first", t.identifier));
    }
    workflow::run_agent(&st.db, task_id).map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No agent works {}: drag an agent onto {} on the Team page, or pick an agent", t.identifier, t.state_name))
}

/// Quitting: no new runs, Stop every live one, and wait until they have ended (at most `wait`). Returns
/// how many were live. Stop escalates to SIGKILL after 10 s, so 12 s is enough.
pub async fn stop_all(st: &AppState, wait: Duration) -> usize {
    st.runs.closing.store(true, Ordering::SeqCst);
    let ids: Vec<String> = st.runs.live.lock().unwrap().keys().cloned().collect();
    for id in &ids {
        stop(st, id);
    }
    let t0 = Instant::now();
    while !st.runs.live.lock().unwrap().is_empty() && t0.elapsed() < wait {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    ids.len()
}

/// Gizai exits with runs still live (asked to quit again while they were being stopped, or they didn't end in time):
/// ends their process groups at once (SIGKILL). Each is recorded as stopped because Gizai quit as soon as it has
/// ended. Returns how many were live.
pub fn kill_all(st: &AppState) -> usize {
    mark_closing(st);
    let live: Vec<StopHandle> = st.runs.live.lock().unwrap().values().map(|l| l.stop.clone()).collect();
    for s in &live {
        s.kill();
    }
    // their previews too (GA-182): a preview never outlives its run
    crate::screenshots::end_previews(&st.runs.previews);
    live.len()
}

/// Gizai is quitting: no new runs or chat answers start, and those that end from now on were stopped because Gizai
/// quit.
pub fn mark_closing(st: &AppState) {
    st.runs.closing.store(true, Ordering::SeqCst);
}

/// Gizai isn't quitting after all (Stay, when quitting asked about unsaved text: see `unsaved`): runs and chat answers
/// start again.
pub fn unmark_closing(st: &AppState) {
    st.runs.closing.store(false, Ordering::SeqCst);
}

pub fn is_closing(st: &AppState) -> bool {
    st.runs.closing.load(Ordering::SeqCst)
}

/// The agent a Run without a chosen agent would start (the assigned agent, else the first agent on the card's column).
pub fn suggest(st: &AppState, task_id: &str) -> Option<String> {
    choose_agent(st, task_id).ok().map(|(a, _)| a)
}

/// Why a run didn't start: a start that can't work (Claude Code missing, a wrong model, no repository, …), a card already
/// put on hold for it (a git folder an earlier run changed), a worktree that couldn't be prepared, a start that only has to wait
/// (the run limit, a paused agent, the agent's budget, …), or anything else.
enum StartError {
    Card(String),
    Held(String),
    /// Preparing the card's worktree failed (`prepare_worktree`): as `Held` when the agent that was to start put the card
    /// on hold (`held`), else as `Card`. The card and the app get `reason`; Hersir's log gets `logged`, which names the
    /// project's setup command rather than shows its text (GA-281).
    Unprepared { reason: String, logged: String, held: bool },
    Wait(String),
    /// GA-369: a card the queue would start waits because this computer is busy; its activity says so, once while it
    /// stays busy (`run_cpu::note_waiting`). Otherwise as `Wait`.
    Busy(String),
    Other(String),
}

impl StartError {
    fn message(self) -> String {
        match self {
            StartError::Card(m) | StartError::Held(m) | StartError::Wait(m) | StartError::Busy(m) | StartError::Other(m) => m,
            StartError::Unprepared { reason, .. } => reason,
        }
    }
}

impl From<String> for StartError {
    fn from(s: String) -> Self { StartError::Other(s) }
}

impl From<&str> for StartError {
    fn from(s: &str) -> Self { StartError::Other(s.to_string()) }
}

/// Starts a run and returns its id plus a handle that resolves when it has finished and its verdict is applied.
pub async fn start(st: &AppState, task_id: &str, agent_id: Option<String>, bin_override: Option<String>, trigger: &str)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    let (run_id, done) = start_inner(st, task_id, agent_id, bin_override, trigger, None, None, &mut None).await.map_err(StartError::message)?;
    if trigger == "manual" && let Ok(r) = core_runs::get(&st.db, &run_id) {
        resume_pull(st, &r.agent_id);
    }
    Ok((run_id, done))
}

/// A session to resume instead of starting one: Continue.
struct Resume {
    session: String,
    /// The CLI that ran the session: only it (that program, that account) can resume it.
    cli: gizai_core::clis::Cli,
    /// Why the run being continued stopped, told to the agent.
    reason: String,
    /// It ended asking for a decision: what was written on the card since, told to the agent instead.
    answer: Option<String>,
    /// Gizai's own nudge (`nudge_for`): the run ended without a result, and the agent hears `prompt::nudge_prompt`.
    nudge: bool,
    /// Continue with a message (GA-31): the note of whoever continued it, told to the agent next to `reason` (or the
    /// answer) and saved on the card as their comment once the run is recorded.
    note: Option<ContinueNote>,
}

/// A note for a continued run (GA-31): from you (the text box next to Continue, or Done, continue) or from the Chief
/// (`continue_agent_run`'s `note`).
struct ContinueNote {
    /// Who wrote it: the comment's author.
    by: String,
    /// Their name, as the prompt says it.
    by_name: String,
    text: String,
}

impl ContinueNote {
    /// The note of `by`, None when it is empty.
    fn of(st: &AppState, by: &str, text: Option<String>) -> Option<ContinueNote> {
        let text = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())?;
        Some(ContinueNote { by: by.to_string(), by_name: actor_name(st, by), text })
    }
}

/// An actor's name (a person or an agent), for a prompt or a comment.
pub(crate) fn actor_name(st: &AppState, actor_id: &str) -> String {
    team::agent(&st.db, actor_id).map(|m| m.name).ok()
        .or_else(|| gizai_core::users::list(&st.db).ok()?.into_iter().find(|p| p.id == actor_id).map(|p| p.name))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "The user".into())
}

/// Continue: resumes a stopped run's session in its worktree, as a new run of the same agent on the same CLI. Only the
/// card's latest run continues, and only one that stopped part-way. A hold on the card is cleared: you asked for
/// the work (clearing also resets its failure count).
pub async fn continue_run(st: &AppState, run_id: &str, bin_override: Option<String>)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    continue_inner(st, run_id, bin_override, false, None).await
}

/// Continue with a message (GA-31): `continue_run` with your note for the agent (the text box next to Continue), like
/// "use the existing CSV writer". The note goes into the continued run's prompt, next to why the run stopped, and is saved
/// on the card as your comment. None or an empty note: a plain Continue.
pub async fn continue_with_note(st: &AppState, run_id: &str, note: Option<String>, bin_override: Option<String>)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    let note = ContinueNote::of(st, &st.you_id, note);
    continue_inner(st, run_id, bin_override, false, note).await
}

/// The Chief's Continue after an answer (`continue_agent_run`): also a run that ended asking for a decision
/// (`needs_decision`) resumes, told what was written on the card since it ended.
pub async fn continue_answered(st: &AppState, run_id: &str) -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    continue_inner(st, run_id, None, true, None).await
}

/// `continue_answered` with the Chief's note (`continue_agent_run`'s `note`), from `lead`: saved on the card as its
/// comment and told to the agent like a person's note. On a run that asked for a decision, the note counts as an answer
/// written on the card.
pub async fn continue_answered_with_note(st: &AppState, run_id: &str, lead: &str, note: Option<String>)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    let note = ContinueNote::of(st, lead, note);
    continue_inner(st, run_id, None, true, note).await
}

/// "Run this for me", Done, continue (GA-31): you ran the commands the card's latest run asked you to run (`run_for_me`
/// on its `needs_decision` result). That run continues, like the Chief's Continue after an answer, with your note that
/// the commands were run (saved on the card as your comment), so the agent checks that they worked and carries on. A
/// hold on the card is cleared.
pub async fn continue_after_run_for_me(st: &AppState, task_id: &str) -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    let last = core_runs::list_for_task(&st.db, task_id).map_err(|e| e.to_string())?.into_iter().next()
        .ok_or("this card has no run to continue")?;
    if last.outcome.as_deref() != Some("needs_decision") || last.run_for_me.is_empty() {
        return Err("its last run didn't ask you to run anything: Continue or Run starts the agent".into());
    }
    let note = ContinueNote::of(st, &st.you_id, Some(ran_for_me_note(&last.run_for_me)));
    continue_inner(st, &last.id, None, true, note).await
}

/// Done, continue's note: the commands, and that they were run.
pub fn ran_for_me_note(commands: &[String]) -> String {
    let (what, worked) = if commands.len() == 1 { ("the command", "it worked") } else { ("the commands", "they worked") };
    format!("Done: I ran {what} you asked me to run.\n\n```sh\n{}\n```\n\nCheck that {worked}, then carry on.", commands.join("\n"))
}

/// The Chief answered the question the run `run_id` ended with (GA-70, `ask_lead`): that run continues with the answer
/// as the Chief's note, like `continue_answered_with_note`. The error says whether the start only has to wait (true:
/// "Runs at once" is full, the agent is paused or over its budget, the card's run is starting) or can't work (false).
pub(crate) async fn continue_for_question(st: &AppState, run_id: &str, lead: &str, answer: &str)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), (bool, String)> {
    // GA-261: a Continue takes the card's hold off, and GA-101's waits for your OK: only you take that one off.
    let card = core_runs::get(&st.db, run_id).ok().and_then(|r| r.task_id).and_then(|id| tasks::get(&st.db, &id).ok());
    if card.is_some_and(|t| t.waits_for_your_ok()) {
        return Err((false, crate::tools::ONLY_THE_USER.into()));
    }
    let note = ContinueNote::of(st, lead, Some(answer.to_string()));
    continue_with(st, run_id, None, true, note).await.map_err(|e| match e {
        StartError::Wait(m) | StartError::Busy(m) => (true, m),
        other => (false, other.message()),
    })
}

async fn continue_inner(st: &AppState, run_id: &str, bin_override: Option<String>, answered: bool, note: Option<ContinueNote>)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), String> {
    continue_with(st, run_id, bin_override, answered, note).await.map_err(StartError::message)
}

async fn continue_with(st: &AppState, run_id: &str, bin_override: Option<String>, answered: bool, note: Option<ContinueNote>)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), StartError> {
    let run = core_runs::get(&st.db, run_id).map_err(|e| e.to_string())?;
    let task_id = run.task_id.clone().ok_or("only a card's run can continue")?;
    let latest = core_runs::list_for_task(&st.db, &task_id).map_err(|e| e.to_string())?.into_iter().next();
    if latest.as_ref().map(|r| r.id.as_str()) != Some(run_id) {
        return Err("only the card's latest run can continue".into());
    }
    let asked = answered && run.status == "succeeded" && run.outcome.as_deref() == Some("needs_decision");
    let stopped = matches!(run.status.as_str(), "timed_out" | "failed" | "cancelled")
        || (run.status == "succeeded" && run.outcome.as_deref() == Some("no_result")) || asked;
    if !stopped {
        return Err("this run finished; Run starts a new one".into());
    }
    let answer = if asked {
        let since = run.ended_at.unwrap_or(run.created_at);
        // The Chief's comment that asked you (GA-70) is told to the agent with the rest, but it is no answer.
        let asking = run.lead.as_ref().and_then(|l| l.comment_id.clone());
        let said: Vec<(bool, String)> = comments::list(&st.db, &task_id).unwrap_or_default().into_iter()
            .filter(|c| c.created_at > since && c.run_id.as_deref() != Some(run_id))
            .map(|c| (asking.as_deref() != Some(c.id.as_str()), format!("{}: {}", c.author_name, c.body_md.trim())))
            .collect();
        // A note is an answer too: it is saved on the card with the run (`start_inner`).
        if !said.iter().any(|(answer, _)| *answer) && note.is_none() {
            return Err("nobody has answered on the card since this run asked for a decision".into());
        }
        let lines: Vec<String> = said.into_iter().map(|(_, l)| l).collect();
        Some(lines[lines.len().saturating_sub(5)..].join("\n\n"))
    } else {
        None
    };
    let cli = crate::clis::of_agent(st, run.adapter.as_deref())?;
    if !Kind::parse(&cli.kind).is_some_and(Kind::can_resume) {
        return Err(format!("{} can't continue a run: Run starts the card fresh", cli.name).into());
    }
    let session = run.session_id.clone().filter(|s| !s.is_empty()).ok_or_else(|| format!("this run has no {} session to continue", cli.name))?;
    if !run.worktree_path.as_deref().is_some_and(|p| Path::new(p).is_dir()) {
        return Err("its worktree is gone; Run starts the card fresh".into());
    }
    let reason = run.error.clone().filter(|e| !e.trim().is_empty()).unwrap_or_else(|| "it ended without a result".into());
    let started = start_inner(st, &task_id, Some(run.agent_id.clone()), bin_override, "manual",
                              Some(Resume { session, cli, reason, answer, nudge: false, note }), None, &mut None).await?;
    resume_pull(st, &run.agent_id);
    if tasks::get(&st.db, &task_id).is_ok_and(|t| t.hold.is_some()) {
        let patch = gizai_core::model::TaskPatch { hold: Some(String::new()), ..Default::default() };
        if tasks::update(&st.db, &st.you_id, &task_id, patch).is_ok() {
            (st.notify)(Note::RowsChanged("tasks"));
        }
    }
    Ok(started)
}

/// A start nobody is watching (the queue, Gizai's nudge with the session to resume): a start that can't work puts the
/// card on hold "blocked" with the reason (it stays where it was, and its failure count doesn't change), so Jeffrey sees
/// why, and the agent stops taking cards until a person starts or edits it. When another card's failure paused the agent
/// while this card was starting, the card only waits again: one failure holds one card. A start that only has to wait
/// leaves the card waiting for the next pull.
///
/// `claim` and `checked` are the queue's (`pull`): the card it claimed, and what the agent's next card waits for. That
/// one is told once this start is past its quick checks, or else once this start has ended, a pause it caused included,
/// so the agent's best card is the one a start that can't work holds.
async fn start_background(st: &AppState, task_id: &str, agent_id: &str, trigger: &str, resume: Option<Resume>, claim: Option<Starting>,
                          checked: Option<tokio::sync::oneshot::Sender<()>>) -> Option<tokio::task::JoinHandle<RunSummary>> {
    let mut checked = checked;
    let started = start_inner(st, task_id, Some(agent_id.to_string()), None, trigger, resume, claim, &mut checked).await;
    let out = match started {
        Ok((_, done)) => Some(done),
        Err(StartError::Card(reason)) => { cant_start(st, agent_id, task_id, trigger, &reason, &reason); None }
        Err(StartError::Held(reason)) => { pause_pull(st, agent_id, &reason); None }
        // Hersir's log gets `logged`: a failed setup command named, not shown (GA-281)
        Err(StartError::Unprepared { reason, logged, held: false }) => { cant_start(st, agent_id, task_id, trigger, &reason, &logged); None }
        Err(StartError::Unprepared { reason, logged, held: true }) => { pause_pull_logged(st, agent_id, &reason, &logged); None }
        Err(StartError::Wait(_)) => None,
        Err(StartError::Busy(why)) => { crate::run_cpu::note_waiting(st, task_id, &why); None }
        Err(StartError::Other(reason)) => { eprintln!("hersir: {trigger} start of an agent failed: {}", redact::hidden(&reason)); None }
    };
    drop(checked);
    out
}

/// A start nobody watches that can't work on the card: the agent stops taking cards and the card goes on hold with
/// `reason`, or, when another card's failure paused the agent meanwhile, the card only waits. Hersir's log gets `logged`
/// for why (`pause_pull_logged`).
fn cant_start(st: &AppState, agent_id: &str, task_id: &str, trigger: &str, reason: &str, logged: &str) {
    if pause_pull_logged(st, agent_id, reason, logged) {
        hold_card(st, agent_id, task_id, reason);
    } else {
        eprintln!("hersir: {trigger} start of an agent failed while its pull was paused, the card waits: {}",
                  redact::hidden(redact::first_line(logged)));
    }
}

/// Puts the card on hold "blocked" with the reason, as `actor` (the agent that couldn't start), so Jeffrey sees why.
fn hold_card(st: &AppState, actor: &str, task_id: &str, reason: &str) {
    let patch = TaskPatch { hold: Some("blocked".into()), hold_reason: Some(reason.to_string()), ..Default::default() };
    if tasks::update(&st.db, actor, task_id, patch).is_ok() {
        (st.notify)(Note::RowsChanged("tasks"));
    }
}

/// Where the project's main branch is fetched from, as the run prompt says it: "GitHub", "Bitbucket", or "the project's
/// repository" for another git URL.
fn fetched_from(project: &Project) -> &'static str {
    project.repo_url.as_deref()
        .and_then(|u| gizai_core::repo_url::normalize(u).ok().flatten())
        .and_then(|l| gizai_core::repo_url::provider_name(&l.provider))
        .unwrap_or("the project's repository")
}

/// The card's worktree: its own when it has one; else a finished card's worktree of the same project, taken over so
/// its build stays warm (`worktrees::take_over`, which empties a build folder over `worktrees::BUILD_LIMIT`); else a new
/// one, after the oldest finished one made room when the project is at its cap (`worktrees::make_room`, HT-116). A new or taken-over worktree is noted as still to prepare. Off the async threads: a take-over measures the
/// finished card's build folder, and can delete a big one.
async fn open_worktree(st: &AppState, project: &Project, task: &Task, repo: &Path, start: &str) -> Result<worktree::Worktree, StartError> {
    let (st, project, task, repo, start) = (st.clone(), project.clone(), task.clone(), repo.to_path_buf(), start.to_string());
    tokio::task::spawn_blocking(move || open_worktree_now(&st, &project, &task, &repo, &start))
        .await.map_err(|e| StartError::Other(e.to_string()))?
}

fn open_worktree_now(st: &AppState, project: &Project, task: &Task, repo: &Path, start: &str) -> Result<worktree::Worktree, StartError> {
    let base_dir = st.data_dir.join("worktrees").join(&project.key);
    // the card's own branch when it has one (a gizai/ one from before 0.17.0 stays), else a new hersir/ one (GA-249)
    let branch = worktree::card_branch(task.branch.as_deref(), &task.identifier, &task.title);
    let has_own = base_dir.join(&task.identifier).exists() || worktree::worktree_of(repo, &branch).ok().flatten().is_some();
    // HT-116: one worktree per card across all its runs (builder, QA, merge and fix rounds): its own when it has one; else a
    // finished card's taken over, or at the project's cap the oldest finished one that may go makes room
    let taken = if has_own { None } else { crate::worktrees::make_room(st, project, task, repo, &base_dir, start) };
    let wt = match taken {
        Some(w) => w,
        None => worktree::ensure_on(repo, &base_dir, &task.identifier, &branch, start).map_err(|e| StartError::Card(e.to_string()))?,
    };
    if wt.created {
        worktree::mark_unprepared(&wt.path, wt.reused.as_ref().map(|r| r.head.as_str())).map_err(|e| StartError::Card(e.to_string()))?;
    }
    Ok(wt)
}

/// Prepares a new or taken-over worktree before the agent starts: the project's copies, the install of what is still
/// missing, then its setup command (`gizai_agents::prepare`). A command that fails puts the card on hold "blocked"
/// with its output, as `holder` (the agent that was to start); no run starts, so it doesn't count as a failed run, and
/// the next start prepares again. Without `holder` (a person's start by hand, GA-111) the card gets no hold: the error
/// says why.
async fn prepare_worktree(st: &AppState, holder: Option<&str>, task: &Task, project: &Project, repo: &Path, wt: &worktree::Worktree,
                          todo: worktree::Unprepared) -> Result<(), StartError> {
    let plan = Prepare { copy: project.worktree_copy.clone(), install: project.worktree_install, setup: project.worktree_setup.clone() };
    // The copies from the project's own folder hold its lock: not while it is being updated from chat
    // (`code::start_update`) or the Editor, and the other way round, so no card copies a half-installed node_modules/.
    // Copies go side by side (a read lock). The install and the setup command run in the worktree only, so they go
    // without it (GA-191): one card's long install doesn't hold up an update or another card's copy.
    let copied = {
        let folder = crate::code::folder_lock(st, repo);
        let _copying = folder.read().await;
        let (main, dir, plan, memory) = (repo.to_path_buf(), wt.path.clone(), plan.clone(), st.run_memory.clone());
        tokio::task::spawn_blocking(move || {
            let path = command_path();
            // HT-19: the linked folder's own Claude Code settings (`.claude/settings.local.json`), as its vendor/ and
            // node_modules/, kept out of git; one that can't be copied leaves the run on your user and project settings.
            if let Err(e) = worktree::copy_claude_local(&main, &dir) {
                eprintln!("hersir: couldn't copy {} into {}: {e}", claude_settings::LOCAL_SETTINGS, dir.display());
            }
            // GA-202: in the slice of the agent runs, under their memory limit (Linux)
            prep::copy_in(&main, &dir, &plan, Some(path.as_os_str()), memory.slice().as_ref())
        }).await.map_err(|e| StartError::Other(e.to_string()))?
    };
    let (dir, memory) = (wt.path.clone(), st.run_memory.clone());
    let done = tokio::task::spawn_blocking(move || {
        let path = command_path();
        prep::install_in(&dir, &plan, todo.since.as_deref(), Some(path.as_os_str()), memory.slice().as_ref(), copied)
    }).await.map_err(|e| StartError::Other(e.to_string()))?;
    match done {
        Ok(did) => {
            worktree::mark_prepared(&wt.path).map_err(|e| StartError::Card(e.to_string()))?;
            let what = did.summary();
            if !what.is_empty() {
                eprintln!("hersir: prepared {}'s worktree: {what}", task.identifier);
            }
            Ok(())
        }
        Err(failed) => {
            let reason = format!("Preparing its worktree failed: {failed}");
            if let Some(agent_id) = holder {
                hold_card(st, agent_id, &task.id, &reason);
            }
            // the project's setup command named, not shown: its text can hold a secret as a plain argument (GA-281)
            let logged = format!("Preparing its worktree failed: {}", failed.logged());
            Err(StartError::Unprepared { reason, logged, held: holder.is_some() })
        }
    }
}

/// How long `command_path` keeps your login shell's PATH (Linux): a burst of calls (a chat page, a run's start, the
/// Editor's apps) starts one login shell.
pub const LOGIN_PATH_TTL: Duration = Duration::from_secs(60);

/// Your login shell's PATH and when it was read (Linux), kept for `LOGIN_PATH_TTL`.
static LOGIN_PATH: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// The login shells `login_path` started (Linux).
static LOGIN_SHELLS: AtomicUsize = AtomicUsize::new(0);

/// The PATH for the commands that prepare a worktree (and the coding CLIs Settings finds and runs start): on Linux
/// Gizai's own, then the folders your login shell adds (started from the app launcher, Gizai often lacks ~/.local/bin,
/// mise or nvm), as read in the last minute (`LOGIN_PATH_TTL`). On macOS and Windows Gizai's own: macOS took your login
/// shell's at start (`shell_path`), and a Windows app gets the full PATH.
pub fn command_path() -> std::ffi::OsString {
    path_with_login(false)
}

/// `command_path` with your login shell's PATH read now, for what looks for a program installed a moment ago (Settings →
/// Coding CLIs finding the CLIs and saving them); the calls after it get this PATH.
pub fn fresh_command_path() -> std::ffi::OsString {
    path_with_login(true)
}

fn path_with_login(fresh: bool) -> std::ffi::OsString {
    let own = std::env::var_os("PATH").unwrap_or_default();
    if cfg!(any(windows, target_os = "macos")) {
        return own;
    }
    crate::shell_path::with_login_path(own, &login_path(fresh))
}

/// Your login shell's PATH (Linux): the one read less than `LOGIN_PATH_TTL` ago, else (or when `fresh`) read now with
/// `bash -lc`. One read at a time: a call while another reads waits for it, and gets what it read.
fn login_path(fresh: bool) -> String {
    let mut kept = LOGIN_PATH.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, path)) = kept.as_ref() && !fresh && at.elapsed() < LOGIN_PATH_TTL {
        return path.clone();
    }
    let at = Instant::now();
    LOGIN_SHELLS.fetch_add(1, Ordering::SeqCst);
    let path = std::process::Command::new("bash").args(["-lc", "printf '\\n%s' \"$PATH\""]).stdin(std::process::Stdio::null()).output().ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().last().map(str::to_string))
        .unwrap_or_default();
    *kept = Some((at, path.clone()));
    path
}

/// For tests: how many login shells `command_path` and `fresh_command_path` started in this process (Linux; none on
/// macOS and Windows).
#[doc(hidden)]
pub fn login_shells() -> usize {
    LOGIN_SHELLS.load(Ordering::SeqCst)
}

/// For tests: the kept login PATH as if it was read `by` earlier, so a test needn't wait a minute for it to go stale.
#[doc(hidden)]
pub fn age_login_path(by: Duration) {
    let mut kept = LOGIN_PATH.lock().unwrap_or_else(|e| e.into_inner());
    *kept = kept.take().and_then(|(at, path)| Some((at.checked_sub(by)?, path)));
}

/// `claim`: the card as the queue claimed it (`pull`); None: the start claims it. `checked`: told once the start is past
/// its quick checks (the agent, its CLI and model, the card's project), before the fetch and the worktree; the queue's
/// next card of the same agent waits for that (`pull`).
async fn start_inner(st: &AppState, task_id: &str, agent_id: Option<String>, bin_override: Option<String>, trigger: &str, resume: Option<Resume>,
                     claim: Option<Starting>, checked: &mut Option<tokio::sync::oneshot::Sender<()>>)
    -> Result<(String, tokio::task::JoinHandle<RunSummary>), StartError> {
    if st.runs.closing.load(Ordering::SeqCst) {
        return Err(StartError::Wait("Hersir is quitting".into()));
    }
    let _starting = match claim {
        Some(c) => c,
        None => Starting::take(st, task_id, Some(agent_id.as_deref().unwrap_or_default()))
            .ok_or_else(|| StartError::Wait("This card's run is already starting: Hersir is getting its worktree ready".into()))?,
    };
    if let Ok(t) = tasks::get(&st.db, task_id) {
        if t.archived_at.is_some() {
            return Err(StartError::Other(format!("{} is archived: restore it first", t.identifier)));
        }
        // GA-228: nor while it builds on a card that isn't merged yet. It only waits: the queue takes it once that card
        // is merged (Run, Continue and the Chief's start_agent_run and continue_agent_run say so).
        if !t.waits_for.is_empty() {
            return Err(StartError::Wait(builds_on::waits_message(&t.identifier, &t.waits_for)));
        }
    }
    let max = get_settings(st).max_concurrent_runs;
    // the other cards under way count, those still starting too: cards start side by side (GA-191)
    if under_way(st, None, Some(task_id)) as u32 >= max {
        return Err(StartError::Wait(format!("{max} runs are already active; wait for one to finish or raise the limit in Settings")));
    }
    // GA-202: no new run while the runs use most of their memory limit or the computer has little free.
    if let Some(why) = crate::run_memory::wait_reason(st) {
        return Err(StartError::Wait(why));
    }
    // GA-369: nor a card the queue starts while this computer is busy: it waits, and the queue starts it once that eases
    // (it tries again when a run ends, and once a minute). Your own Run and Continue, the Chief's, Hersir's nudge (which
    // nobody would start again) and chats aren't held.
    if trigger == "assigned" && let Some(why) = crate::run_cpu::busy_reason(st) {
        return Err(StartError::Busy(why));
    }
    // GA-212: nor a test run while its project's other cards fill its Test runs at once, those still starting too.
    if let Some(why) = test_runs_full(st, task_id) {
        return Err(StartError::Wait(why));
    }
    let (agent_id, role) = match agent_id {
        Some(a) => { let m = team::agent(&st.db, &a).map_err(|e| e.to_string())?; (m.actor_id, m.role_key) }
        None => choose_agent(st, task_id)?,
    };
    _starting.for_agent(&agent_id);
    let agent = team::agent(&st.db, &agent_id).map_err(|e| e.to_string())?;
    if agent.status != "active" {
        return Err(StartError::Wait(format!("{} is paused", agent.name)));
    }
    // HT-49: a monthly budget as saved no longer counts
    // HT-44: a Coordinator whose project is archived takes no more work
    if let Some(p) = agent.coordinator_of.as_deref()
        && !gizai_core::coordinator::takes_work(&st.db, p).unwrap_or(false)
    {
        return Err(StartError::Card(format!("{} takes no more work: its project is archived", agent.name)));
    }
    // HT-22: the card's own pick, the agent's own line, the card's project's, the agents' default (`runs_on::resolve`)
    let line = gizai_core::runs_on::resolve(&st.db, task_id, Some(&agent_id)).map_err(|e| StartError::Card(e.to_string()))?;
    let agent = gizai_core::runs_on::with_line(agent, &line);
    let cli = crate::clis::of_agent(st, agent.adapter.as_deref()).map_err(StartError::Card)?;
    // The agent may have moved to another CLI since the run being continued: its session isn't there.
    if let Some(r) = resume.as_ref().filter(|r| r.cli.id != cli.id) {
        return Err(format!("{} now runs on {}, and this run was on {}: Run starts the card fresh on {}",
                           agent.name, cli.name, r.cli.name, cli.name).into());
    }
    // finding the CLI's program can start your login shell (GA-191: off the async runtime)
    // HT-15: for an account that is the command you type, `typed` starts it through your shell
    let crate::clis::Launch { spec, typed } = {
        let (st2, cli2, bin) = (st.clone(), cli.clone(), bin_override.clone());
        tokio::task::spawn_blocking(move || crate::clis::launch(&st2, &cli2, bin)).await.map_err(|e| StartError::Other(e.to_string()))?
            .map_err(StartError::Card)?
    };
    if let Some(model) = agent.model.as_deref().map(str::trim).filter(|m| !m.is_empty() && *m != "default") {
        check_model(st, &cli, &spec, bin_override.is_some(), model, &agent.name).await?;
    }
    let task = tasks::get(&st.db, task_id).map_err(|e| e.to_string())?;
    let project = projects::get(&st.db, task.project_id.as_deref().unwrap_or_default()).map_err(|e| StartError::Card(e.to_string()))?;
    let repo = project.repo_path.clone().filter(|p| !p.trim().is_empty())
        .ok_or_else(|| StartError::Card(format!("Link a git repository to {} first (project page → Edit)", project.name)))?;
    // Past the quick checks: the queue's next card of this agent may start too (`pull`).
    if let Some(tx) = checked.take() {
        let _ = tx.send(());
    }
    // HT-140: a shared card starts only on the computer that took it, once Hersir Cloud gave it the claim (offline, or taken
    // by another computer: it doesn't start, and only waits)
    let shared = {
        let (st2, id) = (st.clone(), task_id.to_string());
        tokio::task::spawn_blocking(move || crate::claims::before_run(&st2, &id)).await.map_err(|e| StartError::Other(e.to_string()))?
            .map_err(StartError::Wait)?
    };
    // With a link (GitHub, Bitbucket or another git URL), a card starts from the main branch just fetched from it, and
    // a card that already has a branch hears how far that main has moved on.
    // HT-111: a card of a batch, and the batch's QA card, start from the batch's feature branch just fetched
    // (`batches::project_for`); the QA card also gets the project's main branch just fetched, which it merges in.
    let in_batch = crate::batches::project_for(st, task_id, &project);
    let batch_qa = in_batch.default_branch != project.default_branch
        && gizai_core::batches::of_task(&st.db, task_id).ok().flatten().is_some_and(|(_, r)| r == gizai_core::batches::Role::Qa);
    let (start, main) = {
        let (p, main_p, dir) = (in_batch.clone(), project.clone(), PathBuf::from(&repo));
        tokio::task::spawn_blocking(move || -> Result<(String, Option<String>), gizai_agents::AgentError> {
            let start = crate::git::start_point(&p, &dir, Some(crate::git::START_FETCH_LIMIT))?;
            let main = if batch_qa { Some(crate::git::start_point(&main_p, &dir, Some(crate::git::START_FETCH_LIMIT))?) } else { None };
            Ok((start, main))
        }).await.map_err(|e| StartError::Other(e.to_string()))?.map_err(|e| StartError::Card(e.to_string()))?
    };
    if project.repo_url.is_some() {
        crate::code::fetched(st, &project.key);
    }
    // A card the queue or Gizai's nudge starts waits when another of the agent's cards failed meanwhile: asked before its
    // worktree is made and again before its process spawns.
    let queued = matches!(trigger, "assigned" | core_runs::RESULT_NUDGE);
    let wait_if_paused = || match pull_paused(st, &agent_id) {
        Some(why) if queued => Err(StartError::Wait(format!("{} stopped taking cards: {why}", agent.name))),
        _ => Ok(()),
    };
    wait_if_paused()?;
    let wt = open_worktree(st, &project, &task, Path::new(&repo), &start).await?;
    if let Some(todo) = worktree::unprepared(&wt.path) {
        prepare_worktree(st, Some(&agent_id), &task, &project, Path::new(&repo), &wt, todo).await?;
    }
    // GA-322: a run doesn't start in a worktree whose git folder an earlier run changed (Codex's sandbox may write the
    // worktree's own folder in the repository's git folder): the card goes on hold "blocked" with what changed, as the
    // agent. Checked after the preparation, at every start, Continue too.
    if let Some(why) = git_folder_problem(Path::new(&repo), &wt.path).await {
        hold_card(st, &agent_id, task_id, &why);
        return Err(StartError::Held(why));
    }
    let behind = if project.repo_url.is_none() || wt.created { 0 } else {
        let (dir, from) = (wt.path.clone(), start.clone());
        tokio::task::spawn_blocking(move || worktree::behind(&dir, &from).unwrap_or(0)).await.unwrap_or(0)
    };
    let base = project.repo_url.as_ref().map(|_| BaseInfo {
        from: start.strip_prefix("refs/remotes/").or_else(|| start.strip_prefix("refs/")).unwrap_or(&start).to_string(),
        behind,
    });

    // Gizai may have begun to quit while the worktree was made ready.
    if is_closing(st) {
        return Err(StartError::Other("Hersir is quitting".into()));
    }
    wait_if_paused()?;
    let session = resume.as_ref().map(|r| r.session.clone()).unwrap_or_else(ids::new_id);
    let log_dir = st.data_dir.join("runs");
    std::fs::create_dir_all(&log_dir).map_err(|e| StartError::Other(e.to_string()))?;
    // A continued session gets a log of its own: each run shows only its own output.
    let log_path = match &resume {
        Some(_) => { let tag = ids::new_id(); log_dir.join(format!("{session}-{}.jsonl", &tag[tag.len() - 8..])) }
        None => log_dir.join(format!("{session}.jsonl")),
    };
    let wt_path = wt.path.to_string_lossy().to_string();
    // A Continue (a person's, the Chief's, Done, continue) is recorded as `nudge`. Gizai's own nudge is too, marked
    // nudged (`create_nudge`), and reads as `result_nudge`.
    let db_trigger = if resume.is_some() { "nudge" } else { trigger };
    let log = log_path.to_string_lossy();
    let run_id = if resume.as_ref().is_some_and(|r| r.nudge) {
        core_runs::create_nudge(&st.db, &agent_id, task_id, &role, &session, &wt_path, &wt_path, &wt.branch, &log)
    } else {
        core_runs::create_with_trigger(&st.db, &agent_id, task_id, &role, db_trigger, &session, &wt_path, &wt_path, &wt.branch, &log)
    }.map_err(|e| StartError::Other(e.to_string()))?;
    // HT-140: the shared card's claim names the run now
    if let Some(card) = shared {
        let (st2, rid) = (st.clone(), run_id.clone());
        let _ = tokio::task::spawn_blocking(move || crate::claims::run_started(&st2, &card, &rid)).await;
    }
    // The note of whoever continued it goes on the card as their comment, now that the run is recorded: a start that
    // didn't get this far leaves no comment behind.
    if let Some(n) = resume.as_ref().and_then(|r| r.note.as_ref()) {
        match comments::add(&st.db, &n.by, task_id, &n.text, None) {
            Ok(_) => (st.notify)(Note::RowsChanged("comments")),
            Err(e) => eprintln!("hersir: saving the note for run {run_id} as a comment failed: {e}"),
        }
    }
    // HT-89: your answer on the card to a question that went to you is no longer kept in Memory (GA-70 kept it there): it
    // stays on the card.

    let head = { let dir = wt.path.clone(); tokio::task::spawn_blocking(move || worktree::rev_parse(&dir, "HEAD").ok()).await.ok().flatten() };
    if let Some(sha) = head {
        let _ = core_runs::set_base_sha(&st.db, &run_id, &sha);
    }

    let recent: Vec<(String, String)> = comments::list(&st.db, task_id).unwrap_or_default().into_iter().rev().take(10).rev()
        .map(|c| (c.author_name, c.body_md)).collect();
    let limits = { let s = get_settings(st); RunLimits { minutes: s.max_run_minutes, tool_calls: s.max_run_tool_calls } };
    // GA-228: the cards it builds on, listed after its description, so the agent knows their code is on main.
    let builds_on: Vec<prompt::BuiltOn> = builds_on::of(&st.db, task_id).map(|b| b.builds_on).unwrap_or_default().into_iter()
        .map(|l| prompt::BuiltOn { identifier: l.identifier, title: l.title, merged: l.merged, column: l.column }).collect();
    let ctx = TaskContext {
        identifier: task.identifier.clone(), title: task.title.clone(), description_md: task.description_md.clone(),
        acceptance_md: task.acceptance_md.clone().unwrap_or_default(), recent_comments: recent, role: role.clone(),
        qa_issues: if role == "qa" { vec![] } else { core_runs::last_qa_issues(&st.db, task_id).unwrap_or_default() },
        limits: Some(limits), base, project_goal_md: project.goal_md.clone().unwrap_or_default(), builds_on,
    };
    let instructions = agent.instructions_md.clone().filter(|i| !i.trim().is_empty()).unwrap_or_else(|| gizai_core::seed::role_template(&role));
    // HT-49: agents have no folders of Hersir's own any more: their CLI's own settings give them extra folders. Hersir still
    // gives what it gives itself (the worktree, the run's temp folder, a Coordinator's code copy); folders as saved are
    // left unread.
    let folders: Vec<RunFolder> = vec![];
    let mut notes: Vec<String> = vec![];
    // The worktree's own `.gizai-tmp`, out of git status and empty: the screenshots and the preview go there (GA-182).
    let own_temp = worktree::prepare_temp(&wt.path);
    // HT-19: Claude Code's local settings stay out of the card's commits: the ones its worktree got from the linked folder,
    // and the ones Claude Code writes there when you always allow something (each run, also in a worktree from before).
    if let Err(e) = worktree::exclude_claude_local(&wt.path) {
        eprintln!("hersir: couldn't keep {} out of git for run {run_id}: {e}", claude_settings::LOCAL_SETTINGS);
    }
    // GA-210: the run's temp folder is short and outside the worktree, Gizai's data folder and any git repository, and
    // empty: every CLI gets it as TMPDIR, TMP and TEMP, and may read and change it. When it can't be used the run gets
    // `.gizai-tmp`, as before; without that either it still starts. Its log says why.
    let run_temp = worktree::prepare_run_temp(&st.temp_base, &wt.path);
    let temp_dir = match (&run_temp, &own_temp) {
        (Ok(d), _) => Some(d.to_string_lossy().to_string()),
        (Err(why), Ok(own)) => {
            notes.push(format!("Couldn't use a short temp folder for this run: {why}. TMPDIR, TMP and TEMP point at {} instead, where the \
                                browser may not start (its socket path can be too long).", own.display()));
            Some(own.to_string_lossy().to_string())
        }
        (Err(why), Err(e)) => {
            notes.push(format!("Couldn't make this run's temp folder: {why}; nor {}: {e}. TMPDIR, TMP and TEMP stay as they were.",
                               wt.path.join(worktree::TEMP_DIR).display()));
            None
        }
    };
    if let (Ok(_), Err(e)) = (&run_temp, &own_temp) {
        eprintln!("hersir: couldn't make {} for run {run_id}: {e}", wt.path.join(worktree::TEMP_DIR).display());
    }
    let run_temp_used = run_temp.is_ok();
    // GA-92: the agent's own `git push` to the project's repository goes the way Gizai's push after the run goes, through
    // git settings in the run's environment only (every CLI, new and continued runs); on Bitbucket its fetch from the
    // old SSH host goes to ssh.bitbucket.org too (GA-315). Over HTTPS without gh the run starts without them, and its log
    // says why.
    let (st2, p2, dir) = (st.clone(), project.clone(), wt.path.clone());
    let git_config = match tokio::task::spawn_blocking(move || crate::pulls::run_git_config(&st2, &p2, &dir)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            notes.push(format!("Couldn't set up this run's own git push over HTTPS with gh's login (Settings → GitHub): {e}. A git \
                                push in this run goes as the repository's remote says."));
            vec![]
        }
        Err(e) => {
            eprintln!("hersir: setting up the own git push of run {run_id} failed: {e}");
            vec![]
        }
    };
    // HT-19: a Claude Code run goes on your CLI's own setup (`agent_cli::task_exec`): your settings and the project's decide
    // what it may do, with their MCP servers, hooks, skills and slash commands. HT-21: Hersir has no tool rules of its own for
    // any CLI: no allowed commands and no permission mode of the agent's. Codex runs in its workspace-write sandbox; only
    // its Web switches as saved still count (`web_for_run`).
    let claude = spec.kind == Kind::ClaudeCode;
    // The agent's CLI tools as saved (`gizai_core::cli_tools`): its Web switches and Slash commands and skills.
    let saved_tools = gizai_core::cli_tools::agent_saved(&st.db, &agent_id, &role).unwrap_or_default();
    // HT-19: a Claude Code run works in the permission mode you set for the project in Claude Code's own settings (its
    // linked folder's, a folder above it, else yours: `claude_settings::permission_mode`), else acceptEdits, so a file edit
    // never asks. HT-21: none for the other CLIs: their usual one (`agent_cli::task_exec`).
    let permission_mode = if claude {
        let (dir, env) = (PathBuf::from(&repo), spec.env.clone());
        tokio::task::spawn_blocking(move || {
            let home = PathBuf::from(gizai_core::clis::home());
            let user = claude_settings::user_dir(&env, &home);
            claude_settings::permission_mode(&dir, &home, &user)
        }).await.ok().flatten().map(|f| f.mode).unwrap_or_else(|| claude_settings::NO_MODE.to_string())
    } else {
        String::new()
    };
    // HT-88: the worktree's AGENTS.md as it is now (a continued run's too): "How this run works" names it with its size.
    let agents_md = { let dir = wt.path.clone(); tokio::task::spawn_blocking(move || gizai_agents::agents_md::read(&dir).map(|a| a.own)).await.ok().flatten() };
    // "How this run works" ends every task prompt, new and continued.
    let rules = prompt::RunRules {
        kind: spec.kind, mode: permission_mode.clone(),
        folders: folders.iter().map(|f| f.path.clone()).collect(), temp_dir: temp_dir.clone(), agents_md,
    };
    // HT-19: no run gets MCP servers from Hersir: a Claude Code run has the ones of your own settings, and Codex runs never
    // had them. HT-20: Hersir keeps no list of MCP servers any more.
    let mcp_config: Option<PathBuf> = None;
    // GA-182: the agent's browser (with its take_screenshot on) came with its MCP servers, on Claude Code only. HT-19: so no
    // run has Hersir's browser now, and no run gets the Screenshots section.
    let browser_in_run = false;
    // The agent's Web switches as saved, as far as Codex takes them; Claude Code goes by your settings.
    let (web, web_notes) = if claude { (agent_cli::WebTools::default(), vec![]) } else { web_for_run(&agent.name, &saved_tools, spec.kind, &cli.name) };
    notes.extend(web_notes);
    // Slash commands and skills (the Built-in tools switch, as saved) were for Claude Code only, which has yours now: on
    // another CLI the run goes without them, and its log says why.
    if !claude && saved_tools.slash_commands && let Some(why) = gizai_agents::tool_catalog::slash_support(spec.kind) {
        notes.push(format!("{} runs on {}, so this run goes without slash commands and skills: {why}", agent.name, cli.name));
    }
    // Content from outside (an MCP server's answers, web pages, search results, the browser) is data: the prompt says so. A
    // CLI that reaches the web in every run gets it in every run, and so does Claude Code, whose MCP servers and web tools
    // come from your settings (HT-19).
    let untrusted = claude || web.search || web.fetch || gizai_agents::tool_catalog::web_in_every_run(spec.kind);
    let note = resume.as_ref().and_then(|r| r.note.as_ref()).map(|n| prompt::Note { from: n.by_name.clone(), text: n.text.clone() });
    // HT-89: a card's run gets no Memory section: Memory is the Chief's. What the agents need is in the repository's
    // AGENTS.md, which "How this run works" names (HT-88).
    // Screenshots (GA-182): a run whose agent has the browser and takes screenshots, on a card (or project) with them on,
    // in a project with a Preview command, gets the Screenshots section, and its preview is served first. Any other run
    // starts as before.
    let mut shots = if spec.kind == Kind::ClaudeCode && crate::screenshots::gets_section(st, browser_in_run, &agent_id, &role, &task, &project) {
        Some(crate::screenshots::start(st, &run_id, &role, &project, &wt.path).await)
    } else {
        None
    };
    if let Some(n) = shots.as_mut().and_then(|s| s.note.take()) {
        notes.push(n);
    }
    // Docs: a builder's run in a project whose Docs page keeps a changelog is asked for the card's line
    let changelog = project.dev_docs && !project.docs_off.iter().any(|s| s == "changelog") && !["lead", "coordinator", "qa", "devops"].contains(&role.as_str());
    // HT-111: a card of a batch, and the batch's QA card, hear how the batch works at the end of "How this run works"
    let batch = crate::batches::run_lines(st, task_id, &crate::batches::shown_ref(&start),
                                          &crate::batches::shown_ref(main.as_deref().unwrap_or(&project.default_branch)));
    let base_prompt = prompt::with_batch(&prompt::with_rules(&prompt::with_changelog(&prompt::with_screenshots(&match &resume {
        Some(Resume { nudge: true, .. }) => prompt::nudge_prompt(Some(limits)),
        Some(Resume { answer: Some(a), .. }) => prompt::answered_prompt_with(a, note.as_ref(), Some(limits)),
        Some(r) => prompt::continue_prompt_with(&r.reason, note.as_ref(), Some(limits)),
        None => prompt::build_from(&ctx, &instructions, fetched_from(&project)),
    }, shots.as_ref().map(|s| &s.section)), changelog), &rules), batch.as_ref());
    // A worktree's commits go to the repository's git folder, outside the worktree. GA-263: Codex's sandbox may write only
    // the parts of it that a commit writes (`worktree::commit_dirs`), never its config or hooks. With rerere on in your
    // git config, every commit would make the git folder's rr-cache, which the sandbox refuses: there the run's own git
    // goes without rerere (a writable rr-cache would let an agent leave a conflict resolution for your own merges).
    let mut git_config = git_config;
    let writable_dirs: Vec<String> = if spec.kind == Kind::Codex {
        if permission_mode != "danger-full-access" {
            git_config.push(("rerere.enabled".into(), "false".into()));
        }
        let dir = wt.path.clone();
        tokio::task::spawn_blocking(move || worktree::commit_dirs(&dir)).await.ok().and_then(Result::ok).unwrap_or_default()
            .into_iter().map(|d| d.to_string_lossy().to_string()).collect()
    } else {
        vec![]
    };
    // HT-102: Codex's models no longer take the effort minimal: an agent that has it saved runs on low, and its log says so
    let effort = match agent.effort.as_deref() {
        Some(e) if spec.kind == Kind::Codex && gizai_agents::kinds::codex::effort(e) != e.trim() => {
            notes.push(gizai_agents::kinds::codex::MINIMAL_NOTE.to_string());
            Some(gizai_agents::kinds::codex::effort(e).to_string())
        }
        _ => agent.effort.clone(),
    };
    let run = TaskRun {
        session_id: session.clone(), resume: resume.is_some(),
        prompt: if untrusted { format!("{base_prompt}\n\n{}", gizai_agents::mcp_run::UNTRUSTED) } else { base_prompt },
        permission_mode, mcp_config: None, disallowed_tools: vec![], web, slash_commands: false,
        model: agent.model.clone(), max_budget_usd: get_settings(st).max_run_usd, effort,
        writable_dirs, mcp_servers: vec![],
        folders, temp_dir, git_config,
    };
    // GA-202: the CLI and everything it starts run in the slice of the agent runs, under their memory limit (Linux), in a
    // scope with the run's own limit, Memory per run (GA-277), which it keeps to its end.
    let mut exec = process::Exec { slice: st.run_memory.slice(), typed, ..agent_cli::task_exec(&spec, &run) };
    let per_run = exec.slice.as_ref().and_then(|s| s.run_limit());
    // GA-182: the agent's own commands find the preview (HERSIR_PREVIEW_PORT, _URL and _DIR, and the GIZAI_ ones; not PORT)
    if let Some(s) = &shots {
        exec.env.extend(s.env.iter().cloned());
    }
    // HT-116: a Rust project's runs share their compiled crates through sccache when it is installed (not a shared target/:
    // `prepare::shared_rust_cache` says why). Not on Codex: its sandbox can't start sccache's server or write its cache.
    if spec.kind != Kind::Codex {
        let (dir, path) = (wt.path.clone(), command_path());
        let shared = tokio::task::spawn_blocking(move || gizai_agents::prepare::shared_rust_cache(&dir, &path)).await.unwrap_or_default();
        exec.env.extend(shared);
    }
    // The log says which CLI wrote it, so it can be read again after the run (Claude Code's needs no header), then Gizai's
    // notes. HT-19: after them, a Claude Code run's log says it went on your own setup, so a finished run's notes on its
    // MCP servers read as the live run's (`agent_cli::own_setup_line`).
    let head: String = (spec.kind != Kind::ClaudeCode).then(|| agent_cli::log_header(spec.kind)).into_iter()
        .chain(notes.iter().map(|n| agent_cli::note_line(n)))
        .chain((spec.kind == Kind::ClaudeCode).then(agent_cli::own_setup_line))
        .map(|l| format!("{l}\n")).collect();
    let drop_config = || if let Some(p) = &mcp_config { let _ = std::fs::remove_file(p); };
    if !head.is_empty() {
        if let Err(e) = std::fs::write(&log_path, head) {
            drop_config();
            let _ = core_runs::finish(&st.db, &run_id, "failed", None, 0, 0, 0, Some(&e.to_string()));
            return Err(StartError::Other(e.to_string()));
        }
    }
    // HT-19, HT-20: every MCP server of a Claude Code run is one of your own settings (`mcp_run::own_not_connected`). HT-101: a
    // CLI on ACP's wire gets the run's turn through it (the prompt, its session again, the model, the folders)
    let parser = agent_cli::Parser::for_run(&spec, &run, &wt.path);
    let mut handle = match process::spawn_exec::<RunEvent, _>(&exec, &wt.path, &log_path,
        Caps { max_time: std::time::Duration::from_secs(limits.minutes * 60), max_tool_calls: limits.tool_calls, after_result: st.runs.after_result() },
        parser) {
        Ok(h) => h,
        Err(e) => {
            drop_config();
            let msg = e.to_string();
            record_head(&st.db, &run_id, &wt.path);
            let _ = core_runs::finish(&st.db, &run_id, "failed", None, 0, 0, 0, Some(&msg));
            (st.notify)(Note::RowsChanged("runs"));
            // The CLI couldn't be started: a start that can't work, not a failed run.
            return Err(StartError::Card(msg));
        }
    };
    let _ = core_runs::set_running(&st.db, &run_id, handle.pid);
    // The Run panel shows the notes first, as the log has them.
    let noted: Vec<SeqEvent> = notes.into_iter().enumerate().map(|(i, text)| SeqEvent { seq: i as u64, event: RunEvent::Note { text } }).collect();
    st.runs.live.lock().unwrap().insert(run_id.clone(), Live {
        task_id: task_id.to_string(), agent_id: agent_id.clone(), stop: handle.stop.clone(), next_seq: noted.len() as u64, events: noted,
        agent_name: agent.name.clone(), answers: handle.answers.clone(), asks: vec![],
    });
    // The process runs: a card in a To do-type column moves to its next column (from Backlog, for a person's Run, to In
    // progress), as the agent. No dispatch.
    let moved_from = match workflow::move_on_start(&st.db, &agent_id, task_id) {
        Ok(from) => from,
        Err(e) => { eprintln!("hersir: moving {} to In progress failed: {e}", task.identifier); None }
    };
    if moved_from.is_some() {
        (st.notify)(Note::RowsChanged("tasks"));
    }
    // Quitting began just now and may have missed this run: it stops with the others.
    if is_closing(st) {
        stop(st, &run_id);
    }
    (st.notify)(Note::RunsChanged);
    (st.notify)(Note::RowsChanged("runs"));

    let st2 = st.clone();
    let rid = run_id.clone();
    let tid = task_id.to_string();
    let cli_name = cli.name.clone();
    let kind = spec.kind;
    let dir = wt.path.clone();
    let run_config = mcp_config.clone();
    let agent_name = agent.name.clone();
    let shots_agent = agent_id.clone();
    let done = tokio::spawn(async move {
        let mut result: Option<RunEvent> = None;
        let mut capped: Option<String> = None;
        let mut exit = String::new();
        let mut tools = 0usize;
        let mut refused: Vec<Refusal> = vec![];
        // GA-202: the processes Linux ended in this run at the memory limit for agent runs together, and GA-277: at its
        // own limit, Memory per run
        let (mut ended_together, mut ended_per_run) = (0u64, 0u64);
        // GA-211: the processes Gizai ended at the run's end that it left running in its scope
        let mut left: Vec<gizai_agents::run_memory::Leftover> = vec![];
        // GA-221: whether Gizai ended the CLI because it stayed quiet once the agent was done, and the agent's last text
        // that said so (with its HERSIR_RESULT line), its result when the CLI gave none
        let (mut after_result, mut done_text) = (false, None);
        // HT-19: the questions that still waited for your answer when the run hit its time limit
        let mut unanswered: Vec<Ask> = vec![];
        while let Some(ev) = handle.events.recv().await {
            // What Claude Code heard of the account's limits, or HT-108 Codex's app server: kept for this run's CLI (the Usage
            // page's Subscription tab), not shown in the Run panel.
            if let RunEvent::Limits { info } = &ev {
                crate::limits::from_chat(&st2, &rid, info);
                continue;
            }
            // Linux ended a process in the run at a memory limit: the card's activity says so at once, once for each
            // limit (the run's own, or all runs' together), the run's own note at its end.
            if let RunEvent::Other { raw_type } = &ev && let Some(kill) = process::oom_kill(raw_type) {
                let own = per_run.filter(|_| kill.own_limit);
                let new = kill.count.saturating_sub(ended_together + ended_per_run);
                let ended = if own.is_some() { &mut ended_per_run } else { &mut ended_together };
                if *ended == 0 && new > 0 {
                    crate::run_memory::ended_on_card(&st2, &tid, &agent_name, own);
                }
                *ended += new;
                continue;
            }
            // A process the run left running in its scope, ended: the run's note at its end names it.
            if let RunEvent::Other { raw_type } = &ev && let Some(l) = process::leftover(raw_type) {
                left.push(l);
                continue;
            }
            // HT-19: a question whether a tool may run waits under Waiting for you in the chat, naming the agent and the
            // card, until you answer it (`answer`) or the run ends.
            if let RunEvent::PermissionAsk { request_id, tool, input, suggestions } = &ev {
                let ask = Ask { request_id: request_id.clone(), tool: tool.clone(), input: input.clone(), suggestions: suggestions.clone(), since: ids::now_ms() };
                if let Some(l) = st2.runs.live.lock().unwrap().get_mut(&rid) {
                    l.asks.push(ask);
                }
                (st2.notify)(Note::RowsChanged("runs"));
                // and a desktop notification, under the switch for cards on hold (`notifications::run_asks`)
                crate::notifications::poke(&st2);
            }
            // At the time limit, the questions nobody answered yet: the run ends with needs_decision and them (`finish_run`).
            if let RunEvent::Other { raw_type } = &ev && raw_type.starts_with("cap_exceeded") && raw_type.ends_with(":time") && capped.is_none() && !after_result {
                unanswered = st2.runs.live.lock().unwrap().get(&rid).map(|l| l.asks.clone()).unwrap_or_default();
            }
            match &ev {
                RunEvent::ToolUse { .. } => tools += 1,
                RunEvent::Text { text } if ev.is_result() => done_text = Some(text.clone()),
                RunEvent::Refused { tool, input, reason } => refused.push(Refusal { tool: tool.clone(), input: input.clone(), reason: reason.clone() }),
                // Codex names its session itself: Continue resumes that one.
                RunEvent::Init { session_id, .. } if !session_id.is_empty() && *session_id != session => {
                    let _ = core_runs::set_session(&st2.db, &rid, session_id);
                }
                RunEvent::Result { .. } => result = Some(ev.clone()),
                // A cap, or Gizai's end once the agent was done: whichever came first says how the run ended.
                RunEvent::Other { raw_type } if raw_type.starts_with("cap_exceeded") && capped.is_none() && !after_result => capped = Some(raw_type.clone()),
                RunEvent::Other { raw_type } if raw_type == process::ENDED_AFTER_RESULT && capped.is_none() => after_result = true,
                RunEvent::Other { raw_type } if raw_type.starts_with("exit:") => exit = raw_type.clone(),
                _ => {}
            }
            push_event(&st2, &rid, ev);
        }
        let capped = capped.map(|c| if c.ends_with(":time") {
            format!("stopped at the time limit of {} minutes per run (Settings → Runs)", limits.minutes)
        } else {
            format!("stopped at the limit of {} tool calls per run (Settings → Runs)", limits.tool_calls)
        });
        // GA-221: that text is the result only when Gizai ended the CLI once the agent was done and no result came.
        let done_text = done_text.filter(|_| after_result && result.is_none());
        if ended_per_run > 0 {
            note_run(&st2, &rid, &crate::run_memory::ended_note(&st2, ended_per_run, per_run));
        }
        if ended_together > 0 {
            note_run(&st2, &rid, &crate::run_memory::ended_note(&st2, ended_together, None));
        }
        // The run's process group has ended, whatever way (finished, Stop, a limit): its throwaway files go, its MCP
        // config (with its servers' secrets) first. GA-266: the MCP config went at the init line already, or when Claude
        // Code ended without one (`process::spawn_exec`); this is the last check.
        if let Some(p) = &run_config {
            let _ = std::fs::remove_file(p);
        }
        // GA-182: its preview's whole tree ends, then its screenshots go onto the card, before its .gizai-tmp is emptied.
        // A run Gizai's quitting stopped collects nothing (as `finish_run` tells such a run).
        let mut shots_note = None;
        if let Some(run_shots) = shots {
            let finished = (matches!(&result, Some(RunEvent::Result { is_error: false, .. })) || done_text.is_some())
                && (exit == "exit:0" || after_result);
            let quit = is_closing(&st2) && (st2.runs.stopped.lock().unwrap().contains(&rid) || !finished);
            let (text, preview_left) = crate::screenshots::finish(&st2, &rid, &tid, &shots_agent, &dir, run_shots, !quit).await;
            left.extend(preview_left);
            shots_note = text;
        }
        // GA-211: what the run left running in its scope (and its preview in the preview's), which Gizai ended: each
        // process once. Nothing when it left nothing.
        if !left.is_empty() {
            note_run(&st2, &rid, &crate::run_memory::leftovers_note(&left));
        }
        if let Some(text) = shots_note {
            note_run(&st2, &rid, &text);
        }
        if let Err(e) = worktree::empty_temp(&dir) {
            eprintln!("hersir: couldn't empty the .gizai-tmp folder of run {rid}: {e}");
        }
        if run_temp_used && let Err(e) = worktree::empty_run_temp(&st2.temp_base, &dir) {
            eprintln!("hersir: couldn't empty the temp folder of run {rid}: {e}");
        }
        // The limit a Claude Code run that failed says it hit (its result, else its stderr). Never from a successful run's
        // text: an agent may quote one. HT-108: Codex's came with the run's own events.
        let failed_text = match &result {
            _ if kind != Kind::ClaudeCode => None,
            Some(RunEvent::Result { is_error: true, text, .. }) => Some(text.clone()),
            Some(_) => None,
            // GA-221: Gizai ended it after the agent's final text: a run that finished
            None if done_text.is_some() => None,
            None => Some(stderr_tail(&rid, &st2)),
        };
        crate::limits::after_run(&st2, &rid, kind, failed_text.as_deref()).await;
        let ran = Ran { result, capped, exit, tools, moved_from, queued, refused, after_result, done_text, unanswered, agent_name: agent_name.clone() };
        finish_run(&st2, &rid, &tid, &dir, ran, &cli_name).await
    });
    Ok((run_id, done))
}

/// The Web switches a run of the agent `name` on a CLI of `kind` gets, as saved (`t`, its CLI tools: HT-21 reads them apart
/// from its settings), and a note for each it can't take.
pub(crate) fn web_for_run(name: &str, t: &gizai_core::cli_tools::CliTools, kind: Kind, cli_name: &str) -> (agent_cli::WebTools, Vec<String>) {
    let (search, fetch, domains) = gizai_agents::tool_catalog::web_support(kind);
    let mut notes = vec![];
    let search_on = t.web_search && search.is_none();
    if t.web_search && let Some(why) = search {
        notes.push(format!("{} runs on {cli_name}, so this run goes without web search: {why}", name));
    }
    // A domain list a CLI can't keep to leaves fetching out, rather than letting it fetch any page.
    let why_not_fetch = fetch.or(if t.fetch_domains.is_empty() { None } else { domains });
    let fetch_on = t.web_fetch && why_not_fetch.is_none();
    if t.web_fetch && let Some(why) = why_not_fetch {
        notes.push(format!("{} runs on {cli_name}, so this run goes without fetching pages: {why}", name));
    }
    let web = agent_cli::WebTools { search: search_on, fetch: fetch_on, fetch_domains: if fetch_on { t.fetch_domains.clone() } else { vec![] } };
    (web, notes)
}

/// GA-322: what is wrong with the git folder of the card worktree `wt` of the project's repository `repo`, in a sentence
/// for the card's hold (`worktree::git_folder_problem`); None when nothing is. Off the async threads.
async fn git_folder_problem(repo: &Path, wt: &Path) -> Option<String> {
    let (repo, wt) = (repo.to_path_buf(), wt.to_path_buf());
    tokio::task::spawn_blocking(move || worktree::git_folder_problem(&repo, &wt)).await.ok().flatten()
}

/// GA-322: `git_folder_problem` once the run `run_id` has ended in its worktree `dir`, with the repository of its card's
/// project. None for a run without a worktree (as `record_head`), without a card, or of a project without a repository.
async fn git_folder_after(st: &AppState, run_id: &str, dir: &Path) -> Option<String> {
    if !dir.join(".git").exists() {
        return None;
    }
    let task = tasks::get(&st.db, core_runs::get(&st.db, run_id).ok()?.task_id.as_deref()?).ok()?;
    let project = projects::get(&st.db, task.project_id.as_deref()?).ok()?;
    let repo = project.repo_path.filter(|p| !p.trim().is_empty())?;
    git_folder_problem(Path::new(&repo), dir).await
}

/// Saves the commit the run's worktree `dir` ended at (`runs.head_sha`). With the one it started at, it gives the
/// commits the run made (`commits`). Only a worktree counts: never the commit of a repository around it.
pub(crate) fn record_head(db: &gizai_core::db::Db, run_id: &str, dir: &Path) {
    if !dir.join(".git").exists() {
        return;
    }
    if let Ok(sha) = worktree::rev_parse(dir, "HEAD") {
        let _ = core_runs::set_head_sha(db, run_id, &sha);
    }
}

/// The commits a finished run made, oldest first: from the commit it started at to the one it ended at, along its
/// branch's own line (`worktree::commits`). Read in its worktree, else in the project's repository (once the worktree
/// is gone: they share their commits).
pub fn commits(st: &AppState, run_id: &str) -> Result<Vec<worktree::Commit>, String> {
    let run = core_runs::get(&st.db, run_id).map_err(|e| e.to_string())?;
    let (Some(base), Some(head)) = (run.base_sha.as_deref(), run.head_sha.as_deref()) else {
        return Err("Hersir didn't save where this run started and ended".into());
    };
    if let Some(wt) = run.worktree_path.as_deref().map(Path::new).filter(|p| p.join(".git").exists())
        && let Ok(list) = worktree::commits(wt, base, head)
    {
        return Ok(list);
    }
    let repo = tasks::get(&st.db, run.task_id.as_deref().unwrap_or_default()).ok()
        .and_then(|t| projects::get(&st.db, t.project_id.as_deref().unwrap_or_default()).ok())
        .and_then(|p| p.repo_path).filter(|p| !p.trim().is_empty())
        .ok_or("Couldn't read its commits: its worktree is gone and its project has no git repository")?;
    worktree::commits(Path::new(&repo), base, head).map_err(|e| format!("Couldn't read its commits: {e}"))
}

/// The agent's model must be one its Claude Code offers (its /model list, or a full model id): a wrong name can't work.
/// When the list can't be read, the run starts and Claude Code itself says what is wrong.
async fn check_model(st: &AppState, cli: &gizai_core::clis::Cli, spec: &agent_cli::CliSpec, own_bin: bool, model: &str, agent: &str)
    -> Result<(), StartError> {
    if spec.kind != Kind::ClaudeCode || model.starts_with("claude-") {
        return Ok(());
    }
    let list = if own_bin {
        gizai_agents::models::fetch_models_with_env(&spec.bin, &st.data_dir, &spec.env).await.map_err(|e| e.to_string())
    } else {
        models_for(st, Some(cli.id.as_str()), false).await
    };
    let Ok(list) = list else { return Ok(()) };
    let base = model.split('[').next().unwrap_or(model);
    if list.is_empty() || list.iter().any(|m| m.value == model || m.value == base || m.resolved_model.as_deref() == Some(model)) {
        return Ok(());
    }
    let names: Vec<&str> = list.iter().map(|m| m.value.as_str()).collect();
    Err(StartError::Card(format!("{} has no model called {model} (it offers {}): pick another model for {agent} on the Team page",
                                 cli.name, names.join(", "))))
}

/// What a run's process left behind. `capped`: why Gizai stopped the run at a limit, if it did. `tools`: how many tool
/// calls it made. `moved_from`: the column the card was in before the start moved it on (To do → its next column).
/// `queued`: the queue started it, not a person. `refused`: the tool calls its CLI refused (Refused in this run).
/// `after_result`: Gizai ended its CLI because it stayed quiet once the agent was done (GA-221,
/// `process::ENDED_AFTER_RESULT`); `done_text`: then, without a result line, the agent's last text with its HERSIR_RESULT
/// line, which stands for the result.
struct Ran {
    result: Option<RunEvent>,
    capped: Option<String>,
    exit: String,
    tools: usize,
    moved_from: Option<String>,
    queued: bool,
    refused: Vec<Refusal>,
    after_result: bool,
    done_text: Option<String>,
    /// HT-19: the questions whether a tool may run that still waited for your answer when the run hit its time limit.
    unanswered: Vec<Ask>,
    /// HT-19: the agent's name, for the summary that asks them.
    agent_name: String,
}

/// HT-19: a run that hit its time limit while its questions waited for your answer ends with needs_decision and them,
/// so its card goes on hold with the question, as any agent's question does. `minutes`: the time limit.
fn unanswered_outcome(agent: &str, asks: &[Ask], minutes: u64) -> Outcome {
    let what: Vec<String> = asks.iter().map(|a| match a.command() {
        Some(c) => format!("to run `{c}`"),
        None => format!("to use {}", a.what()),
    }).collect();
    let summary = format!("{agent} asked {}, and nobody answered within the run's time limit of {minutes} minutes. Allow it in your \
                           CLI's settings, or answer it in the chat when it asks again, and continue the card.", what.join(" and "));
    Outcome {
        outcome: "needs_decision".into(),
        summary,
        issues: asks.iter().map(|a| format!("May {agent} {}?", match a.command() { Some(c) => format!("run `{c}`"), None => format!("use {}", a.what()) })).collect(),
    }
}

/// Claude Code's own words for a missing or expired login. HT-101: and the line of a CLI on ACP's wire that says you aren't
/// signed in (`wires::acp::Habits::sign_in_line`).
fn login_problem(error: &str) -> bool {
    let e = error.to_lowercase();
    ["/login", "not logged in", "invalid api key", "oauth token has expired", "authentication_error", "please log in", "not signed in:"]
        .iter().any(|m| e.contains(m))
}

/// `dir`: the run's worktree. `cli`: the CLI's name, for the reason a run failed.
async fn finish_run(st: &AppState, run_id: &str, task_id: &str, dir: &Path, ran: Ran, cli: &str) -> RunSummary {
    let Ran { result, capped, exit, tools, moved_from, queued, refused, after_result, done_text, unanswered, agent_name } = ran;
    let exit = exit.as_str();
    let stopped = st.runs.stopped.lock().unwrap().remove(run_id);
    let (cost, input, output, text, ok) = match (&result, done_text) {
        (Some(RunEvent::Result { cost_usd, input_tokens, output_tokens, text, is_error, .. }), _) =>
            ((cost_usd.unwrap_or(0.0) * 1_000_000.0).round() as i64, *input_tokens, *output_tokens, text.clone(), !is_error),
        // GA-221: Gizai ended the CLI after the agent's final text and no result line came: that text is the result.
        (_, Some(text)) if after_result => (0, 0, 0, text, true),
        _ => (0, 0, 0, String::new(), false),
    };
    let parsed = outcome::parse(&text);
    // Memory (GA-19): what the agent wants kept for its next runs. HT-89: shown on the run below, no longer saved in Memory.
    let learned = outcome::learned(&text);
    // Docs: the card's changelog line, from the agent that built it
    let changelog = outcome::changelog(&text);
    // "Run this for me" (GA-31): the commands a `needs_decision` asks you to run, kept with its verdict below.
    let run_for_me: Vec<String> = parsed.as_ref().filter(|o| o.outcome == "needs_decision").map(|o| o.run_for_me.clone()).unwrap_or_default();
    let verdict: Option<Outcome> = parsed.map(|o| Outcome { outcome: o.outcome, summary: o.summary, issues: o.issues });
    // GA-368: QA's summary of a pass, which becomes the description of the card's pull request once it is in Review
    let qa_passed: Option<String> = verdict.as_ref().filter(|v| v.outcome == "qa_pass").map(|v| v.summary.clone());
    // GA-221: a run whose CLI Gizai ended once the agent was done has finished, whatever its exit code.
    let finished = ok && (exit == "exit:0" || after_result);
    // While Gizai quits, a run that didn't finish was stopped by the quit, also when its agent ended first: logging
    // out sends SIGTERM to the agents as well as to Gizai. It doesn't count as a failure.
    let quit = is_closing(st) && (stopped || !finished);
    let cancelled = stopped || quit;
    let status = if cancelled { "cancelled" } else if capped.is_some() { "timed_out" } else if finished { "succeeded" } else { "failed" };
    // HT-19: it hit its time limit while a question waited for your answer: it ends with needs_decision and the question,
    // so the card goes on hold with it, as after any agent's question (a verdict of its own it wrote before is overruled).
    let asked = status == "timed_out" && !unanswered.is_empty();
    let verdict = if asked { Some(unanswered_outcome(&agent_name, &unanswered, get_settings(st).max_run_minutes)) } else { verdict };
    let run_for_me = if asked { vec![] } else { run_for_me };
    let error = match status {
        "cancelled" => Some(if quit { STOPPED_BY_QUIT } else { "stopped" }.to_string()),
        "timed_out" => capped.clone(),
        "failed" => Some(match &result {
            Some(RunEvent::Result { text, .. }) if !text.trim().is_empty() => format!("{cli}: {}", text.trim().chars().take(300).collect::<String>()),
            Some(RunEvent::Result { subtype, .. }) => format!("{cli} ended with {subtype}"),
            _ => {
                let tail = stderr_tail(run_id, st);
                format!("{cli} exited without a result ({}){}", exit.trim_start_matches("exit:"),
                        if tail.is_empty() { String::new() } else { format!(": {tail}") })
            }
        }),
        _ => None,
    };
    if status == "succeeded" && after_result {
        note_run(st, run_id, &after_result_note(cli));
    }
    // GA-322: first, whether the run changed its worktree's git folder (Codex's sandbox may write the worktree's own
    // folder in the repository's git folder). Then the card stays where it is, on hold with what changed, whatever the
    // run's answer, and Hersir pushes nothing. Its own git there doesn't read what changed (`worktree::git_command`).
    let tampered = git_folder_after(st, run_id, dir).await;
    if let Some(why) = &tampered {
        note_run(st, run_id, why);
    }
    record_head(&st.db, run_id, dir);
    let agent = core_runs::get(&st.db, run_id).map(|r| r.agent_id).unwrap_or_default();
    let unstarted = status == "failed" && tools == 0 && error.as_deref().is_some_and(login_problem);
    // Gizai pushes the card's branch itself (GA-56), before the run counts as ended and the card moves on, so the next
    // agent (QA) and the pull request Hersir opens after QA's pass (GA-368) find it on the remote, also when the agent's
    // own push was refused. Not after a run that couldn't start working, nor for a run Gizai's quitting stopped, nor
    // after one that changed its git folder.
    let pushed = if quit || unstarted || tampered.is_some() { None } else { push_after_run(st, run_id, dir).await };
    for text in pushed.as_ref().map(AfterRun::notes).unwrap_or_default() {
        note_run(st, run_id, &text);
    }
    let unpushed = tampered.or_else(|| pushed.and_then(|p| p.push.err()));
    // A Stop pressed while Gizai pushed came after the run had ended: it changes nothing.
    st.runs.stopped.lock().unwrap().remove(run_id);
    if !refused.is_empty() && let Err(e) = core_runs::set_refused(&st.db, run_id, &refused) {
        eprintln!("hersir: saving what run {run_id} was refused failed: {e}");
    }
    let _ = core_runs::finish(&st.db, run_id, status, verdict.as_ref(), cost, input, output, error.as_deref());
    // HT-154: a phone whose switch "A run failed" is on hears it (also one that couldn't start working: it needs you too)
    if status == "failed" {
        crate::notifications::run_failed(st, task_id, &agent_name, error.as_deref());
    }
    // HT-11: what of its input came from the prompt cache (part of it), as its result line says
    if let Some(RunEvent::Result { input_tokens, cache_read_tokens, .. }) = &result && *cache_read_tokens > 0 {
        let _ = core_runs::set_cache_reads(&st.db, run_id, crate::chat::cache_share(input, *cache_read_tokens, *input_tokens));
    }
    // HT-89: a `learned` list shows on the run (its log, in the Runs tab) and changes no note: Memory is the Chief's.
    if verdict.is_some() && let Some(text) = learned_note(&learned) {
        note_run(st, run_id, &text);
    }
    if status == "succeeded" && verdict.as_ref().is_some_and(|v| v.outcome == "ready_for_testing")
        && let Some((kind, line)) = &changelog
        && let Err(e) = gizai_core::devdocs::set_change(&st.db, Some(&agent), task_id, kind, line)
    {
        note_run(st, run_id, &format!("The card's changelog line wasn't kept: {e}"));
    }
    let mut moved = false;
    let mut nudge = None;
    // Only a run that finished has a verdict for the gates (HT-19: or one that timed out on your answer), and only then do its
    // commands to run count.
    let (gated, asks) = if status == "succeeded" || asked { (verdict.as_ref(), run_for_me.as_slice()) } else { (None, &[][..]) };
    // HT-111: what a batch does after this run: a builder's done answer on one of its cards, or QA's fail on its QA card; only
    // after a run whose verdict the gates applied (pushed, started, not stopped)
    let batch_step: Option<(String, String, Vec<String>)> = (unpushed.is_none() && !unstarted && !cancelled).then_some(()).and(gated)
        .filter(|v| matches!(v.outcome.as_str(), "ready_for_testing" | "qa_fail")).map(|v| (v.outcome.clone(), v.summary.clone(), v.issues.clone()));
    if let Some(reason) = &unpushed {
        // The push failed, or the run changed its git folder (GA-322): the card stays where it is, on hold with the
        // reason, whatever the run's answer (its summary is still posted), so it shows in the Inbox. Nothing retries: the
        // next run's end pushes again. Commands it asks you to run are kept with its verdict, so the held card still
        // shows them.
        if cancelled {
            hold_card(st, &agent, task_id, reason);
        } else if let Err(e) = workflow::hold_unpushed_with(&st.db, run_id, gated, asks, reason) {
            eprintln!("hersir: holding the card of run {run_id} failed: {e}");
        }
        if status == "failed" && !quit {
            pause_pull(st, &agent, error.as_deref().unwrap_or("its last run failed"));
        }
    } else if unstarted {
        // Claude Code couldn't start working (not logged in): not a failed run. The card goes back where it was, on hold;
        // one failure holds one card, so a card the queue started before another card's failure paused the agent only
        // waits again.
        let reason = error.clone().unwrap_or_default();
        let first = pause_pull(st, &agent, &reason);
        let done = if first || !queued { workflow::hold_unstarted(&st.db, run_id, &reason) } else { workflow::release_unstarted(&st.db, run_id) };
        if let Err(e) = done {
            eprintln!("hersir: holding the card of run {run_id} failed: {e}");
        }
        if let Some(from) = &moved_from {
            let _ = workflow::put_back(&st.db, &agent, task_id, from);
        }
    } else if !cancelled {
        match workflow::apply_outcome_with(&st.db, run_id, gated, asks) {
            Ok(g) => {
                moved = g.moved_to.is_some();
                // GA-70: the Chief took the question; it answers (and continues this session) or asks you.
                if let Some(lead) = &g.lead {
                    crate::ask_lead::start(st, run_id, lead);
                }
            }
            Err(e) => eprintln!("hersir: applying the outcome of run {run_id} failed: {e}"),
        }
        // It ended normally without its result line: Gizai continues it once (never after Stop, a limit or a failure).
        if status == "succeeded" && verdict.is_none() {
            nudge = nudge_for(st, run_id, task_id);
        }
        // A failing CLI must not run through the whole queue.
        if status == "failed" && !quit {
            pause_pull(st, &agent, error.as_deref().unwrap_or("its last run failed"));
        }
    }
    st.runs.live.lock().unwrap().remove(run_id);
    // HT-111: QA's fail on a batch's QA card sends the cards it names back to their builders before the agents take their next
    // cards, so the QA card, which builds on them, doesn't start again meanwhile
    let batch_role = batch_step.as_ref().and_then(|_| gizai_core::batches::of_task(&st.db, task_id).ok().flatten()).map(|(_, r)| r);
    if let (Some((outcome, summary, issues)), Some(gizai_core::batches::Role::Qa)) = (&batch_step, batch_role)
        && outcome == "qa_fail"
    {
        crate::batches::after_qa_fail(st, &agent, run_id, task_id, issues, summary);
    }
    (st.notify)(Note::RowsChanged("tasks"));
    (st.notify)(Note::RowsChanged("comments"));
    (st.notify)(Note::RunsChanged);
    // HT-140: a shared card's claim is released as its run ends; the card stays taken here, so its next run claims it again
    if !quit {
        let (st2, task, rid) = (st.clone(), task_id.to_string(), run_id.to_string());
        let _ = tokio::task::spawn_blocking(move || crate::claims::run_ended(&st2, &task, &rid)).await;
    }
    // A slot is free and the card may now belong to another agent (Testing → QA): agents take their next cards. A card
    // that was stopped or stayed put isn't restarted (`workflow::waiting_for`). Gizai's nudge goes first, so the queue
    // doesn't start the card afresh meanwhile.
    if !quit {
        let (st2, task, agent) = (st.clone(), task_id.to_string(), agent.clone());
        tokio::spawn(async move {
            if let Some(resume) = nudge {
                start_nudge(&st2, &task, &agent, resume).await;
            }
            pull(&st2).await;
        });
    }
    // In Review, now that the run has ended: after QA's pass Hersir opens the card's pull request itself, or gives the
    // branch's open one QA's new summary (GA-368), so agents need no GitHub login; the run's end waits for it. After any
    // other run a pull request the agent opened shows on the card at once, not at the next PR check.
    if let (Some((outcome, _, _)), Some(role)) = (&batch_step, batch_role) {
        // HT-111: a batch's card goes into the batch's feature branch, without QA (QA's fail on its QA card was handled above)
        if outcome == "ready_for_testing" && role == gizai_core::batches::Role::Card {
            crate::batches::after_builder(st, task_id).await;
        }
    } else if moved && tasks::get(&st.db, task_id).is_ok_and(|t| t.state_category == "review") {
        match &qa_passed {
            Some(summary) => {
                crate::pulls::open_after_qa(st, task_id, summary).await;
            }
            None => crate::pulls::check_soon(st, task_id),
        }
    }
    RunSummary { run_id: run_id.to_string(), status: status.into(), outcome: verdict.map(|v| v.outcome), cost_usd_micros: cost, error }
}

/// What Gizai's push after a run did (GA-56).
struct AfterRun {
    branch: String,
    /// What went, or why it couldn't, in plain words.
    push: Result<worktree::Pushed, String>,
    /// Files with uncommitted changes in the run's worktree: they stay there, Gizai pushes only commits.
    uncommitted: usize,
}

impl AfterRun {
    /// What the run's output says about it, a note each: what went ("Gizai pushed …", which the Run panel shows as good
    /// news) or why it couldn't, and the uncommitted changes left behind. Empty when nothing went and nothing was left.
    fn notes(&self) -> Vec<String> {
        let mut said: Vec<String> = match &self.push {
            Ok(worktree::Pushed::Commits(n)) => vec![format!("Hersir pushed {} ({n} {})", self.branch, if *n == 1 { "commit" } else { "commits" })],
            Ok(worktree::Pushed::Nothing) => vec![],
            Err(why) => vec![why.trim().to_string()],
        };
        if self.uncommitted > 0 {
            let n = self.uncommitted;
            said.push(format!("Its worktree has {n} uncommitted {}, which Hersir doesn't push", if n == 1 { "change" } else { "changes" }));
        }
        said.into_iter().map(|s| if s.ends_with('.') { s } else { s + "." }).collect()
    }
}

/// Gizai's push after a run (GA-56): the run's branch goes to the project's GitHub, Bitbucket or git link when it has
/// commits that remote doesn't have (`worktree::push_new_commits`). It goes where Open pull request pushes and over the
/// same Push over setting (`pulls::push_to`, `pulls::push_over_for`), never forced and tried once, so it doesn't matter
/// whether the agent's own push was refused. None: nothing to push to (no link or repository) or no branch.
async fn push_after_run(st: &AppState, run_id: &str, dir: &Path) -> Option<AfterRun> {
    let run = core_runs::get(&st.db, run_id).ok()?;
    let branch = run.branch.filter(|b| !b.trim().is_empty())?;
    let task = tasks::get(&st.db, run.task_id.as_deref()?).ok()?;
    // HT-111: a batch's card started from the batch's feature branch, which the remote has
    let project = crate::batches::project_for(st, &task.id, &projects::get(&st.db, task.project_id.as_deref()?).ok()?);
    let repo = PathBuf::from(project.repo_path.clone().filter(|p| !p.trim().is_empty())?);
    let link = gizai_core::repo_url::normalize(project.repo_url.as_deref()?).ok().flatten()?;
    let (st2, dir) = (st.clone(), dir.to_path_buf());
    let after = tokio::task::spawn_blocking(move || {
        let push = push_card(&st2, &project, &repo, &link, &branch);
        AfterRun { uncommitted: worktree::uncommitted(&dir).unwrap_or(0), branch, push }
    }).await;
    match after {
        Ok(a) => {
            if let Err(why) = &a.push {
                // git's words, without a login in a remote's address (GA-281)
                eprintln!("hersir: after run {run_id}: {}", redact::hidden(why));
            }
            Some(a)
        }
        Err(e) => {
            eprintln!("hersir: pushing after run {run_id} failed: {e}");
            None
        }
    }
}

/// Gizai's push of a card's `branch` (GA-56), after a run and for a person's card (GA-111, `hand::push`): to the
/// project's link `link`, through your remote for it (where Open pull request pushes, `pulls::push_to`) and over the same
/// Push over setting (`pulls::push_over_for`), only when the branch has commits that remote doesn't have
/// (`worktree::push_new_commits`), never forced, tried once. Blocking: it talks to the remote.
pub(crate) fn push_card(st: &AppState, project: &Project, repo: &Path, link: &gizai_core::repo_url::RepoUrl, branch: &str)
    -> Result<worktree::Pushed, String> {
    let over = crate::pulls::push_over_for(st, &link.provider).map_err(|e| format!("Couldn't push {branch}: {e}"))?;
    // the main branch the card started from, as last fetched: the remote has its commits
    let base = crate::git::start_point(project, repo, None).map_err(crate::pulls::plain)?;
    worktree::push_new_commits(repo, &crate::pulls::push_to(repo, &link.url), branch, &base, &over).map_err(crate::pulls::plain)
}

/// GA-111: Open in editor, on a card assigned to you (contract C4's start). Its worktree is made, or taken over, and
/// prepared from main just fetched, as for an agent's run (`open_worktree`, `prepare_worktree`); meanwhile the card
/// counts as starting (`working_on`), so no agent's run starts on it. Then, in one write, it is pinned to you, you become
/// its implementer and it moves on from To do as you (`workflow::start_by_hand`). A preparation that fails puts no hold
/// on the card: the error says why, and the next Open in editor prepares again. Refused, in a plain sentence, while an
/// agent works on the card or its run starts, as `workflow::start_by_hand_check` says (an archived card, one not
/// assigned to you, one in Deploy, Done or Cancelled), and when the card's worktree is on another branch than the card's.
/// On a card that is yours by hand already it makes sure the worktree is there and ready. Returns the worktree.
pub async fn start_by_hand(st: &AppState, task_id: &str) -> Result<worktree::Worktree, String> {
    if is_closing(st) {
        return Err("Hersir is quitting".into());
    }
    let task = tasks::get(&st.db, task_id).map_err(|e| e.to_string())?;
    let busy = || format!("An agent is working on {}: wait for its run to end", task.identifier);
    if working_on(st, task_id) {
        return Err(busy());
    }
    workflow::start_by_hand_check(&st.db, &st.you_id, task_id).map_err(|e| e.to_string())?;
    let _starting = Starting::take(st, task_id, None).ok_or_else(busy)?;
    let project = projects::get(&st.db, task.project_id.as_deref().unwrap_or_default()).map_err(|e| e.to_string())?;
    let repo = project.repo_path.clone().filter(|p| !p.trim().is_empty())
        .ok_or_else(|| format!("Link a git repository to {} first (project page → Edit)", project.name))?;
    let start = {
        let (p, dir) = (project.clone(), PathBuf::from(&repo));
        tokio::task::spawn_blocking(move || crate::git::start_point(&p, &dir, Some(crate::git::START_FETCH_LIMIT)))
            .await.map_err(|e| e.to_string())?.map_err(crate::pulls::plain)?
    };
    if project.repo_url.is_some() {
        crate::code::fetched(st, &project.key);
    }
    let wt = open_worktree(st, &project, &task, Path::new(&repo), &start).await.map_err(StartError::message)?;
    // Commit, Push and Hand over work on the card's branch (`hand`): its worktree must have it checked out.
    if let Some(b) = task.branch.as_deref().filter(|b| !b.trim().is_empty() && *b != wt.branch) {
        return Err(format!("{}'s worktree is on branch {}, not on the card's branch {b}: switch it back first", task.identifier, wt.branch));
    }
    // GA-322: nor one whose git folder a run changed, which your editor's git would follow
    if let Some(why) = git_folder_problem(Path::new(&repo), &wt.path).await {
        return Err(why);
    }
    if let Some(todo) = worktree::unprepared(&wt.path) {
        prepare_worktree(st, None, &task, &project, Path::new(&repo), &wt, todo).await.map_err(StartError::message)?;
    }
    workflow::start_by_hand(&st.db, &st.you_id, task_id, &wt.branch).map_err(|e| e.to_string())?;
    (st.notify)(Note::RowsChanged("tasks"));
    Ok(wt)
}

/// GA-221: the note on a finished run whose CLI (`cli`) Gizai ended because it hadn't exited once the agent was done.
fn after_result_note(cli: &str) -> String {
    let minutes = process::AFTER_RESULT.as_secs() / 60;
    format!("{cli} hadn't exited {minutes} minutes after the agent's final message, so Hersir ended it and kept the result. \
             Something the run started was probably still running in the background, such as a server.")
}

/// HT-89: the note on a run whose result line has a `learned` list (`outcome::learned`): the lines as the agent wrote them, under
/// a line that says they aren't kept, as Memory is the Chief's. A line that looks like a secret (`memory::secret_in`) isn't shown.
/// None without lines.
pub fn learned_note(lines: &[String]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    let listed: Vec<String> = lines.iter().map(|l| match gizai_core::memory::secret_in(l) {
        Some(_) => "- (a line that looks like a secret, not shown)".to_string(),
        None => format!("- {l}"),
    }).collect();
    Some(format!("{LEARNED_NOT_KEPT}\n{}", listed.join("\n")))
}

/// HT-89: the first line of `learned_note`.
pub const LEARNED_NOT_KEPT: &str = "What this run learned isn't kept: Memory is the Chief's. What the next agent here needs goes in the \
repository's AGENTS.md.";

/// Gizai's note on a run that is ending: in its log, where Show output reads it later, and in the Run panel now.
pub(crate) fn note_run(st: &AppState, run_id: &str, text: &str) {
    if let Ok(run) = core_runs::get(&st.db, run_id) {
        use std::io::Write;
        let added = std::fs::OpenOptions::new().create(true).append(true).open(&run.log_path)
            .and_then(|mut log| writeln!(log, "{}", agent_cli::note_line(text)));
        if let Err(e) = added {
            eprintln!("hersir: couldn't add a note to the log of run {run_id}: {e}");
        }
    }
    push_event(st, run_id, RunEvent::Note { text: text.to_string() });
}

/// HT-19: the questions of the live runs that wait for your answer, the oldest first (`waiting::entries`).
pub fn open_asks(st: &AppState) -> Vec<OpenAsk> {
    let live = st.runs.live.lock().unwrap();
    let mut out: Vec<OpenAsk> = live.iter().flat_map(|(run_id, l)| l.asks.iter().map(move |a| OpenAsk {
        run_id: run_id.clone(), task_id: l.task_id.clone(), agent_name: l.agent_name.clone(), ask: a.clone(),
    })).collect();
    out.sort_by(|a, b| a.ask.since.cmp(&b.ask.since).then_with(|| a.run_id.cmp(&b.run_id)));
    out
}

/// HT-19: your answer to the question `request_id` of the live run `run_id` (under Waiting for you): `allow` lets its tool
/// run this once; `always` lets it run and gives Claude Code the question's own suggestions, so it asks no more for what
/// they cover (none: as `allow`); `deny` makes the tool's call fail, and the agent goes on without it. The question
/// leaves the list, and the Run panel notes the answer. An error when the run has ended, or the question was answered.
pub fn answer(st: &AppState, run_id: &str, request_id: &str, answer: &str) -> Result<(), String> {
    let (ask, answers) = {
        let live = st.runs.live.lock().unwrap();
        let Some(l) = live.get(run_id) else { return Err("This run has ended, so it no longer waits for an answer".into()) };
        let Some(ask) = l.asks.iter().find(|a| a.request_id == request_id).cloned() else {
            return Err("This question was answered already".into());
        };
        (ask, l.answers.clone())
    };
    let (reply, said) = match answer {
        "allow" => (process::Answer::Allow { updated_permissions: vec![] }, "You allowed"),
        "always" => (process::Answer::Allow { updated_permissions: ask.suggestions.clone() }, "You always allowed"),
        "deny" => (process::Answer::Deny { message: DENIED.into() }, "You denied"),
        other => return Err(format!("{other} isn't an answer: allow, always or deny")),
    };
    let sent = answers.answer(request_id, reply).map_err(|e| e.to_string());
    // Answered, or it can't be any more (its turn is over): either way it waits no longer.
    if let Some(l) = st.runs.live.lock().unwrap().get_mut(run_id) {
        l.asks.retain(|a| a.request_id != request_id);
    }
    (st.notify)(Note::RowsChanged("runs"));
    sent?;
    push_event(st, run_id, RunEvent::Note { text: format!("{said}: {}", ask.what()) });
    Ok(())
}

/// HT-19: what the agent reads when you deny its question.
pub const DENIED: &str = "The user denied this in Hersir's chat. Go on without it.";

/// The live run's next event: numbered, kept for the Run panel (its last `BUFFER`) and queued for the window (`stream`),
/// all under the live runs' lock, so the window gets them in `seq` order. Nothing when the run isn't live.
fn push_event(st: &AppState, run_id: &str, event: RunEvent) {
    let mut live = st.runs.live.lock().unwrap();
    let Some(l) = live.get_mut(run_id) else { return };
    let seq = l.next_seq;
    l.next_seq += 1;
    l.events.push(SeqEvent { seq, event: event.clone() });
    if l.events.len() > BUFFER {
        l.events.remove(0);
    }
    crate::stream::run_event(st, run_id, SeqEvent { seq, event });
}

/// Gizai's nudge (GA-54): a run that ended normally without its HERSIR_RESULT line (succeeded, `no_result`) is continued
/// once, by itself, in the same session, like Continue. Often the agent ended its message to wait for something outside
/// the run (CI, a release, a deploy), and nothing would ever wake it up. What to resume, or None: the run was Gizai's
/// nudge itself (its card is held stalled instead, `workflow::apply_outcome`), the card is on hold (the third run
/// without a result holds it too), a person moved it to Backlog, Done or Cancelled, or its CLI has no session to resume
/// or its worktree is gone.
fn nudge_for(st: &AppState, run_id: &str, task_id: &str) -> Option<Resume> {
    let run = core_runs::get(&st.db, run_id).ok()?;
    if run.status != "succeeded" || run.outcome.as_deref() != Some("no_result") || run.nudged {
        return None;
    }
    let task = tasks::get(&st.db, task_id).ok()?;
    if task.hold.is_some() || task.archived_at.is_some() || matches!(task.state_category.as_str(), "backlog" | "done" | "cancelled") {
        return None;
    }
    let cli = crate::clis::of_agent(st, run.adapter.as_deref()).ok()?;
    if !Kind::parse(&cli.kind).is_some_and(Kind::can_resume) || !run.worktree_path.as_deref().is_some_and(|p| Path::new(p).is_dir()) {
        return None;
    }
    let session = run.session_id.filter(|s| !s.is_empty())?;
    Some(Resume { session, cli, reason: "it ended without a result".into(), answer: None, nudge: true, note: None })
}

/// Starts Gizai's nudge (`nudge_for`) only when a start is allowed now: Gizai isn't quitting, agents aren't paused in
/// Settings, the agent's pull isn't paused, the agent is active, within its budget and its cards at once, and "Runs at
/// once" has room. Otherwise nothing changes: the run stays without a result. Like the queue's start, one that can't
/// work holds the card "blocked" (`start_background`). Boxed, like `pull`: a finishing run starts it (start → finish →
/// nudge → start).
fn start_nudge<'a>(st: &'a AppState, task_id: &'a str, agent_id: &'a str, resume: Resume)
    -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        if !takes_cards(st, agent_id) {
            return;
        }
        let Ok(agent) = team::agent(&st.db, agent_id) else { return };
        // its cards under way, those still starting too (GA-191)
        if under_way(st, Some(agent_id), None) as i64 >= agent.max_runs.max(1) {
            return;
        }
        // The start checks the rest: active, budget, Runs at once (a wait, so nothing changes). Its own trigger
        // (`result_nudge`), so the Runs list tells it from a Continue.
        if start_background(st, task_id, agent_id, core_runs::RESULT_NUDGE, Some(resume), None, None).await.is_some() {
            eprintln!("hersir: a run on card {task_id} ended without a result: continued it once");
        }
    })
}

/// The last lines the CLI wrote to stderr (argument errors, login problems), at most 400 characters.
fn stderr_tail(run_id: &str, st: &AppState) -> String {
    let Ok(run) = core_runs::get(&st.db, run_id) else { return String::new() };
    let text = std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(3)..].join(" · ");
    let chars: Vec<char> = tail.chars().collect();
    if chars.len() > 400 { chars[chars.len() - 400..].iter().collect() } else { tail }
}

/// Starts a run and waits for it to finish (tests, and anything that wants the result).
pub async fn run_once(st: &AppState, task_id: &str, agent_id: Option<String>, bin_override: Option<String>) -> Result<RunSummary, String> {
    let (_, done) = start(st, task_id, agent_id, bin_override, "manual").await?;
    done.await.map_err(|e| e.to_string())
}

/// A card changed (it landed in a column or was assigned): the agents take their best waiting cards (`pull`), so a card
/// waits its turn by priority. Returns the card's
/// identifier when it was one of the cards started. Boxed because a finishing run pulls the next one (start → finish →
/// pull → start).
pub fn dispatch<'a>(st: &'a AppState, task_id: &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
    Box::pin(dispatch_inner(st, task_id))
}

async fn dispatch_inner(st: &AppState, task_id: &str) -> Option<String> {
    let started = pull(st).await;
    if !started.iter().any(|(t, _)| t == task_id) {
        return None;
    }
    tasks::get(&st.db, task_id).ok().map(|t| t.identifier)
}

/// The queue: each active agent whose pull isn't paused takes its best waiting cards (`workflow::waiting_for`: the cards
/// of the Auto columns it is on and the cards assigned to it in Auto columns, by priority) until it is at its cards at
/// once, the "Runs at once" limit is reached, or nothing waits. Its old wake-up setting changes nothing. Runs when a card
/// lands in a column, whenever a run ends, and once a minute. Returns the cards it started, with their runs' handles.
pub fn pull(st: &AppState) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<(String, tokio::task::JoinHandle<RunSummary>)>> + Send + '_>> {
    Box::pin(pull_inner(st))
}

async fn pull_inner(st: &AppState) -> Vec<(String, tokio::task::JoinHandle<RunSummary>)> {
    if blocking(st, |st| get_settings(st).agents_paused).await.unwrap_or(true) || is_closing(st) {
        return vec![];
    }
    // The lock covers choosing and claiming the cards only (GA-191): the next pull (a run's end, a card that changed, the
    // minute's) claims more while these start, and the claims count against the run limits (`under_way`).
    let claims = {
        let _one = st.runs.pulling.lock().await;
        blocking(st, claim_cards).await.unwrap_or_default()
    };
    // Each claimed card's start (the fetch, its worktree, the copies, the install) in a task of its own: one card's install
    // doesn't hold up the next card. An agent's cards pass their quick checks one after the other, best first, so a start
    // that can't work (a wrong model, no repository) holds the best card and the others go back to waiting, as before.
    let mut checked: HashMap<String, tokio::sync::oneshot::Receiver<()>> = HashMap::new();
    let starts: Vec<_> = claims.into_iter().map(|c| {
        let (tell, told) = tokio::sync::oneshot::channel();
        let before = checked.insert(c.agent.clone(), told);
        let st = st.clone();
        tokio::spawn(async move {
            if let Some(before) = before {
                let _ = before.await;
            }
            // a card this pull started may have failed already: a failing CLI must not run through the queue
            let agent = c.agent.clone();
            if !blocking(&st, move |st| takes_cards(st, &agent)).await.unwrap_or(false) {
                return None;
            }
            let task = c.task.clone();
            start_background(&st, &task, &c.agent, "assigned", None, Some(c.claim), Some(tell)).await.map(|done| (task, done))
        })
    }).collect();
    let mut started = vec![];
    for s in starts {
        if let Ok(Some(s)) = s.await {
            started.push(s);
        }
    }
    started
}

/// A card the queue claimed for an agent's run (`claim_cards`).
struct Claimed {
    task: String,
    agent: String,
    claim: Starting,
}

/// The queue's choice: each active agent whose pull isn't paused takes its best waiting cards nobody works on, until it
/// has its cards at once under way or "Runs at once" is reached, counting the runs under way and the cards claimed so far
/// (`under_way`). Each is claimed for its agent at once, so no other start takes it.
fn claim_cards(st: &AppState) -> Vec<Claimed> {
    let max = get_settings(st).max_concurrent_runs as usize;
    // GA-202: while memory is short no card starts; each start checks again (`start_inner`).
    if crate::run_memory::wait_reason(st).is_some() {
        return vec![];
    }
    // GA-369: whether this computer is busy, read at each pull so the board check never sees an old answer. The cards are
    // claimed anyway: each start that waits for it says so in its card's activity (`start_inner`).
    let _ = crate::run_cpu::busy_reason(st);
    let mut claimed = vec![];
    for (_, a) in team::all_agents(&st.db).unwrap_or_default() {
        if a.status != "active" || !takes_cards(st, &a.actor_id) {
            continue;
        }
        let slots = a.max_runs.max(1) as usize;
        while under_way(st, Some(&a.actor_id), None) < slots && under_way(st, None, None) < max {
            let live: HashSet<String> = st.runs.live.lock().unwrap().values().map(|l| l.task_id.clone()).collect();
            let waiting = workflow::waiting_for(&st.db, &a.actor_id).unwrap_or_default();
            // GA-212: a card in Testing waits while its project's Test runs at once is full, the cards claimed so far
            // counted (they are starting); the agent takes its next card.
            let Some((task, claim)) = waiting.into_iter().filter(|t| !live.contains(t) && test_runs_full(st, t).is_none())
                .find_map(|t| Starting::take(st, &t, Some(&a.actor_id)).map(|c| (t, c))) else { break };
            claimed.push(Claimed { task, agent: a.actor_id.clone(), claim });
        }
    }
    claimed
}

/// `f` with the state on a thread that may wait (for the database, /proc, git or a shell), not on the async runtime's
/// threads, which every async command and event also needs (GA-191). None when `f` panicked.
async fn blocking<T: Send + 'static>(st: &AppState, f: impl FnOnce(&AppState) -> T + Send + 'static) -> Option<T> {
    let st = st.clone();
    tokio::task::spawn_blocking(move || f(&st)).await.ok()
}
