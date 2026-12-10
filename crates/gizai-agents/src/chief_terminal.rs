//! GA-407: the Chief's CLI in a Hersir terminal (`hersir chief`, contract C2): Claude Code or Codex, interactive, with the
//! CLI's own screen and its full tools. The app starts it in a terminal (src-tauri/src/chief_terminal.rs); this is its
//! command line, built as a chat turn's is (`claude::ClaudeArgs`, `cli::codex_args`), but interactive: no `-p`, no stream
//! output, no prompt.
//!
//! Full tools, no bypass (Jefsev, 7 Dec 2026): your own settings of the CLI, its MCP servers, skills, slash commands and
//! hooks apply, with the CLI's own permission prompts. So the command has none of `--strict-mcp-config`,
//! `--allowedTools`, `--setting-sources`, `--restricted`, `--tools`, `--disable-slash-commands` and
//! `--permission-mode` (Claude Code), nor Codex's approval and sandbox settings; and never a flag that skips the prompts
//! (`BYPASS`). Only the folders it may read are kept read only, on Claude Code (`--disallowedTools` with
//! `cli::claude_read_only`'s rules).
//!
//! GA-428: those folders (`ChiefCli::folders`) are the Chief's copies of the code as one folder, `<data dir>/code`, not
//! one per copy, and its own folders beside it. Claude Code asks about each added folder it doesn't trust yet, so all
//! the copies, today's and later ones, make one prompt. Hersir never answers that prompt and never marks a folder as
//! trusted. The window's chat, whose turns show no prompts, keeps one `--add-dir` per copy.
//!
//! GA-408: Claude Code gets one `--settings` of Hersir's (`claude_settings`), which adds only its `PreToolUse` hook
//! (`hersir-mcp --hook`), its status line (`hersir-mcp --status-line`) and `disableAgentView` (GA-439), beside your own
//! settings and hooks: no permission, no allow rule, no other setting. Codex gets no hook: its `PreToolUse` hook can't ask
//! (only deny), and its web search runs at OpenAI, where no hook sees it.
//!
//! GA-439: `disableAgentView` keeps the session in Hersir's terminal. Without it, `←` on an empty prompt (Claude Code's own
//! overview of sessions, agent view) and `/bg` move the session to Claude Code's background service, which goes on with a
//! copy of it outside the terminal. The copy has no Hersir tools, as the session's key works only for the terminal's own
//! processes (GA-266), and a new session id, while the chat keeps the old one: the next `hersir chief` would go on from
//! before the move, without what was said in the copy.
use std::ffi::OsString;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use crate::cli::{Kind, RunFolder, claude_read_only};

/// The name Hersir's MCP server has in the Chief's CLI, as in a chat turn's MCP config (`mcp_run::HERSIR`): its tools are
/// `mcp__hersir__…` (GA-433; `gizai` before).
pub const SERVER: &str = crate::mcp_run::HERSIR;

/// The variables Hersir's MCP shim reads (`hersir-mcp`): the socket and the key. Codex passes them on to the shim from its
/// own environment (`mcp_servers.hersir.env_vars`), so the key is never in its command line.
pub const SHIM_VARS: [&str; 2] = ["HERSIR_SOCKET", "HERSIR_TOKEN"];

/// The flags and settings that would let the CLI skip its own permission prompts: never in the Chief's command line.
pub const BYPASS: [&str; 6] = ["--dangerously-skip-permissions", "bypassPermissions", "--dangerously-bypass-approvals-and-sandbox", "--yolo",
                               "danger-full-access", "--allow-dangerously-skip-permissions"];

/// Which session the CLI starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
    /// A new one: Claude Code's with this id (`--session-id`, so Hersir knows it); Codex picks its own id (None), which
    /// Hersir reads from its session log afterwards (`codex_session_since`).
    New(Option<String>),
    /// Continue this one: `claude --resume <id>`, `codex resume <id>`.
    Resume(String),
}

/// The Chief's CLI as its terminal starts it.
#[derive(Debug, Clone)]
pub struct ChiefCli {
    /// Claude Code or Codex (`can_run`).
    pub kind: Kind,
    pub session: Session,
    /// The Chief's model and effort, when the CLI is of the kind its own Runs on is (a Claude model means nothing to Codex).
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The Chief's instructions and memory, as its chat's system prompt, with the terminal's own lines.
    pub system_prompt: String,
    /// Claude Code: the MCP config file with Hersir's server (`SERVER`), user-only. Your own MCP servers load beside it.
    pub mcp_config: Option<PathBuf>,
    /// GA-408, Claude Code: Hersir's `--settings` (`claude_settings`): its hook, its status line and `disableAgentView`,
    /// which keeps the session in this terminal (GA-439).
    pub settings: Option<String>,
    /// Codex: Hersir's MCP shim, which gets the socket and the key from Codex's environment (`SHIM_VARS`).
    pub shim: Option<PathBuf>,
    /// The folders it may read (`folders`): first the folder that holds the Chief's copies of the code, `<data dir>/code`
    /// (read only; only when there is a copy), then its own folders (agent form → Folders), each as it is set there, none
    /// of them that folder or inside it (GA-428). Claude Code gets each with `--add-dir`, and a deny rule
    /// `Edit(//<folder>/**)` for each read one (`claude_read_only`); Codex none, as it reads outside its writable roots
    /// anyway.
    pub folders: Vec<RunFolder>,
}

/// Whether the Chief can run in a terminal on a CLI of this kind: Claude Code or Codex.
pub fn can_run(kind: Kind) -> bool {
    matches!(kind, Kind::ClaudeCode | Kind::Codex)
}

/// GA-428: the folders the Chief's CLI in a terminal gets (`ChiefCli::folders`). First `code`, the folder that holds the
/// Chief's copies of the code (`<data dir>/code`), read only, when there is a copy (`copies`): one folder for all of them,
/// so Claude Code asks about it once, not once per copy. Then `own`, the Chief's own folders (agent form → Folders), each
/// as it is set there, but none that is `code` or lies inside it, as it is written or as it is on disk (`code_on_disk`;
/// the own folders come as they are on disk), so the copies stay read only. Compared as paths, folder by folder
/// (`Path::starts_with`): `<data dir>/codex` isn't inside it. A folder already in the list isn't added again.
pub fn folders(code: &Path, code_on_disk: Option<&Path>, copies: bool, own: Vec<RunFolder>) -> Vec<RunFolder> {
    let in_code = |p: &Path| p.starts_with(code) || code_on_disk.is_some_and(|c| p.starts_with(c));
    let mut list: Vec<RunFolder> = vec![];
    if copies {
        list.push(RunFolder { path: code.display().to_string(), change: false });
    }
    for f in own {
        let p = Path::new(&f.path);
        if !in_code(p) && !list.iter().any(|d| Path::new(&d.path) == p) {
            list.push(f);
        }
    }
    list
}

impl ChiefCli {
    /// The arguments after the program.
    pub fn args(&self) -> Vec<String> {
        match self.kind {
            Kind::ClaudeCode => self.claude_args(),
            Kind::Codex => self.codex_args(),
            Kind::Gemini | Kind::Other => vec![],
        }
    }

    /// `claude [--session-id <id> | --resume <id>] [--mcp-config <file>] [--settings <Hersir's settings>]
    /// [--model …] [--effort …] --append-system-prompt … [--add-dir <folders…>]
    /// [--disallowedTools=Edit(//<folder>/**),…]`.
    fn claude_args(&self) -> Vec<String> {
        let mut a: Vec<String> = vec![];
        match &self.session {
            Session::Resume(id) => a.extend(["--resume".into(), id.clone()]),
            Session::New(Some(id)) => a.extend(["--session-id".into(), id.clone()]),
            Session::New(None) => {}
        }
        if let Some(p) = &self.mcp_config {
            a.extend(["--mcp-config".into(), p.display().to_string()]);
        }
        if let Some(s) = &self.settings {
            a.extend(["--settings".into(), s.clone()]);
        }
        if let Some(m) = &self.model {
            a.extend(["--model".into(), m.clone()]);
        }
        if let Some(e) = &self.effort {
            a.extend(["--effort".into(), e.clone()]);
        }
        if !self.system_prompt.is_empty() {
            a.extend(["--append-system-prompt".into(), self.system_prompt.clone()]);
        }
        // Variadic options last, each followed only by its own values (as `ClaudeArgs::argv`).
        if !self.folders.is_empty() {
            a.push("--add-dir".into());
            a.extend(self.folders.iter().map(|f| f.path.clone()));
        }
        a.extend(crate::claude::tools_flag("--disallowedTools", &claude_read_only(&self.folders)));
        a
    }

    /// `codex [resume <id>] [-m …] [-c model_reasoning_effort=…] -c mcp_servers.hersir.command=<shim>
    /// -c mcp_servers.hersir.env_vars=["HERSIR_SOCKET","HERSIR_TOKEN"] -c developer_instructions=<the system prompt>`.
    fn codex_args(&self) -> Vec<String> {
        let mut a: Vec<String> = vec![];
        if let Session::Resume(id) = &self.session {
            a.extend(["resume".into(), id.clone()]);
        }
        if let Some(m) = &self.model {
            a.extend(["-m".into(), m.clone()]);
        }
        if let Some(e) = &self.effort {
            a.extend(["-c".into(), format!("model_reasoning_effort={}", toml_string(e))]);
        }
        if let Some(shim) = &self.shim {
            a.extend(["-c".into(), format!("mcp_servers.{SERVER}.command={}", toml_string(&shim.display().to_string()))]);
            a.extend(["-c".into(), format!("mcp_servers.{SERVER}.env_vars=[{}]", SHIM_VARS.map(toml_string).join(","))]);
        }
        if !self.system_prompt.is_empty() {
            a.extend(["-c".into(), format!("developer_instructions={}", toml_string(&self.system_prompt))]);
        }
        a
    }
}

/// GA-408: the PreToolUse hook's mode of Hersir's shim.
pub const HOOK_FLAG: &str = "--hook";
/// GA-408: the status line's mode of Hersir's shim.
pub const STATUS_LINE_FLAG: &str = "--status-line";
/// GA-408: how long Claude Code lets the hook run at most (seconds), should it ever hang: the hook itself answers within 2.
pub const HOOK_TIMEOUT_S: u64 = 5;

/// GA-408: Hersir's settings for the Chief's Claude Code in a terminal (`--settings`, as JSON): a `PreToolUse` hook for every
/// tool, `<shim> --hook <config>`, and the status line, `<shim> --status-line <config>`, each told the session's MCP config
/// `config` (where it finds the socket and the key, as the shim does). GA-439: and `disableAgentView`, Claude Code's own
/// setting that turns off its overview of sessions (agent view), `/bg` and its background service for this session, so it
/// can't move out of Hersir's terminal, away from Hersir's tools and its chat. Nothing else: no permission and no allow
/// rule, so your own settings and hooks apply as they are, beside these. Each command is run by Claude Code's shell, so
/// both paths are quoted for it (`shell_quote`). On Windows, where that shell is Git Bash or else PowerShell, the hook
/// names the program and its arguments apart (`command` and `args`, which Claude Code runs without a shell), and both use
/// the paths with forward slashes, which either shell takes.
pub fn claude_settings(shim: &Path, config: &Path) -> String {
    settings_json(shim, config).to_string()
}

#[cfg(not(windows))]
fn settings_json(shim: &Path, config: &Path) -> serde_json::Value {
    let run = |flag: &str| format!("{} {flag} {}", shell_quote(&shim.display().to_string()), shell_quote(&config.display().to_string()));
    serde_json::json!({
        "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": run(HOOK_FLAG), "timeout": HOOK_TIMEOUT_S}]}]},
        "statusLine": {"type": "command", "command": run(STATUS_LINE_FLAG)},
        "disableAgentView": true,
    })
}

#[cfg(windows)]
fn settings_json(shim: &Path, config: &Path) -> serde_json::Value {
    let (shim, config) = (shim.display().to_string().replace('\\', "/"), config.display().to_string().replace('\\', "/"));
    let quoted = |p: &str| if p.contains(' ') { format!("\"{p}\"") } else { p.to_string() };
    let status_line = format!("{} {STATUS_LINE_FLAG} {}", quoted(&shim), quoted(&config));
    serde_json::json!({
        "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": shim, "args": [HOOK_FLAG, config],
                                                             "timeout": HOOK_TIMEOUT_S}]}]},
        "statusLine": {"type": "command", "command": status_line},
        "disableAgentView": true,
    })
}

/// `s` for a POSIX shell, as Claude Code runs a hook's command (sh, or Git Bash on Windows): in single quotes, each `'`
/// written as `'\''`.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// `s` as a TOML basic string, for `codex -c key=value`: in double quotes, with `\`, `"` and every control character
/// escaped (a basic string can't hold a line break as it is). JSON's string escapes are TOML's, but for DEL.
pub fn toml_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()).replace('\u{7f}', "\\u007F")
}

/// What to start in the terminal for the CLI's program `bin`, and the arguments that go before its own: on Windows an npm
/// `.cmd` shim runs what the shim would (`os::npm_shim`, as `os::command` does), so the arguments reach the CLI unchanged.
pub fn program(bin: &Path) -> (PathBuf, Vec<OsString>) {
    #[cfg(windows)]
    if let Some((runs, script)) = crate::os::npm_shim(bin) {
        return (runs, script.into_iter().map(OsString::from).collect());
    }
    (bin.to_path_buf(), vec![])
}

/// A session id as the CLIs write them: letters, digits and `-` (a UUID), so it can be part of a file name.
fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Whether Claude Code keeps the session `id` in the account folder `config_dir` (its CLAUDE_CONFIG_DIR, else `~/.claude`):
/// `projects/<the folder it ran in>/<id>.jsonl`. Claude Code writes it once the session has a message, so a session nobody
/// wrote in can't be resumed and the next one starts anew. Only reads.
pub fn claude_session_saved(config_dir: &Path, id: &str) -> bool {
    if !plain_id(id) {
        return false;
    }
    let name = format!("{id}.jsonl");
    std::fs::read_dir(config_dir.join("projects")).into_iter().flatten().flatten().any(|e| e.path().join(&name).is_file())
}

/// GA-408: Claude Code's transcript of the session `id` in the account folder `config_dir`: `projects/<folder>/<id>.jsonl`
/// (`claude_session_saved`). Only reads.
pub fn claude_session_file(config_dir: &Path, id: &str) -> Option<PathBuf> {
    if !plain_id(id) {
        return None;
    }
    let name = format!("{id}.jsonl");
    std::fs::read_dir(config_dir.join("projects")).into_iter().flatten().flatten().map(|e| e.path().join(&name)).find(|p| p.is_file())
}

/// GA-408: the tokens a Claude Code session used, read from its transcript as it grows: each answer's `message.usage`
/// once per message (Claude Code writes a line per block of an answer, each with the answer's usage), input with the
/// cache's (as a chat turn counts them) and output. `offset` is how far it has read: only whole lines count.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscriptTokens {
    pub offset: u64,
    counted: (i64, i64),
    last: Option<(String, i64, i64)>,
}

impl TranscriptTokens {
    /// From `offset` on: what the transcript had then isn't counted (a session that is continued).
    pub fn from(offset: u64) -> TranscriptTokens {
        TranscriptTokens { offset, ..TranscriptTokens::default() }
    }

    /// Reads what the transcript `path` has after `offset` (at most 64 MB at a time). Only reads.
    pub fn read(&mut self, path: &Path) {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut f) = std::fs::File::open(path) else { return };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            // started anew: count it from its start
            *self = TranscriptTokens::default();
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        let mut text = Vec::new();
        if f.take(64 * 1024 * 1024).read_to_end(&mut text).is_err() {
            return;
        }
        let Some(end) = text.iter().rposition(|b| *b == b'\n') else { return };
        for line in text[..end].split(|b| *b == b'\n') {
            self.line(line);
        }
        self.offset += end as u64 + 1;
    }

    fn line(&mut self, line: &[u8]) {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(line) else { return };
        if v.get("type").and_then(|t| t.as_str()) != Some("assistant") {
            return;
        }
        let Some(msg) = v.get("message") else { return };
        let Some(usage) = msg.get("usage").filter(|u| u.is_object()) else { return };
        let n = |k: &str| usage.get(k).and_then(|x| x.as_i64()).unwrap_or(0).max(0);
        let (input, output) = (n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"), n("output_tokens"));
        let id = msg.get("id").and_then(|i| i.as_str()).unwrap_or_default().to_string();
        match &mut self.last {
            Some((last, i, o)) if !id.is_empty() && *last == id => {
                *i = (*i).max(input);
                *o = (*o).max(output);
            }
            _ => {
                if let Some((_, i, o)) = self.last.take() {
                    self.counted = (self.counted.0 + i, self.counted.1 + o);
                }
                self.last = Some((id, input, output));
            }
        }
    }

    /// The input and output tokens counted so far.
    pub fn totals(&self) -> (i64, i64) {
        let (i, o) = self.last.as_ref().map(|(_, i, o)| (*i, *o)).unwrap_or((0, 0));
        (self.counted.0 + i, self.counted.1 + o)
    }
}

/// How much of the end of a Codex session log `codex_tokens` reads: its newest `token_count` event is there.
const CODEX_TOKENS_TAIL: u64 = 4 * 1024 * 1024;

/// GA-408: the tokens a Codex session used so far, from its session log: its newest `token_count` event's
/// `info.total_token_usage` (`input_tokens`, which holds the cached ones, and `output_tokens`). None when it has none
/// yet. Only reads.
pub fn codex_tokens(log: &Path) -> Option<(i64, i64)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(log).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(CODEX_TOKENS_TAIL))).ok()?;
    let mut text = Vec::new();
    f.read_to_end(&mut text).ok()?;
    String::from_utf8_lossy(&text).lines().rev().filter(|l| l.contains("\"token_count\"")).find_map(|l| {
        let v: serde_json::Value = serde_json::from_str(l).ok()?;
        let total = v.pointer("/payload/info/total_token_usage").or_else(|| v.pointer("/info/total_token_usage"))?;
        let n = |k: &str| total.get(k).and_then(|x| x.as_i64()).unwrap_or(0).max(0);
        Some((n("input_tokens"), n("output_tokens")))
    })
}

/// How many of the newest date folders of Codex's session logs `codex_session_since` looks in.
const CODEX_RECENT_DAYS: usize = 3;

/// The longest first line of a Codex session log Hersir reads (its `session_meta`, with Codex's instructions in it).
const CODEX_META_MAX: u64 = 1024 * 1024;

/// Codex: the interactive session it wrote in `cwd` since `since_ms` (ms since 1970), the one written last: its id. From its
/// session logs in the account folder `codex_home` (CODEX_HOME, else `~/.codex`),
/// `sessions/<year>/<month>/<day>/rollout-<time>-<id>.jsonl`, in the newest `CODEX_RECENT_DAYS` date folders: a log changed
/// since then whose first line (`session_meta`) names `cwd` and an interactive session (`codex_meta`), so not one of the
/// `codex exec` runs Hersir starts in the same folder (the Chief's chat turns, board checks and questions). None when there
/// is none, as when nothing was said in the session (Codex writes a session's log with its first message). Only reads.
pub fn codex_session_since(codex_home: &Path, cwd: &Path, since_ms: i64) -> Option<String> {
    let since = std::time::UNIX_EPOCH + std::time::Duration::from_millis(u64::try_from(since_ms).unwrap_or(0));
    let numbered = |dir: &Path| -> Vec<PathBuf> {
        let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| Some((e.file_name().to_str()?.parse::<u32>().ok()?, e.path())))
            .collect();
        found.sort_by_key(|a| std::cmp::Reverse(a.0));
        found.into_iter().map(|(_, p)| p).collect()
    };
    let days: Vec<PathBuf> = numbered(&codex_home.join("sessions")).iter()
        .flat_map(|year| numbered(year).into_iter().flat_map(|month| numbered(&month)).collect::<Vec<_>>())
        .take(CODEX_RECENT_DAYS).collect();
    let wanted = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for day in days {
        for e in std::fs::read_dir(&day).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("rollout-") || !name.ends_with(".jsonl") {
                continue;
            }
            let Some(changed) = e.metadata().ok().and_then(|m| m.modified().ok()).filter(|t| *t >= since) else { continue };
            if best.as_ref().is_some_and(|(t, _)| *t >= changed) {
                continue;
            }
            let Some((id, at)) = codex_meta(&e.path()) else { continue };
            let at = PathBuf::from(at);
            if at == cwd || std::fs::canonicalize(&at).is_ok_and(|c| c == wanted) {
                best = Some((changed, id));
            }
        }
    }
    best.map(|(_, id)| id)
}

/// A Codex session log's id and the folder it ran in, from its first line (`{"type":"session_meta","payload":{"id":…,
/// "cwd":…,"source":"cli"}}`; older logs have them at the top of the line): only for an interactive session, whose `source`
/// is "cli" (`codex exec`'s is "exec", a sub-agent's an object), or one of a Codex that doesn't write `source` yet.
fn codex_meta(log: &Path) -> Option<(String, String)> {
    let f = std::fs::File::open(log).ok()?;
    let mut line = String::new();
    std::io::BufReader::new(std::io::Read::take(f, CODEX_META_MAX)).read_line(&mut line).ok()?;
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let meta = v.get("payload").filter(|p| p.is_object()).unwrap_or(&v);
    if meta.get("source").is_some_and(|s| !s.is_null() && s.as_str() != Some("cli")) {
        return None;
    }
    let id = meta.get("id").and_then(|i| i.as_str()).filter(|i| plain_id(i))?.to_string();
    let cwd = meta.get("cwd").and_then(|c| c.as_str())?.to_string();
    Some((id, cwd))
}
