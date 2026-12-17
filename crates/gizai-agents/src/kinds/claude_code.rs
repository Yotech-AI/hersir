//! HT-100: Claude Code's own part (`kinds::Row`): `claude -p --output-format stream-json`, read through its stream-json wire
//! (`wires::claude::ClaudeWire`). It can do all Hersir asks of a CLI: it runs the chat, asks before a tool its rules don't allow
//! (with Always allow), writes its text as it goes, takes a message during an answer, and reports its context, your plan's
//! limits, a cost and its models.
use serde_json::{Map, Value, json};

use crate::claude::ClaudeArgs;
use crate::cli::{CliSpec, Kind, RunFolder, TaskRun, claude_read_only};
use crate::kinds::{ChatRun, Models, Row};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Asks, McpServer, Turn, Wire};
use crate::wires::claude::ClaudeWire;

pub const ROW: Row = Row {
    kind: Kind::ClaudeCode,
    key: "claude_code",
    can: Abilities {
        chat: true, asks: true, always_allow: true, text_as_written: true, says: true, context: true, limits: true, cost: true,
        models: true,
    },
    task,
    chat: Some(chat),
    keeps: KEEPS,
    // `claude auth login` (Claude Code 2.1.341's own `auth` command)
    login_hint: Some("claude auth login"),
    // `claude auth status` says it, but Hersir doesn't ask it yet: a missing login shows in the answer ("Not logged in")
    login_check: None,
    models: Models::Initialize,
    hersir_tool: crate::mcp_run::hersir_tool,
    version: None,
};

/// The variables with a secret's name that Claude Code reads to sign in, as its own code has them (Claude Code 2.1.325). On
/// Amazon Bedrock it keeps the `AWS_` ones too (`run_env::BEDROCK`).
pub const KEEPS: &[&str] = &[
    "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
    "CLAUDE_TRUSTED_DEVICE_TOKEN", "ANTHROPIC_FOUNDRY_API_KEY", "ANTHROPIC_AWS_API_KEY", "AWS_BEARER_TOKEN_BEDROCK",
];

/// A card's run. HT-19: it goes on your CLI's own setup: your settings and the project's (`ClaudeArgs::own_setup`), with the
/// MCP servers, hooks, skills, slash commands and allowed tools they bring. Hersir adds no tool rules of its own, only the deny
/// rules that keep the agent's read folders read only, and no MCP config. What your settings don't allow asks
/// (`permission_prompt`): the question waits in the chat for your answer. The permission mode is the one you set for the
/// project (`claude_settings::permission_mode`), else acceptEdits, so a file edit never asks. Claude Code's own memory stays
/// off (A7): what agents need goes in the repository's AGENTS.md (HT-89).
pub fn task(cli: &CliSpec, run: &TaskRun) -> Exec {
    ClaudeArgs {
        bin: cli.bin.clone(), prompt: run.prompt.clone(), session_id: run.session_id.clone(), resume: run.resume,
        permission_mode: if run.permission_mode.is_empty() { crate::claude_settings::NO_MODE.into() } else { run.permission_mode.clone() },
        model: run.model.clone(), max_budget_usd: run.max_budget_usd,
        disable_auto_memory: true, effort: run.effort.clone(), env: cli.env.clone(),
        add_dirs: run.folders.iter().map(|f| f.path.clone()).chain(run.temp_dir.clone()).collect(),
        disallowed_tools: claude_read_only(&run.folders),
        own_setup: true, permission_prompt: true,
        ..Default::default()
    }.exec()
}

/// HT-17: the command line of a turn of the Chief's or a Coordinator's (a chat answer, a board check, the heartbeat, a look
/// at an agent's question), on your CLI's own setup (`ClaudeArgs::cli_setup`): your settings, MCP servers, hooks, skills and
/// permission mode, so no `--restricted`, `--tools`, `--permission-mode`, `--setting-sources`, `--strict-mcp-config`, hooks or
/// skills switched off. From the turn: the prompt; its session, resumed (`--resume`), else a new one with Hersir's id
/// (`ChatRun::new_session`); its instructions (`--append-system-prompt`); the model and effort; the folders it reads
/// (`Turn::dirs`) as `--add-dir`, kept read only (`cli::claude_read_only`); the turn's MCP servers in an MCP config
/// (`ChatRun::mcp_file`), whose tools need no question (`--allowedTools=mcp__<server>`, A5); a session not kept
/// (`Turn::ephemeral`). It asks through stdio before a tool your rules don't allow (`permission_prompt`), and a turn whose
/// questions go to the chat (`Asks::Chat`) takes your messages during its answer (`replay_user_messages`). And: its text as it is
/// written, the budget cap (`ChatRun::max_budget_usd`), and Claude Code's own memory off (A7).
pub fn chat_args(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, run: &ChatRun) -> ClaudeArgs {
    let read_only: Vec<RunFolder> = turn.dirs.iter().map(|d| RunFolder { path: d.clone(), change: false }).collect();
    ClaudeArgs {
        bin: spec.bin.clone(), env: spec.env.clone(), typed, prompt: turn.prompt.clone(),
        session_id: turn.session.clone().unwrap_or_else(|| run.new_session.clone()), resume: turn.session.is_some(),
        allowed_tools: turn.mcp.iter().map(|m| format!("mcp__{}", m.name)).collect(),
        append_system_prompt: turn.instructions.clone(),
        model: turn.model.clone(), effort: turn.effort.clone(), max_budget_usd: run.max_budget_usd,
        mcp_config: (!turn.mcp.is_empty()).then(|| run.mcp_file.clone()), partial_messages: true,
        disallowed_tools: claude_read_only(&read_only), add_dirs: turn.dirs.clone(),
        // The Chief's memory is Hersir's (its Memory block and tools), not Claude Code's own.
        disable_auto_memory: true,
        no_session_persistence: turn.ephemeral,
        // HT-63: a message written into the answer is echoed once taken in
        replay_user_messages: turn.asks == Asks::Chat,
        cli_setup: true, permission_prompt: true,
        ..Default::default()
    }
}

/// A turn of the chat (`kinds::ChatStart`): the turn's MCP servers written to `run.mcp_file` (GA-266: Claude Code reads it as
/// it starts, and it is deleted once its init line is in), then `chat_args`, read by Claude Code's wire.
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    if !turn.mcp.is_empty() {
        let servers = turn.mcp.iter().map(|m| (m.name.clone(), server(m))).collect();
        crate::mcp_run::write_config(&run.mcp_file, &crate::mcp_run::config(servers)).map_err(|e| e.to_string())?;
    }
    Ok((chat_args(spec, typed, turn, run).exec(), Box::new(ClaudeWire::new())))
}

/// A turn's MCP server as Claude Code's MCP config has it: a stdio command, with its arguments and environment.
fn server(m: &McpServer) -> Value {
    let env: Map<String, Value> = m.env.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    json!({"type": "stdio", "command": m.command, "args": m.args, "env": env})
}
