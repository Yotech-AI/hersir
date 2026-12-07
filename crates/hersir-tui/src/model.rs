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

/// A run that works now: `live_runs`' answer (src-tauri's `runs::LiveRun`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRun {
    pub run_id: String,
    pub task_id: String,
    pub agent_id: String,
}
