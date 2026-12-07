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
