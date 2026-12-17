//! HT-102: Codex's app server (`codex app-server`) as a wire (`wire::Wire`; docs/research/every-coding-cli.md, 4.2 and 7.3).
//! One process per turn, as with Claude Code and ACP: Hersir starts `codex app-server` and talks JSON-RPC with it on stdio, a
//! message a line, without the `"jsonrpc"` field (Codex leaves it out):
//!
//! - `initialize` with Hersir as the client, then the `initialized` notification;
//! - a new thread (`thread/start`) with the turn's folder, its model, `approvalPolicy: "on-request"` (a question comes to the
//!   chat, A2), `sandbox: "workspace-write"`, Hersir's instructions as `developerInstructions`, Hersir's MCP server for this
//!   thread only in `config.mcp_servers` (its tools need no question: `default_tools_approval_mode: "approve"`, A5), and
//!   `ephemeral` for a board check; or the turn's thread again (`thread/resume`, with the MCP server and its new token);
//! - the prompt (`turn/start`, with the effort: an agent's saved `minimal`, which the app server's models don't take, as
//!   `low`), and once per turn `account/rateLimits/read`;
//! - `turn/completed` ends the turn (`ChatEvent::Result`), and stdin closes so the app server exits.
//!
//! What the app server tells meanwhile becomes the chat's events: text as it is written (`item/agentMessage/delta`, a new item
//! starts a block), reasoning, tool calls (`item/started`, `item/completed`: a command as `Shell`, a file change as `Edit`, a
//! web search as `WebSearch`, an MCP tool as `mcp__<server>__<tool>`, so Hersir's own reads as `mcp__hersir__<tool>`), how full
//! the context is (`thread/tokenUsage/updated`: the last call's tokens and `modelContextWindow`), compacting, and your plan's
//! limits (`account/rateLimits/updated`, and the answer to `account/rateLimits/read`), as `ChatEvent::Limits` with the snapshot
//! under `LIMITS_KEY` (`gizai_core::limits::codex_snapshot`).
//!
//! A question whether something may run (`item/commandExecution/requestApproval`, `item/fileChange/requestApproval`,
//! `item/permissions/requestApproval`) is a `ChatEvent::PermissionAsk` whose answer is `accept` (Allow), `acceptForSession`
//! (Always allow) or `decline` (Deny); a permissions question grants what it asked for, for the turn or the session, or
//! nothing. A question about Hersir's own tool (an MCP elicitation from the server `hersir`) is answered by the wire at once
//! and never shown (A5); another MCP server's tool approval is a question with Allow and Deny; a form an MCP server or the
//! model wants filled in is declined, as Hersir shows no forms. A message written during the answer goes in with `turn/steer`
//! (`say`), echoed as `ChatEvent::Replayed` once the app server took it; Stop sends `turn/interrupt`, and `cancel` for each
//! question that waits.
//!
//! An answer's tokens are its own (`Result`'s): what the thread's total grew by in this turn, as for ACP (HT-117), so the chat
//! counts them as it counts ACP's (`cli::Kind::counts_own_tokens`). Codex reports no cost.
//!
//! The shapes are Codex 0.175.0's, from its own schema (`codex app-server generate-json-schema`; the files the wire reads are in
//! tests/fixtures/codex-app-server-0.175.0/). Version 1's own approval requests (`execCommandApproval`, `applyPatchApproval`)
//! are answered in their own words, should an app server still send them.
//!
//! HT-108: a card's run on Codex is a turn on this wire too (`CodexWire::for_run`, read as the Run panel's events by `RunWire`),
//! with no MCP server and no instructions of Hersir's (the prompt has them). Its `RunSandbox` adds what `codex exec` got with
//! `-c` before, which Codex 0.175.0 deprecated: `turn/start` gets the `workspaceWrite` sandbox policy with the run's writable
//! roots and the network (`sandboxPolicy`), and `thread/start` or `thread/resume` the agent's web search (`web_search`) and the
//! git settings of the agent's own push in Codex's shell environment (`shell_environment_policy.set.<name>`), as dotted keys of
//! the thread's `config`, so the rest of your own Codex settings stays as it is. Checked on Codex 0.175.0 in a scratch home,
//! without a login and without a turn: a `thread/start` with such dotted keys answers with them in its sandbox. What its
//! sandbox or rules don't allow asks in the chat, as a chat turn's question does (`approvalPolicy: "on-request"`, HT-19).
use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use crate::chat_stream::ChatEvent;
use crate::process::Answer;
use crate::wire::{Out, Turn, Wire};

/// The ids of Hersir's requests, one per step of a turn.
pub const ID_INITIALIZE: i64 = 1;
pub const ID_START: i64 = 2;
pub const ID_RESUME: i64 = 3;
pub const ID_TURN: i64 = 4;
pub const ID_LIMITS: i64 = 5;
pub const ID_INTERRUPT: i64 = 6;
/// `turn/start` again, without the effort the app server refused.
pub const ID_TURN_AGAIN: i64 = 7;
/// The first `model/list` of `kinds::codex::probe`; each further page counts up from it.
pub const ID_MODELS: i64 = 8;
/// The first id of a message written during the answer (`turn/steer`): each its own, counting up.
pub const ID_STEER: i64 = 100;

/// The key of the app server's rate limit snapshot in `ChatEvent::Limits`'s `info` (`gizai_core::limits::CODEX_SNAPSHOT`).
pub const LIMITS_KEY: &str = "codexRateLimits";

/// What Codex's tool calls read as in the chat: a command, a file change, a web search.
pub const SHELL: &str = "Shell";
pub const EDIT: &str = "Edit";
pub const WEB_SEARCH: &str = "WebSearch";
/// A permissions question (`item/permissions/requestApproval`): more folders or the network for the turn.
pub const PERMISSIONS: &str = "Permissions";

/// The line an answer fails with when Codex says you aren't signed in.
pub fn sign_in_line() -> String {
    format!("Not signed in: run `{}` in a terminal, then try again.", crate::kinds::codex::LOGIN)
}

/// The version in the app server's answer to `initialize`: its `userAgent` is `<client>/<version> (<system>) …`.
pub fn user_agent_version(result: &Value) -> Option<String> {
    let ua = result.get("userAgent").and_then(Value::as_str)?;
    let first = ua.split_whitespace().next()?;
    let v = first.split_once('/')?.1.trim();
    (!v.is_empty() && v.chars().next().is_some_and(|c| c.is_ascii_digit())).then(|| v.to_string())
}

/// Hersir's tool among an MCP call's server and tool, as `mcp__hersir__<tool>`; any other as `mcp__<server>__<tool>`.
pub fn mcp_tool_name(server: &str, tool: &str) -> String {
    format!("mcp__{server}__{tool}")
}

/// Where the conversation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Initializing,
    Opening,
    Prompting,
    Done,
}

/// What kind of question waits, which decides its answer's shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`: a `decision`.
    Decision,
    /// `item/permissions/requestApproval`: the permissions granted, and for how long.
    Permissions,
    /// `mcpServer/elicitation/request` of another MCP server's tool: an `action`.
    Elicitation,
    /// Version 1's `execCommandApproval` and `applyPatchApproval`: a `decision` in its own words.
    Legacy,
}

/// A question that waits for its answer: its JSON-RPC id as the app server sent it, its kind, and for a permissions question
/// what it asked for.
#[derive(Debug, Clone)]
struct Question {
    id: Value,
    ask: Ask,
    permissions: Value,
}

/// A tool call of the answer: its name as Hersir reads it, its input, and whether its `ToolUse` and its result were given.
#[derive(Debug, Clone, Default)]
struct Call {
    name: String,
    input: Value,
    used: bool,
    ended: bool,
}

/// The answer's own tokens: input (cache reads among them), the part read from the cache, and output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Tokens {
    input: i64,
    cached: i64,
    output: i64,
}

impl Tokens {
    /// A `TokenUsageBreakdown`'s tokens.
    fn of(b: &Value) -> Tokens {
        let n = |k: &str| b.get(k).and_then(Value::as_i64).unwrap_or(0).max(0);
        Tokens { input: n("inputTokens"), cached: n("cachedInputTokens"), output: n("outputTokens") }
    }
}

/// HT-108: what a card's run adds to its thread and turn (`CodexWire::for_run`), in place of `codex exec`'s `-c`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunSandbox {
    /// Folders outside the worktree the run may write: what a commit writes in the repository's git folder (never its
    /// `config` or `hooks`, GA-263), the agent's read and change folders and the run's temp folder. Absolute paths.
    pub writable_roots: Vec<String>,
    /// The sandbox lets the network out (for fetches and pushes).
    pub network: bool,
    /// Web search as the agent's Web switch was saved: `live`, else `disabled`.
    pub web_search: bool,
    /// Variables Codex sets in the environment of the commands it runs (`shell_environment_policy.set`): the git settings of
    /// the agent's own push, which a policy that leaves out names with KEY in them would otherwise drop.
    pub env: Vec<(String, String)>,
}

/// The app server conversation of one turn (`Wire`). See the module's own text.
#[derive(Debug, Clone)]
pub struct CodexWire {
    turn: Turn,
    /// HT-108: a card's run: its sandbox, web search and shell environment (`for_run`). None: a chat turn.
    run: Option<RunSandbox>,
    /// A finished run's log, read again: nothing is written, and the turn isn't known.
    reader: bool,
    stage: Stage,
    thread: Option<String>,
    turn_id: Option<String>,
    model: String,
    /// The thread is open, and its `Init` waits for the status of Hersir's MCP server (`mcpServer/startupStatus/updated`).
    init_due: bool,
    /// Hersir's MCP server: None while its status isn't known, else whether it started.
    mcp_ok: Option<bool>,
    /// `turn/start` went with an effort (`ID_TURN`): when the app server refuses it, the turn starts again without.
    effort_sent: bool,
    questions: BTreeMap<String, Question>,
    /// The text block being written: its item id and its text.
    block: Option<(String, String)>,
    /// The text blocks since the last tool call: the answer's result.
    since_tool: Vec<String>,
    thinking: bool,
    calls: BTreeMap<String, Call>,
    /// The thread's total tokens as the app server last gave them (`thread/tokenUsage/updated`'s `total`).
    total: Option<Tokens>,
    own: Tokens,
    /// How full the context is: the last call's tokens, and the model's window.
    context: Option<i64>,
    window: Option<i64>,
    /// The last error the app server gave up on (`error` without `willRetry`), for a turn that failed without one.
    error: Option<Value>,
    /// The ids of the app server's own requests Hersir answered already (A5), so a line read twice answers once.
    answered: HashSet<String>,
    version: Option<String>,
    /// Messages written during the answer that wait for the app server's answer to their `turn/steer`, by request id.
    steers: BTreeMap<i64, (String, String)>,
    /// Messages written before the turn's id was known: they go in once it is.
    held: Vec<(String, String)>,
    next_steer: i64,
}

impl CodexWire {
    /// The wire of `turn`.
    pub fn new(turn: Turn) -> CodexWire {
        CodexWire {
            turn, run: None, reader: false, stage: Stage::Initializing, thread: None, turn_id: None, model: String::new(), init_due: false,
            mcp_ok: None, effort_sent: false, questions: BTreeMap::new(), block: None, since_tool: vec![], thinking: false,
            calls: BTreeMap::new(), total: None, own: Tokens::default(), context: None, window: None, error: None,
            answered: HashSet::new(), version: None, steers: BTreeMap::new(), held: vec![], next_steer: ID_STEER,
        }
    }

    /// The wire that reads a finished run's log again: it writes nothing and knows no turn, so it goes by the ids of Hersir's
    /// requests (`ID_*`).
    pub fn reader() -> CodexWire {
        CodexWire { reader: true, ..CodexWire::new(Turn::default()) }
    }

    /// HT-108: the wire of a card's run: `turn` (no MCP server, no instructions) in the run's `sandbox`.
    pub fn for_run(turn: Turn, sandbox: RunSandbox) -> CodexWire {
        CodexWire { run: Some(sandbox), ..CodexWire::new(turn) }
    }

    /// Whether it reads a finished run's log again (`reader`).
    pub fn is_reader(&self) -> bool {
        self.reader
    }

    /// The app server's version, once it answered `initialize` (`user_agent_version`).
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    fn request(id: i64, method: &str, params: Value) -> String {
        format!("{}\n", json!({"id": id, "method": method, "params": params}))
    }

    fn notification(method: &str) -> String {
        format!("{}\n", json!({"method": method}))
    }

    /// The `initialize` request.
    pub fn initialize() -> String {
        Self::request(ID_INITIALIZE, "initialize", json!({"clientInfo": {"name": "hersir", "version": env!("CARGO_PKG_VERSION")}}))
    }

    /// The thread's settings of Hersir's: what may run without a question, the sandbox, and Hersir's MCP server for this thread
    /// only, its tools without a question (A5). HT-108: a card's run's web search and shell environment, as dotted keys of the
    /// thread's `config` (`run_config`).
    fn settings(&self) -> serde_json::Map<String, Value> {
        let mut servers = serde_json::Map::new();
        for m in &self.turn.mcp {
            let env: serde_json::Map<String, Value> = m.env.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            let mut server = json!({"command": m.command, "args": m.args, "env": env});
            if crate::mcp_run::is_hersir(&m.name) {
                server["default_tools_approval_mode"] = json!("approve");
            }
            servers.insert(m.name.clone(), server);
        }
        let mut p = serde_json::Map::new();
        p.insert("cwd".into(), json!(self.turn.cwd.display().to_string()));
        p.insert("approvalPolicy".into(), json!("on-request"));
        p.insert("sandbox".into(), json!("workspace-write"));
        let mut config = serde_json::Map::new();
        if !servers.is_empty() {
            config.insert("mcp_servers".into(), Value::Object(servers));
        }
        if let Some(run) = &self.run {
            config.extend(run_config(run));
        }
        if !config.is_empty() {
            p.insert("config".into(), Value::Object(config));
        }
        if let Some(m) = self.turn.model.as_ref().filter(|m| !m.trim().is_empty()) {
            p.insert("model".into(), json!(m.trim()));
        }
        p
    }

    /// After `initialize`: the thread, new or the turn's own again.
    fn open_thread(&mut self, out: &mut Out) {
        self.stage = Stage::Opening;
        out.write.push(Self::notification("initialized"));
        let mut p = self.settings();
        match self.turn.session.clone().filter(|s| !s.trim().is_empty()) {
            Some(s) => {
                p.insert("threadId".into(), json!(s));
                out.write.push(Self::request(ID_RESUME, "thread/resume", Value::Object(p)));
            }
            None => {
                if let Some(i) = self.turn.instructions.as_ref().filter(|i| !i.trim().is_empty()) {
                    p.insert("developerInstructions".into(), json!(i));
                }
                if self.turn.ephemeral {
                    p.insert("ephemeral".into(), json!(true));
                }
                out.write.push(Self::request(ID_START, "thread/start", Value::Object(p)));
            }
        }
    }

    /// The thread is open: the turn starts, and the plan's limits are asked once. Its `Init` waits for the status of Hersir's
    /// MCP server when there is one and it isn't known yet.
    fn opened(&mut self, out: &mut Out, thread: String, result: &Value) {
        self.model = result.get("model").and_then(Value::as_str).map(str::to_string)
            .or_else(|| self.turn.model.clone()).unwrap_or_default();
        self.thread = Some(thread);
        self.init_due = true;
        if self.turn.mcp.is_empty() || self.mcp_ok.is_some() {
            self.init(out);
        }
        if self.reader {
            return;
        }
        self.stage = Stage::Prompting;
        self.start_turn(out, ID_TURN);
        out.write.push(Self::request(ID_LIMITS, "account/rateLimits/read", Value::Null));
    }

    /// `turn/start` (`ID_TURN`, with the effort) or again without it (`ID_TURN_AGAIN`). HT-108: a card's run's with its sandbox
    /// policy (`sandbox_policy`), which holds for a new thread and a continued one alike.
    fn start_turn(&mut self, out: &mut Out, id: i64) {
        let mut p = json!({
            "threadId": self.thread.clone().unwrap_or_default(),
            "input": [{"type": "text", "text": self.turn.prompt}],
        });
        let effort = self.turn.effort.as_deref().map(str::trim).filter(|e| !e.is_empty()).map(crate::kinds::codex::effort);
        self.effort_sent = id == ID_TURN && effort.is_some();
        if let (true, Some(e)) = (id == ID_TURN, effort) {
            p["effort"] = json!(e);
        }
        if let Some(run) = &self.run {
            p["sandboxPolicy"] = sandbox_policy(run);
        }
        out.write.push(Self::request(id, "turn/start", p));
    }

    /// The turn hears of the thread once (`ChatEvent::Init`): its id, the model, and whether Hersir's MCP server started.
    fn init(&mut self, out: &mut Out) {
        if !self.init_due {
            return;
        }
        self.init_due = false;
        out.events.push(ChatEvent::Init {
            session_id: self.thread.clone().unwrap_or_default(), model: self.model.clone(),
            mcp_status: (!self.turn.mcp.is_empty()).then(|| if self.mcp_ok == Some(false) { "failed" } else { "connected" }.to_string()),
        });
    }

    /// The turn fails with `text`: the result says so, and stdin closes so the app server exits.
    fn fail(&mut self, out: &mut Out, text: String) {
        self.end_block(out);
        self.init(out);
        self.stage = Stage::Done;
        out.events.push(self.result(true, "error".into(), text));
        out.close = true;
    }

    fn result(&self, is_error: bool, subtype: String, text: String) -> ChatEvent {
        ChatEvent::Result {
            is_error, subtype, text, cost_usd: None, input_tokens: self.own.input, output_tokens: self.own.output,
            num_turns: if is_error && self.own == Tokens::default() { 0 } else { 1 }, cache_read_tokens: self.own.cached,
            context_window: self.window,
        }
    }

    /// An error as the answer's text: the sign-in line when Codex says you aren't signed in.
    fn error_text(error: &Value) -> String {
        let message = error.get("message").and_then(Value::as_str).unwrap_or("").trim();
        let info = error.get("codexErrorInfo").or_else(|| error.pointer("/data/codexErrorInfo")).cloned().unwrap_or(Value::Null);
        let lower = message.to_ascii_lowercase();
        if info.as_str() == Some("unauthorized")
            || ["not logged in", "not signed in", "codex login", "authentication required", "unauthorized", "401"].iter().any(|m| lower.contains(m)) {
            return sign_in_line();
        }
        let details = error.get("additionalDetails").and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty() && !message.contains(d));
        match (message.is_empty(), details) {
            (false, None) => message.to_string(),
            (false, Some(d)) => format!("{message}: {d}"),
            (true, Some(d)) => d.to_string(),
            (true, None) => match info {
                Value::String(s) => s,
                Value::Null => format!("error {}", error.get("code").and_then(Value::as_i64).unwrap_or(0)),
                other => other.to_string(),
            },
        }
    }

    /// The text block being written ends: its text as a `Text`.
    fn end_block(&mut self, out: &mut Out) {
        if let Some((_, text)) = self.block.take() && !text.is_empty() {
            self.since_tool.push(text.clone());
            out.events.push(ChatEvent::Text { text });
        }
    }

    /// A text block of item `id` is being written: a new one starts unless it is that item's.
    fn block_of(&mut self, out: &mut Out, id: &str) {
        if !matches!(&self.block, Some((b, _)) if b == id) {
            self.end_block(out);
            self.block = Some((id.to_string(), String::new()));
            out.events.push(ChatEvent::BlockStart);
        }
    }

    /// A response to one of Hersir's requests.
    fn response(&mut self, out: &mut Out, id: i64, v: &Value) {
        let error = v.get("error").filter(|e| !e.is_null());
        let result = v.get("result").cloned().unwrap_or(Value::Null);
        match id {
            ID_INITIALIZE => {
                if let Some(e) = error {
                    return self.fail(out, Self::error_text(e));
                }
                self.version = user_agent_version(&result);
                if !self.reader {
                    self.open_thread(out);
                }
            }
            ID_START | ID_RESUME => {
                if let Some(e) = error {
                    let text = Self::error_text(e);
                    // No Init: the chat starts a new session with a hand-over (`chat::attempt_once`'s caller)
                    self.end_block(out);
                    self.stage = Stage::Done;
                    out.events.push(self.result(true, "error".into(), if id == ID_START { text } else { format!("the session couldn't be resumed: {text}") }));
                    out.close = true;
                    return;
                }
                let thread = result.pointer("/thread/id").and_then(Value::as_str).map(str::to_string)
                    .or_else(|| self.turn.session.clone()).unwrap_or_default();
                self.opened(out, thread, &result);
            }
            ID_TURN | ID_TURN_AGAIN => {
                if let Some(e) = error {
                    if id == ID_TURN && self.effort_sent && !self.reader {
                        // An effort the model doesn't take: the turn goes on with the model's own
                        out.events.push(ChatEvent::Other { raw_type: "effort_refused".into() });
                        return self.start_turn(out, ID_TURN_AGAIN);
                    }
                    return self.fail(out, Self::error_text(e));
                }
                if let Some(t) = result.pointer("/turn/id").and_then(Value::as_str) {
                    self.turn_id = Some(t.to_string());
                }
                self.steer_held(out);
            }
            ID_LIMITS => match result.get("rateLimits").filter(|r| r.is_object()) {
                Some(r) => out.events.push(ChatEvent::Limits { info: json!({LIMITS_KEY: r}) }),
                // Not signed in, or an API key: no plan limits
                None => out.events.push(ChatEvent::Other { raw_type: "rate_limits_unknown".into() }),
            },
            n if n >= ID_STEER => match self.steers.remove(&n) {
                Some((uuid, text)) if error.is_none() => out.events.push(ChatEvent::Replayed { uuid: Some(uuid), text }),
                // The turn had ended, or takes no steering: the message waits for the next answer
                _ => out.events.push(ChatEvent::Other { raw_type: "steer_refused".into() }),
            },
            _ => out.events.push(ChatEvent::Other { raw_type: "response".into() }),
        }
    }

    /// The messages written before the turn's id was known go in now.
    fn steer_held(&mut self, out: &mut Out) {
        for (uuid, text) in std::mem::take(&mut self.held) {
            if let Some(line) = self.steer(&uuid, &text) {
                out.write.push(line);
            }
        }
    }

    /// The `turn/steer` that writes `text` into the turn under way.
    fn steer(&mut self, uuid: &str, text: &str) -> Option<String> {
        let (thread, turn) = (self.thread.clone()?, self.turn_id.clone()?);
        let id = self.next_steer;
        self.next_steer += 1;
        self.steers.insert(id, (uuid.to_string(), text.to_string()));
        Some(Self::request(id, "turn/steer", json!({
            "threadId": thread, "expectedTurnId": turn, "input": [{"type": "text", "text": text}], "clientUserMessageId": uuid,
        })))
    }

    /// A request of the app server's own: a question whether something may run, or one Hersir answers itself.
    fn server_request(&mut self, out: &mut Out, id: &Value, method: &str, params: &Value) {
        let key = id_key(id);
        let first = !self.reader && self.answered.insert(key.clone());
        let reply = |out: &mut Out, result: Value| if first { out.write.push(format!("{}\n", json!({"id": id, "result": result}))) };
        let item = params.get("itemId").and_then(Value::as_str).unwrap_or_default().to_string();
        let known = self.calls.get(&item).cloned();
        let (ask, tool, input) = match method {
            "item/commandExecution/requestApproval" => {
                let mut input = json!({});
                for k in ["command", "cwd", "reason"] {
                    if let Some(x) = params.get(k).filter(|x| !x.is_null()) {
                        input[k] = x.clone();
                    }
                }
                if input.get("command").is_none() && let Some(c) = known.as_ref().and_then(|c| c.input.get("command")) {
                    input["command"] = c.clone();
                }
                (Ask::Decision, SHELL.to_string(), input)
            }
            "item/fileChange/requestApproval" => {
                let mut input = known.as_ref().map(|c| c.input.clone()).filter(Value::is_object).unwrap_or_else(|| json!({}));
                for k in ["reason", "grantRoot"] {
                    if let Some(x) = params.get(k).filter(|x| !x.is_null()) {
                        input[k] = x.clone();
                    }
                }
                (Ask::Decision, EDIT.to_string(), input)
            }
            "item/permissions/requestApproval" => {
                let mut input = json!({"permissions": params.get("permissions").cloned().unwrap_or(json!({}))});
                if let Some(r) = params.get("reason").filter(|r| !r.is_null()) {
                    input["reason"] = r.clone();
                }
                (Ask::Permissions, PERMISSIONS.to_string(), input)
            }
            "execCommandApproval" => {
                let input = json!({"command": params.get("command").cloned().unwrap_or(Value::Null), "cwd": params.get("cwd").cloned().unwrap_or(Value::Null)});
                (Ask::Legacy, SHELL.to_string(), input)
            }
            "applyPatchApproval" => (Ask::Legacy, EDIT.to_string(), json!({"changes": params.get("fileChanges").cloned().unwrap_or(Value::Null)})),
            "mcpServer/elicitation/request" => {
                let server = params.get("serverName").and_then(Value::as_str).unwrap_or_default();
                // A5: Hersir's own tools need no question
                if crate::mcp_run::is_hersir(server) {
                    reply(out, json!({"action": "accept", "content": null}));
                    out.events.push(ChatEvent::Other { raw_type: method.into() });
                    return;
                }
                let meta = params.get("_meta").cloned().unwrap_or(Value::Null);
                let approval = ["codex_approval_kind", "approval_kind", "kind"].iter()
                    .filter_map(|k| meta.get(*k).and_then(Value::as_str)).any(|k| k.contains("tool"));
                if !approval {
                    // A form Hersir can't show: declined
                    reply(out, json!({"action": "decline", "content": null}));
                    out.events.push(ChatEvent::Other { raw_type: method.into() });
                    return;
                }
                let tool = ["tool_name", "toolName", "tool"].iter().find_map(|k| meta.get(*k).and_then(Value::as_str))
                    .map(|t| mcp_tool_name(server, t)).unwrap_or_else(|| format!("mcp__{server}"));
                let message = params.get("message").cloned().unwrap_or(Value::Null);
                (Ask::Elicitation, tool, json!({"message": message, "arguments": meta.get("tool_params").or_else(|| meta.get("arguments")).cloned().unwrap_or(Value::Null)}))
            }
            "item/tool/requestUserInput" => {
                // The model's own questions to you: Hersir shows no form, so it gets no answers
                reply(out, json!({"answers": {}}));
                out.events.push(ChatEvent::Other { raw_type: method.into() });
                return;
            }
            _ => {
                if first {
                    out.write.push(format!("{}\n", json!({"id": id, "error": {"code": -32601, "message": format!("Hersir doesn't take {method}")}})));
                }
                out.events.push(ChatEvent::Other { raw_type: method.into() });
                return;
            }
        };
        // A5: a question about Hersir's own tool is answered at once and never shown
        if crate::mcp_run::hersir_tool(&tool).is_some() {
            if first {
                out.write.push(answer_line(&Question { id: id.clone(), ask, permissions: Value::Null }, Pick::Allow));
            }
            return;
        }
        let permissions = params.get("permissions").cloned().unwrap_or(Value::Null);
        // Always allow: for the rest of the session; an MCP server's tool approval offers Allow and Deny only
        let suggestions = if ask == Ask::Elicitation { vec![] } else { vec![json!({"decision": "acceptForSession"})] };
        self.questions.insert(key.clone(), Question { id: id.clone(), ask, permissions });
        out.events.push(ChatEvent::PermissionAsk { request_id: key, tool, input, suggestions });
    }

    /// A notification.
    fn notification_in(&mut self, out: &mut Out, method: &str, p: &Value) {
        match method {
            "item/agentMessage/delta" => {
                self.init(out);
                self.thinking = false;
                let id = p.get("itemId").and_then(Value::as_str).unwrap_or_default().to_string();
                let delta = p.get("delta").and_then(Value::as_str).unwrap_or_default();
                self.block_of(out, &id);
                if let Some((_, t)) = &mut self.block {
                    t.push_str(delta);
                }
                if !delta.is_empty() {
                    out.events.push(ChatEvent::Delta { text: delta.to_string() });
                }
            }
            "item/started" | "item/completed" => {
                self.init(out);
                let item = p.get("item").cloned().unwrap_or(Value::Null);
                self.item(out, method == "item/started", &item);
            }
            "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" | "item/reasoning/summaryPartAdded" => {
                if !self.thinking {
                    self.end_block(out);
                    self.thinking = true;
                    out.events.push(ChatEvent::ThinkingStart);
                }
            }
            "thread/tokenUsage/updated" => {
                let u = p.get("tokenUsage").cloned().unwrap_or(Value::Null);
                if let Some(w) = u.get("modelContextWindow").and_then(Value::as_i64).filter(|w| *w > 0) {
                    self.window = Some(w);
                }
                let last = u.get("last").map(Tokens::of).unwrap_or_default();
                let total = u.get("total").map(Tokens::of);
                // the turn's own: what the total grew by since the last update; the first update of the process counts its last call
                let grew = match (self.total, total) {
                    (Some(was), Some(now)) => Tokens { input: (now.input - was.input).max(0), cached: (now.cached - was.cached).max(0),
                                                        output: (now.output - was.output).max(0) },
                    (None, _) => last,
                    (Some(_), None) => Tokens::default(),
                };
                if total.is_some() {
                    self.total = total;
                }
                self.own = Tokens { input: self.own.input + grew.input, cached: self.own.cached + grew.cached, output: self.own.output + grew.output };
                match u.pointer("/last/totalTokens").and_then(Value::as_i64).filter(|t| *t > 0) {
                    Some(t) => {
                        self.context = Some(t);
                        out.events.push(ChatEvent::Context { tokens: t });
                    }
                    None => out.events.push(ChatEvent::Other { raw_type: method.into() }),
                }
            }
            "account/rateLimits/updated" => match p.get("rateLimits").filter(|r| r.is_object()) {
                Some(r) => out.events.push(ChatEvent::Limits { info: json!({LIMITS_KEY: r}) }),
                None => out.events.push(ChatEvent::Other { raw_type: method.into() }),
            },
            "mcpServer/startupStatus/updated" => {
                let ours = p.get("name").and_then(Value::as_str).is_some_and(crate::mcp_run::is_hersir);
                let of_thread = p.get("threadId").and_then(Value::as_str).is_none_or(|t| self.thread.as_deref().is_none_or(|own| own == t));
                if ours && of_thread {
                    match p.get("status").and_then(Value::as_str) {
                        Some("ready") => self.mcp_ok = Some(true),
                        Some("failed") | Some("cancelled") => self.mcp_ok = Some(false),
                        _ => {}
                    }
                    if self.mcp_ok.is_some() && self.thread.is_some() {
                        self.init(out);
                    }
                }
                out.events.push(ChatEvent::Other { raw_type: method.into() });
            }
            "turn/started" => {
                if let Some(t) = p.pointer("/turn/id").and_then(Value::as_str) && self.turn_id.is_none() {
                    self.turn_id = Some(t.to_string());
                    self.steer_held(out);
                }
                out.events.push(ChatEvent::Other { raw_type: method.into() });
            }
            "turn/completed" => self.completed(out, p),
            "error" => {
                if p.get("willRetry").and_then(Value::as_bool) == Some(true) {
                    out.events.push(ChatEvent::Retrying);
                } else {
                    self.error = p.get("error").cloned();
                    out.events.push(ChatEvent::Other { raw_type: method.into() });
                }
            }
            "thread/compacted" => out.events.push(ChatEvent::Compacted),
            "serverRequest/resolved" => {
                // a question the app server no longer waits for (the turn moved on): it goes from the chat's list with the turn
                if let Some(r) = p.get("requestId") {
                    self.questions.remove(&id_key(r));
                }
                out.events.push(ChatEvent::Other { raw_type: method.into() });
            }
            other => out.events.push(ChatEvent::Other { raw_type: other.to_string() }),
        }
    }

    /// An item starts (`first`) or is done: text, reasoning, a tool call, compacting.
    fn item(&mut self, out: &mut Out, first: bool, item: &Value) {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or_default();
        let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        if kind != "reasoning" {
            self.thinking = false;
        }
        match kind {
            "agentMessage" => {
                self.block_of(out, &id);
                if !first {
                    // the item's own text counts: deltas may have been left out
                    if let (Some((_, t)), Some(full)) = (&mut self.block, item.get("text").and_then(Value::as_str)) {
                        *t = full.to_string();
                    }
                    self.end_block(out);
                }
            }
            "reasoning" => {
                if first && !self.thinking {
                    self.end_block(out);
                    self.thinking = true;
                    out.events.push(ChatEvent::ThinkingStart);
                }
            }
            "contextCompaction" => out.events.push(if first { ChatEvent::Compacting } else { ChatEvent::Compacted }),
            "commandExecution" | "fileChange" | "mcpToolCall" | "webSearch" | "dynamicToolCall" | "imageView" => self.tool(out, first, kind, &id, item),
            "" => out.events.push(ChatEvent::Other { raw_type: "item".into() }),
            other => out.events.push(ChatEvent::Other { raw_type: other.to_string() }),
        }
    }

    /// A tool call starts (`ToolStart`, `ToolUse`) or ends (`ToolResult`).
    fn tool(&mut self, out: &mut Out, first: bool, kind: &str, id: &str, item: &Value) {
        self.end_block(out);
        let fresh = !self.calls.contains_key(id);
        let mut call = self.calls.remove(id).unwrap_or_default();
        let s = |k: &str| item.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let (name, input) = match kind {
            "commandExecution" => (SHELL.to_string(), json!({"command": s("command"), "cwd": s("cwd")})),
            "fileChange" => (EDIT.to_string(), json!({"changes": item.get("changes").and_then(Value::as_array).into_iter().flatten()
                .map(|c| json!({"path": c.get("path").cloned().unwrap_or(Value::Null), "kind": c.get("kind").cloned().unwrap_or(Value::Null)}))
                .collect::<Vec<_>>()})),
            "mcpToolCall" => (mcp_tool_name(&s("server"), &s("tool")), item.get("arguments").cloned().filter(|a| !a.is_null()).unwrap_or(json!({}))),
            "webSearch" => (WEB_SEARCH.to_string(), json!({"query": s("query")})),
            "imageView" => ("ViewImage".to_string(), json!({"path": s("path")})),
            _ => (s("tool"), item.get("arguments").cloned().filter(|a| !a.is_null()).unwrap_or(json!({}))),
        };
        if call.name.is_empty() {
            call.name = name;
        }
        if call.input.is_null() || call.input == json!({}) {
            call.input = input;
        }
        if fresh {
            self.since_tool.clear();
            out.events.push(ChatEvent::ToolStart { id: id.to_string(), name: call.name.clone() });
        }
        if !call.used {
            call.used = true;
            out.events.push(ChatEvent::ToolUse { id: id.to_string(), name: call.name.clone(), input: call.input.clone() });
        }
        if !first && !call.ended {
            call.ended = true;
            let status = item.get("status").and_then(Value::as_str).unwrap_or("completed");
            let failed = matches!(status, "failed" | "declined") || item.get("success").and_then(Value::as_bool) == Some(false);
            out.events.push(ChatEvent::ToolResult { tool_use_id: id.to_string(), is_error: failed, text: tool_text(kind, item) });
        }
        self.calls.insert(id.to_string(), call);
    }

    /// `turn/completed`: the answer's result.
    fn completed(&mut self, out: &mut Out, p: &Value) {
        self.end_block(out);
        self.init(out);
        self.stage = Stage::Done;
        let turn = p.get("turn").cloned().unwrap_or(Value::Null);
        let status = turn.get("status").and_then(Value::as_str).unwrap_or("completed");
        let event = match status {
            "completed" => self.result(false, "success".into(), self.since_tool.join("\n\n")),
            "interrupted" => self.result(true, "cancelled".into(), "stopped".into()),
            _ => {
                let error = turn.get("error").filter(|e| !e.is_null()).cloned().or_else(|| self.error.clone());
                let text = error.as_ref().map(Self::error_text).unwrap_or_else(|| "the turn failed".into());
                let subtype = error.as_ref().and_then(|e| e.get("codexErrorInfo")).and_then(Value::as_str).unwrap_or("error").to_string();
                self.result(true, subtype, text)
            }
        };
        out.events.push(event);
        out.close = true;
    }
}

/// HT-108: a card's run's keys in the thread's `config`, each a dotted path into Codex's settings, as `-c` took them, so only that
/// one value changes: `web_search` (`live` or `disabled`), and `shell_environment_policy.set.<name>` for each variable of
/// `RunSandbox::env`.
pub fn run_config(run: &RunSandbox) -> serde_json::Map<String, Value> {
    let mut c = serde_json::Map::new();
    c.insert("web_search".into(), json!(if run.web_search { "live" } else { "disabled" }));
    for (name, value) in &run.env {
        c.insert(format!("shell_environment_policy.set.{name}"), json!(value));
    }
    c
}

/// HT-108: a card's run's sandbox policy in `turn/start` (`sandboxPolicy`): `workspaceWrite`, which writes the worktree, plus
/// `RunSandbox::writable_roots`, and the network as `RunSandbox::network` says.
pub fn sandbox_policy(run: &RunSandbox) -> Value {
    json!({"type": "workspaceWrite", "writableRoots": run.writable_roots, "networkAccess": run.network})
}

/// A JSON-RPC id as the key of a question (`ChatEvent::PermissionAsk::request_id`): a string as it is, a number in digits.
fn id_key(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A finished tool call's result as text.
fn tool_text(kind: &str, item: &Value) -> String {
    match kind {
        "commandExecution" => {
            let output = item.get("aggregatedOutput").and_then(Value::as_str).unwrap_or_default().to_string();
            match item.get("exitCode").and_then(Value::as_i64) {
                Some(code) if code != 0 && output.trim().is_empty() => format!("exit code {code}"),
                _ => output,
            }
        }
        "fileChange" => item.get("changes").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|c| c.get("path").and_then(Value::as_str)).map(|p| format!("Changed {p}")).collect::<Vec<_>>().join("\n"),
        "mcpToolCall" => {
            if let Some(e) = item.pointer("/error/message").and_then(Value::as_str) {
                return e.to_string();
            }
            item.pointer("/result/content").and_then(Value::as_array).into_iter().flatten()
                .filter_map(|c| c.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n")
        }
        "webSearch" => item.get("query").and_then(Value::as_str).unwrap_or_default().to_string(),
        _ => item.get("contentItems").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|c| c.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
    }
}

/// Which answer a question gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Allow,
    Always,
    Deny,
    Cancel,
}

/// The response to the question `q`, in the shape of its kind.
fn answer_line(q: &Question, pick: Pick) -> String {
    let result = match q.ask {
        Ask::Decision => json!({"decision": match pick {
            Pick::Allow => "accept", Pick::Always => "acceptForSession", Pick::Deny => "decline", Pick::Cancel => "cancel",
        }}),
        Ask::Legacy => json!({"decision": match pick {
            Pick::Allow => "approved", Pick::Always => "approved_for_session", Pick::Deny => "denied", Pick::Cancel => "abort",
        }}),
        Ask::Permissions => match pick {
            Pick::Allow => json!({"permissions": q.permissions, "scope": "turn"}),
            Pick::Always => json!({"permissions": q.permissions, "scope": "session"}),
            Pick::Deny | Pick::Cancel => json!({"permissions": {}, "scope": "turn"}),
        },
        Ask::Elicitation => json!({"action": match pick {
            Pick::Allow | Pick::Always => "accept", Pick::Deny => "decline", Pick::Cancel => "cancel",
        }, "content": null}),
    };
    format!("{}\n", json!({"id": q.id, "result": result}))
}

impl Wire for CodexWire {
    fn open(&mut self) -> Vec<String> {
        if self.reader { vec![] } else { vec![Self::initialize()] }
    }

    fn line(&mut self, line: &str) -> Out {
        let mut out = Out::default();
        let line = line.trim();
        if line.is_empty() {
            return out;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            out.events.push(ChatEvent::Other { raw_type: "invalid".into() });
            return out;
        };
        let method = v.get("method").and_then(Value::as_str);
        let id = v.get("id").filter(|i| !i.is_null());
        let params = v.get("params").cloned().unwrap_or(Value::Null);
        match (method, id) {
            (Some(m), Some(id)) => self.server_request(&mut out, &id.clone(), m, &params),
            (Some(m), None) => self.notification_in(&mut out, m, &params),
            (None, Some(id)) => match id.as_i64() {
                Some(n) => self.response(&mut out, n, &v),
                None => out.events.push(ChatEvent::Other { raw_type: "response".into() }),
            },
            (None, None) => out.events.push(ChatEvent::Other { raw_type: "unknown".into() }),
        }
        if self.reader {
            out.write.clear();
            out.close = false;
        }
        out
    }

    fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String> {
        let q = self.questions.remove(request_id)?;
        let pick = match answer {
            Answer::Allow { updated_permissions } if updated_permissions.is_empty() => Pick::Allow,
            Answer::Allow { .. } => Pick::Always,
            Answer::Deny { .. } => Pick::Deny,
        };
        Some(answer_line(&q, pick))
    }

    /// A message during the answer goes in with `turn/steer`; one written before the turn's id is known waits for it (an empty
    /// line now). None once the turn is over: the message waits for the next answer.
    fn say(&mut self, uuid: &str, text: &str) -> Option<String> {
        if self.reader || matches!(self.stage, Stage::Done) {
            return None;
        }
        if self.turn_id.is_none() {
            self.held.push((uuid.to_string(), text.to_string()));
            return Some(String::new());
        }
        self.steer(uuid, text)
    }

    fn stop(&mut self) -> Vec<String> {
        if self.reader || self.stage == Stage::Done {
            return vec![];
        }
        let mut lines: Vec<String> = std::mem::take(&mut self.questions).values().map(|q| answer_line(q, Pick::Cancel)).collect();
        if let (Some(thread), Some(turn)) = (&self.thread, &self.turn_id) && self.stage == Stage::Prompting {
            lines.insert(0, Self::request(ID_INTERRUPT, "turn/interrupt", json!({"threadId": thread, "turnId": turn})));
        }
        lines
    }

    fn finish(&mut self) -> Vec<ChatEvent> {
        let mut out = Out::default();
        self.end_block(&mut out);
        out.events
    }
}

/// HT-108: a card's run on Codex's app server (`cli::Parser::for_run`), or a finished one's log read again (`CodexWire::reader`):
/// the wire's events as the Run panel's (`stream::run_events`), and its lines as they are.
#[derive(Debug, Clone)]
pub struct RunWire(pub CodexWire);

impl Wire<crate::stream::RunEvent> for RunWire {
    fn open(&mut self) -> Vec<String> {
        self.0.open()
    }

    fn line(&mut self, line: &str) -> Out<crate::stream::RunEvent> {
        let Out { events, write, close } = self.0.line(line);
        Out { events: events.iter().flat_map(crate::stream::run_events).collect(), write, close }
    }

    fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String> {
        self.0.answer(request_id, answer)
    }

    fn say(&mut self, uuid: &str, text: &str) -> Option<String> {
        self.0.say(uuid, text)
    }

    fn stop(&mut self) -> Vec<String> {
        self.0.stop()
    }

    fn finish(&mut self) -> Vec<crate::stream::RunEvent> {
        self.0.finish().iter().flat_map(crate::stream::run_events).collect()
    }
}
