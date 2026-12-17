//! HT-100: Codex's own part (`kinds::Row`). A card's run is `codex exec --json`, read as plain JSON lines (`cli::Codex`), with
//! the three things Hersir sets for it (A6, HT-21), until Codex's card runs move to the app server (their own card).
//!
//! HT-102: the chat, the board checks, the heartbeat and the Chief's look at an agent's question run on Codex's own app server
//! (`codex app-server`, JSON-RPC on stdio), read and written through its wire (`wires::codex`; docs/research/every-coding-cli.md,
//! 4.2 and 7.3). On it Codex asks before what its sandbox or its rules don't allow (`approvalPolicy: "on-request"`), and the
//! question comes to the chat (Allow, Always allow, Deny); it writes its text as it goes, takes a message during an answer
//! (`turn/steer`), says how full its context is and reports your plan's limits. It reports no cost in money.
//!
//! What is Codex's own besides:
//! - You sign in with `codex login` in a terminal; `codex login status` exits 0 when you are signed in, and else prints "Not
//!   logged in" and exits 1 (`Row::login_check`).
//! - Its models and their effort levels come from the app server's `model/list`, which answers without a login (`probe`).
//!   Each model has its own levels (low to max, and for most ultra); `minimal`, which an agent may have saved before, isn't one
//!   of them any more and runs as `low` (`effort`).
//! - Its version is in the app server's answer to `initialize` (`userAgent`). A Codex whose app server doesn't answer
//!   `model/list` speaks only the app server's first protocol, or has no app server: it can't run the chat until it is updated
//!   (`Probe::v2`, `OLD_LINE`).
//! - A7: Codex's own memories aren't Hersir's to switch off for one run: Codex 0.175.0 has no checked setting for that.
//!
//! Checked on Codex 0.175.0 in a scratch home, without a login and without a turn: the app server's own schema (`codex
//! app-server generate-json-schema`, the shapes the wire reads are in tests/fixtures/codex-app-server-0.175.0/), its answers to
//! `initialize`, `model/list`, `account/read` and `account/rateLimits/read`, and a `thread/start` with Hersir's MCP server in
//! its `config` (with `default_tools_approval_mode`), which it took (all in that folder's probe.jsonl, paths cut out). No prompt
//! was sent to the real CLI.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{ChatRun, Models, Row};
use crate::models::ModelOption;
use crate::os::{self, End};
use crate::process::Exec;
use crate::typed::Typed;
use crate::wire::{Abilities, Turn, Wire};
use crate::wires::codex::{CodexWire, ID_INITIALIZE, ID_MODELS};

pub const ROW: Row = Row {
    kind: Kind::Codex,
    key: "codex",
    can: Abilities {
        chat: true, asks: true, always_allow: true, text_as_written: true, says: true, context: true, limits: true, cost: false,
        models: true,
    },
    task,
    chat: Some(chat),
    keeps: KEEPS,
    login_hint: Some(LOGIN),
    login_check: Some(&["login", "status"]),
    models: Models::List,
    hersir_tool,
    version: Some(app_server_of),
};

/// What to type in a terminal to sign in to Codex.
pub const LOGIN: &str = "codex login";

/// The variables with a secret's name that Codex reads to sign in, as its own code has them (Codex 0.163.0).
pub const KEEPS: &[&str] = &["OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN"];

/// The arguments that start Codex's app server.
pub const APP_SERVER: &str = "app-server";

/// A card's run: `codex_args`, the prompt on stdin.
pub fn task(cli: &CliSpec, run: &TaskRun) -> Exec {
    Exec { bin: cli.bin.clone(), args: codex_args(run), env: cli.env.clone(), stdin: run.prompt.clone(), kind: Some(cli.kind), ..Exec::default() }
}

/// Hersir's tool in a name Codex's output gives it: `mcp__hersir__<tool>` on the app server (`wires::codex`), `hersir.<tool>` in
/// a card's run (`codex exec`, `cli::Codex`).
pub fn hersir_tool(name: &str) -> Option<&str> {
    crate::mcp_run::hersir_tool(name).or_else(|| {
        name.strip_prefix(crate::mcp_run::HERSIR).and_then(|t| t.strip_prefix('.')).filter(|t| !t.is_empty() && !t.contains('.'))
    })
}

/// HT-102: the effort a Codex turn or run gets for the effort `saved`: `minimal`, which Codex's models no longer take, as `low`;
/// any other as it is.
pub fn effort(saved: &str) -> &str {
    if saved.trim().eq_ignore_ascii_case("minimal") { "low" } else { saved.trim() }
}

/// HT-102: the note in the run log of a run whose agent has `minimal` saved as its effort (`effort`).
pub const MINIMAL_NOTE: &str = "Codex's models no longer take the effort minimal: this run uses low. Pick another effort for the \
agent to change it.";

/// HT-102: Codex's app server, as the chat, a board check and Settings start it: the program with `app-server`, nothing on stdin
/// but the wire's lines.
pub fn app_server(cli: &CliSpec, typed: Option<Typed>) -> Exec {
    Exec { bin: cli.bin.clone(), args: vec![APP_SERVER.into()], env: cli.env.clone(), kind: Some(cli.kind), typed, ..Exec::default() }
}

/// `app_server` for `Row::version`.
fn app_server_of(cli: &CliSpec) -> Exec {
    app_server(cli, None)
}

/// HT-102: a turn of the chat (`kinds::ChatStart`): Codex's app server, and the turn on its wire. Hersir's MCP server goes in with
/// `thread/start` or `thread/resume` (`config.mcp_servers`), with the turn's token in its environment: no file is written
/// (`ChatRun::mcp_file` stays unused), and nothing in Codex's own settings. Codex has no budget cap in money
/// (`ChatRun::max_budget_usd`) and names its threads itself (`ChatRun::new_session`).
pub fn chat(spec: &CliSpec, typed: Option<Typed>, turn: &Turn, _run: &ChatRun) -> Result<(Exec, Box<dyn Wire>), String> {
    Ok((app_server(spec, typed), Box::new(CodexWire::new(turn.clone()))))
}

/// HT-102: what Codex's app server says of itself before any turn (`probe`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    /// Its version, from its answer to `initialize` (`wires::codex::user_agent_version`); None when it gave none or has no app
    /// server.
    pub version: Option<String>,
    /// It speaks the app server's version 2 protocol, which the chat needs (it answered `model/list`). False: it has no app
    /// server, or only the first protocol: it must be updated (`OLD_LINE`).
    pub v2: bool,
    /// Its models with their own effort levels, as `model/list` lists them (hidden ones left out), the default first.
    pub models: Vec<ModelOption>,
}

/// HT-102: the line of a Codex that can't run the chat because it is too old (`Probe::v2`), for its row in Settings → Coding CLIs
/// and its tooltip in the chat's pills.
pub fn old_line(version: Option<&str>) -> String {
    match version {
        Some(v) => format!("Codex {v} is too old for the chat: update Codex"),
        None => "this Codex is too old for the chat: update Codex".into(),
    }
}

/// How long Settings and the model pill wait for the app server (`probe`).
pub const PROBE_LIMIT: Duration = Duration::from_secs(15);

/// How many pages of `model/list` are read at most.
const MODEL_PAGES: i64 = 10;

/// JSON-RPC's error code for a method the other side doesn't have.
const METHOD_NOT_FOUND: i64 = -32601;

/// HT-102: asks Codex's app server `exec` (`app_server`, with a run's environment), started in `cwd`, for its version and its
/// models: `initialize`, `initialized`, then `model/list` page by page. No thread is started and nothing is sent to a model, so
/// it costs nothing and needs no login. Once it answered, or after `limit`, it ends with everything it started, before its stdin
/// closes. Ok with `Probe::v2` false: it has no app server (it said so as it ended) or doesn't know `model/list`. Err: it didn't
/// start, ended without a word Hersir knows, answered with another error, or didn't answer in time. Blocks: call it off the
/// async threads.
pub fn probe(exec: &Exec, cwd: &Path, limit: Duration) -> Result<Probe, String> {
    let wrapped = exec.typed.as_ref().map(|t| t.wrap(exec.clone()));
    let exec = wrapped.as_ref().unwrap_or(exec);
    let mut cmd = os::command(&exec.bin);
    for name in crate::run_env::left_out_now(exec.kind, &exec.env) {
        cmd.env_remove(name);
    }
    cmd.args(&exec.args).envs(exec.env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).current_dir(cwd)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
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
    // what it says as it ends: an old Codex without an app server says so there
    let said = child.stderr.take().map(|mut err| std::thread::spawn(move || {
        let mut bytes = vec![];
        let _ = err.by_ref().take(64 * 1024).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    }));
    let got = match stdin.as_mut() {
        Some(s) => conversation(s, &rx, limit),
        None => Err(Talk::Failed("it has no stdin".into())),
    };
    let why = "Hersir asked Codex's app server for its version and models";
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
    let said = said.and_then(|h| h.join().ok()).unwrap_or_default();
    match got {
        Ok(p) => Ok(p),
        Err(Talk::Ended) if no_app_server(&said) => Ok(Probe { version: None, v2: false, models: vec![] }),
        Err(Talk::Ended) => Err(match said.lines().map(str::trim).rfind(|l| !l.is_empty()) {
            Some(l) => format!("it ended before it answered: {}", crate::stream::cut(l, 300)),
            None => "it ended before it answered".into(),
        }),
        Err(Talk::Failed(e)) => Err(e),
    }
}

/// How the conversation of `probe` went wrong.
enum Talk {
    /// The app server's output ended first.
    Ended,
    Failed(String),
}

/// Whether what Codex wrote as it ended says it has no `app-server` command (a Codex from before the app server).
fn no_app_server(said: &str) -> bool {
    let s = said.to_ascii_lowercase();
    s.contains(APP_SERVER) && ["unrecognized subcommand", "unexpected argument", "unknown command", "invalid value", "found argument"]
        .iter().any(|w| s.contains(w))
}

/// The lines of `probe`'s conversation, written on `stdin`, with the app server's lines coming in on `rx`.
fn conversation(stdin: &mut impl Write, rx: &mpsc::Receiver<String>, limit: Duration) -> Result<Probe, Talk> {
    let deadline = Instant::now() + limit;
    let mut write = |line: String| stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush())
        .map_err(|e| Talk::Failed(format!("it didn't take Hersir's request: {e}")));
    write(CodexWire::initialize())?;
    let mut probe = Probe::default();
    let mut page = ID_MODELS;
    loop {
        let line = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => return Err(Talk::Failed(format!("it didn't answer within {} seconds", limit.as_secs()))),
            Err(RecvTimeoutError::Disconnected) => return Err(Talk::Ended),
        };
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        // a notification, or a request of its own: passed over
        if v.get("method").is_some() {
            continue;
        }
        let Some(id) = v.get("id").and_then(Value::as_i64) else { continue };
        let error = v.get("error").filter(|e| !e.is_null());
        let result = v.get("result").cloned().unwrap_or(Value::Null);
        if id == ID_INITIALIZE {
            if let Some(e) = error {
                return Err(Talk::Failed(format!("it answered initialize with an error: {}", message(e))));
            }
            probe.version = crate::wires::codex::user_agent_version(&result);
            write(format!("{}\n", json!({"method": "initialized"})))?;
            write(format!("{}\n", json!({"id": page, "method": "model/list", "params": {}})))?;
            continue;
        }
        if id != page {
            continue;
        }
        if let Some(e) = error {
            if unknown_method(e) {
                probe.v2 = false;
                return Ok(probe);
            }
            return Err(Talk::Failed(format!("it answered model/list with an error: {}", message(e))));
        }
        probe.v2 = true;
        probe.models.extend(models_of(&result));
        match result.get("nextCursor").and_then(Value::as_str).filter(|c| !c.is_empty()) {
            Some(cursor) if page < ID_MODELS + MODEL_PAGES - 1 => {
                page += 1;
                write(format!("{}\n", json!({"id": page, "method": "model/list", "params": {"cursor": cursor}})))?;
            }
            _ => return Ok(probe),
        }
    }
}

/// A JSON-RPC error's message.
fn message(e: &Value) -> String {
    e.get("message").and_then(Value::as_str).map(str::trim).filter(|m| !m.is_empty()).map(str::to_string)
        .unwrap_or_else(|| format!("error {}", e.get("code").and_then(Value::as_i64).unwrap_or(0)))
}

/// Whether an error says the app server doesn't have the method asked for: JSON-RPC's code for it, or the words the first
/// protocol's app server answers an unknown method with.
fn unknown_method(e: &Value) -> bool {
    let m = message(e).to_ascii_lowercase();
    e.get("code").and_then(Value::as_i64) == Some(METHOD_NOT_FOUND)
        || ["unknown variant", "method not found", "unknown method", "not supported", "unsupported method"].iter().any(|w| m.contains(w))
}

/// The models of one page of `model/list` (`data`), hidden ones left out, Codex's default first: each by the name `thread/start`
/// takes (`model`), with its own effort levels (`supportedReasoningEfforts`).
pub fn models_of(result: &Value) -> Vec<ModelOption> {
    let s = |m: &Value, k: &str| m.get(k).and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string);
    let mut data: Vec<&Value> = result.get("data").and_then(Value::as_array).into_iter().flatten()
        .filter(|m| m.get("hidden").and_then(Value::as_bool) != Some(true)).collect();
    data.sort_by_key(|m| m.get("isDefault").and_then(Value::as_bool) != Some(true));
    data.into_iter()
        .filter_map(|m| {
            let value = s(m, "model").or_else(|| s(m, "id"))?;
            let levels: Vec<String> = m.get("supportedReasoningEfforts").and_then(Value::as_array).into_iter().flatten()
                .filter_map(|e| e.get("reasoningEffort").and_then(Value::as_str).or_else(|| e.as_str()))
                .map(str::to_string).collect();
            Some(ModelOption {
                resolved_model: s(m, "id").filter(|id| *id != value),
                display_name: s(m, "displayName").unwrap_or_else(|| value.clone()),
                description: s(m, "description").unwrap_or_default(),
                supports_effort: !levels.is_empty(),
                effort_levels: levels,
                value,
            })
        })
        .collect()
}

/// A TOML string for `codex -c key=value`.
fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `codex exec --json … -` (a new session) or `codex exec resume --json … <session> -`; the prompt comes on stdin.
/// HT-21: the three things Hersir still sets for a Codex run, as a Codex run can't ask anyone: approval_policy "never",
/// web search as the agent's Web switch was saved, and the sandbox. The sandbox is set with `-c`, which both forms take:
/// always "workspace-write", which may write the worktree and what a commit writes in the repository's git folder
/// (`TaskRun::writable_dirs`; not its config or hooks, GA-263) and use the network (for fetches and pushes). An agent's
/// read-only or danger-full-access saved before HT-21 is no longer read.
fn codex_args(run: &TaskRun) -> Vec<String> {
    let mut a: Vec<String> = vec!["exec".into()];
    if run.resume {
        a.push("resume".into());
    }
    a.push("--json".into());
    if let Some(m) = &run.model {
        a.extend(["-m".into(), m.clone()]);
    }
    if let Some(e) = &run.effort {
        a.extend(["-c".into(), format!("model_reasoning_effort={}", toml_str(e))]);
    }
    a.extend(["-c".into(), r#"approval_policy="never""#.into()]);
    // Web search only when the agent has it on: Codex 0.154 takes "live", "indexed", "cached" or "disabled".
    a.extend(["-c".into(), if run.web.search { r#"web_search="live""# } else { r#"web_search="disabled""# }.into()]);
    a.extend(["-c".into(), r#"sandbox_mode="workspace-write""#.into()]);
    a.extend(["-c".into(), "sandbox_workspace_write.network_access=true".into()]);
    // What a commit writes in the repository's git folder (`objects`, `refs`, `logs`, the worktree's own `worktrees/<name>`),
    // the agent's read and change folders and the run's temp folder. Never the git folder itself: an agent could put a hook
    // or a program setting in its config or hooks, which your own git in your checkout would run, outside any sandbox. Codex
    // 0.163.0 keeps `worktrees/<name>` read-only under a writable git folder (it protects the folder the worktree's .git
    // points at), but not when it is a writable root itself.
    let roots: Vec<String> = run.writable_dirs.iter().chain(run.folders.iter().filter(|f| f.change).map(|f| &f.path))
        .chain(&run.temp_dir).map(|d| toml_str(d)).collect();
    if !roots.is_empty() {
        a.extend(["-c".into(), format!("sandbox_workspace_write.writable_roots=[{}]", roots.join(","))]);
    }
    // The git settings of the agent's own push, also in the policy's `set`: a policy that leaves out names with KEY in
    // them (ignore_default_excludes = false) would keep GIT_CONFIG_COUNT without GIT_CONFIG_KEY_0, and then every git
    // command fails.
    for (name, value) in crate::connection::git_env(&run.git_config) {
        a.extend(["-c".into(), format!("shell_environment_policy.set.{name}={}", toml_str(&value))]);
    }
    if run.resume {
        a.push(run.session_id.clone());
    }
    a.push("-".into());
    a
}
