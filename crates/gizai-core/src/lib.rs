//! Gizai core: SQLite store, domain and workflow rules. Never imports Tauri.
pub mod db;
// GA-386: this computer's name, its own at a new install, and renaming it.
pub mod devices;
pub mod ids;
pub mod seed;
pub mod onboarding;
pub mod model;
pub mod clients;
pub mod users;
pub mod projects;
pub mod project_scan;
pub mod tasks;
pub mod builds_on;
// HT-111: feature batches: related cards merge into one feature branch, with one QA round and one pull request to main.
pub mod batches;
pub mod comments;
pub mod sortkey;
pub mod team;
pub mod coordinator;
// HT-113: one short text per team that every Coordinator and the Chief get
pub mod team_rules;
pub mod devdocs;
pub mod docs;
pub mod memory;
pub mod files;
pub mod readable;
pub mod screenshots;
pub mod runs;
pub mod usage;
pub mod limits;
pub mod settings;
pub mod workflow;
pub mod questions;
pub mod pending;
pub mod board;
// HT-72: the Chief's heartbeat: what is stuck across the boards, found in code.
pub mod heartbeat;
// HT-73: a quiet main chat shows what moved on the boards, built in code at a beat of the Chief's heartbeat.
pub mod board_summary;
// GA-344: the cards that changed after a change counter, for a view of the board that asks again and again.
pub mod feed;
// GA-435: every card, project, client, agent, person and doc, as the Chief's Claude Code lists them after @.
pub mod chat;
// HT-27: search over every message, cards, pull requests and files.
pub mod search;
pub mod clis;
// HT-22: Settings → Defaults: what the Chief, the Coordinators and the agents run on, and a card's run's line.
pub mod runs_on;
pub mod tokens;
pub mod repo_url;
pub mod pulls;
pub mod worktrees;
pub mod folders;
pub mod editor;
pub mod columns;
pub mod labels;
pub mod cli_tools;
pub mod servers_gone;
pub mod housekeeping;
pub mod backups;
pub mod restore;
pub mod scope;
// HT-135: the sharing schema: what a project shared with a Hersir Cloud workspace sends, and what stays here.
pub mod sharing;
// HT-136: sharing a project with a workspace: the capture triggers, the outbox, the secret check and run summaries.
pub mod cloud_share;
// HT-139: a shared project on a member's computer: opening it, applying Hersir Cloud's rows and changes, members.
pub mod cloud_copy;
// HT-140: Take and claims: what this computer knows of a shared card's claim, and whose a shared card is here.
pub mod cloud_claims;
pub mod templates;
// HT-155: a project's website: its address checked, its page's head and icon read safely, the icon kept as a 64 × 64 PNG.
pub mod site;
mod util;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;
