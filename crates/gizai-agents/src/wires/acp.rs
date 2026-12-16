//! HT-101: the Agent Client Protocol (ACP, version 1) as a wire (`wire::Wire`; docs/research/every-coding-cli.md, 4.8 and 7.2).
//! One process per turn, as with Claude Code: Hersir starts the CLI in its ACP mode (`opencode acp`, `grok agent stdio`, an
//! Other entry's own arguments) and talks JSON-RPC 2.0 with it on stdio, a line a message:
//!
//! - `initialize` (protocol version 1, no file or terminal abilities of Hersir's: the CLI uses its own), then `authenticate`
//!   when the kind names a method the CLI offers (`Habits::auth_method`);
//! - a new session (`session/new` with the turn's folder, Hersir's MCP server, the folders it reads when the CLI takes more
//!   (`additionalDirectories`), the instructions as a system prompt when the CLI takes one), or the turn's session again: `session/resume` where the CLI has it, else
//!   `session/load`, whose replay of the conversation is dropped;
//! - the model and the effort through `session/set_config_option`, for the session's options of category `model` and
//!   `thought_level`, one after the other;
//! - the prompt (`session/prompt`), with Hersir's instructions in front of it in a new session of a CLI that takes no system
//!   prompt; its answer's stop reason ends the turn (`ChatEvent::Result`), and stdin closes so the CLI exits. A turn that keeps
//!   no session (a board check, `Turn::ephemeral`) sends `session/close` and `session/delete` first, where the CLI has them.
//!
//! What the CLI tells meanwhile (`session/update`) becomes the chat's events: text as it is written (a new `messageId` starts a
//! block), thinking, tool calls and their results, how full the context is (`usage_update`), compacting. A question whether a
//! tool may run (`session/request_permission`) is a `ChatEvent::PermissionAsk` whose answer picks the option of its kind
//! (`Wire::answer`): Allow `allow_once`, Always allow `allow_always` (none: `allow_session`, then as Allow), Deny `reject_once`
//! (none: `abort`, then the outcome `cancelled`). A question about Hersir's own tool is answered by the wire at once (allow
//! once) and never shown (A5). Hersir's tool reads as `mcp__hersir__<tool>`, whatever the CLI calls it (`Habits::tool_name`).
//! Stop sends `session/cancel`, with `cancelled` for each question that waits. A message during an answer isn't something ACP
//! takes (`say`: None).
//!
//! Each request of Hersir's has an id of its own step (`ID_*`), so a response says what it answers, also when a finished
//! run's log is read again without the turn (`AcpWire::reader`).
//!
//! HT-104: the CLI's version is in its answer to `initialize` (`agent_version`): ACP's `agentInfo.version`, or, as Grok Build
//! 1.x gives it (it has no `agentInfo`), `_meta.agentVersion`.
//!
//! HT-107: what Antigravity adds to ACP in `_meta.antigravity` (`ANTIGRAVITY`). Its `initialize` says it takes a system
//! prompt (`agentCapabilities._meta.antigravity.systemPrompt.append`): Hersir's instructions then go in `_meta.antigravity`'s
//! `systemPrompt` (`{"append": …}`) with the session, new or again, not in front of the first prompt. It loads the tools of
//! the MCP servers a client gives it only when its model asks for them (`call_mcp_tool`): Hersir's own server is named in
//! `_meta.antigravity.eagerMcpServers`, so its tools are in the session from the start, as `mcp_hersir_<tool>`.
//!
//! HT-105: Muse Code's questions offer the options `allow_once`, `allow_session` and `abort`, outside ACP's own kinds: Always
//! allow picks `allow_session` where there is no `allow_always` (and offers the button for it), Deny picks `abort` where there is
//! no `reject_once` (`answer_line`). Its answer to a session without a login, -32000 "log in to Muse before opening a session",
//! is the sign-in line (`needs_sign_in`).
use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use crate::chat_stream::ChatEvent;
use crate::process::Answer;
use crate::wire::{Out, Turn, Wire};

/// The protocol version Hersir speaks.
pub const PROTOCOL_VERSION: i64 = 1;

/// HT-104: the CLI's version in its answer to `initialize` (`result`): ACP's `agentInfo.version`, else `_meta.agentVersion`, where
/// Grok Build 1.x puts it (1.0.112 has no `agentInfo`). None: it gives neither.
pub fn agent_version(result: &Value) -> Option<String> {
    ["/agentInfo/version", "/_meta/agentVersion"].iter()
        .filter_map(|p| result.pointer(p).and_then(Value::as_str))
        .map(str::trim).find(|v| !v.is_empty()).map(str::to_string)
}

/// The ids of Hersir's requests, one per step of a turn.
pub const ID_INITIALIZE: i64 = 1;
pub const ID_AUTHENTICATE: i64 = 2;
pub const ID_NEW: i64 = 3;
pub const ID_RESUME: i64 = 4;
pub const ID_LOAD: i64 = 5;
pub const ID_MODEL: i64 = 6;
pub const ID_EFFORT: i64 = 7;
pub const ID_PROMPT: i64 = 8;
pub const ID_CLOSE: i64 = 9;
pub const ID_DELETE: i64 = 10;

/// ACP's error code for a CLI that needs you to sign in first (`auth_required`).
pub const AUTH_REQUIRED: i64 = -32000;

/// HT-107: the key of Antigravity's additions to ACP in `_meta` (`initialize`'s `agentCapabilities._meta`, a session's `_meta`).
pub const ANTIGRAVITY: &str = "antigravity";

/// JSON-RPC's error code for a method the other side doesn't have.
const METHOD_NOT_FOUND: i64 = -32601;

/// What is a kind's own on the wire (`kinds::Row`): how you sign in, and how it names Hersir's tools.
#[derive(Debug, Clone, Copy)]
pub struct Habits {
    /// What to type in a terminal to sign in, like `opencode auth login` (`kinds::Row::login_hint`); None: the CLI's own docs say.
    pub login_hint: Option<&'static str>,
    /// The `authenticate` method the kind signs in with when the CLI offers it (Grok Build's cached login); None: none is sent.
    pub auth_method: Option<&'static str>,
    /// A tool call's name as Hersir reads it, from the name the CLI gives it and its input: Hersir's own tools as
    /// `mcp__hersir__<tool>` (`mcp_run::hersir_tool`), any other as it is.
    pub tool_name: fn(&str, &Value) -> String,
}

impl Habits {
    /// The line an answer fails with when the CLI says you aren't signed in.
    pub fn sign_in_line(&self) -> String {
        match self.login_hint {
            Some(h) => format!("Not signed in: run `{h}` in a terminal, then try again."),
            None => "Not signed in: sign in to this CLI in a terminal, as its own docs say, then try again.".into(),
        }
    }
}

/// An Other entry that speaks ACP (`kinds::acp`): nothing to type that Hersir knows, no `authenticate` method, and Hersir's tools
/// named in any of the usual ways (`tool_name`).
pub const ANY: Habits = Habits { login_hint: None, auth_method: None, tool_name };

/// Hersir's tool in a name the CLIs on ACP give a tool of the MCP server `hersir`, as `mcp__hersir__<tool>`: as Claude Code
/// names it (`mcp__hersir__<tool>`, through an adapter), Antigravity's `mcp_hersir_<tool>`, OpenCode's `hersir_<tool>`, and
/// `hersir.<tool>` or `hersir/<tool>`; a `use_tool` with the server and the tool in its input. Any other name as it is. HT-104:
/// Grok Build's own names (`hersir__<tool>`, also in `use_tool`'s `tool_name`) are its kind's (`kinds::grok::tool_name`).
pub fn tool_name(name: &str, input: &Value) -> String {
    if crate::mcp_run::hersir_tool(name).is_some() {
        return name.to_string();
    }
    let h = crate::mcp_run::HERSIR;
    let own = ["mcp_", ""].iter().flat_map(|p| ["_", ".", "/"].map(move |s| (p, s)))
        .find_map(|(p, s)| name.strip_prefix(p).and_then(|n| n.strip_prefix(h)).and_then(|n| n.strip_prefix(s)))
        .filter(|t| plain_tool(t));
    if let Some(t) = own {
        return format!("{}{t}", crate::mcp_run::HERSIR_TOOL);
    }
    if name == "use_tool" {
        let field = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k).and_then(Value::as_str)).map(str::to_string);
        let server = field(&["server", "server_name", "serverName", "mcp_server"]);
        let tool = field(&["tool", "tool_name", "toolName", "name"]);
        if let (Some(s), Some(t)) = (server, tool) && s == h && plain_tool(&t) {
            return format!("{}{t}", crate::mcp_run::HERSIR_TOOL);
        }
    }
    name.to_string()
}

/// Whether `error`, the error of a response, says the CLI needs you to sign in first: ACP's `auth_required` (-32000) with a
/// message about signing in ("Authentication required", HT-105 Muse Code's "log in to Muse before opening a session"), or a
/// message that says so in other words with any code.
pub fn needs_sign_in(error: &Value) -> bool {
    let code = error.get("code").and_then(Value::as_i64);
    let lower = error.get("message").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    code == Some(AUTH_REQUIRED) && ["auth", "login", "log in", "sign"].iter().any(|m| lower.contains(m))
        || ["not logged in", "not signed in", "authentication required", "unauthenticated"].iter().any(|m| lower.contains(m))
}

/// A tool's own name as Hersir's server gives them: letters, digits and single underscores, not starting with one.
fn plain_tool(t: &str) -> bool {
    !t.is_empty() && !t.starts_with('_') && !t.contains("__") && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Where the conversation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Initializing,
    Authenticating,
    Opening,
    Configuring,
    Prompting,
    Done,
}

/// A question that waits for its answer: its JSON-RPC id as the CLI sent it, and its options (id, kind).
#[derive(Debug, Clone)]
struct Question {
    id: Value,
    options: Vec<(String, String)>,
}

/// A tool call of the answer: its name as Hersir reads it, its input, and whether its `ToolUse` and its result were given.
#[derive(Debug, Clone, Default)]
struct Call {
    name: String,
    input: Value,
    used: bool,
    ended: bool,
}

/// What the CLI said it can do in its answer to `initialize` and its session's options.
#[derive(Debug, Clone, Default)]
struct Can {
    load: bool,
    resume: bool,
    close: bool,
    delete: bool,
    system_prompt: bool,
    /// HT-107: it takes a system prompt in `_meta.antigravity.systemPrompt` (`{"append": …}`), as Antigravity says in its
    /// `initialize` (`agentCapabilities._meta.antigravity.systemPrompt.append`)
    meta_prompt: bool,
    /// HT-107: its `initialize` has Antigravity's additions (`agentCapabilities._meta.antigravity`): a session names the MCP
    /// servers whose tools it loads from the start (`eagerMcpServers`)
    antigravity: bool,
    /// It takes more folders for a session (`additionalDirectories`)
    dirs: bool,
    auth_methods: Vec<String>,
}

/// The ACP conversation of one turn (`Wire`). See the module's own text.
#[derive(Debug, Clone)]
pub struct AcpWire {
    turn: Turn,
    habits: Habits,
    /// A finished run's log, read again: nothing is written, and the turn isn't known.
    reader: bool,
    stage: Stage,
    can: Can,
    session: Option<String>,
    /// The session is a new one (its first prompt gets the instructions when the CLI takes no system prompt).
    new_session: bool,
    /// `session/load` replays the conversation until it answers: those updates are dropped.
    loading: bool,
    /// The session's options (`configOptions`), as the CLI last gave them.
    options: Vec<Value>,
    /// The model's option is set, or was asked for: the next option to set is the effort's.
    model_done: bool,
    model: String,
    questions: BTreeMap<String, Question>,
    /// The text block being written: its `messageId` (when the CLI gives one) and its text.
    block: Option<(Option<String>, String)>,
    /// The text blocks since the last tool call: a card's run reads its result there (HERSIR_RESULT).
    since_tool: Vec<String>,
    thinking: bool,
    calls: BTreeMap<String, Call>,
    /// How full the context is (`usage_update`): tokens in it, and the window's size.
    used: Option<i64>,
    size: Option<i64>,
    cost_usd: Option<f64>,
    /// Hersir's MCP server didn't start, as a `notice` said before the session was open.
    mcp_failed: bool,
    /// The ids of the CLI's own requests Hersir answered already (A5), so a line read twice answers once.
    answered: HashSet<String>,
    /// HT-104: the CLI's version, as its answer to `initialize` gave it (`agent_version`).
    version: Option<String>,
}

impl AcpWire {
    /// The wire of `turn` on a kind with `habits`.
    pub fn new(turn: Turn, habits: Habits) -> AcpWire {
        AcpWire {
            turn, habits, reader: false, stage: Stage::Initializing, can: Can::default(), session: None, new_session: false,
            loading: false, options: vec![], model_done: false, model: String::new(), questions: BTreeMap::new(), block: None,
            since_tool: vec![], thinking: false, calls: BTreeMap::new(), used: None, size: None, cost_usd: None, mcp_failed: false,
            answered: HashSet::new(), version: None,
        }
    }

    /// HT-104: the CLI's version, once it answered `initialize` (`agent_version`); None before, or when it gives none.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The wire that reads a finished run's log again (`cli::parse_log`): it writes nothing and knows no turn, so it goes by the
    /// ids of Hersir's requests (`ID_*`).
    pub fn reader(habits: Habits) -> AcpWire {
        AcpWire { reader: true, ..AcpWire::new(Turn::default(), habits) }
    }

    fn request(&self, id: i64, method: &str, params: Value) -> String {
        format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
    }

    fn notification(&self, method: &str, params: Value) -> String {
        format!("{}\n", json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    /// The `initialize` request.
    fn initialize(&self) -> String {
        self.request(ID_INITIALIZE, "initialize", json!({
            "protocolVersion": PROTOCOL_VERSION,
            "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
            "clientInfo": {"name": "hersir", "title": "Hersir", "version": env!("CARGO_PKG_VERSION")},
        }))
    }

    /// The turn's MCP servers as ACP's stdio servers.
    fn mcp_servers(&self) -> Value {
        Value::Array(self.turn.mcp.iter().map(|m| json!({
            "name": m.name, "command": m.command, "args": m.args,
            "env": m.env.iter().map(|(k, v)| json!({"name": k, "value": v})).collect::<Vec<_>>(),
        })).collect())
    }

    fn cwd(&self) -> String {
        self.turn.cwd.display().to_string()
    }

    /// The turn's instructions, when it has any.
    fn instructions(&self) -> Option<&String> {
        self.turn.instructions.as_ref().filter(|i| !i.trim().is_empty())
    }

    /// HT-107: a session's `_meta` for a CLI with Antigravity's additions (`Can::antigravity`, `Can::meta_prompt`): the
    /// instructions as the system prompt's addition (`systemPrompt.append`), and Hersir's MCP server among the turn's as one
    /// whose tools are loaded from the start (`eagerMcpServers`). None for any other CLI, or when there is neither.
    fn session_meta(&self) -> Option<Value> {
        let mut own = serde_json::Map::new();
        if self.can.meta_prompt && !self.can.system_prompt && let Some(i) = self.instructions() {
            own.insert("systemPrompt".into(), json!({"append": i}));
        }
        let eager: Vec<&str> = self.turn.mcp.iter().map(|m| m.name.as_str()).filter(|n| crate::mcp_run::is_hersir(n)).collect();
        if self.can.antigravity && !eager.is_empty() {
            own.insert("eagerMcpServers".into(), json!(eager));
        }
        (!own.is_empty()).then(|| json!({ANTIGRAVITY: own}))
    }

    /// `params` with the session's `_meta` (`session_meta`), when it has one.
    fn with_meta(&self, mut params: Value) -> Value {
        if let Some(meta) = self.session_meta() {
            params["_meta"] = meta;
        }
        params
    }

    /// After `initialize` (and `authenticate`): the session, new or the turn's own again.
    fn open_session(&mut self, out: &mut Out) {
        self.stage = Stage::Opening;
        match self.turn.session.clone() {
            Some(s) if self.can.resume => {
                let params = self.with_meta(json!({"sessionId": s, "cwd": self.cwd(), "mcpServers": self.mcp_servers()}));
                out.write.push(self.request(ID_RESUME, "session/resume", params));
            }
            Some(s) if self.can.load => {
                self.loading = true;
                let params = self.with_meta(json!({"sessionId": s, "cwd": self.cwd(), "mcpServers": self.mcp_servers()}));
                out.write.push(self.request(ID_LOAD, "session/load", params));
            }
            // No Init: the chat starts a new session with a hand-over (`chat::attempt_once`'s caller)
            Some(_) => self.fail(out, "this CLI can't resume a session (its initialize has neither loadSession nor resume)".into()),
            None => {
                let mut params = json!({"cwd": self.cwd(), "mcpServers": self.mcp_servers()});
                if self.can.dirs && !self.turn.dirs.is_empty() {
                    params["additionalDirectories"] = json!(self.turn.dirs);
                }
                if self.can.system_prompt && let Some(i) = self.instructions() {
                    params["systemPrompt"] = json!({"mode": "append", "text": i});
                }
                let params = self.with_meta(params);
                self.new_session = true;
                out.write.push(self.request(ID_NEW, "session/new", params));
            }
        }
    }

    /// The session is open (`sessionId`, its options): the turn hears of it, and the model and effort are set.
    fn opened(&mut self, out: &mut Out, session: String, result: &Value) {
        self.loading = false;
        if let Some(o) = result.get("configOptions").and_then(Value::as_array) {
            self.options = o.clone();
        }
        self.model = self.turn.model.clone().or_else(|| self.current("model")).unwrap_or_default();
        self.session = Some(session.clone());
        out.events.push(ChatEvent::Init {
            session_id: session, model: self.model.clone(),
            mcp_status: (!self.turn.mcp.is_empty()).then(|| if self.mcp_failed { "failed" } else { "connected" }.to_string()),
        });
        self.stage = Stage::Configuring;
        self.configure(out);
    }

    /// The current value of the session's option of `category`.
    fn current(&self, category: &str) -> Option<String> {
        self.option(category).and_then(|o| o.get("currentValue").and_then(Value::as_str)).map(str::to_string)
    }

    fn option(&self, category: &str) -> Option<&Value> {
        self.options.iter().find(|o| o.get("category").and_then(Value::as_str) == Some(category))
    }

    /// The next option to set (the model's, then the effort's), else the prompt.
    fn configure(&mut self, out: &mut Out) {
        if self.reader {
            return;
        }
        let session = self.session.clone().unwrap_or_default();
        let set = |wire: &Self, category: &str, value: &Option<String>| -> Option<(String, String)> {
            let value = value.as_ref().filter(|v| !v.trim().is_empty())?;
            let o = wire.option(category)?;
            let id = o.get("id").and_then(Value::as_str)?;
            (o.get("currentValue").and_then(Value::as_str) != Some(value)).then(|| (id.to_string(), value.clone()))
        };
        if !self.model_done {
            self.model_done = true;
            if let Some((id, value)) = set(self, "model", &self.turn.model) {
                out.write.push(self.request(ID_MODEL, "session/set_config_option", json!({"sessionId": session, "configId": id, "value": value})));
                return;
            }
        }
        if let Some((id, value)) = set(self, "thought_level", &self.turn.effort) {
            // asked once: the effort's option no longer differs once the CLI answers, or it is left as it is
            self.turn.effort = None;
            out.write.push(self.request(ID_EFFORT, "session/set_config_option", json!({"sessionId": session, "configId": id, "value": value})));
            return;
        }
        self.prompt(out);
    }

    /// The prompt, with Hersir's instructions in front of it in a new session of a CLI that takes no system prompt (HT-107: nor
    /// one in `_meta.antigravity`).
    fn prompt(&mut self, out: &mut Out) {
        self.stage = Stage::Prompting;
        let text = match self.instructions() {
            Some(i) if self.new_session && !self.can.system_prompt && !self.can.meta_prompt => format!("{i}\n\n{}", self.turn.prompt),
            _ => self.turn.prompt.clone(),
        };
        let session = self.session.clone().unwrap_or_default();
        out.write.push(self.request(ID_PROMPT, "session/prompt", json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})));
    }

    /// The turn fails with `text`: the result says so, and stdin closes so the CLI exits.
    fn fail(&mut self, out: &mut Out, text: String) {
        self.end_block(out);
        self.stage = Stage::Done;
        out.events.push(ChatEvent::Result {
            is_error: true, subtype: "error".into(), text, cost_usd: self.cost_usd, input_tokens: 0, output_tokens: 0, num_turns: 0,
            cache_read_tokens: 0, context_window: self.size,
        });
        out.close = true;
    }

    /// The error a response gives, as the answer's text: the sign-in line when the CLI needs you to sign in (`needs_sign_in`).
    fn error_text(&self, error: &Value) -> String {
        let code = error.get("code").and_then(Value::as_i64);
        let message = error.get("message").and_then(Value::as_str).unwrap_or("").trim();
        if needs_sign_in(error) {
            return self.habits.sign_in_line();
        }
        let data = error.get("data").map(|d| match d {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        }).unwrap_or_default();
        match (message.is_empty(), data.trim().is_empty()) {
            (false, true) => message.to_string(),
            (false, false) => format!("{message}: {}", data.trim()),
            (true, false) => data.trim().to_string(),
            (true, true) => format!("error {}", code.unwrap_or(0)),
        }
    }

    /// The text block being written ends: its text as a `Text`.
    fn end_block(&mut self, out: &mut Out) {
        if let Some((_, text)) = self.block.take() && !text.is_empty() {
            self.since_tool.push(text.clone());
            out.events.push(ChatEvent::Text { text });
        }
    }

    /// A response to one of Hersir's requests.
    fn response(&mut self, out: &mut Out, id: i64, v: &Value) {
        let error = v.get("error").filter(|e| !e.is_null());
        let result = v.get("result").cloned().unwrap_or(Value::Null);
        match id {
            ID_INITIALIZE => {
                if let Some(e) = error {
                    return self.fail(out, self.error_text(e));
                }
                self.version = agent_version(&result);
                let caps = result.get("agentCapabilities").cloned().unwrap_or(Value::Null);
                let session = caps.get("sessionCapabilities").cloned().unwrap_or(Value::Null);
                let has = |v: &Value, k: &str| v.get(k).is_some_and(|x| !x.is_null() && x != &Value::Bool(false));
                // HT-107: Antigravity's additions
                let own = caps.pointer(&format!("/_meta/{ANTIGRAVITY}")).filter(|o| o.is_object());
                self.can = Can {
                    meta_prompt: own.and_then(|o| o.pointer("/systemPrompt/append")).and_then(Value::as_bool).unwrap_or(false),
                    antigravity: own.is_some(),
                    load: caps.get("loadSession").and_then(Value::as_bool).unwrap_or(false),
                    resume: has(&session, "resume"),
                    close: has(&session, "close"),
                    delete: has(&session, "delete"),
                    system_prompt: has(&session, "systemPrompt"),
                    dirs: has(&session, "additionalDirectories"),
                    auth_methods: result.get("authMethods").and_then(Value::as_array).into_iter().flatten()
                        .filter_map(|m| m.get("id").and_then(Value::as_str)).map(str::to_string).collect(),
                };
                if self.reader {
                    return;
                }
                match self.habits.auth_method.filter(|m| self.can.auth_methods.iter().any(|a| a == m)) {
                    Some(m) => {
                        self.stage = Stage::Authenticating;
                        out.write.push(self.request(ID_AUTHENTICATE, "authenticate", json!({"methodId": m})));
                    }
                    None => self.open_session(out),
                }
            }
            ID_AUTHENTICATE => match error {
                Some(_) => self.fail(out, self.habits.sign_in_line()),
                None if !self.reader => self.open_session(out),
                None => {}
            },
            ID_NEW | ID_RESUME | ID_LOAD => {
                if let Some(e) = error {
                    let text = self.error_text(e);
                    return self.fail(out, if id == ID_NEW { text } else { format!("the session couldn't be resumed: {text}") });
                }
                let session = match id {
                    ID_NEW => result.get("sessionId").and_then(Value::as_str).map(str::to_string),
                    _ => self.turn.session.clone().or_else(|| result.get("sessionId").and_then(Value::as_str).map(str::to_string)),
                }.unwrap_or_default();
                self.opened(out, session, &result);
            }
            ID_MODEL | ID_EFFORT => {
                // A model or effort the CLI doesn't take: the turn goes on with the CLI's own
                if let Some(o) = result.get("configOptions").and_then(Value::as_array) {
                    self.options = o.clone();
                }
                if error.is_some() {
                    out.events.push(ChatEvent::Other { raw_type: if id == ID_MODEL { "model_refused" } else { "effort_refused" }.into() });
                } else if id == ID_MODEL && let Some(m) = &self.turn.model {
                    self.model = m.clone();
                }
                self.configure(out);
            }
            ID_PROMPT => {
                if let Some(e) = error {
                    return self.fail(out, self.error_text(e));
                }
                self.end_block(out);
                self.stage = Stage::Done;
                let stop = result.get("stopReason").and_then(Value::as_str).unwrap_or("end_turn").to_string();
                // HT-107: Antigravity gives the turn's tokens in its `_meta` too (`turnUsage`), with ACP's names
                let u = result.get("usage").filter(|u| u.is_object())
                    .or_else(|| result.pointer(&format!("/_meta/{ANTIGRAVITY}/turnUsage")).filter(|u| u.is_object()))
                    .cloned().unwrap_or(Value::Null);
                let n = |keys: &[&str]| keys.iter().find_map(|k| u.get(*k).and_then(Value::as_i64)).unwrap_or(0);
                let (input, output) = (n(&["inputTokens", "input_tokens"]), n(&["outputTokens", "output_tokens"]));
                let cache_read = n(&["cachedReadTokens", "cacheReadTokens", "cache_read_tokens"]);
                let cache_write = n(&["cachedWriteTokens", "cacheWriteTokens", "cache_write_tokens"]);
                let text = match stop.as_str() {
                    "end_turn" => self.since_tool.join("\n\n"),
                    "max_tokens" => "it stopped at the model's output limit".into(),
                    "max_turn_requests" => "it stopped at the CLI's limit of model requests per answer".into(),
                    "refusal" => "the model refused to answer".into(),
                    "cancelled" => "stopped".into(),
                    other => format!("it stopped ({other})"),
                };
                out.events.push(ChatEvent::Result {
                    is_error: stop != "end_turn", subtype: if stop == "end_turn" { "success".into() } else { stop }, text, cost_usd: self.cost_usd,
                    input_tokens: input + cache_read + cache_write, output_tokens: output, num_turns: 1, cache_read_tokens: cache_read,
                    context_window: self.size,
                });
                if !self.reader && self.turn.ephemeral && let Some(s) = self.session.clone() {
                    if self.can.close {
                        out.write.push(self.request(ID_CLOSE, "session/close", json!({"sessionId": s})));
                    }
                    if self.can.delete {
                        out.write.push(self.request(ID_DELETE, "session/delete", json!({"sessionId": s})));
                    }
                }
                out.close = true;
            }
            _ => out.events.push(ChatEvent::Other { raw_type: "response".into() }),
        }
    }

    /// A request of the CLI's own: a question whether a tool may run, or one Hersir doesn't take (no file or terminal ability).
    fn cli_request(&mut self, out: &mut Out, id: &Value, method: &str, params: &Value) {
        let key = id_key(id);
        if method != "session/request_permission" {
            if !self.reader && self.answered.insert(key) {
                out.write.push(format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "error": {"code": METHOD_NOT_FOUND, "message": format!("Hersir doesn't take {method}")}})));
            }
            out.events.push(ChatEvent::Other { raw_type: method.to_string() });
            return;
        }
        let call = params.get("toolCall").cloned().unwrap_or(Value::Null);
        let call_id = call.get("toolCallId").and_then(Value::as_str).unwrap_or_default().to_string();
        let known = self.calls.get(&call_id).cloned();
        let input = call.get("rawInput").filter(|i| !i.is_null()).cloned().or_else(|| known.as_ref().map(|c| c.input.clone())).unwrap_or(Value::Null);
        // HT-104: a question that gives its tool only a title (a label like "Read") names it as its call did as it started
        let named = NAMES.iter().any(|p| call.pointer(p).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()));
        let name = match (raw_name(&call), known) {
            (_, Some(k)) if !named && !k.name.is_empty() => (self.habits.tool_name)(&k.name, &input),
            (Some(n), _) => (self.habits.tool_name)(&n, &input),
            (None, k) => k.map(|c| c.name).unwrap_or_default(),
        };
        let options: Vec<(String, String)> = params.get("options").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|o| Some((o.get("optionId")?.as_str()?.to_string(), o.get("kind").and_then(Value::as_str).unwrap_or_default().to_string())))
            .collect();
        let question = Question { id: id.clone(), options };
        // A5: Hersir's own tool needs no question: allowed once, and never shown
        if crate::mcp_run::hersir_tool(&name).is_some() {
            if !self.reader && self.answered.insert(key) {
                out.write.push(answer_line(&question, Pick::Allow));
            }
            return;
        }
        // Always allow: its allow_always option, else (HT-105, Muse Code) its allow_session one
        let of_kind = |kind: &str| -> Vec<Value> {
            params.get("options").and_then(Value::as_array).into_iter().flatten()
                .filter(|o| o.get("kind").and_then(Value::as_str) == Some(kind)).cloned().collect()
        };
        let always = Some(of_kind(ALLOW_ALWAYS)).filter(|a| !a.is_empty()).unwrap_or_else(|| of_kind(ALLOW_SESSION));
        self.questions.insert(key.clone(), question);
        out.events.push(ChatEvent::PermissionAsk { request_id: key, tool: name, input, suggestions: always });
    }

    /// A `session/update`.
    fn update(&mut self, out: &mut Out, u: &Value) {
        if self.loading {
            return;
        }
        let kind = u.get("sessionUpdate").and_then(Value::as_str).unwrap_or_default();
        if kind != "agent_thought_chunk" {
            self.thinking = false;
        }
        match kind {
            "agent_message_chunk" => {
                let Some(text) = u.pointer("/content/text").and_then(Value::as_str).filter(|_| u.pointer("/content/type").and_then(Value::as_str) == Some("text"))
                else { return out.events.push(ChatEvent::Other { raw_type: kind.into() }) };
                let id = u.get("messageId").and_then(Value::as_str).map(str::to_string);
                let same = matches!(&self.block, Some((b, _)) if id.is_none() || b == &id);
                if !same {
                    self.end_block(out);
                    self.block = Some((id, String::new()));
                    out.events.push(ChatEvent::BlockStart);
                }
                if let Some((_, t)) = &mut self.block {
                    t.push_str(text);
                }
                out.events.push(ChatEvent::Delta { text: text.to_string() });
            }
            "agent_thought_chunk" => {
                self.end_block(out);
                if !self.thinking {
                    self.thinking = true;
                    out.events.push(ChatEvent::ThinkingStart);
                }
            }
            "tool_call" | "tool_call_update" => self.tool(out, kind == "tool_call", u),
            "usage_update" => {
                if let Some(size) = u.get("size").and_then(Value::as_i64).filter(|s| *s > 0) {
                    self.size = Some(size);
                }
                if let Some(c) = u.get("cost").filter(|c| c.get("currency").and_then(Value::as_str).is_none_or(|c| c.eq_ignore_ascii_case("USD")))
                    .and_then(|c| c.get("amount")).and_then(Value::as_f64) {
                    self.cost_usd = Some(c);
                }
                match u.get("used").and_then(Value::as_i64) {
                    Some(used) => {
                        self.used = Some(used);
                        out.events.push(ChatEvent::Context { tokens: used });
                    }
                    None => out.events.push(ChatEvent::Other { raw_type: kind.into() }),
                }
            }
            "compaction_update" => {
                let state = ["status", "state", "phase"].iter().find_map(|k| u.get(*k).and_then(Value::as_str)).unwrap_or_default().to_ascii_lowercase();
                out.events.push(if ["start", "progress", "compacting", "running"].iter().any(|w| state.contains(w)) { ChatEvent::Compacting } else { ChatEvent::Compacted });
            }
            "notice" => {
                let text = ["message", "text", "notice"].iter().find_map(|k| u.get(*k).and_then(Value::as_str)).unwrap_or_default().to_ascii_lowercase();
                if text.contains(crate::mcp_run::HERSIR) && ["fail", "error", "couldn't", "could not"].iter().any(|w| text.contains(w)) {
                    self.mcp_failed = true;
                }
                out.events.push(ChatEvent::Other { raw_type: kind.into() });
            }
            "config_option_update" => {
                if let Some(o) = u.get("configOptions").and_then(Value::as_array) {
                    self.options = o.clone();
                }
                out.events.push(ChatEvent::Other { raw_type: kind.into() });
            }
            other => out.events.push(ChatEvent::Other { raw_type: if other.is_empty() { "session/update".into() } else { other.into() } }),
        }
    }

    /// A `tool_call` (`first`) or a `tool_call_update`: the call starts (`ToolStart`), runs (`ToolUse`, once) and ends (`ToolResult`).
    fn tool(&mut self, out: &mut Out, first: bool, u: &Value) {
        self.end_block(out);
        let id = u.get("toolCallId").and_then(Value::as_str).unwrap_or_default().to_string();
        let fresh = !self.calls.contains_key(&id);
        let mut call = self.calls.remove(&id).unwrap_or_default();
        if let Some(i) = u.get("rawInput").filter(|i| !i.is_null()) {
            call.input = i.clone();
        }
        if let Some(n) = raw_name(u).filter(|_| first || call.name.is_empty() || u.get("name").is_some()) {
            call.name = (self.habits.tool_name)(&n, &call.input);
        } else if !call.name.is_empty() {
            // the input may name Hersir's tool only now (Grok Build's `use_tool`)
            call.name = (self.habits.tool_name)(&call.name, &call.input);
        }
        if fresh {
            self.since_tool.clear();
            out.events.push(ChatEvent::ToolStart { id: id.clone(), name: call.name.clone() });
        }
        let status = u.get("status").and_then(Value::as_str).unwrap_or(if first { "pending" } else { "" });
        if matches!(status, "in_progress" | "completed" | "failed") && !call.used {
            call.used = true;
            out.events.push(ChatEvent::ToolUse { id: id.clone(), name: call.name.clone(), input: if call.input.is_null() { json!({}) } else { call.input.clone() } });
        }
        if matches!(status, "completed" | "failed") && !call.ended {
            call.ended = true;
            out.events.push(ChatEvent::ToolResult { tool_use_id: id.clone(), is_error: status == "failed", text: tool_text(u) });
        }
        self.calls.insert(id, call);
    }
}

/// A JSON-RPC id as the key of a question (`ChatEvent::PermissionAsk::request_id`): a string as it is, a number in digits.
fn id_key(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Where a tool call gives its tool's name, not a title (`raw_name`).
const NAMES: [&str; 5] = ["/name", "/_meta/toolName", "/_meta/tool_name", "/_meta/name", "/toolName"];

/// The name a tool call gives its tool: its `name` (or `_meta`'s, or HT-104 Grok Build's `toolName`, an xAI addition beside
/// a title like "Read" for `read_file`), else its title.
fn raw_name(call: &Value) -> Option<String> {
    NAMES.iter().chain(&["/title"])
        .find_map(|p| call.pointer(p).and_then(Value::as_str).filter(|s| !s.trim().is_empty())).map(str::to_string)
}

/// A finished tool call's result as text: its content's text, else what its raw output says.
fn tool_text(u: &Value) -> String {
    let content: Vec<String> = u.get("content").and_then(Value::as_array).into_iter().flatten().filter_map(|c| {
        match c.get("type").and_then(Value::as_str) {
            Some("content") => c.pointer("/content/text").and_then(Value::as_str).map(str::to_string),
            Some("diff") => c.get("path").and_then(Value::as_str).map(|p| format!("Changed {p}")),
            _ => c.get("text").and_then(Value::as_str).map(str::to_string),
        }
    }).collect();
    if !content.is_empty() {
        return content.join("\n");
    }
    match u.get("rawOutput") {
        Some(Value::String(s)) => s.clone(),
        Some(o @ Value::Object(_)) => match o.get("content").and_then(Value::as_array) {
            Some(parts) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
            None => ["output", "result", "error", "stdout"].iter().find_map(|k| o.get(*k).and_then(Value::as_str)).map(str::to_string)
                .unwrap_or_else(|| o.to_string()),
        },
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Which option an answer picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Allow,
    Always,
    Deny,
    Cancel,
}

/// ACP's option kind that allows a tool from now on.
pub const ALLOW_ALWAYS: &str = "allow_always";
/// HT-105: Muse Code's option kind that allows a tool for the rest of the session: Always allow where there is no `allow_always`.
pub const ALLOW_SESSION: &str = "allow_session";
/// HT-105: Muse Code's option kind that refuses the tool: Deny where there is no `reject_once`.
pub const ABORT: &str = "abort";

/// The response to the question `q`: the option of the answer's kind, or the outcome `cancelled` when it has none. Always allow:
/// `allow_always`, else (HT-105, Muse Code) `allow_session`, else as Allow. Allow: `allow_once`, else another allow that isn't
/// for always, else `allow_always`. Deny: `reject_once`, else (HT-105, Muse Code) `abort`.
fn answer_line(q: &Question, pick: Pick) -> String {
    let of = |kind: &str| q.options.iter().find(|(_, k)| k == kind).map(|(id, _)| id.clone());
    let option = match pick {
        Pick::Always => of(ALLOW_ALWAYS).or_else(|| of(ALLOW_SESSION)).or_else(|| of("allow_once")),
        Pick::Allow => of("allow_once").or_else(|| q.options.iter().find(|(_, k)| k.starts_with("allow") && k != ALLOW_ALWAYS && k != ALLOW_SESSION).map(|(id, _)| id.clone()))
            .or_else(|| of(ALLOW_SESSION)).or_else(|| of(ALLOW_ALWAYS)),
        Pick::Deny => of("reject_once").or_else(|| of(ABORT)),
        Pick::Cancel => None,
    };
    let outcome = match option {
        Some(id) => json!({"outcome": "selected", "optionId": id}),
        None => json!({"outcome": "cancelled"}),
    };
    format!("{}\n", json!({"jsonrpc": "2.0", "id": q.id, "result": {"outcome": outcome}}))
}

impl Wire for AcpWire {
    fn open(&mut self) -> Vec<String> {
        if self.reader { vec![] } else { vec![self.initialize()] }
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
        match (method, id) {
            (Some(m), Some(id)) => self.cli_request(&mut out, &id.clone(), m, v.get("params").unwrap_or(&Value::Null)),
            (Some("session/update"), None) => {
                let update = v.pointer("/params/update").cloned().unwrap_or(Value::Null);
                self.update(&mut out, &update);
            }
            (Some(m), None) => out.events.push(ChatEvent::Other { raw_type: m.to_string() }),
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

    fn say(&mut self, _uuid: &str, _text: &str) -> Option<String> {
        None
    }

    fn stop(&mut self) -> Vec<String> {
        if self.reader || self.stage == Stage::Done {
            return vec![];
        }
        let mut lines: Vec<String> = std::mem::take(&mut self.questions).values().map(|q| answer_line(q, Pick::Cancel)).collect();
        if let Some(s) = &self.session && self.stage == Stage::Prompting {
            lines.insert(0, self.notification("session/cancel", json!({"sessionId": s})));
        }
        lines
    }

    fn finish(&mut self) -> Vec<ChatEvent> {
        let mut out = Out::default();
        self.end_block(&mut out);
        out.events
    }
}

/// HT-101: a card's run on the ACP wire (`cli::Parser::Acp`): the wire's `ChatEvent`s as the Run panel's `RunEvent`s
/// (`stream::run_events`).
#[derive(Debug, Clone)]
pub struct RunWire(pub AcpWire);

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

/// HT-101: a recording of `scripts/record-cli.mjs` (`tests/fixtures/<kind>-<version>.jsonl`), read back through the wire: the
/// lines the CLI wrote go in as they came, each question is allowed once as the recording's was, and the wire's own lines are
/// checked against what the recording sent, one by one, by their method (and for a response, its id). A recording that ended
/// early (`--only initialize`) checks only what it has. The turn is the recording's: its prompt, in its folder, without MCP
/// servers, model or effort. HT-104: the recorder signs in with the CLI's own login and sends no `authenticate`; when the
/// kind's habits send one (Grok Build's `cached_token`) and the recording has none, the replay answers it as the CLI answers a
/// login that works (`{}`), and it isn't compared.
#[derive(Debug, Clone, Default)]
pub struct Replayed {
    /// The chat's events the wire gave.
    pub events: Vec<ChatEvent>,
    /// The lines the wire wrote, as JSON.
    pub sent: Vec<Value>,
    /// HT-104: the CLI's version, as its answer to `initialize` gave it (`agent_version`).
    pub version: Option<String>,
}

/// Reads `recording` back through the wire with `habits` (see `Replayed`). Err: a line that isn't JSON, a recording without its
/// header, or a line the wire wrote that isn't the one the recording sent at that place.
pub fn replay(recording: &str, habits: Habits) -> Result<Replayed, String> {
    let mut rows = recording.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str::<Value>(l).map_err(|e| format!("not JSON: {e}: {l}")));
    let header = rows.next().ok_or("an empty recording")??;
    if header.get("recording").and_then(Value::as_str) != Some("acp") {
        return Err(format!("not a recording of an ACP turn: {header}"));
    }
    let rows: Vec<Value> = rows.collect::<Result<_, _>>()?;
    let is_auth = |v: &Value| v.get("method").and_then(Value::as_str) == Some("authenticate");
    // the recorder's own login: the kind's `authenticate` is answered here, and left out of the comparison
    let answer_auth = !rows.iter().filter_map(|r| r.get("sent")).any(is_auth);
    let turn = Turn { prompt: header.get("prompt").and_then(Value::as_str).unwrap_or_default().to_string(), cwd: "<cwd>".into(), ..Turn::default() };
    let mut wire = AcpWire::new(turn, habits);
    let mut out = Replayed::default();
    fn write(wire: &mut AcpWire, out: &mut Replayed, lines: Vec<String>, answer_auth: bool) -> Result<(), String> {
        for l in lines {
            let v: Value = serde_json::from_str(l.trim()).map_err(|e| format!("the wire wrote a line that isn't JSON: {e}: {l}"))?;
            let auth = answer_auth && v.get("method").and_then(Value::as_str) == Some("authenticate");
            let id = v.get("id").cloned().unwrap_or(Value::Null);
            out.sent.push(v);
            if auth {
                let Out { events, write: more, .. } = wire.line(&json!({"jsonrpc": "2.0", "id": id, "result": {}}).to_string());
                out.events.extend(events);
                write(wire, out, more, answer_auth)?;
            }
        }
        Ok(())
    }
    let first = wire.open();
    write(&mut wire, &mut out, first, answer_auth)?;
    let mut expected: Vec<Value> = vec![];
    for row in rows {
        if let Some(sent) = row.get("sent") {
            expected.push(sent.clone());
        } else if let Some(got) = row.get("got") {
            let Out { events, write: lines, .. } = wire.line(&got.to_string());
            write(&mut wire, &mut out, lines, answer_auth)?;
            for e in &events {
                if let ChatEvent::PermissionAsk { request_id, .. } = e {
                    let line = wire.answer(request_id, Answer::Allow { updated_permissions: vec![] }).into_iter().collect();
                    write(&mut wire, &mut out, line, answer_auth)?;
                }
            }
            out.events.extend(events);
        }
    }
    out.version = wire.version().map(str::to_string);
    let what = |v: &Value| match v.get("method").and_then(Value::as_str) {
        Some(m) => m.to_string(),
        None => format!("the response to {}", v.get("id").cloned().unwrap_or(Value::Null)),
    };
    let compared: Vec<&Value> = out.sent.iter().filter(|v| !(answer_auth && is_auth(v))).collect();
    for (i, want) in expected.iter().enumerate() {
        let Some(got) = compared.get(i) else { return Err(format!("the recording sent {} at line {}, the wire nothing", what(want), i + 1)) };
        if what(got) != what(want) || (got.get("method").is_none() && got.get("id") != want.get("id")) {
            return Err(format!("the recording sent {} as message {}, the wire {}", what(want), i + 1, what(got)));
        }
    }
    Ok(out)
}
