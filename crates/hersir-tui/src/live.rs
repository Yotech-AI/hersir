//! Live: what Hersir says changed, and what hersir-tui loads again for it, as the window does for the same event.
//!
//! - `rows-changed` `{table}`: a write. The window loads again only the reads that show that table (`src/lib/tables.ts`,
//!   `READS`), once per frame however many came; here once per draw (`App::refresh`), with the same tables (`reads`).
//! - `runs-changed`: a run started or ended. The window loads `live_runs` again (`src/lib/useLiveRuns.ts`): the status
//!   bar's "at work" and the cards' ● marks.
//! - `run-events` `{runId, events: [{seq, event}]}`: a live run's new events, at most once per run every 250 ms. The
//!   views that show a run take them (`Changed::run_events`); nothing is loaded again for them.
//! - `chat-events` `{threadId, events}`: a chat's answer as it is written, at most once per chat every 250 ms. A batch with
//!   a `message` (yours, the Chief's, a tool's, a note) loads that chat's messages again (`Changed::chat`); the text being
//!   written isn't shown: the Chief's reply shows when it is a message.
//! - `chat-changed`: an answer started or ended; the open chat asks again whether the Chief answers there (`chat_live`).
//! - The connection back after it was lost (`Live::Back`): everything, as nothing was heard meanwhile; a run's log asks
//!   for its events after the last one it has.
//!
//! - `terminals-changed` (the whole list of Hersir's terminals): the Chief's pane sees its session end (GA-413), and
//!   where its terminal shows while another place has it (`attachedTo`, GA-423).
//! - A terminal's output (`Live::Output`, from C1's `attach`): not an event and not a read; it goes straight to the views
//!   (`View::output`, the Chief's pane), with nothing loaded again. So does C1's `terminal-taken` (`Live::Taken`,
//!   `View::taken`), in its order with the output: another place took the terminal.
//! - `backups-changed`, `restore-changed` and `update-changed` (GA-415): Settings' Data and Updates load again
//!   (`Changed::event`); a restore or an update ends with Hersir restarting, and hersir-tui reconnects.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The events hersir-tui watches.
pub const WATCH: &[&str] = &[
    "rows-changed",
    "runs-changed",
    "run-events",
    "chat-events",
    "chat-changed",
    "terminals-changed",
    "backups-changed",
    "restore-changed",
    "update-changed",
];

/// The events that change nothing but what Settings shows of them (`Changed::events`).
pub const SETTINGS_EVENTS: &[&str] = &["backups-changed", "restore-changed", "update-changed"];

/// What a `Source` connected to Hersir tells the app, from its own thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Live {
    /// One of Hersir's events (`WATCH`), with the window's payload.
    Event { name: String, payload: Value },
    /// An attached terminal's output (`terminal-output`): its id, its number (from 1 after each `attach`) and its bytes.
    Output { id: String, seq: u64, data: Vec<u8> },
    /// GA-423: another place took an attached terminal (`terminal-taken`): its id and that place ("window",
    /// "hersir-tui"). Its output comes no more.
    Taken { id: String, by: String },
    /// The connection is lost: the status bar says "Reconnecting…" (`Source::connection`).
    Lost,
    /// Connected again, watching again: everything loads again.
    Back,
}

/// What changed since the last draw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changed {
    /// Everything (connected again).
    pub all: bool,
    /// The tables `rows-changed` named.
    pub tables: BTreeSet<String>,
    /// A run started or ended (`runs-changed`).
    pub runs: bool,
    /// Live runs' new events (`run-events`), by run id, as Hersir sent them (`{seq, event}`), in the order they came.
    pub run_events: BTreeMap<String, Vec<Value>>,
    /// The chats with a new or changed message (`chat-events` with a `message`), by id.
    pub chats: BTreeSet<String>,
    /// A chat's answer started or ended (`chat-changed`).
    pub chat_live: bool,
    /// Hersir's terminals as `terminals-changed` listed them last (the window's `TerminalSession`s).
    pub terminals: Option<Value>,
    /// Other events that came (`SETTINGS_EVENTS`: `backups-changed`, …), by name.
    pub events: BTreeSet<String>,
}

impl Changed {
    pub fn everything() -> Changed {
        Changed { all: true, ..Changed::default() }
    }

    pub fn is_empty(&self) -> bool {
        !self.all
            && !self.runs
            && self.tables.is_empty()
            && self.run_events.is_empty()
            && self.chats.is_empty()
            && !self.chat_live
            && self.terminals.is_none()
            && self.events.is_empty()
    }

    /// Only live runs' new events: no read may have changed.
    pub fn only_run_events(&self) -> bool {
        !self.all && !self.runs && self.tables.is_empty() && self.chats.is_empty() && !self.chat_live && self.events.is_empty()
    }

    /// Whether the event `name` came (`backups-changed`), or everything changed.
    pub fn event(&self, name: &str) -> bool {
        self.all || self.events.contains(name)
    }

    /// Whether the chat `thread_id`'s messages may have changed: a message in it, or everything.
    pub fn chat(&self, thread_id: &str) -> bool {
        self.all || self.chats.contains(thread_id) || self.tables.contains("chat_messages")
    }

    /// Whether a read of these tables shows something that changed.
    pub fn any(&self, tables: &[&str]) -> bool {
        self.all || tables.iter().any(|t| self.tables.contains(*t))
    }

    /// Whether the answer to the window's read command `cmd` may have changed (`reads`).
    pub fn read(&self, cmd: &str) -> bool {
        self.any(reads(cmd))
    }

    /// As `read`, without the tables that only feed its counts (`counts`): for what shows the read but not its counts
    /// (the board, the sidebar, a picker), as the window's `useData` with `counts: false`.
    pub fn read_without_counts(&self, cmd: &str) -> bool {
        let skip = counts(cmd);
        self.all || reads(cmd).iter().any(|t| !skip.contains(t) && self.tables.contains(*t))
    }

    /// Adds what an event says changed; an event that changes nothing shown is left out.
    pub fn add(&mut self, live: &Live) {
        match live {
            Live::Event { name, payload } => match name.as_str() {
                "rows-changed" => match payload.get("table").and_then(Value::as_str) {
                    Some(table) => {
                        self.tables.insert(table.to_string());
                    }
                    // a write that doesn't say which table: every read, as the window's for a read it doesn't know
                    None => self.all = true,
                },
                "runs-changed" => self.runs = true,
                "run-events" => {
                    if let Some(run) = payload.get("runId").and_then(Value::as_str) {
                        let events = payload.get("events").and_then(Value::as_array).cloned().unwrap_or_default();
                        self.run_events.entry(run.to_string()).or_default().extend(events);
                    }
                }
                "chat-changed" => self.chat_live = true,
                "terminals-changed" => self.terminals = Some(payload.clone()),
                other if SETTINGS_EVENTS.contains(&other) => {
                    self.events.insert(other.to_string());
                }
                "chat-events" => {
                    let events = payload.get("events").and_then(Value::as_array);
                    let message = events.is_some_and(|evs| evs.iter().any(|e| e.get("kind").and_then(Value::as_str) == Some("message")));
                    if message && let Some(id) = payload.get("threadId").and_then(Value::as_str) {
                        self.chats.insert(id.to_string());
                    }
                }
                _ => {}
            },
            Live::Output { .. } | Live::Taken { .. } | Live::Lost => {}
            Live::Back => self.all = true,
        }
    }
}

const CARDS: &[&str] = &["tasks", "workflow_states", "projects", "actors", "runs", "labels"];
const CHATS: &[&str] = &["chat_threads", "chat_messages", "pending_actions", "tasks"];

/// The tables the answer to the window's read command `cmd` comes from, as `src/lib/tables.ts`'s `READS` has them,
/// counts included (`counts` names those; `Changed::read_without_counts` leaves them out). A read it doesn't know:
/// none, so only `Changed::everything` loads it again.
pub fn reads(cmd: &str) -> &'static [&'static str] {
    match cmd {
        "list_tasks" | "get_task" | "get_builds_on" => CARDS,
        "list_comments" => &["comments", "actors"],
        "list_teams" => &["teams"],
        "get_team" => &["teams", "team", "actors", "workflow_states", "labels"],
        "list_chat_threads" => CHATS,
        // a call's preview reads the board and memory as they are now (src-tauri's tools/preview.rs)
        "pending_actions" => &["pending_actions", "chat_threads", "tasks", "docs", "actors", "team", "projects"],
        "list_runs" => &["runs", "tasks", "actors"],
        "list_files" => &["files"],
        // GA-414: the projects', clients', agents', people's and labels' pages, with their counts
        "list_projects" | "get_project" => &["projects", "clients", "tasks", "runs"],
        "list_clients" | "get_client" => &["clients", "contacts", "tasks", "projects"],
        "list_contacts" => &["contacts"],
        "get_agent" => &["actors", "team", "teams"],
        "agent_runs" => &["runs", "tasks", "actors"],
        "list_users" => &["actors", "tasks"],
        "list_labels" => &["labels", "tasks"],
        "project_time" => &["runs", "tasks", "workflow_states"],
        // GA-415: Memory, Docs, Usage and Settings (src/lib/tables.ts; Settings' own reads answer from the settings rows)
        "memory_notes" => &["docs", "actors", "runs", "chat_messages"],
        "memory_recent" => &["docs", "actors", "runs", "tasks"],
        "memory_search" | "list_docs" | "get_doc" => &["docs"],
        "usage_summary" => &["runs", "tasks", "actors", "projects", "teams"],
        "subscription_limits" => &["subscription_limits", "settings", "actors", "team", "teams", "chat_threads"],
        "get_settings" | "list_clis" | "list_mcp_servers" | "ask_lead_enabled" | "memory_enabled" => &["settings"],
        _ => &[],
    }
}

/// Of a read's tables (`reads`), those that only feed its counts and sums, as `src/lib/tables.ts`'s `COUNTS`: a
/// project's open and done cards and this month's cost, a person's open cards, a client's projects and cards. What
/// doesn't show them (the board, the sidebar, a picker) leaves them out, so a card's write doesn't load its projects.
pub fn counts(cmd: &str) -> &'static [&'static str] {
    match cmd {
        "list_projects" | "get_project" => &["tasks", "runs"],
        "list_users" => &["tasks"],
        "list_clients" | "get_client" => &["tasks", "projects"],
        _ => &[],
    }
}
