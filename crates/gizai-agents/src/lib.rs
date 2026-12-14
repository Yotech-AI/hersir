//! Agent runtime pieces: the coding CLIs (Claude Code, Codex, Gemini, others) and their command lines, stream parsing, outcomes, git worktrees and how they are prepared,
//! the Chief's read-only copies of the projects' code,
//! a card's changes from git, pull requests (gh, and Bitbucket's REST API), the connection to GitHub and Bitbucket (pushes over SSH or HTTPS, gh's
//! login), prompts and process control,
//! Gizai's own updates (the release check, a release's signature, downloading or building and installing a release), terminals (your shell in a
//! pseudo-terminal), the PDF copies LibreOffice makes for the Chief, and Hersir's server in Claude Desktop's settings. Never imports Tauri.
pub mod behind;
pub mod bitbucket;
pub mod browser;
pub mod changes;
pub mod chat_stream;
pub mod checkout;
pub mod claude;
pub mod claude_desktop;
pub mod claude_settings;
pub mod cli;
pub mod connection;
pub mod copies;
pub mod editor;
pub mod env;
pub mod github;
pub mod libreoffice;
pub mod mcp_client;
pub mod mcp_import;
pub mod mcp_run;
pub mod mcp_tools;
pub mod models;
pub mod oauth;
pub mod os;
pub mod outcome;
pub mod prepare;
pub mod preview;
pub mod process;
pub mod prompt;
pub mod redact;
pub mod release_sig;
pub mod run_cpu;
pub mod run_env;
pub mod run_memory;
pub mod screenshots;
pub mod secrets;
pub mod signal_log;
pub mod stream;
pub mod terminal;
pub mod tool_catalog;
pub mod typed;
pub mod update;
pub mod web_check;
pub mod worktree;

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("{0} is not a git repository")]
    NotGitRepo(PathBuf),
    #[error("git: {0}")]
    Git(String),
    #[error("could not start the agent: {0}")]
    Spawn(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    /// HT-16: an answer to a run's question that can't be given (`process::Answers::answer`).
    #[error("{0}")]
    Answer(String),
}
