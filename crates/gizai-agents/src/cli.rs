//! The coding CLIs an agent can run on: Claude Code, Codex, or any other program. For each kind, the command
//! line of one headless task run and how its output turns into the same `RunEvent`s the Run panel shows.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde_json::Value;

use crate::process::Exec;
use crate::stream::{self, RunEvent, cut, summarize};

/// How Gizai starts a CLI and reads what it writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `claude -p --output-format stream-json`
    ClaudeCode,
    /// `codex exec --json`
    Codex,
    /// Any other program: the prompt as an argument or on stdin, its output read as plain text.
    Other,
    /// HT-103: OpenCode, `opencode acp`, on ACP's wire with its own habits (`kinds::opencode`).
    OpenCode,
    /// HT-101: another program that speaks ACP, the Agent Client Protocol, with the arguments that start that mode (`acp`,
    /// `--acp`, `agent stdio`): read and written through ACP's wire (`wires::acp`).
    Acp,
    /// HT-104: Grok Build, `grok agent stdio`, on ACP's wire with its own habits (`kinds::grok`).
    Grok,
    /// HT-107: Antigravity, Google's CLI, `agy acp`, on ACP's wire with its own habits (`kinds::antigravity`).
    Antigravity,
    /// HT-105: Muse Code, Meta's CLI, `muse acp`, on ACP's wire with its own habits (`kinds::muse`).
    Muse,
}

impl Kind {
    pub fn parse(key: &str) -> Option<Kind> {
        match key {
            "claude_code" => Some(Kind::ClaudeCode),
            "codex" => Some(Kind::Codex),
            "other" => Some(Kind::Other),
            "opencode" => Some(Kind::OpenCode),
            "acp" => Some(Kind::Acp),
            "grok" => Some(Kind::Grok),
            "antigravity" => Some(Kind::Antigravity),
            "muse" => Some(Kind::Muse),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Kind::ClaudeCode => "claude_code",
            Kind::Codex => "codex",
            Kind::Other => "other",
            Kind::OpenCode => "opencode",
            Kind::Acp => "acp",
            Kind::Grok => "grok",
            Kind::Antigravity => "antigravity",
            Kind::Muse => "muse",
        }
    }

    /// HT-104: whether Hersir talks to it on ACP's wire (`wires::acp`): an Other that speaks ACP, OpenCode, Grok Build, (HT-107)
    /// Antigravity and (HT-105) Muse Code. ACP gives an answer's own tokens, not the session's so far (`gizai_core::chat::acp_turn_cost`); HT-117: the
    /// chat counts them by this.
    pub fn speaks_acp(self) -> bool {
        matches!(self, Kind::OpenCode | Kind::Acp | Kind::Grok | Kind::Antigravity | Kind::Muse)
    }

    /// HT-102: whether a chat answer on it reports its own tokens, not the session's so far: every kind on ACP's wire
    /// (`speaks_acp`), and Codex, whose wire counts what the thread's total grew by in the turn (`wires::codex`). The chat counts
    /// them as an answer's own (`gizai_core::chat::acp_turn_cost`).
    pub fn counts_own_tokens(self) -> bool {
        self.speaks_acp() || self == Kind::Codex
    }

    /// Whether a stopped run can continue its session (a plain-text CLI has none Gizai knows).
    pub fn can_resume(self) -> bool {
        self != Kind::Other
    }
}

/// One CLI as Gizai starts it.
#[derive(Debug, Clone)]
pub struct CliSpec {
    pub kind: Kind,
    pub bin: PathBuf,
    /// Set on top of Gizai's own environment, e.g. CLAUDE_CONFIG_DIR for a second Claude Code account.
    pub env: Vec<(String, String)>,
    /// Other only: its arguments. `{prompt}` is replaced by the prompt (else the prompt goes in on stdin) and
    /// `{model}` by the agent's model (without a model, that argument is left out, with the option before it in
    /// `-m {model}`, alone in `--model={model}`). HT-101: for an Other that speaks ACP, the arguments that start that mode
    /// (`acp`, `--acp`, `agent stdio`), as they are.
    pub args: String,
}

/// One task run, whatever the CLI.
#[derive(Debug, Clone, Default)]
pub struct TaskRun {
    pub prompt: String,
    /// The session to start (Claude Code) or to resume.
    pub session_id: String,
    pub resume: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Claude Code's permission mode: HT-19, the mode you set for the project (`claude_settings::permission_mode`); empty is
    /// acceptEdits. HT-21: Hersir has no tool rules of its own, so the other CLIs ignore it: Codex runs in its
    /// workspace-write sandbox (`codex_args`).
    pub permission_mode: String,
    pub max_budget_usd: Option<f64>,
    /// Folders outside the worktree the agent must be able to write: the parts of the repository's git folder that a
    /// commit in the worktree writes (`worktree::commit_dirs`: `objects`, `refs`, `logs` and its own `worktrees/<name>`),
    /// never the git folder itself, its `config` or its `hooks` (Codex's sandbox only lets it write the worktree).
    pub writable_dirs: Vec<String>,
    /// The names of the run's own MCP servers. HT-20: Hersir keeps no MCP servers, so a run has none, and every CLI
    /// ignores this.
    pub mcp_servers: Vec<String>,
    /// The agent's own folders (agent form → Folders) that are there: see `task_exec` for what each CLI gets.
    pub folders: Vec<RunFolder>,
    /// The run's temp folder, short and outside the worktree (`worktree::prepare_run_temp`), or `<worktree>/.gizai-tmp`
    /// when that one can't be used (`worktree::prepare_temp`): every CLI gets it as TMPDIR, TMP and TEMP, and may read
    /// and change it like one of the agent's folders (see `task_exec`). None when Gizai couldn't make either.
    pub temp_dir: Option<String>,
    /// The git settings that send the agent's own push to the project's repository the way Gizai pushes
    /// (`connection::PushOver::run_config`), and in Codex's sandbox `rerere.enabled=false` (its commits can't make the
    /// git folder's `rr-cache`, see `worktree::commit_dirs`): every CLI gets them as GIT_CONFIG_COUNT, GIT_CONFIG_KEY_<n>
    /// and GIT_CONFIG_VALUE_<n> (`task_exec`). Empty: none.
    pub git_config: Vec<(String, String)>,
    /// Was Claude Code's MCP config of the agent's servers. HT-19: a Claude Code run gets the MCP servers of your own
    /// settings instead, and every CLI ignores this.
    pub mcp_config: Option<PathBuf>,
    /// Was Claude Code's list of more tools to refuse (the MCP tools switched off). HT-19: every CLI ignores it.
    pub disallowed_tools: Vec<String>,
    /// The agent's Web switches as saved, in Codex's own terms (`task_exec`). HT-19:
    /// Claude Code goes by your settings.
    pub web: WebTools,
    /// Was the agent's Slash commands and skills switch on Claude Code. HT-19: a Claude Code run has your skills and
    /// slash commands, and every CLI ignores this.
    pub slash_commands: bool,
}

/// The Web switches of a run. Claude Code gets `WebSearch` and `WebFetch` (or one `WebFetch(domain:…)` per domain) in its
/// allowed tools; Codex `web_search="live"`, or `"disabled"` when off. Off by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebTools {
    pub search: bool,
    pub fetch: bool,
    /// Claude Code: only these domains; none = any page.
    pub fetch_domains: Vec<String>,
}

/// One of the agent's folders for a run (absolute, as it is on disk).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFolder {
    pub path: String,
    /// Read and change; else read only.
    pub change: bool,
}

/// Claude Code's deny rules that keep the read folders read only: `Edit(//<path>/**)` and `Write(//<path>/**)`. In a
/// permission rule `//` starts an absolute path (a single `/` is relative to the settings). On Windows Claude Code
/// matches a path in its POSIX form: `C:\Users\me\x` → `Edit(//c/Users/me/x/**)`.
pub fn claude_read_only(folders: &[RunFolder]) -> Vec<String> {
    folders.iter().filter(|f| !f.change)
        .flat_map(|f| { let p = rule_path(&f.path); ["Edit", "Write"].map(|t| format!("{t}(/{p}/**)")) })
        .collect()
}

/// A folder's absolute path as Claude Code's permission rules see it, without a slash at the end: on Linux and macOS as
/// it is (`/home/me/x`); on Windows with `/` between its folders and the drive a lower case first folder
/// (`C:\Users\me\x` → `/c/Users/me/x`).
fn rule_path(path: &str) -> String {
    let p = if cfg!(windows) { path.replace('\\', "/") } else { path.to_string() };
    let p = p.trim_end_matches('/');
    match p.as_bytes() {
        [d, b':', ..] if cfg!(windows) && d.is_ascii_alphabetic() => format!("/{}{}", d.to_ascii_lowercase() as char, &p[2..]),
        _ => p.to_string(),
    }
}

/// What a CLI can't be given of the agent's folders, as a note for the run log: an Other CLI gets none.
pub fn folders_left_out(kind: Kind, folders: &[RunFolder]) -> Option<String> {
    let (left, why) = match kind {
        Kind::Other => (folders.iter().collect::<Vec<_>>(), "this CLI can't be given folders"),
        // HT-101: an ACP session gets them as its additional folders
        Kind::ClaudeCode | Kind::Codex | Kind::OpenCode | Kind::Acp | Kind::Grok | Kind::Antigravity | Kind::Muse => (vec![], ""),
    };
    let paths: Vec<&str> = left.iter().map(|f| f.path.as_str()).collect();
    (!paths.is_empty()).then(|| format!("Left out the folder{} {}: {why}.", if paths.len() == 1 { "" } else { "s" }, paths.join(", ")))
}

/// The command for one task run on `cli`. The agent's folders:
/// - Claude Code: `--add-dir` for each, and deny rules for `Edit` and `Write` in each read folder (`claude_read_only`);
/// - Codex: its sandbox reads every folder anyway; a read and change folder becomes a writable root (workspace-write);
/// - Other: none.
///
/// The run's temp folder comes after them as one more read and change folder (`--add-dir`, a writable root): it is
/// outside the worktree, and without that Claude Code refuses a command or the Write tool there. Every CLI gets it as
/// TMPDIR, TMP and TEMP, then the git settings of the agent's own push (`TaskRun::git_config`) as GIT_CONFIG_COUNT,
/// GIT_CONFIG_KEY_<n> and GIT_CONFIG_VALUE_<n>, after its own environment lines. Codex gets those also in its shell environment policy (`codex_args`).
pub fn task_exec(cli: &CliSpec, run: &TaskRun) -> Exec {
    let mut exec = cli_exec(cli, run);
    if let Some(dir) = &run.temp_dir {
        exec.env.extend(crate::worktree::temp_env(std::path::Path::new(dir)));
    }
    exec.env.extend(crate::connection::git_env(&run.git_config));
    exec
}

/// HT-100: each kind's own command line (`kinds::Row::task`).
fn cli_exec(cli: &CliSpec, run: &TaskRun) -> Exec {
    (crate::kinds::row(cli.kind).task)(cli, run)
}

/// HT-100: an Other CLI's arguments are its kind's own (`kinds::other`).
pub use crate::kinds::other::{other_args, split_args};

// ---- reading the output ----

/// The first line of a run log that isn't Claude Code's: which parser reads the rest.
pub fn log_header(kind: Kind) -> String {
    serde_json::json!({"type": "gizai_cli", "kind": kind.key()}).to_string()
}

/// The kind a log's header names. HT-99: a kind Hersir no longer has (an older run's) reads as plain text, so its log
/// still shows what the CLI wrote.
fn header_kind(line: &str) -> Option<Kind> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    (v.get("type")?.as_str()? == "gizai_cli").then(|| Kind::parse(v.get("kind").and_then(Value::as_str).unwrap_or_default()).unwrap_or(Kind::Other))
}

/// A line of Gizai's own in a run log (after the header, before the CLI's output): a note the Run panel shows.
pub fn note_line(text: &str) -> String {
    serde_json::json!({"type": "gizai_note", "text": text}).to_string()
}

fn note_of(line: &str) -> Option<RunEvent> {
    if !line.contains("\"gizai_note\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    (v.get("type")?.as_str()? == "gizai_note").then(|| RunEvent::Note { text: text_of(&v, "text") })
}

/// HT-19: a line of Gizai's own at the top of a Claude Code card run's log: the run went on your CLI's own setup. The Run
/// panel doesn't show it. HT-20: every Claude Code run's MCP servers but Hersir's own are your CLI's, so the notes on them
/// no longer depend on it (`mcp_run::own_not_connected`); a log keeps it, and reading one skips it.
pub fn own_setup_line() -> String {
    serde_json::json!({"type": "gizai_mcp", "own_setup": true}).to_string()
}

/// A `gizai_mcp` line of Gizai's own: `own_setup_line`, or one from before HT-20 that named the MCP servers Claude Code
/// signed in to. A log's reader skips it.
fn gizai_mcp(line: &str) -> bool {
    line.contains("\"gizai_mcp\"")
        && serde_json::from_str::<Value>(line.trim()).ok().is_some_and(|v| v.get("type").and_then(Value::as_str) == Some("gizai_mcp"))
}

/// A finished run's log → its events. A log without a header is Claude Code's.
pub fn parse_log(text: &str) -> Vec<RunEvent> {
    let mut lines = text.lines().peekable();
    let kind = match lines.peek().and_then(|l| header_kind(l)) {
        Some(k) => { lines.next(); k }
        None => Kind::ClaudeCode,
    };
    let mut p = Parser::new(kind);
    let mut out: Vec<RunEvent> = vec![];
    for l in lines {
        if gizai_mcp(l) {
            continue;
        }
        match note_of(l) {
            Some(n) => out.push(n),
            None => out.extend(p.line(l)),
        }
    }
    out.extend(p.finish());
    out
}

/// Turns one CLI's output into `RunEvent`s, line by line; `finish` gives what is still due when the output ends.
pub enum Parser {
    Claude(Claude),
    Codex(Codex),
    Text(Text),
    /// HT-101: a CLI on ACP's wire (`wires::acp::RunWire`), which also writes: the conversation, the answers to its questions,
    /// Stop's `session/cancel`.
    Acp(Box<crate::wires::acp::RunWire>),
}

impl Parser {
    /// The parser of a kind's output. HT-101: for ACP, one that reads a finished run's log again (`AcpWire::reader`), which
    /// writes nothing: a live run's comes from `for_run`.
    pub fn new(kind: Kind) -> Parser {
        match kind {
            Kind::ClaudeCode => Parser::Claude(Claude::default()),
            Kind::Codex => Parser::Codex(Codex::default()),
            Kind::Other => Parser::Text(Text::default()),
            Kind::OpenCode => Parser::Acp(Box::new(crate::wires::acp::RunWire(crate::wires::acp::AcpWire::reader(crate::kinds::opencode::HABITS)))),
            Kind::Acp => Parser::Acp(Box::new(crate::wires::acp::RunWire(crate::wires::acp::AcpWire::reader(crate::kinds::acp::HABITS)))),
            Kind::Grok => Parser::Acp(Box::new(crate::wires::acp::RunWire(crate::wires::acp::AcpWire::reader(crate::kinds::grok::HABITS)))),
            Kind::Antigravity => Parser::Acp(Box::new(crate::wires::acp::RunWire(crate::wires::acp::AcpWire::reader(crate::kinds::antigravity::HABITS)))),
            Kind::Muse => Parser::Acp(Box::new(crate::wires::acp::RunWire(crate::wires::acp::AcpWire::reader(crate::kinds::muse::HABITS)))),
        }
    }

    /// HT-101: the parser, as the wire, of a live card's run `run` on `cli` in the worktree `cwd`: for a kind on ACP's wire the
    /// conversation of that run (`kinds::acp::run_wire`); for the others `new`.
    pub fn for_run(cli: &CliSpec, run: &TaskRun, cwd: &std::path::Path) -> Parser {
        match cli.kind {
            // HT-103: OpenCode's habits (`opencode auth login`, Hersir's tools as hersir_<tool>)
            Kind::OpenCode => Parser::Acp(Box::new(crate::kinds::acp::run_wire(run, cwd, crate::kinds::opencode::HABITS))),
            Kind::Acp => Parser::Acp(Box::new(crate::kinds::acp::run_wire(run, cwd, crate::kinds::acp::HABITS))),
            // HT-104: Grok Build's habits (its kept login, Hersir's tools through `use_tool`)
            Kind::Grok => Parser::Acp(Box::new(crate::kinds::acp::run_wire(run, cwd, crate::kinds::grok::HABITS))),
            // HT-107: Antigravity's habits (`agy login`, Hersir's tools as mcp_hersir_<tool> or through `call_mcp_tool`)
            Kind::Antigravity => Parser::Acp(Box::new(crate::kinds::acp::run_wire(run, cwd, crate::kinds::antigravity::HABITS))),
            // HT-105: Muse Code's habits (`muse` to sign in, its questions' allow_session and abort)
            Kind::Muse => Parser::Acp(Box::new(crate::kinds::acp::run_wire(run, cwd, crate::kinds::muse::HABITS))),
            kind => Parser::new(kind),
        }
    }

    pub fn line(&mut self, line: &str) -> Vec<RunEvent> {
        match self {
            Parser::Claude(p) => p.line(line),
            Parser::Codex(p) => p.line(line),
            Parser::Text(p) => p.line(line),
            Parser::Acp(w) => crate::wire::Wire::line(w.as_mut(), line).events,
        }
    }

    pub fn finish(&mut self) -> Vec<RunEvent> {
        match self {
            Parser::Claude(_) => vec![],
            Parser::Codex(p) => p.finish(),
            Parser::Text(p) => p.finish(),
            Parser::Acp(w) => crate::wire::Wire::finish(w.as_mut()),
        }
    }
}

/// HT-100: a card's run reads its CLI through its parser, as its wire (`process::spawn_exec`): Claude Code's questions are
/// answered and your messages written as Claude Code's wire does (`wires::claude`); Codex and Other take neither, and none
/// writes anything as it starts or to stop. HT-101: a CLI on ACP's wire talks through it (`Parser::Acp`).
impl crate::wire::Wire<RunEvent> for Parser {
    fn open(&mut self) -> Vec<String> {
        match self {
            Parser::Acp(w) => w.open(),
            _ => vec![],
        }
    }

    fn line(&mut self, line: &str) -> crate::wire::Out<RunEvent> {
        if let Parser::Acp(w) = self {
            return w.line(line);
        }
        let events = Parser::line(self, line);
        if let Parser::Claude(c) = self {
            c.questions.asked(&events);
        }
        crate::wire::Out::events(events)
    }

    fn answer(&mut self, request_id: &str, answer: crate::process::Answer) -> Option<String> {
        match self {
            Parser::Claude(c) => c.questions.answer(request_id, answer),
            Parser::Acp(w) => w.answer(request_id, answer),
            Parser::Codex(_) | Parser::Text(_) => None,
        }
    }

    fn say(&mut self, uuid: &str, text: &str) -> Option<String> {
        match self {
            Parser::Claude(_) => Some(crate::claude::user_line(uuid, text)),
            Parser::Acp(w) => w.say(uuid, text),
            Parser::Codex(_) | Parser::Text(_) => None,
        }
    }

    fn stop(&mut self) -> Vec<String> {
        match self {
            Parser::Acp(w) => w.stop(),
            _ => vec![],
        }
    }

    fn finish(&mut self) -> Vec<RunEvent> {
        Parser::finish(self)
    }
}

/// Claude Code's stream-json (`stream::parse_line`), and each refused tool call as it happens: a `system` line with
/// subtype `permission_denied` names the call by its id and says why, and the call's own `tool_use` block said what it
/// asked for. The result line's `permission_denials` then adds only the calls not shown yet, so a run stopped before
/// its result (Stop, a limit) keeps the refusals it had.
#[derive(Default)]
pub struct Claude {
    /// What each tool call so far asked for, by its id: (tool, command or file).
    asked: HashMap<String, (String, String)>,
    /// The refused calls already shown, by id.
    refused: HashSet<String>,
    /// HT-100: its questions that wait for their answer (`Wire::answer`).
    questions: crate::wires::claude::Questions,
}

impl Claude {
    pub fn line(&mut self, line: &str) -> Vec<RunEvent> {
        let mut evs = stream::parse_line(line);
        if line.contains("\"mcp_servers\"") {
            evs.extend(mcp_states(line));
        }
        let watch = ["\"tool_use\"", "\"permission_denied\"", "\"permission_denials\""];
        if !watch.iter().any(|w| line.contains(w)) {
            return evs;
        }
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return evs };
        match (v.get("type").and_then(Value::as_str), v.get("subtype").and_then(Value::as_str)) {
            (Some("assistant"), _) => {
                for b in v.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
                    if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                        self.asked.insert(text_of(b, "id"), (text_of(b, "name"), stream::refused_input(&b["input"])));
                    }
                }
            }
            (Some("system"), Some("permission_denied")) => {
                let id = text_of(&v, "tool_use_id");
                if self.refused.insert(id.clone()) || id.is_empty() {
                    let (tool, input) = self.asked.get(&id).cloned().unwrap_or_else(|| (text_of(&v, "tool_name"), String::new()));
                    let reason = [text_of(&v, "decision_reason"), text_of(&v, "message")].into_iter().find(|r| !r.trim().is_empty()).unwrap_or_default();
                    evs = vec![RunEvent::Refused { tool, input, reason: stream::cut(reason.trim(), 300) }];
                }
            }
            (Some("result"), _) => {
                // `stream::parse_line` gave one Refused per denial, in their order: drop those already shown.
                let ids: Vec<String> = v.get("permission_denials").and_then(Value::as_array).into_iter().flatten()
                    .map(|d| text_of(d, "tool_use_id")).collect();
                let mut i = 0;
                evs.retain(|e| match e {
                    RunEvent::Refused { .. } => {
                        let id = ids.get(i).cloned().unwrap_or_default();
                        i += 1;
                        id.is_empty() || !self.refused.contains(&id)
                    }
                    _ => true,
                });
            }
            _ => {}
        }
        evs
    }
}

/// An init line's MCP servers besides Hersir's own (`hersir`, or `gizai` from before, `mcp_run::is_hersir`): their states,
/// and a note for each that didn't connect. HT-20: each is one of your CLI's own (`mcp_run::own_not_connected`).
fn mcp_states(line: &str) -> Vec<RunEvent> {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return vec![] };
    if v.get("type").and_then(Value::as_str) != Some("system") || v.get("subtype").and_then(Value::as_str) != Some("init") {
        return vec![];
    }
    let states: Vec<(String, String)> = crate::mcp_run::init_states(&v).unwrap_or_default().into_iter()
        .filter(|(n, _)| !crate::mcp_run::is_hersir(n)).collect();
    if states.is_empty() {
        return vec![];
    }
    let mut out: Vec<RunEvent> = states.iter().filter_map(|(n, s)| crate::mcp_run::own_not_connected(n, s)).map(|text| RunEvent::Note { text }).collect();
    out.push(RunEvent::McpServers { servers: states.into_iter().map(|(name, status)| stream::McpState { name, status }).collect() });
    out
}

fn text_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn result(is_error: bool, subtype: &str, text: String, input_tokens: i64, output_tokens: i64) -> RunEvent {
    RunEvent::Result { is_error, subtype: subtype.into(), text, cost_usd: None, input_tokens, output_tokens, num_turns: 1, cache_read_tokens: 0 }
}

/// `codex exec --json`: thread.started, item.started/completed (agent_message, command_execution, file_change,
/// mcp_tool_call, web_search, reasoning, …), turn.completed with the tokens, turn.failed and error.
#[derive(Default)]
pub struct Codex {
    last_message: String,
    error: Option<String>,
    /// Tool items already shown (started), so each counts once.
    shown: HashSet<String>,
    done: bool,
}

impl Codex {
    fn tool(item: &Value) -> Option<(String, String)> {
        match item.get("type").and_then(Value::as_str)? {
            "command_execution" => Some(("Shell".into(), cut(&text_of(item, "command"), 120))),
            "file_change" => {
                let paths: Vec<String> = item.get("changes").and_then(Value::as_array).map(|c| c.iter().map(|x| text_of(x, "path")).collect()).unwrap_or_default();
                Some(("Edit".into(), cut(&paths.join(", "), 120)))
            }
            "mcp_tool_call" => Some((format!("{}.{}", text_of(item, "server"), text_of(item, "tool")), summarize(item.get("arguments").unwrap_or(&Value::Null)))),
            "web_search" => Some(("WebSearch".into(), cut(&text_of(item, "query"), 120))),
            _ => None,
        }
    }

    pub fn line(&mut self, line: &str) -> Vec<RunEvent> {
        let line = line.trim();
        if line.is_empty() {
            return vec![];
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return vec![RunEvent::Other { raw_type: "invalid".into() }] };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("unknown").to_string();
        let item = v.get("item").cloned().unwrap_or(Value::Null);
        let id = text_of(&item, "id");
        match ty.as_str() {
            "thread.started" => vec![RunEvent::Init { session_id: text_of(&v, "thread_id"), model: String::new() }],
            "item.started" => match Self::tool(&item) {
                Some((name, summary)) if self.shown.insert(id) => vec![RunEvent::ToolUse { name, summary }],
                _ => vec![RunEvent::Other { raw_type: ty }],
            },
            "item.completed" => {
                let kind = text_of(&item, "type");
                match kind.as_str() {
                    "agent_message" => {
                        self.last_message = text_of(&item, "text");
                        vec![RunEvent::Text { text: self.last_message.clone() }]
                    }
                    "error" => {
                        self.error = Some(text_of(&item, "message"));
                        vec![RunEvent::Other { raw_type: "error".into() }]
                    }
                    _ => {
                        let mut out = vec![];
                        if let Some((name, summary)) = Self::tool(&item) {
                            if self.shown.insert(id) {
                                out.push(RunEvent::ToolUse { name, summary });
                            }
                            if kind == "command_execution" || kind == "mcp_tool_call" {
                                let failed = text_of(&item, "status") == "failed" || item.get("exit_code").and_then(Value::as_i64).is_some_and(|c| c != 0);
                                let preview = match item.get("aggregated_output").and_then(Value::as_str) {
                                    Some(o) => o.to_string(),
                                    None => item.get("result").or_else(|| item.get("error")).map(|r| r.to_string()).unwrap_or_default(),
                                };
                                out.push(RunEvent::ToolResult { is_error: failed, preview: cut(&preview, 200) });
                            }
                        }
                        if out.is_empty() { vec![RunEvent::Other { raw_type: if kind.is_empty() { ty } else { kind } }] } else { out }
                    }
                }
            }
            "turn.completed" => {
                self.done = true;
                let u = v.get("usage").cloned().unwrap_or(Value::Null);
                let n = |k: &str| u.get(k).and_then(Value::as_i64).unwrap_or(0);
                vec![result(false, "success", self.last_message.clone(), n("input_tokens"), n("output_tokens"))]
            }
            "turn.failed" => {
                self.done = true;
                let msg = v.pointer("/error/message").and_then(Value::as_str).map(str::to_string)
                    .or_else(|| self.error.clone()).unwrap_or_else(|| "the turn failed".into());
                vec![result(true, "error", msg, 0, 0)]
            }
            "error" => {
                self.error = Some(text_of(&v, "message"));
                vec![RunEvent::Other { raw_type: "error".into() }]
            }
            _ => vec![RunEvent::Other { raw_type: ty }],
        }
    }

    /// Ended without a turn result: an error it reported is the result.
    pub fn finish(&mut self) -> Vec<RunEvent> {
        match (&self.error, self.done) {
            (Some(e), false) => { self.done = true; vec![result(true, "error", e.clone(), 0, 0)] }
            _ => vec![],
        }
    }
}

/// How much of a plain-text CLI's output its result keeps: the end, where the HERSIR_RESULT line is.
const TEXT_KEEP: usize = 32 * 1024;

/// Removes terminal colours and cursor moves, and keeps what a progress line (`\r`) ended with.
pub fn plain(line: &str) -> String {
    let line = line.rsplit('\r').find(|s| !s.is_empty()).unwrap_or("");
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() || n == '~' {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else if !c.is_control() || c == '\t' {
            out.push(c);
        }
    }
    out
}

/// Plain text: every line is text, and the end of the output is the result.
#[derive(Default)]
pub struct Text {
    all: String,
}

impl Text {
    pub fn line(&mut self, line: &str) -> Vec<RunEvent> {
        let t = plain(line);
        self.all.push_str(&t);
        self.all.push('\n');
        if self.all.len() > 2 * TEXT_KEEP {
            let mut from = self.all.len() - TEXT_KEEP;
            while !self.all.is_char_boundary(from) {
                from += 1;
            }
            self.all.drain(..from);
        }
        if t.trim().is_empty() { vec![] } else { vec![RunEvent::Text { text: t }] }
    }

    pub fn finish(&mut self) -> Vec<RunEvent> {
        let mut from = self.all.len().saturating_sub(TEXT_KEEP);
        while !self.all.is_char_boundary(from) {
            from += 1;
        }
        vec![result(false, "success", self.all[from..].trim().to_string(), 0, 0)]
    }
}
