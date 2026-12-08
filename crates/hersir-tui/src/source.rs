//! Where the views' data comes from: a `Source` answers the window's own commands (`src/api.ts`), by name and with the
//! window's arguments. `--demo` has the demo data (`demo.rs`); without it, the Hersir on this computer (`hersir.rs`). No
//! view knows which it has.
use crate::live::Live;
use crate::model::{BulkResult, CardChanges, ChatMessage, ChatStatus, ChatThread, ChiefTerminal, ChiefThread, FileDiff, FileHere, LiveRun, PendingCall, SeqEvent, Team};
use gizai_core::builds_on::BuildsOn;
use gizai_core::model::{Comment, FileRow, Person, Project, Run, Task, TaskFilter};
use gizai_core::screenshots::ScreenshotSet;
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
    /// A terminal's output from now on (C1's `attach`), first what it kept: it comes as `Live::Output`, from the
    /// source's thread or from `take_live`. It replaces what was attached to that terminal before.
    fn attach(&self, _terminal_id: &str) -> Answer<()> {
        Err(SourceError("This source has no terminals.".into()))
    }
    /// No more of a terminal's output (C1's `detach`); the terminal goes on.
    fn detach(&self, _terminal_id: &str) -> Answer<()> {
        Ok(())
    }
    /// One of the window's commands whose answer nobody waits for: a terminal's typed keys, its size, an
    /// acknowledgement (`terminal_input`, `terminal_resize`, `terminal_ack`). Sent at once, in order; the caller never
    /// waits, and what goes wrong is lost.
    fn send(&self, cmd: &str, args: Value) {
        let _ = self.call(cmd, args);
    }
    /// What the source says by itself without a thread of its own (the demo's terminal: its output, its end), taken
    /// before each draw.
    fn take_live(&self) -> Vec<Live> {
        Vec::new()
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
    /// The files on a card, a project or a client (`ownerType` "task", "project" or "client").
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
    /// A card's changed files with their counts: its worktree, else its branch, the range saved at its merge, its merge
    /// commit or its pull request (`note` says which when not the worktree).
    fn card_changes(&self, task_id: &str) -> Answer<CardChanges> {
        ask(self, "card_changes", json!({ "taskId": task_id }))
    }
    /// What one run committed: from the commit it started at to the one it ended at.
    fn run_changes(&self, run_id: &str) -> Answer<CardChanges> {
        ask(self, "run_changes", json!({ "runId": run_id }))
    }
    /// One changed file's texts at `from` and `to` (None: the worktree on disk) and git's hunks between them.
    fn card_file_diff(&self, task_id: &str, path: &str, old_path: Option<&str>, from: &str, to: Option<&str>) -> Answer<FileDiff> {
        ask(self, "card_file_diff", json!({ "taskId": task_id, "path": path, "oldPath": old_path, "from": from, "to": to }))
    }
    /// A card's screenshot sets, newest run first.
    fn list_screenshots(&self, task_id: &str) -> Answer<Vec<ScreenshotSet>> {
        ask(self, "list_screenshots", json!({ "taskId": task_id }))
    }
    /// Where a run's screenshot is on this computer (the terminal gets the path, not the bytes).
    fn screenshot_bytes(&self, file_id: &str) -> Answer<FileHere> {
        ask(self, "screenshot_bytes", json!({ "fileId": file_id }))
    }
    /// Where a file on a card, a project or a client is on this computer.
    fn open_file(&self, id: &str) -> Answer<FileHere> {
        ask(self, "open_file", json!({ "id": id }))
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
    /// The Chief in a terminal (contract C2): continues its last session (`fresh` false) or starts a new one, at this
    /// size, on `runs_on` (a coding CLI by its name in Settings → Coding CLIs: `[chief] runs_on` in config.toml) or, when
    /// None, the Chief's own Runs on. While it runs, the same one (`resumed`); refused with Hersir's sentence for a new
    /// one meanwhile, or for another CLI than the one it runs on.
    fn chief_terminal_open(&self, cols: u16, rows: u16, runs_on: Option<&str>, fresh: bool) -> Answer<ChiefTerminal> {
        ask(self, "chief_terminal_open", json!({ "cols": cols, "rows": rows, "runsOn": runs_on, "fresh": fresh }))
    }
    /// The chat of the Chief in the terminal, and its terminal while one runs.
    fn chief_terminal_thread(&self) -> Answer<ChiefThread> {
        ask(self, "chief_terminal_thread", json!({}))
    }
    /// Ends a terminal's session (the Chief's: `>chief stop`).
    fn terminal_close(&self, id: &str) -> Answer<()> {
        ask::<Value, _>(self, "terminal_close", json!({ "id": id })).map(|_| ())
    }
    /// Clear hold, and OK on a card that waits for your OK: the window's `updateTask(id, { hold: "" })`.
    fn clear_hold(&self, id: &str) -> Answer<()> {
        self.update_task(id, json!({ "hold": "" }))
    }

    // A card's writes (GA-412), each the window's own command with its arguments.

    /// People: the assignee picker's first group (agents are the team's members).
    fn list_users(&self) -> Answer<Vec<Person>> {
        ask(self, "list_users", json!({}))
    }
    /// A new card (the window's `createTask`): its id.
    fn create_task(&self, input: Value) -> Answer<String> {
        ask(self, "create_task", json!({ "input": input }))
    }
    /// Changes the fields in `patch` (camelCase, as the window's `TaskPatch`; "" clears an optional one).
    fn update_task(&self, id: &str, patch: Value) -> Answer<()> {
        ask::<Value, _>(self, "update_task", json!({ "id": id, "patch": patch })).map(|_| ())
    }
    /// To a column, at a place in it (`sort_key`).
    fn move_task(&self, id: &str, state_id: &str, sort_key: &str) -> Answer<()> {
        ask::<Value, _>(self, "move_task", json!({ "id": id, "stateId": state_id, "sortKey": sort_key })).map(|_| ())
    }
    /// The card's labels, all of them.
    fn set_task_labels(&self, id: &str, label_ids: &[String]) -> Answer<()> {
        ask::<Value, _>(self, "set_task_labels", json!({ "id": id, "labelIds": label_ids })).map(|_| ())
    }
    fn add_builds_on(&self, id: &str, on: &str) -> Answer<()> {
        ask::<Value, _>(self, "add_builds_on", json!({ "id": id, "on": on })).map(|_| ())
    }
    fn remove_builds_on(&self, id: &str, on: &str) -> Answer<()> {
        ask::<Value, _>(self, "remove_builds_on", json!({ "id": id, "on": on })).map(|_| ())
    }
    fn add_comment(&self, task_id: &str, body_md: &str) -> Answer<String> {
        ask(self, "add_comment", json!({ "taskId": task_id, "bodyMd": body_md }))
    }
    /// The archived cards of every project, the most recently archived first.
    fn list_archived_tasks(&self) -> Answer<Vec<Task>> {
        ask(self, "list_archived_tasks", json!({ "projectId": null }))
    }
    /// Archives a card in Done; refused for another column or while an agent works on it.
    fn archive_task(&self, id: &str) -> Answer<()> {
        ask::<Value, _>(self, "archive_task", json!({ "id": id })).map(|_| ())
    }
    /// Archives these cards (each in Done) in one write; a card that can't go is skipped with why.
    fn archive_tasks(&self, ids: &[String]) -> Answer<BulkResult> {
        ask(self, "archive_tasks", json!({ "ids": ids }))
    }
    /// Puts an archived card back at the bottom of its Done column.
    fn restore_task(&self, id: &str) -> Answer<()> {
        ask::<Value, _>(self, "restore_task", json!({ "id": id })).map(|_| ())
    }
    /// Who a Run without a chosen agent would start now: the assigned agent, else the first agent on the card's column.
    fn suggest_agent(&self, task_id: &str) -> Answer<Option<String>> {
        ask(self, "suggest_agent", json!({ "taskId": task_id }))
    }
    /// Run: starts an agent on the card (None: the suggested one); the run's id.
    fn start_run(&self, task_id: &str, agent_id: Option<&str>) -> Answer<String> {
        ask(self, "start_run", json!({ "taskId": task_id, "agentId": agent_id }))
    }
    fn stop_run(&self, run_id: &str) -> Answer<()> {
        ask::<Value, _>(self, "stop_run", json!({ "runId": run_id })).map(|_| ())
    }
    /// Continue: resumes a stopped run's session, with your note (it goes on the card as your comment too).
    fn continue_run(&self, run_id: &str, note: Option<&str>) -> Answer<String> {
        let note = note.map(str::trim).filter(|n| !n.is_empty());
        ask(self, "continue_run", json!({ "runId": run_id, "note": note }))
    }
}

impl<S: Source + ?Sized> Commands for S {}

fn ask<T: DeserializeOwned, S: Source + ?Sized>(source: &S, cmd: &str, args: Value) -> Answer<T> {
    let value = source.call(cmd, args)?;
    serde_json::from_value(value).map_err(|e| SourceError(format!("Hersir's answer to {cmd} didn't fit: {e}")))
}
