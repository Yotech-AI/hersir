//! HT-100: what is each kind of coding CLI's own, one row per kind (docs/research/every-coding-cli.md, 7.1): what it can do as
//! Hersir drives it (`wire::Abilities`), the command line of a card's run, the keys of Hersir's environment it keeps, how you
//! sign in and whether Hersir can see that you did, where its models come from, how it names Hersir's tools, and how a turn of
//! the chat starts on it. Each kind's part is a module of its own; a new kind is a module and a row here.
//!
//! The rows are the kinds: Claude Code, Codex (HT-102, HT-108: on its app server), Other (plain text, card runs
//! only), HT-101's Other that speaks ACP (`acp`: the chat, the board checks and cards, on ACP's wire) and HT-104's Grok Build
//! (`grok`, on ACP's wire with its own habits). gizai-core keeps
//! which kinds run the chat as well (`gizai_core::clis::chat_problem`), as it doesn't depend on this
//! crate: the two say the same.
//!
//! HT-103: OpenCode (`opencode`, `opencode acp` on ACP's wire with its own habits), and whether you are signed in to a kind
//! that has a command for it (`signed_in`).
//!
//! HT-102: Codex runs the chat on its own app server (`codex app-server`, `wires::codex`); HT-108: its card runs too, in place
//! of `codex exec`.
//!
//! HT-107: Antigravity (`antigravity`, `agy acp` on ACP's wire with its own habits), and what a sign-in check said when it
//! can't tell whether you are signed in (`sign_in`, `SignIn::said`).
//!
//! HT-105: Muse Code (`muse`, `muse acp` on ACP's wire with its own habits), whose sign-in check is its ACP mode itself
//! (`muse::sign_in`).
pub mod acp;
pub mod antigravity;
pub mod claude_code;
pub mod codex;
pub mod muse;
pub mod opencode;
pub mod grok;
pub mod other;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::cli::{CliSpec, Kind, TaskRun};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};

/// Where a kind's models come from, for the model pill and the agent form (`claude_models`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Models {
    /// Claude Code's own list, asked with its stream-json `initialize` (`models::fetch_models`).
    Initialize,
    /// HT-102: Codex's app server's `model/list`, each model with its own effort levels (`codex::probe`).
    List,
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
    /// Its key in Settings → Coding CLIs (`Cli::kind`): claude_code, codex, other, acp, opencode, grok, antigravity, muse.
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
    /// The arguments of the command that says whether you are signed in (exit 0: yes; HT-103: OpenCode's answer is read,
    /// `opencode::signed_in`; HT-105: Muse Code's ACP mode, asked to open a session, `muse::sign_in`), like `login status`;
    /// None: Hersir has no such check for it yet, and whether you are signed in is unknown (`CliStatus::login`, `signed_in`).
    pub login_check: Option<&'static [&'static str]>,
    /// Where its models come from.
    pub models: Models,
    /// Hersir's own tool that a tool name in its output names (Claude Code: `mcp__hersir__<tool>` → `<tool>`); None for any
    /// other name.
    pub hersir_tool: fn(&str) -> Option<&str>,
    /// HT-104: the program in its ACP mode, whose answer to `initialize` gives its version for its row in Settings → Coding CLIs
    /// (`kinds::acp::version`; HT-102: Codex's app server, `kinds::codex::probe`); None: Hersir reads no version of a program of
    /// this kind (an account that is the command you type shows what its `--version` printed, HT-15).
    pub version: Option<fn(&CliSpec) -> Exec>,
}

/// Every kind, in the order Settings lists them.
pub static ROWS: [Row; 8] = [claude_code::ROW, codex::ROW, other::ROW, acp::ROW, opencode::ROW, grok::ROW, antigravity::ROW, muse::ROW];

/// The row of `kind`.
pub fn row(kind: Kind) -> &'static Row {
    match kind {
        Kind::ClaudeCode => &ROWS[0],
        Kind::Codex => &ROWS[1],
        Kind::OpenCode => &ROWS[4],
        Kind::Other => &ROWS[2],
        Kind::Acp => &ROWS[3],
        Kind::Grok => &ROWS[5],
        Kind::Antigravity => &ROWS[6],
        Kind::Muse => &ROWS[7],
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

/// HT-103: how long the command that says whether you are signed in (`Row::login_check`) may take.
pub const LOGIN_LIMIT: Duration = Duration::from_secs(20);

/// HT-107: what the command that says whether you are signed in answered (`sign_in`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignIn {
    /// Some(true) or Some(false), as the kind reads the answer; None: unknown.
    pub signed_in: Option<bool>,
    /// What the CLI said, as a line for its row in Settings → Coding CLIs, when it couldn't tell (Antigravity's `agy login
    /// --status` without a keyring, `antigravity::sign_in`); None for a plain answer, and for the other kinds.
    pub said: Option<String>,
}

/// HT-103: whether you are signed in to the CLI `spec` (`sign_in`): Some(true) or Some(false); None when it can't be told.
pub fn signed_in(spec: &CliSpec, typed: Option<&Typed>, cwd: &Path) -> Option<bool> {
    sign_in(spec, typed, cwd).signed_in
}

/// HT-103: whether you are signed in to the CLI `spec`, by its kind's command for it (`Row::login_check`), started as a run of
/// it starts (its environment, without the keys of Hersir's environment it doesn't keep; through your shell for an account
/// that is the command you type, `typed`) in `cwd`: yes or no, as the kind reads the answer (OpenCode its list,
/// `opencode::signed_in`; HT-107 Antigravity its exit code and what it said, `antigravity::sign_in`; HT-105 Muse Code whether its
/// ACP mode opens a session, `muse::sign_in`; any other its exit code).
/// Unknown: the kind has no such command, or it didn't start, or didn't finish within `LOGIN_LIMIT` (then it is ended with
/// what it started; Antigravity's says so, with what it said until then). It blocks: call it off the async threads.
pub fn sign_in(spec: &CliSpec, typed: Option<&Typed>, cwd: &Path) -> SignIn {
    use std::io::Read;
    let Some(args) = row(spec.kind).login_check else { return SignIn::default() };
    if spec.kind == Kind::Muse {
        return muse::sign_in(spec, typed, cwd);
    }
    let exec = Exec { bin: spec.bin.clone(), args: args.iter().map(|a| a.to_string()).collect(), env: spec.env.clone(), kind: Some(spec.kind),
                      ..Exec::default() };
    let exec = match typed {
        Some(t) => t.wrap(exec),
        None => exec,
    };
    let mut cmd = crate::os::command(&exec.bin);
    for name in crate::run_env::left_out_now(exec.kind, &exec.env) {
        cmd.env_remove(name);
    }
    cmd.args(&exec.args).envs(exec.env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).current_dir(cwd)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let Ok((mut child, tree)) = crate::os::spawn_tree(&mut cmd, false) else { return SignIn::default() };
    // each of its outputs is read on a thread of its own, and comes back on `rx` once it closes
    let (tx, rx) = std::sync::mpsc::channel::<(bool, String)>();
    let mut readers = 0;
    let outs: [(bool, Option<Box<dyn Read + Send>>); 2] = [
        (false, child.stdout.take().map(|o| Box::new(o) as Box<dyn Read + Send>)),
        (true, child.stderr.take().map(|e| Box::new(e) as Box<dyn Read + Send>)),
    ];
    for (is_err, out) in outs {
        let Some(mut out) = out else { continue };
        let tx = tx.clone();
        readers += 1;
        std::thread::spawn(move || {
            let mut bytes = vec![];
            let _ = out.read_to_end(&mut bytes);
            let _ = tx.send((is_err, String::from_utf8_lossy(&bytes).into_owned()));
        });
    }
    drop(tx);
    if readers < 2 {
        tree.end_for(crate::os::End::Kill, "Hersir asked a CLI whether you are signed in, and couldn't read its answer");
        let _ = child.wait();
        return SignIn::default();
    }
    let until = Instant::now() + LOGIN_LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                tree.end_for(crate::os::End::Kill, "Hersir asked a CLI whether you are signed in, and it didn't answer within 20 seconds");
                let _ = child.wait();
                break None;
            }
        }
    };
    // what it left running would keep its output open
    if tree.alive() {
        tree.end_for(crate::os::End::Kill, "Hersir asked a CLI whether you are signed in, and it left something running");
    }
    let (mut out, mut err) = (String::new(), String::new());
    let read_until = Instant::now() + Duration::from_secs(2);
    for _ in 0..readers {
        match rx.recv_timeout(read_until.saturating_duration_since(Instant::now())) {
            Ok((true, text)) => err = text,
            Ok((false, text)) => out = text,
            Err(_) => break,
        }
    }
    match (spec.kind, status) {
        (Kind::Antigravity, status) => antigravity::sign_in(status.is_some(), status.and_then(|s| s.code()), &format!("{out}\n{err}")),
        (_, None) => SignIn::default(),
        (Kind::OpenCode, Some(_)) => SignIn { signed_in: opencode::signed_in(&out), said: None },
        (_, Some(status)) => SignIn { signed_in: Some(status.success()), said: None },
    }
}

/// HT-103: the arguments an account of `kind` that is the command you type is tried with before it is saved
/// (`typed::Typed::try_once`): `--version`, and OpenCode's `--standalone` so the try never touches its background service.
pub fn version_args(kind: Option<Kind>) -> Vec<String> {
    match kind {
        Some(Kind::OpenCode) => opencode::VERSION.map(String::from).to_vec(),
        _ => vec!["--version".to_string()],
    }
}
