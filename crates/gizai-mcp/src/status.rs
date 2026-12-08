//! GA-408: `hersir-mcp --status-line <config>`, Claude Code's status line for the Chief's CLI that Hersir starts in a
//! terminal (`statusLine` in the same `--settings` as the hook, `crate::hook`). Each time Claude Code draws its status
//! line, it runs this with the session's status on stdin (`session_id`, `model`, `cost.total_cost_usd`, `context_window`,
//! …). It does two things at once:
//! - tells Hersir the session's cost so far ([`report`], over the socket with the session's key from `<config>`), so the
//!   Chief's terminal counts on the Usage page and in the Chief's spend (Hersir reads the tokens from the session's own
//!   transcript, which it finds by the session's id);
//! - prints your own status line, when your Claude Code settings have one ([`own_command`]: the project's
//!   `.claude/settings.local.json` and `.claude/settings.json`, then `settings.json` in `$CLAUDE_CONFIG_DIR`, else
//!   `~/.claude`), by running its command with the same input; else a short line of its own ([`short_line`]): the model,
//!   the context used and the cost.
//!
//! Hersir's flag settings (`--settings`) take the place of your own `statusLine`, which is why this runs it. A Hersir that
//! doesn't answer changes nothing on screen. It always exits with 0.
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long the report to Hersir may take.
const REPORT_WITHIN: Duration = Duration::from_millis(1000);

/// How long your own status line's command may take before the short line shows instead.
const OWN_WITHIN: Duration = Duration::from_secs(5);

/// The usage report's hello line on Hersir's socket: the session's key, its id and its cost so far (in USD, as Claude
/// Code's status line gives it: `cost.total_cost_usd`, for this run of the CLI).
pub fn report(token: &str, input: &Value) -> String {
    let session = input.get("session_id").and_then(Value::as_str).unwrap_or_default();
    let cost = input.pointer("/cost/total_cost_usd").and_then(Value::as_f64);
    format!("{}\n", json!({"token": token, "usage": {"session": session, "cost_usd": cost}}))
}

/// A usage report in a hello line (`report`): the session and its cost so far, if it is one.
#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub session: String,
    /// USD, for this run of the CLI; None when Claude Code gave none.
    pub cost_usd: Option<f64>,
}

/// The usage report in a hello line, if it is one.
pub fn usage_of(hello: &Value) -> Option<Usage> {
    let u = hello.get("usage")?;
    Some(Usage { session: u.get("session").and_then(Value::as_str).unwrap_or_default().to_string(),
                 cost_usd: u.get("cost_usd").and_then(Value::as_f64).filter(|c| c.is_finite() && *c >= 0.0) })
}

/// Hersir's answer to a usage report.
pub fn noted_line() -> String {
    format!("{}\n", json!({"noted": true}))
}

/// The short status line: the model, the context used and the cost, like `Opus 4.5 · 23% context · $0.42`; what the input
/// lacks is left out.
pub fn short_line(input: &Value) -> String {
    let mut parts: Vec<String> = vec![];
    if let Some(m) = input.pointer("/model/display_name").or_else(|| input.pointer("/model/id")).and_then(Value::as_str).filter(|m| !m.is_empty()) {
        parts.push(m.to_string());
    }
    let used = input.pointer("/context_window/used_percentage").and_then(Value::as_f64).or_else(|| {
        let tokens = input.pointer("/context_window/total_input_tokens")?.as_f64()?;
        let size = input.pointer("/context_window/context_window_size")?.as_f64().filter(|s| *s > 0.0)?;
        Some(tokens * 100.0 / size)
    });
    if let Some(p) = used.filter(|p| p.is_finite()) {
        parts.push(format!("{}% context", p.round().clamp(0.0, 999.0)));
    }
    if let Some(c) = input.pointer("/cost/total_cost_usd").and_then(Value::as_f64).filter(|c| c.is_finite()) {
        parts.push(format!("${c:.2}"));
    }
    parts.join(" · ")
}

/// Whether a status line command is this one (Hersir's own): it is never run from here again.
fn is_ours(command: &str) -> bool {
    command.contains("--status-line") && (command.contains("hersir-mcp") || command.contains("gizai-mcp"))
}

/// The `statusLine` command of your own Claude Code settings, the first that has one: the project's
/// `.claude/settings.local.json`, then its `.claude/settings.json` (in `project`, the folder Claude Code runs in), then
/// `settings.json` in your account folder `account` (`$CLAUDE_CONFIG_DIR`, else `~/.claude`). Hersir's own is skipped.
pub fn own_command(project: Option<&Path>, account: Option<&Path>) -> Option<String> {
    let mut files: Vec<PathBuf> = vec![];
    if let Some(p) = project {
        files.push(p.join(".claude").join("settings.local.json"));
        files.push(p.join(".claude").join("settings.json"));
    }
    if let Some(a) = account {
        files.push(a.join("settings.json"));
    }
    files.iter().find_map(|f| {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?;
        let line = v.get("statusLine")?;
        if line.get("type").and_then(Value::as_str).is_some_and(|t| t != "command") {
            return None;
        }
        line.get("command")?.as_str().map(str::trim).filter(|c| !c.is_empty() && !is_ours(c)).map(str::to_string)
    })
}

/// Your Claude Code account folder: `$CLAUDE_CONFIG_DIR`, else `~/.claude`.
fn account_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join(".claude"))
}

/// Runs your status line's `command` with the shell (`sh -c`; `cmd /C` on Windows) in `cwd`, `input` on its stdin, as
/// Claude Code would: its output, when it ends within `OWN_WITHIN` (else it is ended).
fn run_own(command: &str, input: &[u8], cwd: Option<&Path>) -> Option<String> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(command);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    if let Some(d) = cwd.filter(|d| d.is_dir()) {
        cmd.current_dir(d);
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        let _ = tx.send(out);
    });
    match rx.recv_timeout(OWN_WITHIN) {
        Ok(out) => {
            let _ = child.wait();
            Some(String::from_utf8_lossy(&out).into_owned())
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

/// `hersir-mcp --status-line <config>`: see the top of this file. Always exits with 0.
pub fn run(args: &[OsString]) -> ExitCode {
    let started = Instant::now();
    let Some(input) = crate::hook::read_input(Duration::from_millis(1000)) else { return ExitCode::SUCCESS };
    // The report goes while your own status line runs.
    let key = crate::hook::config_arg(args).and_then(|c| crate::hook::key_in(Path::new(&c)));
    let reporting = key.map(|(socket, token)| {
        let line = report(&token, &input);
        std::thread::spawn(move || crate::hook::exchange(&socket, &line, started + REPORT_WITHIN))
    });
    let project = input.pointer("/workspace/project_dir").or_else(|| input.get("cwd")).and_then(Value::as_str).map(PathBuf::from);
    let shown = own_command(project.as_deref(), account_dir().as_deref())
        .and_then(|c| run_own(&c, input.to_string().as_bytes(), project.as_deref()))
        .unwrap_or_else(|| format!("{}\n", short_line(&input)));
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(shown.as_bytes()).and_then(|_| out.flush());
    if let Some(r) = reporting {
        let _ = r.join();
    }
    ExitCode::SUCCESS
}
