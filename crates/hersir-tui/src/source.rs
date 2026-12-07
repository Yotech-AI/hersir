//! Where the views' data comes from: a `Source` answers the window's own commands (`src/api.ts`), by name and with the
//! window's arguments. `--demo` has the demo data (`demo.rs`); without it, the Hersir on this computer (`hersir.rs`). No
//! view knows which it has.
use crate::model::{ChatMessage, ChatStatus, ChatThread, LiveRun, PendingCall, SeqEvent, Team};
use gizai_core::builds_on::BuildsOn;
use gizai_core::model::{Comment, FileRow, Project, Run, Task, TaskFilter};
use gizai_core::team::TeamSummary;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt;

/// Why a command has no answer, as a sentence to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceError(pub String);

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Answer<T> = Result<T, SourceError>;

/// What the status bar says about the connection: "Demo data", "Hersir on <computer>" or "Reconnecting…".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub text: String,
    /// Something is wrong (not connected): the status bar shows it as an error.
    pub problem: bool,
}

pub trait Source {
    /// The answer to one of the window's commands, with its arguments in camelCase as the window's `invoke` sends them
    /// (`list_comments` with `{"taskId": …}`).
    fn call(&self, cmd: &str, args: Value) -> Answer<Value>;
    /// The connection, for the status bar.
    fn connection(&self) -> Connection;
    /// What the status line should say once, taken: Hersir's sentence for a call it refused, or why reconnecting doesn't
    /// work. None: nothing new.
    fn take_notice(&self) -> Option<String> {
        None
    }
}

/// The window's commands the views use, typed: `source.list_tasks(…)`. Each is `call` with the window's arguments; the
/// answer is read into gizai-core's model types, else into the crate's own (`model.rs`).
pub trait Commands: Source {
    fn you_id(&self) -> Answer<String> {
        ask(self, "you_id", json!({}))
    }
    fn list_teams(&self) -> Answer<Vec<TeamSummary>> {
        ask(self, "list_teams", json!({}))
    }
    /// A team with its board's columns and members; None: the first team.
    fn get_team(&self, id: Option<&str>) -> Answer<Team> {
        ask(self, "get_team", json!({ "id": id }))
    }
    fn list_projects(&self) -> Answer<Vec<Project>> {
        ask(self, "list_projects", json!({}))
    }
    fn list_tasks(&self, filter: &TaskFilter) -> Answer<Vec<Task>> {
        ask(self, "list_tasks", json!({ "filter": filter }))
    }
    fn get_task(&self, id: &str) -> Answer<Task> {
        ask(self, "get_task", json!({ "id": id }))
    }
    fn get_builds_on(&self, id: &str) -> Answer<BuildsOn> {
        ask(self, "get_builds_on", json!({ "id": id }))
    }
    fn list_comments(&self, task_id: &str) -> Answer<Vec<Comment>> {
        ask(self, "list_comments", json!({ "taskId": task_id }))
    }
    fn list_runs(&self, task_id: &str) -> Answer<Vec<Run>> {
        ask(self, "list_runs", json!({ "taskId": task_id }))
    }
    /// A card's files (`ownerType` "task").
    fn list_files(&self, owner_type: &str, owner_id: &str) -> Answer<Vec<FileRow>> {
        ask(self, "list_files", json!({ "ownerType": owner_type, "ownerId": owner_id }))
    }
    /// The runs that work now, on any card.
    fn live_runs(&self) -> Answer<Vec<LiveRun>> {
        ask(self, "live_runs", json!({}))
    }
    /// A run's events numbered after `after_seq` (all of them for None), oldest first, at most the last 500.
    fn run_events(&self, run_id: &str, after_seq: Option<u64>) -> Answer<Vec<SeqEvent>> {
        ask(self, "run_events", json!({ "runId": run_id, "afterSeq": after_seq }))
    }
    /// Every chat, newest activity first (the Inbox counts those that wait for you).
    fn list_chat_threads(&self) -> Answer<Vec<ChatThread>> {
        ask(self, "list_chat_threads", json!({ "limit": null }))
    }
    /// A chat's calls of the Chief's that wait for your Approve, each with what it would do now.
    fn pending_actions(&self, thread_id: &str) -> Answer<Vec<PendingCall>> {
        ask(self, "pending_actions", json!({ "threadId": thread_id }))
    }
    /// Approve: runs exactly that call, once; its answer says what happened (`resultMd`). Refused, with Hersir's
    /// sentence, for a call that no longer waits.
    fn approve_pending_action(&self, id: &str) -> Answer<PendingCall> {
        ask(self, "approve_pending_action", json!({ "id": id }))
    }
    /// Approve all: the calls `ids`, one after the other in that order; those that no longer wait are skipped.
    fn approve_pending_actions(&self, ids: &[String]) -> Answer<Vec<PendingCall>> {
        ask(self, "approve_pending_actions", json!({ "ids": ids }))
    }
    /// Discard: nothing runs.
    fn discard_pending_action(&self, id: &str) -> Answer<PendingCall> {
        ask(self, "discard_pending_action", json!({ "id": id }))
    }
    /// A chat's messages, oldest first.
    fn chat_messages(&self, thread_id: &str) -> Answer<Vec<ChatMessage>> {
        ask(self, "chat_messages", json!({ "threadId": thread_id }))
    }
    /// The chat answers being written now.
    fn chat_live(&self) -> Answer<Vec<ChatStatus>> {
        ask(self, "chat_live", json!({}))
    }
    /// Sends your message in the chat (queued while the Chief answers there) and starts its answer.
    fn send_chat(&self, thread_id: &str, text: &str) -> Answer<String> {
        ask(self, "send_chat", json!({ "threadId": thread_id, "text": text, "cli": null, "files": [] }))
    }
    /// × on a Chief chat in the Inbox: it no longer waits for you.
    fn dismiss_chat(&self, thread_id: &str) -> Answer<()> {
        ask::<Value, _>(self, "dismiss_chat", json!({ "threadId": thread_id })).map(|_| ())
    }
    /// Clear hold, and OK on a card that waits for your OK: the window's `updateTask(id, { hold: "" })`.
    fn clear_hold(&self, id: &str) -> Answer<()> {
        ask::<Value, _>(self, "update_task", json!({ "id": id, "patch": { "hold": "" } })).map(|_| ())
    }
}

impl<S: Source + ?Sized> Commands for S {}

fn ask<T: DeserializeOwned, S: Source + ?Sized>(source: &S, cmd: &str, args: Value) -> Answer<T> {
    let value = source.call(cmd, args)?;
    serde_json::from_value(value).map_err(|e| SourceError(format!("Hersir's answer to {cmd} didn't fit: {e}")))
}
