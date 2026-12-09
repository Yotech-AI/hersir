//! GA-408: `hersir-mcp --hook <config>`, Claude Code's `PreToolUse` hook for the Chief's CLI that Hersir starts in a
//! terminal (`hersir chief`). Hersir passes it with `--settings`, beside your own hooks. Before each tool the CLI uses, the
//! hook reads Claude Code's hook input on stdin (`tool_name`, `tool_input`, `session_id`), asks Hersir over its socket with
//! the session's key (from the session's MCP config `<config>`, where the shim gets it too), and prints Claude Code's hook
//! answer: `ask` with a reason, or nothing at all (no decision: the CLI's own rules and prompts apply).
//!
//! - It never answers `allow` (that would skip the CLI's own prompts) and never `deny`, and it always exits with 0: exit
//!   code 2 is a blocking error to Claude Code, so a failure gives no decision instead.
//! - Hersir decides (its chat's rule for tools from outside Hersir): it marks the session after such a tool, and answers
//!   `ask` for a call of its own tools that act in a marked session. The hook decides nothing by itself but this: when
//!   Hersir doesn't answer within [`ANSWER_WITHIN`] of the hook's start (not running, busy, a refused key), a call of
//!   Hersir's tools that act ([`acts`]) gets `ask` with [`NO_ANSWER`], and anything else no decision. The question is sent
//!   before the wait, so a Hersir that answers late still hears it.
//! - It holds Claude Code up for a few milliseconds when Hersir answers, and never for longer than [`ANSWER_WITHIN`] plus
//!   the moment it takes to start.
//!
//! The question is the hello line on the socket (`{"token": …, "hook": {"tool", "input", "session"}}`), and Hersir's
//! answer one line (`{"decision": "ask", "reason": …}` or `{"decision": null}`), after which Hersir closes: [`hello`],
//! [`question_of`], [`answer_line`], [`parse_answer`].
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// How long after it starts the hook waits for Hersir's answer at most: well within the 2 seconds it may hold Claude
/// Code up, with room for starting and writing its answer.
pub const ANSWER_WITHIN: Duration = Duration::from_millis(1500);

/// How long the hook waits for Claude Code's input on stdin (Claude Code writes it at once and closes stdin).
const INPUT_WITHIN: Duration = Duration::from_millis(1000);

/// What Claude Code's prompt says when Hersir didn't answer in time ([`ANSWER_WITHIN`]) for a call of Hersir's tools that
/// acts.
pub const NO_ANSWER: &str = "Hersir didn't answer in time, so it can't tell whether this session used a tool from outside Hersir: OK this call yourself.";

/// What Claude Code names the tools of Hersir's MCP server in the Chief's CLI by: `mcp__hersir__<tool>` (its MCP config's
/// key, `hersir`, since GA-433).
pub const PREFIX: &str = "mcp__hersir__";

/// GA-433: the server's key in the session's MCP config, as Hersir writes it ([`PREFIX`]'s server).
pub const SERVER: &str = "hersir";

/// GA-433: its key in an MCP config Hersir wrote before GA-433, which [`key_in`] still reads.
pub const SERVER_BEFORE: &str = "gizai";

/// Whether Hersir's tool `name` only reads, by its name, as Hersir's catalog marks them (`readOnlyHint`): the gets, lists
/// and reads, check_board and the memory reads. Every other tool of Hersir's acts.
pub fn reads_only(name: &str) -> bool {
    name.starts_with("get_") || name.starts_with("list_") || name.starts_with("read_") || name == "check_board"
        || matches!(name, "memory_list" | "memory_search" | "memory_read")
}

/// Hersir's tool that `tool_name` names (`mcp__hersir__<tool>`), without the prefix: none for any other name, nor for one
/// that only looks like it (`mcp__hersir___x`, `mcp__hersir__a__x`), as Hersir's chat counts it.
///
/// GA-433: it goes by the name Claude Code gives the tool now, so `mcp__gizai__<tool>` (the name until GA-433) isn't one:
/// in the terminal your own MCP servers load beside Hersir's, and a server of yours called gizai is from outside Hersir.
pub fn hersir_tool(tool_name: &str) -> Option<&str> {
    tool_name.strip_prefix(PREFIX).filter(|t| !t.is_empty() && !t.starts_with('_') && !t.contains("__"))
}

/// Whether `tool_name` is one of Hersir's tools that acts (by its name: [`reads_only`]).
pub fn acts(tool_name: &str) -> bool {
    hersir_tool(tool_name).is_some_and(|t| !reads_only(t))
}

/// GA-435: Claude Code's own tools that list or read an MCP server's resources, the server named in their input's `server`.
pub const RESOURCE_TOOLS: [&str; 3] = ["ListMcpResourcesTool", "ReadMcpResourceTool", "ReadMcpResourceDirTool"];

/// GA-435: whether Claude Code's tool `tool_name` with `input` only lists or reads the resources of Hersir's own server
/// ([`SERVER`], by its exact name as [`hersir_tool`] takes it): Hersir's items, which it reads as its tools that read
/// do. Another server's, or every server's (no `server`), is from outside Hersir.
pub fn reads_hersir_resources(tool_name: &str, input: &Value) -> bool {
    RESOURCE_TOOLS.contains(&tool_name) && input.get("server").and_then(Value::as_str) == Some(SERVER)
}

/// What the hook asks Hersir about: the tool Claude Code is about to use, its input, and the CLI's session.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// As Claude Code names it: `WebFetch`, `Bash`, `mcp__otus__search`, `mcp__hersir__create_task`.
    pub tool: String,
    /// The tool's input, as Claude Code gives it (`tool_input`); Null when it gave none.
    pub input: Value,
    /// Claude Code's session (`session_id`); empty when it gave none.
    pub session: String,
}

impl Question {
    /// The question in Claude Code's hook input (`tool_name`, `tool_input`, `session_id`): none without a tool name.
    pub fn from_hook_input(v: &Value) -> Option<Question> {
        let tool = v.get("tool_name")?.as_str().filter(|t| !t.is_empty())?.to_string();
        Some(Question { tool, input: v.get("tool_input").cloned().unwrap_or(Value::Null),
                        session: v.get("session_id").and_then(Value::as_str).unwrap_or_default().to_string() })
    }
}

/// The hook's hello line on Hersir's socket: the session's key and the question.
pub fn hello(token: &str, q: &Question) -> String {
    format!("{}\n", json!({"token": token, "hook": {"tool": q.tool, "input": q.input, "session": q.session}}))
}

/// The question in a hello line (`hello`), if it is one.
pub fn question_of(hello: &Value) -> Option<Question> {
    let h = hello.get("hook")?;
    let tool = h.get("tool")?.as_str().filter(|t| !t.is_empty())?.to_string();
    Some(Question { tool, input: h.get("input").cloned().unwrap_or(Value::Null),
                    session: h.get("session").and_then(Value::as_str).unwrap_or_default().to_string() })
}

/// Hersir's answer to the hook: no decision, or `ask` with the reason Claude Code's prompt shows. There is no allow and no
/// deny.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// No decision: the CLI's own rules and prompts apply.
    None,
    /// Claude Code asks you, with this reason.
    Ask(String),
}

/// Hersir's answer line to the hook.
pub fn answer_line(d: &Decision) -> String {
    let v = match d {
        Decision::None => json!({"decision": null}),
        Decision::Ask(reason) => json!({"decision": "ask", "reason": reason}),
    };
    format!("{v}\n")
}

/// Hersir's answer in a line it wrote (`answer_line`): None for anything else, as a refusal (`{"error": …}`) is.
pub fn parse_answer(line: &str) -> Option<Decision> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    match v.get("decision")? {
        Value::Null => Some(Decision::None),
        Value::String(s) if s == "ask" => {
            Some(Decision::Ask(v.get("reason").and_then(Value::as_str).filter(|r| !r.trim().is_empty()).unwrap_or(NO_ANSWER).to_string()))
        }
        _ => None,
    }
}

/// What the hook prints for Claude Code: `PreToolUse`'s `permissionDecision` `ask` with its reason, or nothing (no
/// decision). Never `allow`, never `deny`.
pub fn output(d: &Decision) -> String {
    match d {
        Decision::None => String::new(),
        Decision::Ask(reason) => format!("{}\n", json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": reason}})),
    }
}

/// The decision when Hersir didn't answer: `ask` for Hersir's tools that act, none for anything else.
pub fn without_hersir(tool: &str) -> Decision {
    if acts(tool) { Decision::Ask(NO_ANSWER.to_string()) } else { Decision::None }
}

/// The socket and the key in the session's MCP config, as Hersir wrote it for its shim: `mcpServers.hersir.env`'s
/// `HERSIR_SOCKET` and `HERSIR_TOKEN` (or their `GIZAI_` names). GA-433: a config without a `hersir` server, written before
/// GA-433, gives its `mcpServers.gizai.env`'s.
pub fn key_in(config: &Path) -> Option<(OsString, String)> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(config).ok()?).ok()?;
    let servers = v.get("mcpServers")?;
    let env = servers.get(SERVER).or_else(|| servers.get(SERVER_BEFORE))?.get("env")?;
    let var = |name: &str| ["HERSIR_", "GIZAI_"].iter().find_map(|p| env.get(format!("{p}{name}"))?.as_str().filter(|s| !s.is_empty()).map(str::to_string));
    Some((OsString::from(var("SOCKET")?), var("TOKEN")?))
}

/// Claude Code's input on stdin, as JSON, when it came within `limit` (read on a thread of its own: a read of stdin can't
/// be cancelled, and the thread ends with the program).
pub(crate) fn read_input(limit: Duration) -> Option<Value> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = std::io::stdin().lock().take(16 * 1024 * 1024).read_to_end(&mut text);
        let _ = tx.send(text);
    });
    serde_json::from_slice(&rx.recv_timeout(limit).ok()?).ok()
}

/// Sends `line` (a hello) to Hersir's socket and reads its one answer line, all before `until`: None when Hersir wasn't
/// reached or didn't answer in time.
pub(crate) fn exchange(socket: &OsStr, line: &str, until: Instant) -> Option<String> {
    let left = until.checked_duration_since(Instant::now())?;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    rt.block_on(async {
        tokio::time::timeout(left, async {
            let stream = crate::desktop::connect(socket).await.ok()?;
            let (r, mut w) = tokio::io::split(stream);
            w.write_all(line.as_bytes()).await.ok()?;
            w.flush().await.ok()?;
            let mut answer = String::new();
            BufReader::new(r).read_line(&mut answer).await.ok()?;
            Some(answer)
        }).await.ok().flatten()
    })
}

/// `hersir-mcp --hook <config>`: see the top of this file. Always exits with 0.
pub fn run(args: &[OsString]) -> ExitCode {
    let started = Instant::now();
    let decision = decide(args, started);
    let text = output(&decision);
    if !text.is_empty() {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());
    }
    ExitCode::SUCCESS
}

/// The hook's decision for this call: Hersir's answer, else [`without_hersir`]'s; none when Claude Code's input can't be
/// read.
fn decide(args: &[OsString], started: Instant) -> Decision {
    let Some(q) = read_input(INPUT_WITHIN).as_ref().and_then(Question::from_hook_input) else { return Decision::None };
    let asked = config_arg(args).and_then(|c| key_in(Path::new(&c))).and_then(|(socket, token)| {
        exchange(&socket, &hello(&token, &q), started + ANSWER_WITHIN)
    });
    match asked.as_deref().and_then(parse_answer) {
        // Hersir never answers allow or deny, and the hook passes nothing else on.
        Some(d) => d,
        None => {
            eprintln!("hersir-mcp: Hersir didn't answer the hook in time");
            without_hersir(&q.tool)
        }
    }
}

/// The value after `--hook` or `--status-line`: the session's MCP config.
pub(crate) fn config_arg(args: &[OsString]) -> Option<OsString> {
    let at = args.iter().position(|a| a == "--hook" || a == "--status-line")?;
    args.get(at + 1).filter(|a| !a.is_empty()).cloned()
}
