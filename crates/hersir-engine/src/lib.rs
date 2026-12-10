//! Hersir's engine (GA-440): its data and everything that works in the background: agents' runs, the Chief's chat, the board
//! checks, pull requests, Remote, the socket the terminal app and `hersir-mcp` use, backups, Hersir Cloud and the release
//! check. It knows no Tauri and no window: what it needs from the program it runs in goes through `App` (`app`), which
//! Hersir's app (`src-tauri`) implements with its window.
//!
//! What that program does, in order: `runtime::give` its tokio runtime (else the engine makes one), `take_data_dir`,
//! `logs::start`, `open`, and `start` once; then `quit::waits` each time it is asked to quit, and `end` when it does.

// What the engine needs from the program it runs in: the window, notifications, the exit.
pub mod app;
pub mod ask_lead;
pub mod backups;
pub mod bitbucket;
pub mod board;
pub mod changes;
pub mod chat;
pub mod chief_terminal;
// Claude Desktop's chat reads your Hersir board: its lasting token and the entry for its settings (GA-338).
pub mod claude_desktop;
// Hersir's client API on its socket, beside MCP: the terminal app uses the Hersir that runs here (GA-404, contract C1).
pub mod client;
pub mod clis;
// Hersir Cloud: signing in, the keys, Cloud Backup and Restore from Hersir Cloud (GA-359).
pub mod cloud;
pub mod code;
mod data;
pub mod devdocs;
pub mod docs_server;
pub mod editor;
pub mod folders;
pub mod git;
pub mod github;
pub mod hand;
pub mod limits;
// Hersir's own log: one file per start in <data>/logs (GA-281).
pub mod logs;
pub mod mcp;
pub mod mcp_servers;
pub mod memory;
pub mod notifications;
pub mod onboarding;
// An image pasted into the Chief Chat's text box, read from the clipboard and saved as a PNG (GA-304).
pub mod pasted;
pub mod pending;
pub mod pulls;
pub mod quit;
// The Chief's readable copy of a file: its text as Markdown (GA-310), or a PDF LibreOffice makes (GA-311).
pub mod readable;
pub mod remote;
pub mod restore;
pub mod run_cpu;
pub mod run_memory;
pub mod runs;
// The tokio runtime the engine's own work runs on.
pub mod runtime;
mod screenshots;
pub mod shell_path;
mod start;
mod state;
pub mod stream;
pub mod terminal;
// `hersir` in a terminal opens the terminal app, hersir-tui, and `hersir --window` the window (GA-417).
pub mod terminal_app;
// The terminal key, which the terminal app sends to use Hersir's client API (GA-404).
pub mod terminal_client;
mod testing;
pub mod tools;
pub mod update;
pub mod worktrees;

pub use app::App;
pub use data::{backup_data_dir, data_label, housekeeping, lock_data_dir, open, open_state, take_data_dir};
pub use start::{BACKGROUND, background_start, end, start};
pub use state::AppState;
#[doc(hidden)]
pub use testing::{test_state, test_task};
