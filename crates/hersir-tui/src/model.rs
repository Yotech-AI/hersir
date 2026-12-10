//! The crate's own small types for answers gizai-core has no type for (or whose type holds far more than the views use).
//! Fields the window sends and these leave out are skipped.
use gizai_core::team::WorkflowState;
use serde::{Deserialize, Serialize};

/// A team with its board: `get_team`'s answer (src-tauri's `Team`), without the members' settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub id: String,
    pub name: String,
    /// The board's columns, in any order: `columns` puts them in the board's.
    pub states: Vec<WorkflowState>,
    pub members: Vec<Member>,
    /// The labels a card can have (every label: the window's Properties picker lists these).
    #[serde(default)]
    pub labels: Vec<gizai_core::model::Label>,
}

/// The window's priority names (src/lib/taskView.ts); None for no priority.
pub fn priority_name(p: i64) -> Option<&'static str> {
    match p {
        1 => Some("Urgent"),
        2 => Some("High"),
        3 => Some("Medium"),
        4 => Some("Low"),
        _ => None,
    }
}

/// What archiving several cards did (`archive_tasks`, the window's `BulkResult`): the cards that went, and those skipped
/// with why.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BulkResult {
    pub done: Vec<String>,
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Skipped {
    pub identifier: String,
    pub reason: String,
}

impl Team {
    /// The columns in board order.
    pub fn columns(&self) -> Vec<&WorkflowState> {
        let mut cols: Vec<&WorkflowState> = self.states.iter().collect();
        cols.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        cols
    }

    pub fn member(&self, actor_id: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.actor_id == actor_id)
    }
}

/// A person or an agent on a team.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub actor_id: String,
    pub name: String,
    /// person | agent
    pub kind: String,
    pub role_key: String,
    #[serde(default)]
    pub is_lead: bool,
    /// active | paused | archived
    pub status: String,
    // An agent's settings (GA-414: the agents' list and page, and what `update_agent` sends back); `get_team` and
    // `get_agent` send them, a person has none.
    /// The coding CLI it runs on (Settings → Coding CLIs); None: Claude Code.
    #[serde(default)]
    pub adapter: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub permission_mode: Option<String>,
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    #[serde(default)]
    pub instructions_md: Option<String>,
    #[serde(default)]
    pub budget_usd_micros: Option<i64>,
    /// Cards it works on at once.
    #[serde(default = "one")]
    pub max_runs: i64,
    /// It answers on the Chat page (the Chief).
    #[serde(default)]
    pub chat_enabled: bool,
}

fn one() -> i64 {
    1
}

/// What `check_repo` says about a folder (src-tauri's `git::RepoCheck`): a git repository or not, its branch, uncommitted
/// changes, its GitHub or Bitbucket remote as a link, and the paths a new worktree could copy from it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RepoCheck {
    pub is_git: bool,
    pub branch: Option<String>,
    pub dirty: bool,
    pub github: Option<String>,
    pub bitbucket: Option<String>,
    pub suggest_copy: Vec<String>,
}

impl RepoCheck {
    /// The folder's remote as a link: GitHub's, else Bitbucket's.
    pub fn remote(&self) -> Option<String> {
        self.github.clone().or_else(|| self.bitbucket.clone()).filter(|s| !s.trim().is_empty())
    }

    /// The window's note under the folder: whether it is a git repository, its branch and uncommitted changes.
    pub fn note(&self) -> String {
        let branch = self.branch.as_deref().unwrap_or("?");
        if !self.is_git {
            "This folder isn't a git repository".into()
        } else if self.dirty {
            format!("On branch {branch}, with uncommitted changes")
        } else {
            format!("Git repository · on branch {branch}")
        }
    }
}

/// A project's doc: `list_docs`' answer, what the project's page lists of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DocRow {
    pub id: String,
    pub title: String,
    pub current_version: i64,
    pub updated_at: i64,
}

/// A coding CLI agents run on (Settings → Coding CLIs): `list_clis`' answer, what the agent form's Runs on lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cli {
    pub id: String,
    pub name: String,
    /// claude_code | codex | gemini | other
    pub kind: String,
}

/// The MCP servers in this computer's Claude Codes (`scan_claude_code_mcp`, src-tauri's `mcp_servers::Scan`): what the
/// first-time setup offers to import (GA-444).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct McpScan {
    pub servers: Vec<McpCandidate>,
    /// Config files that couldn't be read, in plain words.
    pub problems: Vec<String>,
}

/// A server found in a Claude Code's config file, without its lines' names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct McpCandidate {
    /// Picks it.
    pub key: String,
    pub name: String,
    /// The Claude Code it is in (its name in Settings → Coding CLIs).
    pub account: String,
    /// stdio | http | sse
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    /// The same command or address is in the list already.
    pub already: bool,
    /// Why its name can't be used as it is (taken, or Hersir's own).
    pub clash: Option<String>,
}

/// A chat: `list_chat_threads`' answer (gizai-core's `chat::ChatThread`), with what the Inbox shows of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatThread {
    pub id: String,
    pub title: String,
    /// question | approval: a chat the Chief started; None: your own.
    pub kind: Option<String>,
    /// A chat the Chief started that still waits for you.
    pub waiting: bool,
    pub updated_at: i64,
    /// The Chief's calls that wait for your approval in it.
    pub pending_actions: i64,
    /// The cards a Chief chat is about, by identifier.
    pub tasks: Vec<String>,
    /// The first tool from outside Hersir the chat used (`mcp__otus__search`): from then on what the Chief does there
    /// waits for your OK. None: not marked (or the Chief's After a tool from outside Hersir is on Auto).
    pub outside_tool: Option<String>,
}

impl ChatThread {
    /// It waits for you (the window's `chatWaits`): the Chief started it and you haven't answered or dismissed it, or
    /// calls of the Chief's in it wait for your approval, whoever started it.
    pub fn waits(&self) -> bool {
        crate::inbox::chat_waits(self)
    }

    /// The Chief started it (a question or an approval); not one of your own chats.
    pub fn from_chief(&self) -> bool {
        self.kind.as_deref().is_some_and(|k| !k.is_empty())
    }
}

/// A call of the Chief's that waits for your Approve: `pending_actions`' answer (src-tauri's `pending::PendingView`, the
/// call with what it would do now).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PendingCall {
    pub id: String,
    pub thread_id: String,
    pub tool: String,
    /// The tool from outside Hersir the answer used first; "new commands" for a call kept because it gives an agent
    /// commands the Chief may only add with your OK.
    pub outside_tool: String,
    /// pending; running (approved, under way); approved, failed, discarded or replaced once decided.
    pub status: String,
    pub created_at: i64,
    /// What happened, once decided: "Approved: … ", "Approved: … It failed: …", "Discarded: …".
    pub result_md: Option<String>,
    pub preview: Option<Preview>,
}

/// What a kept call would do (src-tauri's `tools::preview::Preview`): one plain line, what it is about and what changes,
/// the text it saves (or a diff against the current version), and why approving it fails as things are now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preview {
    pub line: String,
    pub fields: Vec<PreviewField>,
    pub text: Option<String>,
    pub diff: Option<Vec<DiffLine>>,
    pub warning: Option<String>,
}

/// A label and the value the call gives; `from`: the value now, for a value that changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PreviewField {
    pub label: String,
    pub value: String,
    pub from: Option<String>,
}

/// A line of a diff: `same`, `add` or `del`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiffLine {
    pub kind: String,
    pub text: String,
}

/// A chat message: `chat_messages`' answer (gizai-core's `chat::ChatMessage`), without the tool's input and result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessage {
    pub id: String,
    pub thread_id: String,
    /// user | agent | tool | system
    pub role: String,
    pub author_name: Option<String>,
    pub body_md: Option<String>,
    pub tool_name: Option<String>,
    pub created_at: i64,
}

/// A chat answer being written now: `chat_live`'s answer (src-tauri's `chat::ChatStatus`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatStatus {
    pub thread_id: String,
    pub run_id: String,
    /// The tool it uses now, when it uses one.
    pub tool: Option<String>,
}

/// A run that works now: `live_runs`' answer (src-tauri's `runs::LiveRun`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRun {
    pub run_id: String,
    pub task_id: String,
    pub agent_id: String,
}

/// A card's or a run's changed files with their counts: `card_changes`' and `run_changes`' answer (src/types.ts's
/// `CardChanges`; gizai-agents' `CardChanges`, in its changes.rs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardChanges {
    /// worktree | branch | merge | pull | run | none: where the changes come from.
    pub source: String,
    /// The commit they are measured from; None without one.
    pub from: Option<String>,
    /// The commit they end at; None: the worktree as it is on disk.
    pub to: Option<String>,
    /// "origin/main", or "main" for a project without a link.
    pub base_label: String,
    pub additions: i64,
    pub deletions: i64,
    /// In path order.
    pub files: Vec<FileChange>,
    /// Why there is nothing to show, or where the changes come from when not the worktree.
    pub note: Option<String>,
}

impl CardChanges {
    /// How many files aren't committed yet.
    pub fn uncommitted(&self) -> usize {
        self.files.iter().filter(|f| f.uncommitted).count()
    }
}

/// One changed file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileChange {
    pub path: String,
    /// Renamed or copied from.
    pub old_path: Option<String>,
    /// added | modified | deleted | renamed | copied | typechange
    pub status: String,
    /// None for a binary file.
    pub additions: Option<i64>,
    pub deletions: Option<i64>,
    pub binary: bool,
    /// Not committed yet (the worktree only).
    pub uncommitted: bool,
}

impl FileChange {
    /// Renamed or copied, with the same content.
    pub fn same_content(&self) -> bool {
        (self.status == "renamed" || self.status == "copied") && !self.binary && self.additions.unwrap_or(0) == 0 && self.deletions.unwrap_or(0) == 0
    }
}

/// One hunk as git prints it with -U0: lines count from 1; a side with 0 lines starts at the line before the change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiffHunk {
    pub old_start: i64,
    pub old_lines: i64,
    pub new_start: i64,
    pub new_lines: i64,
}

/// One changed file's texts and git's hunks: `card_file_diff`'s answer (src/types.ts's `FileDiff`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileDiff {
    pub path: String,
    /// None when added, binary or too large.
    pub old_text: Option<String>,
    /// None when deleted, binary or too large.
    pub new_text: Option<String>,
    pub hunks: Vec<DiffHunk>,
    /// Only for source "pull": this file's part of the pull request's diff.
    pub patch: Option<String>,
    pub binary: bool,
    /// Over 1 MB on a side.
    pub too_large: bool,
    pub old_size: i64,
    pub new_size: i64,
    pub crlf: bool,
}

/// A file Hersir keeps on this computer: `open_file`'s and `screenshot_bytes`' answer to the terminal (contract C1). Its
/// own stored file, by its absolute path: hersir-tui reads it and never changes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileHere {
    pub path: String,
    pub mime: Option<String>,
}

/// A run's event, as the window's run panel shows it: gizai-agents' `stream::RunEvent` (the `event` of `run_events`'
/// answer and of the `run-events` event). Fields the log doesn't show are left out; a kind it doesn't know (`limits`, or
/// one a later Hersir adds) is `Unknown`, and shows nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunEvent {
    Init {
        #[serde(default)]
        model: String,
    },
    Text {
        #[serde(default)]
        text: String,
    },
    /// A tool call: its name, and its input in short (a file, a command, a pattern; Hersir cuts it at 120 characters).
    ToolUse {
        #[serde(default)]
        name: String,
        #[serde(default)]
        summary: String,
    },
    /// A tool call's result: the start of its output (Hersir keeps 200 characters).
    ToolResult {
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        preview: String,
    },
    /// The run's end, as its CLI said it.
    Result {
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        subtype: String,
        #[serde(default)]
        cost_usd: Option<f64>,
        #[serde(default)]
        input_tokens: i64,
        #[serde(default)]
        output_tokens: i64,
        #[serde(default)]
        num_turns: i64,
    },
    /// A line of the CLI's that the log shows only for the run's caps (`cap_exceeded:time`, `:tools`).
    Other {
        #[serde(default)]
        raw_type: String,
    },
    /// Hersir's note in the log (a folder left out, what it pushed after the run).
    Note {
        #[serde(default)]
        text: String,
    },
    /// A tool call the CLI refused: nobody could approve it during the run.
    Refused {
        #[serde(default)]
        tool: String,
        #[serde(default)]
        input: String,
        #[serde(default)]
        reason: String,
    },
    McpServers {
        #[serde(default)]
        servers: Vec<McpServer>,
    },
    #[serde(other)]
    Unknown,
}

/// One MCP server in a run's start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServer {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
}

/// A run's event with its number in the run: `run_events`' answer, and the `events` of `run-events`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeqEvent {
    pub seq: u64,
    pub event: RunEvent,
}

/// How many of a run's events are kept: the last 500, as Hersir gives them (`run_events`) and the window keeps them.
pub const RUN_EVENTS_KEPT: usize = 500;

/// Adds `more` to a run's events `into` (oldest first): one copy per `seq`, in `seq` order, the newest `cap` kept. The
/// window's `mergeEvents` (src/lib/runs.ts). Whether `into` changed.
pub fn merge_events(into: &mut Vec<SeqEvent>, more: Vec<SeqEvent>, cap: usize) -> bool {
    let before = (into.len(), into.first().map(|e| e.seq), into.last().map(|e| e.seq));
    let last = into.last().map(|e| e.seq);
    if more.windows(2).all(|w| w[0].seq < w[1].seq) && more.first().is_none_or(|e| last.is_none_or(|l| e.seq > l)) {
        // the usual case: newer events, in order
        into.extend(more);
    } else {
        let mut by_seq: std::collections::BTreeMap<u64, SeqEvent> = std::mem::take(into).into_iter().map(|e| (e.seq, e)).collect();
        for e in more {
            by_seq.entry(e.seq).or_insert(e);
        }
        *into = by_seq.into_values().collect();
    }
    if into.len() > cap {
        into.drain(..into.len() - cap);
    }
    before != (into.len(), into.first().map(|e| e.seq), into.last().map(|e| e.seq))
}

/// What `chief_terminal_open` answers (contract C2): the terminal, the chat of the Chief in the terminal, the CLI it runs
/// on, and whether it was open already. GA-431: the session's name, spelled as it was first; None for the default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChiefTerminal {
    pub id: String,
    pub thread_id: String,
    pub runs_on: String,
    pub resumed: bool,
    pub name: Option<String>,
}

/// What `chief_terminal_thread` answers (C2): the chat, and the terminal and its CLI while one runs. GA-431: also each
/// session `chief_terminal_list` lists, with its name (None for the default).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChiefThread {
    pub thread_id: String,
    pub terminal_id: Option<String>,
    pub runs_on: Option<String>,
    pub name: Option<String>,
}
