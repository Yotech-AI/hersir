//! Hersir's state: what every part of the engine, the window's commands and a device's or the terminal's calls work on.
use std::path::PathBuf;
use std::sync::Arc;

use gizai_core::db::Db;

use crate::{backups, changes, chat, chief_terminal, client, cloud, code, editor, github, notifications, pulls, remote, restore, runs, stream, update};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub you_id: String,
    pub data_dir: PathBuf,
    pub runs: Arc<runs::RunManager>,
    /// Memory for agent runs (GA-202, see `run_memory`): the limit and, on Linux, the slice agent processes start in.
    /// Off until `run_memory::start`, which Gizai's start calls: a test's Gizai keeps its processes outside systemd, and
    /// its runs don't wait for memory unless the test fakes a reading (`RunsMemory::fake_reading`).
    pub run_memory: Arc<gizai_agents::run_memory::RunsMemory>,
    /// Where the runs' temp folders go (GA-210, `worktree::temp_base`): `/var/tmp/hersir-<uid>` on Linux and macOS (GA-434;
    /// `gizai-<uid>` before, `worktree::older_temp_base`). A test's Hersir keeps them in its own folder (`test_state`).
    pub temp_base: PathBuf,
    /// Where the MCP server for chat turns listens (see `mcp::socket_path`).
    pub mcp_socket: PathBuf,
    /// The `hersir-mcp` shim Claude Code starts in a chat turn (None: not found next to Gizai).
    pub mcp_shim: Option<PathBuf>,
    /// GA-338: where Claude Desktop keeps its settings on this computer (`gizai_agents::claude_desktop::folder`; it may not
    /// be there). A test's Gizai points it into its own folder (`test_state`), never at the real one.
    pub claude_desktop_dir: Option<PathBuf>,
    pub chat: Arc<chat::ChatManager>,
    /// The Chief's read-only copies of the projects' code (see `code`).
    pub code: Arc<code::Copies>,
    /// Pull requests being opened or checked on GitHub (see `pulls`).
    pub pulls: Arc<pulls::PullChecks>,
    /// The pull request diffs a card's Changes fetched lately (see `changes`).
    pub changes: Arc<changes::PullDiffs>,
    /// The Editor's fetches of main, by repository (see `editor`).
    pub editor: Arc<editor::Fetches>,
    /// Log in with GitHub, while gh waits for its code (see `github`).
    pub github: Arc<github::Logins>,
    /// The release check and the update (see `update`).
    pub updates: Arc<update::Updates>,
    /// Held while this Gizai runs: one Gizai per data folder (see `lock_data_dir`).
    pub _lock: Arc<std::fs::File>,
    /// Where MCP servers' secrets live: the OS keychain, or a file standing in for it (HERSIR_FAKE_KEYCHAIN, a debug build
    /// only) in tests.
    pub keychain: Arc<dyn gizai_agents::secrets::Keychain>,
    /// MCP servers' sign-ins in that keychain, refreshed one at a time per server.
    pub tokens: Arc<gizai_agents::oauth::TokenStore>,
    /// Tells the UI what changed (rows, runs, live run events), and the devices that watch this computer's events (GA-373,
    /// `remote::events::tap`, which `open_data` puts around it). A no-op in tests but for those devices; a test that sets its
    /// own wraps it in `remote::events::tap` to keep them.
    pub notify: Arc<dyn Fn(runs::Note) + Send + Sync>,
    /// Run and chat events waiting for their batch to the window (see `stream`).
    pub streams: Arc<stream::Streams>,
    /// Shows desktop notifications and says whether the window is out of sight (see `notifications`): the app's, for data
    /// opened with `open`. Shows nothing for `open_state`; tests set their own.
    pub desktop: notifications::Desktop,
    /// The Inbox as the notifications last saw it (see `notifications::watch`).
    pub inbox: Arc<notifications::Watch>,
    /// The open terminals, in memory only (see `terminal`).
    pub terminals: Arc<gizai_agents::terminal::Terminals>,
    /// The snapshot that runs now, and the quit's (see `backups`).
    pub backups: Arc<backups::Backups>,
    /// The restore that runs now, or the last one since Gizai started (see `restore`).
    pub restores: Arc<restore::Restores>,
    /// Hersir Cloud: the sign-in that waits, the cloud backup or download that runs, and the plan and key as seen last
    /// (see `cloud`).
    pub cloud: Arc<cloud::Cloud>,
    /// Hersir on your other computers (GA-325): Reverb's connection, presence, pairings and sessions, keep-awake (see
    /// `remote`).
    pub remote: Arc<remote::Remote>,
    /// LibreOffice, which makes the PDF copies of Pages, Keynote, Numbers, .doc and .ppt files for the Chief (GA-311, see
    /// `readable`): its profile folder of Hersir's own, `<data>/libreoffice`, and its limit. Tests may set a fake program.
    pub libreoffice: Arc<gizai_agents::libreoffice::LibreOffice>,
    /// GA-404: where the terminal key is (`terminal_client`): the OS keychain under the service `Hersir`
    /// (`gizai_mcp::paths::TERMINAL_KEY_SERVICE`), or the file standing in for the keychain (HERSIR_FAKE_KEYCHAIN, a
    /// debug build only), the same one as `keychain`. Tests keep it in memory (`test_state`).
    pub terminal_keychain: Arc<dyn gizai_agents::secrets::Keychain>,
    /// GA-404: the client API's connections on Hersir's socket, and what runs their calls (see `client`).
    pub clients: Arc<client::Clients>,
    /// GA-407: the Chief in a terminal while it runs (see `chief_terminal`).
    pub chief: Arc<chief_terminal::ChiefTerminal>,
}
