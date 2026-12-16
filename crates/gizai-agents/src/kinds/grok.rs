//! HT-104: Grok Build's own part (`kinds::Row`; docs/research/every-coding-cli.md, 4.4): `grok agent stdio`, read and written
//! through ACP's wire (`wires::acp`) as an Other that speaks ACP is (`kinds::acp`), with what is Grok Build's own:
//!
//! - It signs in with `authenticate` and the login it keeps (`cached_token`, from `grok login`), which Grok Build itself puts
//!   before your API key. A run keeps `XAI_API_KEY` of Hersir's environment (`KEEPS`), which Grok Build falls back on.
//! - Its model calls an MCP server's tool through its tool `use_tool`, with the tool's name `<server>__<tool>` in the call's
//!   input (`tool_name`): Hersir's own reads as `mcp__hersir__<tool>`, any other as `mcp__<server>__<tool>`, which stays a tool
//!   from outside Hersir (HT-18).
//! - Your Claude Code setup: Grok Build reads Claude Code's skills, rules, CLAUDE files in `~/.claude`, MCP servers and hooks
//!   (its `[compat.claude]` cells) unless they are off. In Hersir's runs they are off, by their environment variables, which
//!   hold for that run only and win over `~/.grok/config.toml` (`run_env`); the switch on its entry in Settings → Coding CLIs
//!   (`gizai_core::clis::Cli::claude_setup`) leaves them as your settings have them. Hersir never writes `~/.grok`. The
//!   permission rules in Claude Code's settings files and Claude Code's plugins aren't among those cells: Grok Build reads them
//!   in any case.
//! - A7: its own memory across sessions is off in Hersir's runs (`GROK_MEMORY=0`, for that run only).
//! - Its version: 1.x has no ACP `agentInfo` and gives it in `initialize`'s `_meta.agentVersion` (1.0.112), which Hersir reads
//!   as it reads `agentInfo.version` (`wires::acp::agent_version`). Its row in Settings → Coding CLIs shows it, read from an
//!   `initialize` of its own (`version`, `kinds::acp::version`). Version 1.x and 2.x both start: the same `grok agent stdio`,
//!   ACP version 1 and the same variables, so no version is turned away.
//!
//! Checked on Grok Build 1.0.112 (its `--help`, the user guide in its program, and Jefsev's recording of a turn,
//! `tests/fixtures/grok-1.0.112.jsonl`) and in the docs of 2.x (docs.grok.com/build), which take the same command and variables.
use serde_json::Value;

use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{ChatRun, Models, Row};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};
use crate::wires::acp::{self, AcpWire, Habits};

pub const ROW: Row = Row {
    kind: Kind::Grok,
    key: "grok",
    can: Abilities {
        chat: true, asks: true, always_allow: true, text_as_written: true, says: false, context: true, limits: false, cost: false,
        models: false,
    },
    task,
    chat: Some(chat),
    keeps: KEEPS,
    login_hint: Some(LOGIN),
    // Grok Build has no command that says whether you are signed in: ACP's `authenticate` tells, as a turn starts
    login_check: None,
    models: Models::None,
    hersir_tool,
    version: Some(version),
};

/// The arguments that start its ACP mode.
pub const ARGS: [&str; 2] = ["agent", "stdio"];

/// What to type in a terminal to sign in.
pub const LOGIN: &str = "grok login";

/// The `authenticate` method of the login Grok Build keeps (`~/.grok/auth.json`), as its `initialize` offers it beside
/// `xai.api_key`.
pub const CACHED_LOGIN: &str = "cached_token";

/// The variables with a secret's name that Grok Build reads to sign in: your xAI API key.
pub const KEEPS: &[&str] = &["XAI_API_KEY"];

/// Grok Build's `[compat.claude]` cells as their environment variables, each "false" in a run without your Claude Code setup:
/// skills and commands in `~/.claude` and each `.claude` folder, its rules folders, the CLAUDE files in `~/.claude` and
/// `.claude` folders (a repository's own CLAUDE.md stays), the MCP servers in `~/.claude.json`, the hooks in
/// `~/.claude/settings.json`.
pub const CLAUDE_SETUP: [&str; 5] =
    ["GROK_CLAUDE_SKILLS_ENABLED", "GROK_CLAUDE_RULES_ENABLED", "GROK_CLAUDE_AGENTS_ENABLED", "GROK_CLAUDE_MCPS_ENABLED", "GROK_CLAUDE_HOOKS_ENABLED"];

/// A7: the variable that turns Grok Build's memory across sessions on (1) or off (0) for one run.
pub const MEMORY: &str = "GROK_MEMORY";

/// What is Grok Build's own on the wire: `grok login`, its kept login, and its names of Hersir's tools (`tool_name`).
pub const HABITS: Habits = Habits { login_hint: Some(LOGIN), auth_method: Some(CACHED_LOGIN), tool_name };

/// The environment of a run on Grok Build, from its entry's own lines `env` (`CliSpec::env`): those lines, then each of
/// Hersir's switches they don't set themselves: `GROK_MEMORY=0` (A7), and unless `claude_setup` (the entry's switch is on)
/// each of `CLAUDE_SETUP` as "false". A line of yours wins: Hersir sets nothing you set.
pub fn run_env(env: &[(String, String)], claude_setup: bool) -> Vec<(String, String)> {
    let mut out = env.to_vec();
    let mut set = |name: &str, value: &str| {
        if !out.iter().any(|(k, _)| same(k, name)) {
            out.push((name.to_string(), value.to_string()));
        }
    };
    set(MEMORY, "0");
    if !claude_setup {
        for name in CLAUDE_SETUP {
            set(name, "false");
        }
    }
    out
}

/// Whether two variable names are the same variable: as they are on Linux and macOS, in any case on Windows.
fn same(a: &str, b: &str) -> bool {
    if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b }
}

/// Hersir's own tool that a tool name in its output names, as the wire gives it (`mcp__hersir__<tool>`).
pub fn hersir_tool(name: &str) -> Option<&str> {
    crate::mcp_run::hersir_tool(name)
}

/// A tool call's name as Hersir reads it (`wires::acp::Habits::tool_name`). Grok Build names an MCP server's tool
/// `<server>__<tool>`, and its model calls one through `use_tool`, with that name in the input:
/// `{"tool_name": "hersir__get_overview", "tool_input": {…}}` (or `tool_input_file`). Hersir's own reads as
/// `mcp__hersir__<tool>`, a tool of another server as `mcp__<server>__<tool>`, a tool from outside Hersir as Claude Code's
/// would be. The same for a call named `<server>__<tool>` itself. A call whose name is in a file (`{"file": …}`) stays
/// `use_tool`; an input that names its server on its own, and any other name, are read as an Other that speaks ACP reads them
/// (`wires::acp::tool_name`).
pub fn tool_name(name: &str, input: &Value) -> String {
    let own_server = ["server", "server_name", "serverName", "mcp_server"].iter().any(|k| input.get(*k).is_some());
    let named = match name {
        "use_tool" if !own_server => input.get("tool_name").and_then(Value::as_str),
        "use_tool" => None,
        other => Some(other),
    };
    named.and_then(namespaced).unwrap_or_else(|| acp::tool_name(name, input))
}

/// `<server>__<tool>`, as Grok Build names an MCP server's tool, as Hersir reads it: `mcp__hersir__<tool>` for Hersir's own
/// (a tool's own name as Hersir's server gives them), `mcp__<server>__<tool>` for another server's. None for any other name:
/// one that is already `mcp__…`, has no `__`, or a server name of other characters than letters, digits, `_` and `-`; and
/// `hersir__<x>` whose `<x>` Hersir's server doesn't name a tool so (`hersir___x`, `hersir__a__b`), which stays as it is.
fn namespaced(name: &str) -> Option<String> {
    if name.starts_with("mcp__") {
        return None;
    }
    let (server, tool) = name.split_once("__")?;
    let server_ok = !server.is_empty() && server.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !server_ok || tool.is_empty() {
        return None;
    }
    if server == crate::mcp_run::HERSIR {
        let own = !tool.starts_with('_') && !tool.contains("__") && tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        return own.then(|| format!("{}{tool}", crate::mcp_run::HERSIR_TOOL));
    }
    Some(format!("mcp__{server}__{tool}"))
}

/// The program in its ACP mode (`ARGS`), nothing on stdin but the wire's lines. Its environment is the entry's, with Hersir's
/// switches (`run_env`) already in it (`CliSpec::env`, as Hersir's Settings → Coding CLIs makes it).
fn program(cli: &CliSpec, typed: Option<Typed>) -> Exec {
    Exec { bin: cli.bin.clone(), args: ARGS.map(String::from).to_vec(), env: cli.env.clone(), kind: Some(cli.kind), typed, ..Exec::default() }
}

/// The program whose answer to `initialize` gives its version for its row in Settings (`Row::version`, `kinds::acp::version`):
/// its ACP mode, as a run starts it.
pub fn version(cli: &CliSpec) -> Exec {
    program(cli, None)
}

/// A card's run: the program; the prompt goes in through the wire (`cli::Parser::for_run`, `kinds::acp::run_wire`).
pub fn task(cli: &CliSpec, _run: &TaskRun) -> Exec {
    program(cli, None)
}

/// A turn of the chat (`kinds::ChatStart`): the program, and the turn on ACP's wire with Grok Build's habits, as for an Other
/// that speaks ACP (`kinds::acp::chat`): Hersir's MCP server goes in with `session/new`, and no file is written.
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, _run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    Ok((program(spec, typed), Box::new(AcpWire::new(turn.clone(), HABITS))))
}
