//! HT-101: an Other CLI that speaks ACP, the Agent Client Protocol (`kinds::Row`; docs/research/every-coding-cli.md, 5.2): your
//! own program with the arguments that start its ACP mode (`acp`, `--acp`, `agent stdio`), read and written through ACP's wire
//! (`wires::acp`). It runs the chat, the board checks and cards, as far as that CLI's ACP goes: it asks before a tool its own
//! rules don't allow (Always allow when it offers one), writes its text as it goes and says how full its context is when it
//! sends `usage_update`. It takes no message during an answer, reports no plan limits, and Hersir neither knows how you sign in
//! to it nor lists its models. Cursor, GitHub Copilot CLI, Kiro and the others on ACP's list run this way without a kind each.
use std::path::Path;

use crate::cli::{CliSpec, Kind, TaskRun, split_args};
use crate::kinds::{ChatRun, Models, Row};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Asks, Turn, Wire};
use crate::wires::acp::{self, AcpWire, Habits, RunWire};

pub const ROW: Row = Row {
    kind: Kind::Acp,
    key: "acp",
    can: Abilities {
        chat: true, asks: true, always_allow: true, text_as_written: true, says: false, context: true, limits: false, cost: false,
        models: false,
    },
    task,
    chat: Some(chat),
    // Hersir knows of none: its key goes in its lines in Settings → Coding CLIs
    keeps: &[],
    login_hint: None,
    login_check: None,
    models: Models::None,
    hersir_tool,
};

/// What is this kind's own on the wire: the usual names of Hersir's tools, no sign-in Hersir knows (`wires::acp::ANY`).
pub const HABITS: Habits = acp::ANY;

/// Hersir's own tool that a tool name in its output names, as the wire gives it (`mcp__hersir__<tool>`).
pub fn hersir_tool(name: &str) -> Option<&str> {
    crate::mcp_run::hersir_tool(name)
}

/// The program in its ACP mode: its own arguments (`CliSpec::args`), nothing on stdin but the wire's lines.
fn program(cli: &CliSpec, typed: Option<Typed>) -> Exec {
    Exec { bin: cli.bin.clone(), args: split_args(&cli.args), env: cli.env.clone(), kind: Some(cli.kind), typed, ..Exec::default() }
}

/// A card's run: the program; the prompt goes in through the wire (`run_wire`).
pub fn task(cli: &CliSpec, _run: &TaskRun) -> Exec {
    program(cli, None)
}

/// The turn of a card's run on the wire: its prompt, its session again when it continues, the agent's model and effort, the
/// worktree `cwd` and the agent's folders and the run's temp folder as more folders; no MCP servers (HT-20) and no instructions
/// (the prompt has them). What the CLI asks goes to the chat (HT-19).
pub fn run_turn(run: &TaskRun, cwd: &Path) -> Turn {
    Turn {
        prompt: run.prompt.clone(),
        session: (run.resume && !run.session_id.trim().is_empty()).then(|| run.session_id.clone()),
        instructions: None,
        model: run.model.clone(), effort: run.effort.clone(),
        cwd: cwd.to_path_buf(),
        dirs: run.folders.iter().map(|f| f.path.clone()).chain(run.temp_dir.clone()).collect(),
        mcp: vec![], asks: Asks::Chat, ephemeral: false,
    }
}

/// The wire that reads and writes a card's run (`cli::Parser::for_run`), with this kind's `habits`.
pub fn run_wire(run: &TaskRun, cwd: &Path, habits: Habits) -> RunWire {
    RunWire(AcpWire::new(run_turn(run, cwd), habits))
}

/// A turn of the chat (`kinds::ChatStart`): the program, and the turn on ACP's wire. Hersir's MCP server goes in with
/// `session/new`, with the turn's token in its environment: no file is written (`ChatRun::mcp_file` stays unused), and nothing
/// in the CLI's own settings. ACP has no budget cap (`ChatRun::max_budget_usd`) and the CLI names its sessions itself
/// (`ChatRun::new_session`).
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, _run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    Ok((program(spec, typed), Box::new(AcpWire::new(turn.clone(), HABITS))))
}
