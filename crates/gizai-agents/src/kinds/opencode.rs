//! HT-103: OpenCode's own part (`kinds::Row`; docs/research/every-coding-cli.md, 4.3, 7.2 and 7.6): `opencode acp`, read and
//! written through ACP's wire (`wires::acp`) as an Other that speaks ACP is (`kinds::acp`), with what is OpenCode's own:
//!
//! - `opencode acp` starts a private server of its own, so a Hersir run never joins, starts or stops the background service
//!   your own OpenCode windows use (`opencode serve --service`). Every other OpenCode command Hersir starts gets
//!   `--standalone` for the same reason: the sign-in check (`LOGIN_CHECK`) and the `--version` try of an account that is the
//!   command you type (`VERSION`).
//! - Its ACP takes no system prompt. Hersir's instructions for a chat turn go in `OPENCODE_CONFIG_CONTENT`'s `instructions`
//!   (`with_instructions`), a list of files OpenCode reads as instructions on top of your own: Hersir writes them to a file of
//!   their own (`instructions_file`). When that can't be done (the file can't be written, or your own lines set
//!   `OPENCODE_CONFIG_CONTENT` to something that isn't a JSON object) they go in front of a new session's first prompt, as for
//!   any CLI without a system prompt (`wires::acp`). A card's run has them in its prompt.
//! - Hersir's tools read as `hersir_<tool>` (`<server>_<tool>`, as OpenCode names an MCP server's tools), which the wire
//!   reads as `mcp__hersir__<tool>` (`wires::acp::tool_name`).
//! - You sign in with `opencode auth login` in a terminal; `opencode auth list --format json --standalone` lists what you
//!   signed in to, `[]` when nothing (`signed_in`). Its `initialize` offers `opencode-login`, which only says to run that
//!   command: Hersir sends no `authenticate`. A turn that isn't signed in fails with ACP's `auth_required`, which the wire turns
//!   into the sign-in line (`Habits::sign_in_line`).
//! - Models and effort are the session's options (`configOptions`): the model of category `model` (`provider/model`), the
//!   effort of category `thought_level` (the model's variants), set with `session/set_config_option` (`wires::acp`). OpenCode
//!   lists no models Hersir asks for: the model is a text box.
//! - Its default is to allow every tool but reading `.env` files: it asks only what your own OpenCode permissions say to ask,
//!   and it has no sandbox (`SETTINGS_LINE`).
//! - A7: OpenCode 2.5.1 keeps no memory of its own across sessions (no setting or variable for one), so there is nothing to
//!   turn off.
//!
//! Checked on OpenCode 2.5.1: its `initialize` (tests/fixtures/opencode-2.5.1-initialize.jsonl), `--help`, `--version
//! --standalone`, `auth list --format json --standalone` (`[]` in a home without a login) and that `OPENCODE_CONFIG_CONTENT`'s
//! `instructions` is read as a config document (`debug config --standalone`), each in a scratch home. No turn was sent to the
//! real CLI.
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{ChatRun, Models, Row};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};
use crate::wires::acp::{self, AcpWire, Habits};

pub const ROW: Row = Row {
    kind: Kind::OpenCode,
    key: "opencode",
    can: Abilities {
        chat: true, asks: true, always_allow: true, text_as_written: true, says: false, context: true, limits: false, cost: true,
        models: false,
    },
    task,
    chat: Some(chat),
    keeps: KEEPS,
    login_hint: Some(LOGIN),
    login_check: Some(&LOGIN_CHECK),
    models: Models::None,
    hersir_tool,
    version: None,
};

/// The arguments that start its ACP mode, with a private server of its own.
pub const ARGS: [&str; 1] = ["acp"];

/// What to type in a terminal to sign in.
pub const LOGIN: &str = "opencode auth login";

/// The arguments of the command that lists what you signed in to (`signed_in` reads its answer), without the background
/// service (`--standalone`).
pub const LOGIN_CHECK: [&str; 5] = ["auth", "list", "--format", "json", "--standalone"];

/// The arguments an account that is the command you type is tried with before it is saved (`typed::Typed::try_once`),
/// without the background service.
pub const VERSION: [&str; 2] = ["--version", "--standalone"];

/// OpenCode's own flag for a command that runs with a private server instead of the background service.
pub const STANDALONE: &str = "--standalone";

/// The variables with a secret's name that OpenCode reads to sign in: OpenCode's own key (OpenCode Zen and Go). A provider's
/// key it reads from the environment (`OPENAI_API_KEY`, …) goes in its lines in Settings → Coding CLIs, as for an Other CLI.
pub const KEEPS: &[&str] = &["OPENCODE_API_KEY"];

/// The variable whose JSON OpenCode reads as one more config document, on top of your own config files.
pub const CONFIG_CONTENT: &str = "OPENCODE_CONFIG_CONTENT";

/// Its line in Settings → Coding CLIs: it asks only what your own permissions say to ask, and has no sandbox.
pub const SETTINGS_LINE: &str = "OpenCode allows everything unless your OpenCode permissions say ask or deny.";

/// The start of the name of a file of Hersir's instructions (`instructions_file`), in the folder of the chat's turns.
pub const INSTRUCTIONS_PREFIX: &str = "opencode-instructions-";

/// How long a file of instructions no turn used is kept (`instructions_file`).
pub const INSTRUCTIONS_KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// What is OpenCode's own on the wire: `opencode auth login`, no `authenticate` (its one method only says to run that
/// command), and Hersir's tools as `hersir_<tool>`, which the usual names cover (`wires::acp::tool_name`).
pub const HABITS: Habits = Habits { login_hint: Some(LOGIN), auth_method: None, tool_name: acp::tool_name };

/// Hersir's own tool that a tool name in its output names, as the wire gives it (`mcp__hersir__<tool>`).
pub fn hersir_tool(name: &str) -> Option<&str> {
    crate::mcp_run::hersir_tool(name)
}

/// Whether `stdout`, the answer of `opencode auth list --format json` (`LOGIN_CHECK`), says you signed in to anything:
/// Some(false) for an empty list (`[]`), Some(true) for a list with something in it (each provider with its connections), or
/// an object with a non-empty list in it. None when it isn't such an answer (an old version, an error): unknown.
pub fn signed_in(stdout: &str) -> Option<bool> {
    let text = stdout.trim();
    // the JSON is the answer's last part: a shell's startup file may write lines before it
    let v = serde_json::from_str::<Value>(text).ok().or_else(|| {
        text.char_indices().filter(|(_, c)| *c == '[' || *c == '{').find_map(|(i, _)| serde_json::from_str::<Value>(&text[i..]).ok())
    })?;
    match v {
        Value::Array(list) => Some(!list.is_empty()),
        Value::Object(o) => o.values().find_map(|x| x.as_array().map(|l| !l.is_empty())),
        _ => None,
    }
}

/// The file of Hersir's instructions `text` in `dir` (the folder of the chat's turns), made private to you (0600) when it
/// isn't there yet: named by the text's own hash, so turns with the same instructions use the same file and a session OpenCode
/// resumes sees no change of them. A file that is there already counts as used now; files of instructions no turn used for
/// `INSTRUCTIONS_KEPT` are deleted. Err: it couldn't be written.
pub fn instructions_file(dir: &Path, text: &str) -> std::io::Result<PathBuf> {
    use sha2::Digest;
    let hash: String = sha2::Sha256::digest(text.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let path = dir.join(format!("{INSTRUCTIONS_PREFIX}{hash}.md"));
    let same = std::fs::read(&path).is_ok_and(|b| b == text.as_bytes());
    if same {
        let _ = std::fs::File::options().append(true).open(&path).and_then(|f| f.set_modified(SystemTime::now()));
    } else {
        std::fs::create_dir_all(dir)?;
        // written next to it and moved in, so OpenCode never reads half of it
        let tmp = dir.join(format!("{INSTRUCTIONS_PREFIX}{hash}.{}.tmp", std::process::id()));
        crate::mcp_run::write_private(&tmp, text.as_bytes())?;
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            if !std::fs::read(&path).is_ok_and(|b| b == text.as_bytes()) {
                return Err(e);
            }
        }
    }
    sweep(dir, &path);
    Ok(path)
}

/// Deletes the files of instructions in `dir` but `keep` that no turn used for `INSTRUCTIONS_KEPT`.
fn sweep(dir: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with(INSTRUCTIONS_PREFIX) || e.path() == keep {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age > INSTRUCTIONS_KEPT);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// `OPENCODE_CONFIG_CONTENT` with the file `file` in its `instructions`: `own`, your own value of it, with the file added to
/// its list (a JSON object; its other settings stay), or one of Hersir's own when you set none. None when your own isn't a JSON
/// object, or its `instructions` isn't a list: then it stays as it is.
pub fn config_content(own: Option<&str>, file: &Path) -> Option<String> {
    let path = Value::String(file.display().to_string());
    let mut config = match own.map(str::trim).filter(|o| !o.is_empty()) {
        Some(o) => serde_json::from_str::<Value>(o).ok().filter(Value::is_object)?,
        None => Value::Object(serde_json::Map::new()),
    };
    let list = config.as_object_mut()?.entry("instructions").or_insert_with(|| Value::Array(vec![]));
    list.as_array_mut()?.push(path);
    Some(config.to_string())
}

/// The environment `env` (the entry's own lines, with PATH) of a chat turn whose instructions are `text`, with them in
/// `OPENCODE_CONFIG_CONTENT` (`config_content`), their file in `dir` (`instructions_file`). Your own value counts: the entry's
/// line, else Hersir's own environment's. None when they can't go there: the file can't be written, or your own value isn't a
/// JSON object with a list as its `instructions`.
pub fn with_instructions(env: &[(String, String)], dir: &Path, text: &str) -> Option<Vec<(String, String)>> {
    let at = env.iter().rposition(|(k, _)| same(k, CONFIG_CONTENT));
    let own = match at {
        Some(i) => Some(env[i].1.clone()),
        None => std::env::var(CONFIG_CONTENT).ok(),
    };
    // your own value is checked first, so no file is written for nothing
    config_content(own.as_deref(), Path::new(""))?;
    let file = instructions_file(dir, text).ok()?;
    let content = config_content(own.as_deref(), &file)?;
    let mut out = env.to_vec();
    match at {
        Some(i) => out[i].1 = content,
        None => out.push((CONFIG_CONTENT.to_string(), content)),
    }
    Some(out)
}

/// Whether two variable names are the same variable: as they are on Linux and macOS, in any case on Windows.
fn same(a: &str, b: &str) -> bool {
    if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b }
}

/// The program in its ACP mode (`ARGS`), nothing on stdin but the wire's lines.
fn program(cli: &CliSpec, typed: Option<Typed>) -> Exec {
    Exec { bin: cli.bin.clone(), args: ARGS.map(String::from).to_vec(), env: cli.env.clone(), kind: Some(cli.kind), typed, ..Exec::default() }
}

/// A card's run: the program; the prompt, with Hersir's instructions in it, goes in through the wire (`cli::Parser::for_run`,
/// `kinds::acp::run_wire`).
pub fn task(cli: &CliSpec, _run: &TaskRun) -> Exec {
    program(cli, None)
}

/// A turn of the chat (`kinds::ChatStart`): the program, and the turn on ACP's wire with OpenCode's habits. Hersir's MCP server
/// goes in with `session/new`, with the turn's token in its environment, as for an Other that speaks ACP (`kinds::acp::chat`).
/// Hersir's instructions go in `OPENCODE_CONFIG_CONTENT` (`with_instructions`), their file in the folder of the turn's MCP file
/// (`ChatRun::mcp_file`, which itself stays unused); when they can't, in front of a new session's first prompt. ACP has no
/// budget cap and OpenCode names its sessions itself.
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    let mut exec = program(spec, typed);
    let mut turn = turn.clone();
    let dir = run.mcp_file.parent().filter(|d| !d.as_os_str().is_empty());
    if let (Some(text), Some(dir)) = (turn.instructions.clone().filter(|i| !i.trim().is_empty()), dir)
        && let Some(env) = with_instructions(&exec.env, dir, &text) {
        exec.env = env;
        turn.instructions = None;
    }
    Ok((exec, Box::new(AcpWire::new(turn, HABITS))))
}
