//! HT-100: what is each kind of coding CLI's own, one row per kind (docs/research/every-coding-cli.md, 7.1): what it can do as
//! Hersir drives it (`wire::Abilities`), the command line of a card's run, the keys of Hersir's environment it keeps, how you
//! sign in and whether Hersir can see that you did, where its models come from, how it names Hersir's tools, and how a turn of
//! the chat starts on it. Each kind's part is a module of its own; a new kind is a module and a row here.
//!
//! The rows are the kinds as they are today: Claude Code, Codex (`codex exec`, card runs only), Other (plain text, card runs
//! only), HT-101's Other that speaks ACP (`acp`: the chat, the board checks and cards, on ACP's wire) and HT-104's Grok Build
//! (`grok`, on ACP's wire with its own habits). gizai-core keeps
//! which kinds run the chat as well (`gizai_core::clis::chat_problem`), as it doesn't depend on this
//! crate: the two say the same.
pub mod acp;
pub mod claude_code;
pub mod codex;
pub mod grok;
pub mod other;

use std::path::PathBuf;

use crate::cli::{CliSpec, Kind, TaskRun};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};

/// Where a kind's models come from, for the model pill and the agent form (`claude_models`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Models {
    /// Claude Code's own list, asked with its stream-json `initialize` (`models::fetch_models`).
    Initialize,
    /// It lists none Hersir can ask for: the model is a text box.
    None,
}

/// What Hersir adds to a chat turn (`wire::Turn`) as it starts it on a CLI: Hersir's own, not the turn's. A CLI that has no use
/// for a part leaves it out.
#[derive(Debug, Clone, Default)]
pub struct ChatRun {
    /// A new session's id, for a CLI that takes one from Hersir (Claude Code's `--session-id`), when `Turn::session` is None.
    pub new_session: String,
    /// The turn stops once it has spent this much (Claude Code's `--max-budget-usd`, Settings → Runs); None: no cap.
    pub max_budget_usd: Option<f64>,
    /// Where the turn's MCP servers (`Turn::mcp`) are written for a CLI that reads them from a file (Claude Code's
    /// `--mcp-config`): private to you (0600), and deleted once the CLI has read it (`process::Exec::mcp_config`). The caller
    /// deletes it in any case when the turn ends.
    pub mcp_file: PathBuf,
}

/// How a turn of the chat starts on a kind (`Row::chat`): the program with its arguments, and the wire that reads it. Err: it
/// can't start (the MCP file couldn't be written).
pub type ChatStart = fn(&CliSpec, Option<Typed>, &Turn, &ChatRun) -> Result<(Exec, Box<dyn Wire>), String>;

/// One kind of coding CLI.
pub struct Row {
    pub kind: Kind,
    /// Its key in Settings → Coding CLIs (`Cli::kind`): claude_code, codex, other, acp, grok.
    pub key: &'static str,
    /// What it can do as Hersir drives it; the screens read it (`CliStatus::can`, `ChatCli::can`).
    pub can: Abilities,
    /// The command line of a card's run on it (`cli::task_exec`).
    pub task: fn(&CliSpec, &TaskRun) -> Exec,
    /// How a turn of the chat starts on it; None when it can't run the chat (`Abilities::chat` false).
    pub chat: Option<ChatStart>,
    /// The variables with a secret's name it reads to sign in, which its runs keep of Hersir's environment (`run_env::own`).
    pub keeps: &'static [&'static str],
    /// What to type in a terminal to sign in, like `codex login`; None for a kind without one.
    pub login_hint: Option<&'static str>,
    /// The arguments of the command that says whether you are signed in (exit 0: yes), like `login status`; None: Hersir has
    /// no such check for it yet, and whether you are signed in is unknown (`CliStatus::login`).
    pub login_check: Option<&'static [&'static str]>,
    /// Where its models come from.
    pub models: Models,
    /// Hersir's own tool that a tool name in its output names (Claude Code: `mcp__hersir__<tool>` → `<tool>`); None for any
    /// other name.
    pub hersir_tool: fn(&str) -> Option<&str>,
    /// HT-104: the program in its ACP mode, whose answer to `initialize` gives its version for its row in Settings → Coding CLIs
    /// (`kinds::acp::version`); None: Hersir reads no version of a program of this kind (an account that is the command you
    /// type shows what its `--version` printed, HT-15).
    pub version: Option<fn(&CliSpec) -> Exec>,
}

/// Every kind, in the order Settings lists them.
pub static ROWS: [Row; 5] = [claude_code::ROW, codex::ROW, other::ROW, acp::ROW, grok::ROW];

/// The row of `kind`.
pub fn row(kind: Kind) -> &'static Row {
    match kind {
        Kind::ClaudeCode => &ROWS[0],
        Kind::Codex => &ROWS[1],
        Kind::Other => &ROWS[2],
        Kind::Acp => &ROWS[3],
        Kind::Grok => &ROWS[4],
    }
}

/// The row of the kind saved as `key` (`Cli::kind`); None for a key Hersir doesn't know.
pub fn of_key(key: &str) -> Option<&'static Row> {
    Kind::parse(key.trim()).map(row)
}

/// What the kind saved as `key` can do; a key Hersir doesn't know can do nothing.
pub fn can(key: &str) -> Abilities {
    of_key(key).map(|r| r.can).unwrap_or_default()
}
