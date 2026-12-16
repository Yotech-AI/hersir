//! HT-107: Antigravity's own part (`kinds::Row`; docs/research/every-coding-cli.md, 4.6, 7.2 and 7.6): Google's coding CLI,
//! `agy acp`, read and written through ACP's wire (`wires::acp`) as an Other that speaks ACP is (`kinds::acp`), with what is
//! Antigravity's own:
//!
//! - Its `initialize` says it takes a system prompt (`agentCapabilities._meta.antigravity.systemPrompt.append`): Hersir's
//!   instructions go in the session's `_meta.antigravity.systemPrompt` (`{"append": …}`), with the session new or again
//!   (`wires::acp`, `ANTIGRAVITY`). An `agy` that doesn't say so gets them in front of a new session's first prompt, as any
//!   CLI without a system prompt does. A card's run has them in its prompt.
//! - It loads the tools of an MCP server a client gives it only when its model asks for them, through its tool
//!   `call_mcp_tool`: Hersir's own server is named in `_meta.antigravity.eagerMcpServers`, so its tools are there from the
//!   start, named `mcp_hersir_<tool>` (`mcp_<server>_<tool>`), which the wire reads as `mcp__hersir__<tool>`. A call through
//!   `call_mcp_tool` reads the same (`tool_name`).
//! - You sign in with `agy login` in a terminal (Google, or a Gemini API key); `agy login --status` exits 0 when you are
//!   signed in and 1 when not (`LOGIN_CHECK`). Its login is in the system's keyring: on Linux without one (no Secret Service,
//!   or no D-Bus session) the check fails, or hangs, and its row in Settings → Coding CLIs says what `agy` said
//!   (`sign_in`). A turn that isn't signed in fails with ACP's `auth_required`, which the wire turns into the sign-in line.
//!   Hersir sends no `authenticate`: `agy acp` uses the login `agy login` saved.
//! - Its question whether a tool may run offers Allow (`allow_once`) and Deny (`reject_once`), no Always allow.
//! - Its settings, rules, MCP servers, hooks and login are under `~/.gemini`, which Hersir never writes (it is among the
//!   folders an agent can't be given, `gizai_core::folders`): Hersir's MCP server and instructions go in through the wire.
//! - A7: Antigravity has a memory of its own (its tools `memory_read`, `memory_write` and `memory_search`, a project's
//!   `MEMORY.md`), and no setting, variable or flag that turns it off for one run is documented (1.5.32): it stays as your
//!   Antigravity settings have it.
//!
//! Checked against Antigravity 1.5.32's own texts (its program's messages and changelog) and its docs (antigravity.google/docs:
//! cli/acp, cli/reference, cli/troubleshooting). No turn was sent to the real CLI from here.
use serde_json::Value;

use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{ChatRun, Models, Row, SignIn};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};
use crate::wires::acp::{self, AcpWire, Habits};

pub const ROW: Row = Row {
    kind: Kind::Antigravity,
    key: "antigravity",
    can: Abilities {
        chat: true, asks: true, always_allow: false, text_as_written: true, says: false, context: true, limits: false, cost: false,
        models: false,
    },
    task,
    chat: Some(chat),
    keeps: KEEPS,
    login_hint: Some(LOGIN),
    login_check: Some(&LOGIN_CHECK),
    models: Models::None,
    hersir_tool,
    version: Some(version),
};

/// The program's usual name.
pub const PROGRAM: &str = "agy";

/// The arguments that start its ACP mode.
pub const ARGS: [&str; 1] = ["acp"];

/// What to type in a terminal to sign in.
pub const LOGIN: &str = "agy login";

/// The arguments of the command that says whether you are signed in: exit 0 yes, 1 no (`sign_in`).
pub const LOGIN_CHECK: [&str; 2] = ["login", "--status"];

/// The variables with a secret's name that Antigravity reads to sign in: a Gemini API key.
pub const KEEPS: &[&str] = &["GEMINI_API_KEY"];

/// What is Antigravity's own on the wire: `agy login`, no `authenticate` (it uses the login `agy login` saved), and Hersir's
/// tools as `mcp_hersir_<tool>` or through `call_mcp_tool` (`tool_name`).
pub const HABITS: Habits = Habits { login_hint: Some(LOGIN), auth_method: None, tool_name };

/// Its tool that calls a tool of an MCP server whose tools it hasn't loaded, with the server and the tool in its input.
pub const CALL_MCP_TOOL: &str = "call_mcp_tool";

/// The longest text of what `agy` said that its row shows (`sign_in`).
pub const SAID_MAX: usize = 300;

/// Words in what `agy login --status` said that name why it couldn't tell, as without a keyring: "failed to retrieve token:
/// secret keyring is locked", a D-Bus error. Without them its exit 1 is a plain no.
const REASONS: [&str; 12] = ["keyring", "d-bus", "dbus", "secret service", "secret-service", "secretservice", "keychain",
    "credential manager", "failed", "error", "locked", "unavailable"];

/// Hersir's own tool that a tool name in its output names, as the wire gives it (`mcp__hersir__<tool>`).
pub fn hersir_tool(name: &str) -> Option<&str> {
    crate::mcp_run::hersir_tool(name)
}

/// A tool call's name as Hersir reads it (`wires::acp::Habits::tool_name`). Antigravity names an MCP server's tool
/// `mcp_<server>_<tool>`: Hersir's own reads as `mcp__hersir__<tool>` (`wires::acp::tool_name`). A tool of a server whose
/// tools it didn't load is called through `call_mcp_tool`, with `{"ServerName": …, "ToolName": …, "Arguments": …}` as its
/// input: Hersir's own reads as `mcp__hersir__<tool>`, a tool of another server as `mcp__<server>__<tool>`, a tool from outside
/// Hersir as Claude Code's would be. Any other name as an Other that speaks ACP reads it.
pub fn tool_name(name: &str, input: &Value) -> String {
    if name == CALL_MCP_TOOL {
        let field = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k).and_then(Value::as_str)).map(str::trim).filter(|v| !v.is_empty());
        let server = field(&["ServerName", "serverName", "server_name", "server"]);
        let tool = field(&["ToolName", "toolName", "tool_name", "tool"]);
        if let (Some(s), Some(t)) = (server, tool) && let Some(named) = namespaced(s, t) {
            return named;
        }
    }
    acp::tool_name(name, input)
}

/// The tool `tool` of the MCP server `server` as Hersir reads it: `mcp__hersir__<tool>` for Hersir's own (a tool's own name as
/// Hersir's server gives them), `mcp__<server>__<tool>` for another server's. None when the server's name has other
/// characters than letters, digits, `_` and `-`, or for `hersir`'s tool whose name Hersir's server doesn't give a tool.
fn namespaced(server: &str, tool: &str) -> Option<String> {
    let server_ok = server.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !server_ok || tool.chars().any(char::is_whitespace) {
        return None;
    }
    if server == crate::mcp_run::HERSIR {
        let own = !tool.starts_with('_') && !tool.contains("__") && tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        return own.then(|| format!("{}{tool}", crate::mcp_run::HERSIR_TOOL));
    }
    Some(format!("mcp__{server}__{tool}"))
}

/// Whether you are signed in, as `agy login --status` (`LOGIN_CHECK`) answered: `answered` whether it ended within
/// `kinds::LOGIN_LIMIT` (else it was ended), `code` its exit code (None: it ended by a signal), `said` what it wrote. Exit 0:
/// yes. Exit 1: no, unless what it said names why it couldn't tell (`REASONS`: no keyring, no D-Bus session). Then, and for
/// any other end, whether you are signed in is unknown, and `SignIn::said` says what `agy` said, for its row in Settings →
/// Coding CLIs.
pub fn sign_in(answered: bool, code: Option<i32>, said: &str) -> SignIn {
    let text = said_text(said);
    let check = format!("`{PROGRAM} {}`", LOGIN_CHECK.join(" "));
    let unknown = |line: String| SignIn { signed_in: None, said: Some(line) };
    if !answered {
        let limit = crate::kinds::LOGIN_LIMIT.as_secs();
        return unknown(match text {
            Some(t) => format!("{check} didn't answer within {limit} seconds. It said: {t}"),
            None => format!("{check} didn't answer within {limit} seconds."),
        });
    }
    match (code, text) {
        (Some(0), _) => SignIn { signed_in: Some(true), said: None },
        (Some(1), Some(t)) if names_reason(&t) => unknown(format!("{check} said: {t}")),
        (Some(1), _) => SignIn { signed_in: Some(false), said: None },
        (Some(c), Some(t)) => unknown(format!("{check} ended with exit code {c}: {t}")),
        (Some(c), None) => unknown(format!("{check} ended with exit code {c} and said nothing.")),
        (None, Some(t)) => unknown(format!("{check} was stopped: {t}")),
        (None, None) => unknown(format!("{check} was stopped and said nothing.")),
    }
}

/// Whether `text` names why `agy` couldn't tell whether you are signed in (`REASONS`).
fn names_reason(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    REASONS.iter().any(|r| lower.contains(r))
}

/// What a program said, as one line for its row: its lines without terminal colours and empty ones, each once, joined with a
/// space, the last `SAID_MAX` characters when it is longer (the error comes last). None when it said nothing.
pub fn said_text(said: &str) -> Option<String> {
    let mut lines: Vec<String> = vec![];
    for l in said.lines().map(strip_escapes).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()) {
        if !lines.contains(&l) {
            lines.push(l);
        }
    }
    let text = lines.join(" ");
    if text.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    Some(if chars.len() > SAID_MAX { format!("…{}", chars[chars.len() - SAID_MAX..].iter().collect::<String>()) } else { text })
}

/// `line` without a terminal's escape sequences (colours, cursor moves) and other control characters.
fn strip_escapes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI: ESC [ … a letter; OSC: ESC ] … BEL or ESC \; any other: ESC and the next character
            match chars.next() {
                Some('[') => {
                    for n in chars.by_ref() {
                        if n.is_ascii_alphabetic() || n == '~' {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(n) = chars.next() {
                        if n == '\u{7}' || (n == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else if !c.is_control() || c == '\t' {
            out.push(c);
        }
    }
    out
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

/// A turn of the chat (`kinds::ChatStart`): the program, and the turn on ACP's wire with Antigravity's habits. Hersir's MCP
/// server goes in with the session, with the turn's token in its environment, and its tools loaded from the start; Hersir's
/// instructions as the system prompt's addition (`wires::acp`). No file is written (`ChatRun::mcp_file` stays unused), and
/// nothing under `~/.gemini`. ACP has no budget cap, and Antigravity names its sessions itself.
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, _run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    Ok((program(spec, typed), Box::new(AcpWire::new(turn.clone(), HABITS))))
}
