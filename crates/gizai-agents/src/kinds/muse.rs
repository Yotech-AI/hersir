//! HT-105: Muse Code's own part (`kinds::Row`; docs/research/every-coding-cli.md, 4.5, 7.2 and 7.6): Meta's coding CLI,
//! `muse acp`, read and written through ACP's wire (`wires::acp`) as an Other that speaks ACP is (`kinds::acp`), with what is
//! Muse Code's own:
//!
//! - Over ACP it signs in with your Meta account only, the browser sign-in you choose the first time you start `muse` in a
//!   terminal (or with `/login` in it later): it takes no API key there, so a run keeps no key of Hersir's environment
//!   (`KEEPS`), and Hersir sends no `authenticate`. `muse login` isn't a command its docs name: what to type is `muse`
//!   (`LOGIN`). Without a login, its `session/new` answers -32000 "log in to Muse before opening a session" (what the real
//!   `muse acp` answered without one), which the wire turns into the sign-in line (`wires::acp::needs_sign_in`).
//! - It has no command that says whether you are signed in. Hersir asks `muse acp` itself (`sign_in`): a session opens, or
//!   the answer says to log in (`kinds::acp::session_opens`). The session, without MCP servers or a prompt, is closed and
//!   deleted at once where it has that (its docs say closing and deleting aren't there yet).
//! - Its question whether a tool may run offers the options `allow_once`, `allow_session` and `abort`: Allow, Always allow and
//!   Deny (`wires::acp::answer_line`).
//! - It names an MCP server's tools `mcp__<server>__<tool>`, as Claude Code does: Hersir's own read as they are.
//! - Its settings, rules, MCP servers and login are in `~/.config/muse` (`$XDG_CONFIG_HOME/muse`), which Hersir never writes:
//!   Hersir's MCP server and instructions go in through the wire. It reads `AGENTS.md` and `CLAUDE.md` (also your own
//!   `~/.claude/CLAUDE.md`) by itself.
//! - A7: Muse Code keeps a memory of its own (on by default: a personal memory of each project outside the repository, and
//!   `MEMORY.md` as its index), and no setting, variable or flag that turns it off for one run is documented (1.4.28): it
//!   stays as your Muse Code settings have it.
//!
//! Built from Meta's docs (dev.meta.ai/docs/muse-code: auth, permissions, configuration, changelog up to 1.4.28; the SDK's
//! guide to editors over ACP) and the real `muse acp`'s answer to `session/new` without a login. No turn was sent to the real
//! CLI: its `initialize`, its questions' options and its names of Hersir's tools are as its docs and this card say.
use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{ChatRun, Models, Row, SignIn};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};
use crate::wires::acp::{self, AcpWire, Habits};

pub const ROW: Row = Row {
    kind: Kind::Muse,
    key: "muse",
    can: Abilities {
        chat: true, asks: true, always_allow: true, text_as_written: true, says: false, context: true, limits: false, cost: false,
        models: false,
    },
    task,
    chat: Some(chat),
    keeps: KEEPS,
    login_hint: Some(LOGIN),
    // no command of its own: its ACP mode answers, as a session opens (`sign_in`)
    login_check: Some(&ARGS),
    models: Models::None,
    hersir_tool,
    version: Some(version),
};

/// The program's usual name.
pub const PROGRAM: &str = "muse";

/// The arguments that start its ACP mode.
pub const ARGS: [&str; 1] = ["acp"];

/// What to type in a terminal to sign in: Muse Code itself, whose first start asks you to sign in (`/login` in it asks again).
pub const LOGIN: &str = "muse";

/// The variables with a secret's name that a run on it keeps of Hersir's environment: none. Muse Code reads `META_API_KEY`,
/// but over ACP it signs in with your account only, so the key stays out of its runs (and of the commands its agent runs).
pub const KEEPS: &[&str] = &[];

/// What is Muse Code's own on the wire: `muse` to sign in, no `authenticate` (its one method is a sign-in in your browser), and
/// Hersir's tools as `mcp__hersir__<tool>`, which the usual names cover (`wires::acp::tool_name`). Its questions' options
/// (`allow_session`, `abort`) the wire reads for any CLI (`wires::acp::ALLOW_SESSION`, `ABORT`).
pub const HABITS: Habits = Habits { login_hint: Some(LOGIN), auth_method: None, tool_name: acp::tool_name };

/// Hersir's own tool that a tool name in its output names, as the wire gives it (`mcp__hersir__<tool>`).
pub fn hersir_tool(name: &str) -> Option<&str> {
    crate::mcp_run::hersir_tool(name)
}

/// Whether you are signed in to Muse Code `spec`, as its ACP mode answers (`kinds::acp::session_opens`), started as a run of it
/// starts (its environment, without the keys of Hersir's environment it doesn't keep; through your shell for an account that is
/// the command you type, `typed`) in `cwd`: yes when a session opens, no when it says to log in first (also with only
/// `META_API_KEY` set: over ACP it takes no key). Unknown when it didn't start, answered with another error, or didn't answer
/// within `kinds::LOGIN_LIMIT`. It blocks: call it off the async threads.
pub fn sign_in(spec: &CliSpec, typed: Option<&Typed>, cwd: &std::path::Path) -> SignIn {
    let exec = program(spec, typed.cloned());
    match crate::kinds::acp::session_opens(&exec, cwd, crate::kinds::LOGIN_LIMIT) {
        Ok(opens) => SignIn { signed_in: Some(opens), said: None },
        Err(e) => {
            eprintln!("hersir: whether you are signed in to Muse Code isn't known: {e}");
            SignIn::default()
        }
    }
}

/// The program in its ACP mode (`ARGS`), nothing on stdin but the wire's lines.
fn program(cli: &CliSpec, typed: Option<Typed>) -> Exec {
    Exec { bin: cli.bin.clone(), args: ARGS.map(String::from).to_vec(), env: cli.env.clone(), kind: Some(cli.kind), typed, ..Exec::default() }
}

/// The program whose answer to `initialize` gives its version for its row in Settings (`Row::version`, `kinds::acp::version`):
/// its ACP mode, as a run starts it.
pub fn version(cli: &CliSpec) -> Exec {
    program(cli, None)
}

/// A card's run: the program; the prompt, with Hersir's instructions in it, goes in through the wire (`cli::Parser::for_run`,
/// `kinds::acp::run_wire`).
pub fn task(cli: &CliSpec, _run: &TaskRun) -> Exec {
    program(cli, None)
}

/// A turn of the chat (`kinds::ChatStart`): the program, and the turn on ACP's wire with Muse Code's habits. Hersir's MCP server
/// goes in with `session/new`, with the turn's token in its environment, and Hersir's instructions as its system prompt when its
/// `initialize` says it takes one, else in front of a new session's first prompt (`wires::acp`). No file is written
/// (`ChatRun::mcp_file` stays unused), and nothing under `~/.config/muse`. ACP has no budget cap, and Muse Code names its
/// sessions itself.
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, _run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    Ok((program(spec, typed), Box::new(AcpWire::new(turn.clone(), HABITS))))
}
