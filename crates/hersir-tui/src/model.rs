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
}

/// A chat: `list_chat_threads`' answer, with what the Inbox counts (src/lib/inbox.ts's `Chat`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatThread {
    pub id: String,
    /// question | approval: a chat the Chief started; None: your own.
    pub kind: Option<String>,
    /// A chat the Chief started that still waits for you.
    pub waiting: bool,
    pub updated_at: i64,
    /// The Chief's calls that wait for your approval in it.
    pub pending_actions: i64,
}

impl ChatThread {
    /// It waits for you (the window's `chatWaits`): the Chief started it and you haven't answered or dismissed it, or
    /// calls of the Chief's in it wait for your approval, whoever started it.
    pub fn waits(&self) -> bool {
        (self.kind.as_deref().is_some_and(|k| !k.is_empty()) && self.waiting) || self.pending_actions > 0
    }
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
