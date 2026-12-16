//! HT-101: an Other CLI that speaks ACP, the Agent Client Protocol (`kinds::Row`; docs/research/every-coding-cli.md, 5.2): your
//! own program with the arguments that start its ACP mode (`acp`, `--acp`, `agent stdio`), read and written through ACP's wire
//! (`wires::acp`). It runs the chat, the board checks and cards, as far as that CLI's ACP goes: it asks before a tool its own
//! rules don't allow (Always allow when it offers one), writes its text as it goes and says how full its context is when it
//! sends `usage_update`. It takes no message during an answer, reports no plan limits, and Hersir neither knows how you sign in
//! to it nor lists its models. Cursor, GitHub Copilot CLI, Kiro and the others on ACP's list run this way without a kind each.
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{ChildStdin, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cli::{CliSpec, Kind, TaskRun, split_args};
use crate::kinds::{ChatRun, Models, Row};
use crate::os::{self, End};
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
    version: None,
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

/// HT-104: how long Settings → Coding CLIs waits for a CLI's answer to `initialize` (`version`).
pub const VERSION_LIMIT: Duration = Duration::from_secs(10);

/// HT-104: a CLI's version as its answer to ACP's `initialize` gives it (`wires::acp::agent_version`: `agentInfo.version`, or
/// Grok Build 1.x's `_meta.agentVersion`), for its row in Settings → Coding CLIs (`Row::version`). `exec`, the program in its
/// ACP mode with a run's environment, starts in `cwd` and gets Hersir's `initialize` and nothing else: no login, no session, no
/// turn. Once it answered, or after `limit`, it ends with everything it started, before its stdin closes (a CLI that sees its
/// stdin end may first do what it does at the end of a turn). Ok(None): it answered without a version. Err: it didn't start,
/// ended first, answered with an error, or didn't answer in time. Blocks: call it off the async threads.
pub fn version(exec: &Exec, cwd: &Path, limit: Duration) -> Result<Option<String>, String> {
    talk(exec, cwd, "Hersir read a coding CLI's version from its answer to initialize", |stdin, rx| {
        send(stdin, &initialize_line(), "initialize")?;
        match response(rx, acp::ID_INITIALIZE, "initialize", Instant::now() + limit)? {
            Ok(result) => Ok(acp::agent_version(&result)),
            Err(e) => Err(format!("it answered initialize with an error: {}", said(&e))),
        }
    })
}

/// HT-105: whether the CLI opens a session for you, for a kind that has no other way to say whether you are signed in (Muse
/// Code, `kinds::muse::sign_in`). `exec`, the program in its ACP mode with a run's environment, starts in `cwd` and gets
/// Hersir's `initialize`, then `session/new` in `cwd` without MCP servers: no login of Hersir's (`authenticate`), no prompt, so
/// no model is asked anything. Ok(true): a session opened; it is closed and deleted at once where the CLI has that
/// (`sessionCapabilities.close`, `delete`). Ok(false): the CLI said you need to sign in first (`wires::acp::needs_sign_in`), as
/// Muse Code does without an account login. Err: it didn't start, ended first, answered with another error, or didn't answer
/// within `limit`. Then it ends with everything it started, before its stdin closes. Blocks: call it off the async threads.
pub fn session_opens(exec: &Exec, cwd: &Path, limit: Duration) -> Result<bool, String> {
    talk(exec, cwd, "Hersir asked a coding CLI whether you are signed in", |stdin, rx| {
        let deadline = Instant::now() + limit;
        send(stdin, &initialize_line(), "initialize")?;
        let init = match response(rx, acp::ID_INITIALIZE, "initialize", deadline)? {
            Ok(result) => result,
            Err(e) if acp::needs_sign_in(&e) => return Ok(false),
            Err(e) => return Err(format!("it answered initialize with an error: {}", said(&e))),
        };
        let params = json!({"cwd": cwd.display().to_string(), "mcpServers": []});
        send(stdin, &request(acp::ID_NEW, "session/new", params), "session/new")?;
        let session = match response(rx, acp::ID_NEW, "session/new", deadline)? {
            Ok(result) => result.get("sessionId").and_then(Value::as_str).map(str::to_string),
            Err(e) if acp::needs_sign_in(&e) => return Ok(false),
            Err(e) => return Err(format!("it answered session/new with an error: {}", said(&e))),
        };
        // the session was for this check only
        let caps = init.pointer("/agentCapabilities/sessionCapabilities").cloned().unwrap_or(Value::Null);
        let has = |k: &str| caps.get(k).is_some_and(|x| !x.is_null() && x != &Value::Bool(false));
        if let Some(s) = session {
            for (id, method, can) in [(acp::ID_CLOSE, "session/close", "close"), (acp::ID_DELETE, "session/delete", "delete")] {
                if has(can) && send(stdin, &request(id, method, json!({"sessionId": s})), method).is_ok() {
                    let _ = response(rx, id, method, Instant::now() + Duration::from_secs(2));
                }
            }
        }
        Ok(true)
    })
}

/// A talk with a CLI in its ACP mode outside a turn (`version`, `session_opens`): `exec` starts in `cwd`, without the keys of
/// Hersir's environment its kind doesn't keep (through your shell for an account that is the command you type), and `with`
/// writes to its stdin and reads its lines on stdout as they come in. Once `with` returns, the CLI ends with everything it
/// started (`why` says why, in the log), before its stdin closes. Err: it didn't start, or what `with` said.
fn talk<R>(exec: &Exec, cwd: &Path, why: &str, with: impl FnOnce(&mut ChildStdin, &mpsc::Receiver<String>) -> Result<R, String>)
    -> Result<R, String> {
    let wrapped = exec.typed.as_ref().map(|t| t.wrap(exec.clone()));
    let exec = wrapped.as_ref().unwrap_or(exec);
    let mut cmd = os::command(&exec.bin);
    for name in crate::run_env::left_out_now(exec.kind, &exec.env) {
        cmd.env_remove(name);
    }
    cmd.args(&exec.args).envs(exec.env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).current_dir(cwd)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let (mut child, tree) = os::spawn_tree(&mut cmd, false).map_err(|e| format!("{} couldn't be started: {e}", exec.bin.display()))?;
    let mut stdin = child.stdin.take();
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    let got = match stdin.as_mut() {
        Some(s) => with(s, &rx),
        None => Err("it has no stdin".into()),
    };
    tree.end_for(End::Terminate, why);
    let settled = Instant::now() + Duration::from_secs(2);
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < settled {
        std::thread::sleep(Duration::from_millis(20));
    }
    if matches!(child.try_wait(), Ok(None)) {
        tree.end_for(End::Kill, why);
    }
    let _ = child.wait();
    drop(stdin);
    got
}

/// Hersir's `initialize`, as a turn sends it.
fn initialize_line() -> String {
    AcpWire::new(Turn::default(), acp::ANY).open().concat()
}

/// A request of Hersir's, as one line.
fn request(id: i64, method: &str, params: Value) -> String {
    format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
}

/// Writes `line` (the request `what`) to the CLI's stdin. Err: it didn't take it.
fn send(stdin: &mut ChildStdin, line: &str, what: &str) -> Result<(), String> {
    stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()).map_err(|e| format!("it didn't take {what}: {e}"))
}

/// The CLI's response to Hersir's request `id` (the request `what`), as its lines come in on `rx` until `deadline`: Ok(result),
/// or Err(the error it answered with). What else it writes first (a notification, a request of its own, a response to another
/// id) is passed over. Err: it didn't answer in time, or ended first.
fn response(rx: &mpsc::Receiver<String>, id: i64, what: &str, deadline: Instant) -> Result<Result<Value, Value>, String> {
    // the time it had, in whole seconds (rounded up: 10 for a limit of 10 seconds that started a moment ago)
    let limit = deadline.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64;
    loop {
        let line = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => return Err(format!("it didn't answer {what} within {limit} seconds")),
            Err(RecvTimeoutError::Disconnected) => return Err(format!("it ended before it answered {what}")),
        };
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        if v.get("method").is_some() || v.get("id").and_then(Value::as_i64) != Some(id) {
            continue;
        }
        return Ok(match v.get("error").filter(|e| !e.is_null()) {
            Some(e) => Err(e.clone()),
            None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
        });
    }
}

/// The message of an error a CLI answered with, as the error says it.
fn said(error: &Value) -> String {
    error.get("message").and_then(Value::as_str).unwrap_or("no message").to_string()
}
