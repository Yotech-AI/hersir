//! Claude Code `stream-json` lines with `--include-partial-messages` → what the Chat page needs: text as it is
//! written (deltas), finished text blocks, tool calls with their id and full input, tool results, the end. HT-61: also
//! what the answer does now (`Step`, kept by `Steps`): a thinking block or a tool call that starts, Claude Code compacting
//! the conversation, and a call the API refused that it tries again. HT-187: and the commands it runs in the background, which
//! may go on after its turn (`Jobs`), with where a turn ends and the next one starts in one process (`TurnLines`).
use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatEvent {
    /// `mcp_status`: the status Claude Code reports for Hersir's own MCP server, `hersir` (`gizai` in a line from before
    /// GA-433, `mcp_run::is_hersir`): "connected", "failed", ….
    Init { session_id: String, model: String, mcp_status: Option<String> },
    /// A new text block starts: the text written so far belongs to a finished block.
    BlockStart,
    Delta { text: String },
    Text { text: String },
    ToolUse { id: String, name: String, input: Value },
    ToolResult { tool_use_id: String, is_error: bool, text: String },
    /// `input_tokens` counts cache reads and writes too; HT-11: `cache_read_tokens` is the part read from the prompt cache, and
    /// `context_window` the model's room in tokens, when the line says (`modelUsage`'s `contextWindow`, the largest there).
    Result { is_error: bool, subtype: String, text: String, cost_usd: Option<f64>, input_tokens: i64, output_tokens: i64, num_turns: i64,
             cache_read_tokens: i64, context_window: Option<i64> },
    /// HT-11: an answer's message from the model with its usage: how many tokens the session's context held for that call (its
    /// input, cache reads and writes, and output). The last one in an answer says how full the context is after it.
    Context { tokens: i64 },
    /// `rate_limit_event`: what Claude Code last heard of the account's subscription limits (`rate_limit_info`, as it wrote
    /// it), kept for the turn's coding CLI (`gizai_core::limits`).
    Limits { info: Value },
    /// HT-16: Claude Code asks whether a tool may run (`control_request`, subtype `can_use_tool`, only with
    /// `ClaudeArgs::permission_prompt`), as `RunEvent::PermissionAsk`. The turn waits until `process::Answers::answer` replies.
    PermissionAsk { request_id: String, tool: String, input: Value, suggestions: Vec<Value> },
    /// HT-61: a thinking block starts (`content_block_start` of a `thinking` or `redacted_thinking` block).
    ThinkingStart,
    /// HT-61: a tool call starts (`content_block_start` of a `tool_use` block), before its input is written: its id and tool.
    /// `ToolUse` follows once the whole message is in.
    ToolStart { id: String, name: String },
    /// HT-61: Claude Code compacts the conversation (`{"type":"system","subtype":"status","status":"compacting"}`).
    Compacting,
    /// HT-61: Claude Code is done compacting: its `compact_boundary` line, or a `status` line without "compacting".
    Compacted,
    /// HT-61: the API refused a call and Claude Code tries it again (`{"type":"system","subtype":"api_retry",…}`).
    Retrying,
    /// HT-63: Claude Code took in a user line from stdin and echoes it (`--replay-user-messages`: a `user` line with `isReplay`
    /// true): the line's `uuid` when it gave one, and its text. The prompt's own line comes back so too, without a uuid.
    Replayed { uuid: Option<String>, text: String },
    /// HT-187: every background job that runs now (`{"type":"system","subtype":"background_tasks_changed"}`), each time that
    /// changes: it replaces the list before it. Those Claude Code calls `ambient` are left out.
    Jobs { jobs: Vec<JobLine> },
    /// HT-187: a task started (`task_started`): the tool use it came from, what it is in words, and whether it runs in the
    /// background (None: the line doesn't say). Not an `ambient` one.
    JobStarted { id: String, tool_use_id: Option<String>, what: String, task_type: String, background: Option<bool> },
    /// HT-187: a task changed (`task_updated`): it moved to the background, or (`ended`) it runs no more.
    JobUpdated { id: String, background: Option<bool>, ended: bool },
    /// HT-187: a task ended (`task_notification`).
    JobEnded { id: String },
    /// HT-187 (`TurnLines`): a turn starts in a process whose last one was over: a message it took in, or a background job that
    /// ended and woke it.
    TurnStart,
    /// HT-187 (`TurnLines`): the turn's last message is in (the model ended its turn). Its result line may still come, or be held
    /// back while a background job runs.
    TurnEnd,
    /// HT-187 (`TurnLines`): what one call to the model used, as its last stream event says; `input_tokens` counts cache reads
    /// and writes too.
    Usage { input_tokens: i64, output_tokens: i64 },
    /// HT-187 (`TurnLines`): just before a `Result`: the uuids of the user lines its turn answered, when the line names them.
    ResultOf { uuids: Vec<String> },
    Other { raw_type: String },
}

/// HT-187: a background job as Claude Code's list has it (`ChatEvent::Jobs`): its id, and what it is in words (may be empty).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JobLine {
    pub id: String,
    pub what: String,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(t) => t.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// One line → zero or more events. Blank → none; broken JSON → `Other{invalid}`; never panics.
pub fn parse_line(line: &str) -> Vec<ChatEvent> {
    let line = line.trim();
    if line.is_empty() {
        return vec![];
    }
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![ChatEvent::Other { raw_type: "invalid".into() }];
    };
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("unknown");
    let blocks = || v.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
    match ty {
        "system" => match v.get("subtype").and_then(Value::as_str) {
            Some("init") => {
                let mcp_status = v.get("mcp_servers").and_then(Value::as_array)
                    .and_then(|list| list.iter().find(|m| m.get("name").and_then(Value::as_str).is_some_and(crate::mcp_run::is_hersir)))
                    .and_then(|m| m.get("status").and_then(Value::as_str)).map(str::to_string);
                vec![ChatEvent::Init { session_id: s(&v["session_id"]), model: s(&v["model"]), mcp_status }]
            }
            // HT-61: compacting starts and ends, and a call the API refused is tried again
            Some("status") if v.get("status").and_then(Value::as_str) == Some("compacting") => vec![ChatEvent::Compacting],
            Some("status") | Some("compact_boundary") => vec![ChatEvent::Compacted],
            Some("api_retry") => vec![ChatEvent::Retrying],
            Some(sub) if let Some(ev) = job_event(sub, &v) => vec![ev],
            _ => vec![ChatEvent::Other { raw_type: "system".into() }],
        },
        "stream_event" => {
            let e = &v["event"];
            match e.get("type").and_then(Value::as_str) {
                Some("content_block_start") => match e.pointer("/content_block/type").and_then(Value::as_str) {
                    Some("text") => vec![ChatEvent::BlockStart],
                    Some("thinking") | Some("redacted_thinking") => vec![ChatEvent::ThinkingStart],
                    Some("tool_use") => vec![ChatEvent::ToolStart { id: s(&e["content_block"]["id"]), name: s(&e["content_block"]["name"]) }],
                    _ => vec![],
                },
                Some("content_block_delta") if e.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta") => {
                    vec![ChatEvent::Delta { text: s(&e["delta"]["text"]) }]
                }
                _ => vec![],
            }
        }
        // Claude Code writes some of its own notices ("Not logged in") as a synthetic assistant message: not an answer.
        "assistant" if v.pointer("/message/model").and_then(Value::as_str) == Some("<synthetic>") => vec![ChatEvent::Other { raw_type: "synthetic".into() }],
        "assistant" => {
            let mut out: Vec<ChatEvent> = blocks().iter().filter_map(|b| match b.get("type").and_then(Value::as_str) {
                Some("text") => Some(ChatEvent::Text { text: s(&b["text"]) }),
                Some("tool_use") => Some(ChatEvent::ToolUse { id: s(&b["id"]), name: s(&b["name"]), input: b.get("input").cloned().unwrap_or(Value::Null) }),
                _ => None,
            }).collect();
            if let Some(u) = v.pointer("/message/usage").filter(|u| u.is_object()) {
                let n = |k: &str| u.get(k).and_then(Value::as_i64).unwrap_or(0);
                let tokens = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens") + n("output_tokens");
                if tokens > 0 {
                    out.push(ChatEvent::Context { tokens });
                }
            }
            out
        }
        // HT-63: the echo of a user line from stdin, not a tool's result
        "user" if v.get("isReplay").and_then(Value::as_bool) == Some(true) => vec![ChatEvent::Replayed {
            uuid: v.get("uuid").and_then(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string),
            text: v.pointer("/message/content").map(result_text).unwrap_or_default(),
        }],
        "user" => blocks().iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            .map(|b| ChatEvent::ToolResult {
                tool_use_id: s(&b["tool_use_id"]),
                is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                text: result_text(&b["content"]),
            }).collect(),
        "result" => {
            let subtype = s(&v["subtype"]);
            let u = &v["usage"];
            let n = |k: &str| u.get(k).and_then(Value::as_i64).unwrap_or(0);
            vec![ChatEvent::Result {
                is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(subtype != "success"),
                text: s(&v["result"]),
                cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
                input_tokens: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"),
                output_tokens: n("output_tokens"),
                num_turns: v.get("num_turns").and_then(Value::as_i64).unwrap_or(0),
                cache_read_tokens: n("cache_read_input_tokens"),
                context_window: v.get("modelUsage").and_then(Value::as_object)
                    .and_then(|m| m.values().filter_map(|u| u.get("contextWindow").and_then(Value::as_i64)).filter(|w| *w > 0).max()),
                subtype,
            }]
        }
        "rate_limit_event" if v.get("rate_limit_info").is_some_and(Value::is_object) => vec![ChatEvent::Limits { info: v["rate_limit_info"].clone() }],
        "control_request" => match crate::stream::permission_ask(&v) {
            Some((request_id, tool, input, suggestions)) => vec![ChatEvent::PermissionAsk { request_id, tool, input, suggestions }],
            None => vec![ChatEvent::Other { raw_type: "control_request".into() }],
        },
        other => vec![ChatEvent::Other { raw_type: other.into() }],
    }
}

/// HT-187: what Claude Code's line `subtype` (a `system` line, `v`) says of its background jobs. None for any other line, one
/// without a task's id, and a task that is no activity (`ambient`).
fn job_event(subtype: &str, v: &Value) -> Option<ChatEvent> {
    let ambient = |t: &Value| ["ambient", "skip_transcript"].iter().any(|k| t.get(*k).and_then(Value::as_bool) == Some(true));
    if subtype == "background_tasks_changed" {
        let jobs = v.get("tasks")?.as_array()?.iter().filter(|t| !ambient(t))
            .map(|t| JobLine { id: s(&t["task_id"]), what: s(&t["description"]).trim().to_string() })
            .filter(|j| !j.id.is_empty()).collect();
        return Some(ChatEvent::Jobs { jobs });
    }
    let id = v.get("task_id").and_then(Value::as_str).filter(|i| !i.is_empty())?.to_string();
    match subtype {
        "task_started" if !ambient(v) => Some(ChatEvent::JobStarted {
            id, tool_use_id: v.get("tool_use_id").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
            what: s(&v["description"]).trim().to_string(), task_type: s(&v["task_type"]), background: v.get("is_backgrounded").and_then(Value::as_bool),
        }),
        "task_updated" => Some(ChatEvent::JobUpdated {
            id, background: v.pointer("/patch/is_backgrounded").and_then(Value::as_bool),
            ended: matches!(v.pointer("/patch/status").and_then(Value::as_str), Some("completed" | "failed" | "killed")),
        }),
        "task_notification" => Some(ChatEvent::JobEnded { id }),
        _ => None,
    }
}

/// HT-187: a background job that runs now: its id in Claude Code, what it is (its description, else the first line of its
/// command; empty when neither is known) and since when Hersir knows it (ms since 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub what: String,
    pub since: i64,
}

/// HT-187: the background jobs of one Claude Code process, from its stream's events (`see`). It says nothing of them as it
/// starts, so the list starts empty. Its own list (`ChatEvent::Jobs`) replaces this one each time; a Claude Code that sends no
/// such list is followed by its tasks' starts and ends instead.
#[derive(Debug, Clone, Default)]
pub struct Jobs {
    running: Vec<Job>,
    /// Claude Code sends the whole list, so a single task's start or end says nothing more.
    listed: bool,
    /// A job ran at some time in this process.
    ever: bool,
    /// Tasks that run in the foreground, which may still move to the background: what each is.
    foreground: HashMap<String, String>,
    /// The tool use each task came from.
    from: HashMap<String, String>,
    /// The first line of each command a tool use runs, by the tool use's id.
    commands: HashMap<String, String>,
    /// The tool uses that asked to run in the background.
    asked: HashSet<String>,
}

impl Jobs {
    /// The jobs that run now, the oldest first.
    pub fn running(&self) -> &[Job] {
        &self.running
    }

    /// Whether a job runs now.
    pub fn any(&self) -> bool {
        !self.running.is_empty()
    }

    /// Whether a job runs now or ran before in this process.
    pub fn ever(&self) -> bool {
        self.ever
    }

    /// The stream had `ev` at `now` (ms). True when the list of jobs changed.
    pub fn see(&mut self, ev: &ChatEvent, now: i64) -> bool {
        let before = self.running.clone();
        match ev {
            ChatEvent::ToolUse { id, input, .. } => {
                if let Some(command) = input.get("command").and_then(Value::as_str) {
                    self.commands.insert(id.clone(), crate::redact::first_line(command).to_string());
                }
                if input.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                    self.asked.insert(id.clone());
                }
            }
            ChatEvent::Jobs { jobs } => {
                self.listed = true;
                self.running = jobs.iter().map(|j| {
                    let since = before.iter().find(|b| b.id == j.id).map_or(now, |b| b.since);
                    Job { id: j.id.clone(), what: self.named(&j.id, &j.what), since }
                }).collect();
                self.running.sort_by_key(|j| j.since);
            }
            ChatEvent::JobStarted { id, tool_use_id, what, task_type, background } => {
                if let Some(t) = tool_use_id {
                    self.from.insert(id.clone(), t.clone());
                }
                let what = self.named(id, what);
                if let Some(job) = self.running.iter_mut().find(|j| j.id == *id) {
                    // the list came first, perhaps without what it is
                    if job.what.is_empty() {
                        job.what = what;
                    }
                } else if !self.listed {
                    // Claude Code says it for a shell command and a subagent; a task of another kind is always in the background
                    let background = background.unwrap_or_else(|| {
                        tool_use_id.as_ref().is_some_and(|t| self.asked.contains(t)) || !matches!(task_type.as_str(), "" | "local_bash" | "local_agent")
                    });
                    if background {
                        self.running.push(Job { id: id.clone(), what, since: now });
                    } else {
                        self.foreground.insert(id.clone(), what);
                    }
                }
            }
            ChatEvent::JobUpdated { id, background, ended } if !self.listed => {
                if *ended {
                    self.gone(id);
                } else if *background == Some(true) && let Some(what) = self.foreground.remove(id) {
                    self.running.push(Job { id: id.clone(), what, since: now });
                }
            }
            ChatEvent::JobEnded { id } if !self.listed => self.gone(id),
            _ => {}
        }
        self.ever |= self.any();
        self.running != before
    }

    /// What the task `id` is: `what`, else the first line of the command of the tool use it came from.
    fn named(&self, id: &str, what: &str) -> String {
        if !what.is_empty() {
            return what.to_string();
        }
        self.from.get(id).and_then(|t| self.commands.get(t)).cloned().unwrap_or_default()
    }

    fn gone(&mut self, id: &str) {
        self.running.retain(|j| j.id != id);
        self.foreground.remove(id);
    }
}

/// HT-187: where the turns of one Claude Code process end and start, from its raw lines: a process that stays for a background
/// job takes more than one turn. `add` puts `TurnStart`, `TurnEnd`, `Usage` and `ResultOf` among the events `parse_line` gives
/// for a line, in their place. A subagent's lines (`parent_tool_use_id`) are no turn of the process's own.
#[derive(Debug, Clone, Default)]
pub struct TurnLines {
    /// The last turn is over: its last message or its result is in, and nothing of a next one came.
    over: bool,
    /// The message being streamed has no `assistant` line yet. One that comes after the message's end still belongs to it.
    unwritten: bool,
    /// The input tokens of the call to the model under way, as its first stream event gives them.
    input: i64,
}

impl TurnLines {
    pub fn add(&mut self, line: &str, events: Vec<ChatEvent>) -> Vec<ChatEvent> {
        // most lines are pieces of text inside a turn, which say nothing here
        if !self.over && !["message_start", "content_block_start", "message_delta", "end_turn", "\"result\"", "\"assistant\""].iter().any(|w| line.contains(w)) {
            return events;
        }
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return events };
        if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return events;
        }
        let count = |u: &Value, keys: &[&str]| keys.iter().filter_map(|k| u.get(*k).and_then(Value::as_i64)).sum::<i64>();
        const INPUT: [&str; 3] = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"];
        let (mut before, mut after) = (vec![], vec![]);
        match v.get("type").and_then(Value::as_str) {
            Some("stream_event") => match v.pointer("/event/type").and_then(Value::as_str) {
                Some(kind @ ("message_start" | "content_block_start" | "content_block_delta")) => {
                    if self.over {
                        self.over = false;
                        before.push(ChatEvent::TurnStart);
                    }
                    self.unwritten |= kind != "content_block_delta";
                    if kind == "message_start" {
                        self.input = count(&v["event"]["message"]["usage"], &INPUT);
                    }
                }
                Some("message_delta") => {
                    let used = &v["event"]["usage"];
                    let (input, output) = (count(used, &INPUT).max(self.input), count(used, &["output_tokens"]));
                    if input + output > 0 {
                        after.push(ChatEvent::Usage { input_tokens: input, output_tokens: output });
                    }
                    self.input = 0;
                    if v.pointer("/event/delta/stop_reason").and_then(Value::as_str) == Some("end_turn") && !self.over {
                        self.over = true;
                        after.push(ChatEvent::TurnEnd);
                    }
                }
                _ => {}
            },
            Some("assistant") => {
                let same = std::mem::take(&mut self.unwritten);
                if self.over && !same {
                    self.over = false;
                    before.push(ChatEvent::TurnStart);
                }
                if v.pointer("/message/stop_reason").and_then(Value::as_str) == Some("end_turn") && !self.over {
                    self.over = true;
                    after.push(ChatEvent::TurnEnd);
                }
            }
            Some("result") => {
                self.over = true;
                self.unwritten = false;
                let mut uuids: Vec<String> = v.get("user_message_uuids").and_then(Value::as_array)
                    .map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
                if let Some(one) = v.get("user_message_uuid").and_then(Value::as_str) && !uuids.iter().any(|u| u == one) {
                    uuids.push(one.to_string());
                }
                if !uuids.is_empty() {
                    before.push(ChatEvent::ResultOf { uuids });
                }
            }
            _ => {}
        }
        before.into_iter().chain(events).chain(after).collect()
    }
}

/// HT-61: what an answer of the Chief or a Coordinator does now, as the chat's working line says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// From the start until Claude Code's init line.
    Starting,
    /// A thinking block started, or nothing came yet after the init line or after a tool's result.
    Thinking,
    /// A text block started.
    Writing,
    /// A tool call started, until its result.
    Tool,
    /// Claude Code compacts the conversation, until it is done or the next output.
    Compacting,
    /// A question whether a tool may run waits for you, until it is answered.
    Asking,
    /// The API refused a call and Claude Code tries again, until the next output.
    Retrying,
}

/// HT-61: the step an answer shows, since when (ms since 1970) and its tool, for `Step::Tool` and `Step::Asking`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepNow {
    pub step: Step,
    pub since: i64,
    pub tool: Option<String>,
}

/// HT-61: what an answer does, from its stream's events (`see`) and its questions that wait (`answered`). It starts at
/// `Step::Starting`. A question that waits shows over everything else (`Step::Asking`, the oldest one's tool). While tool calls
/// run, the last one started shows (`Step::Tool`), also when a subagent's thinking or text starts under it; once the last
/// result is in, `Step::Thinking`. Compacting and a retry show until Claude Code is done compacting or the next output.
#[derive(Debug, Clone, PartialEq)]
pub struct Steps {
    /// What the stream shows, before the questions.
    step: Step,
    /// The tool calls under way (id, tool), the last one started last.
    running: Vec<(String, String)>,
    /// The questions that wait (request id, tool), the oldest first.
    asks: Vec<(String, String)>,
    shown: StepNow,
}

impl Steps {
    /// An answer that starts at `now`.
    pub fn new(now: i64) -> Steps {
        Steps { step: Step::Starting, running: vec![], asks: vec![], shown: StepNow { step: Step::Starting, since: now, tool: None } }
    }

    /// What shows now.
    pub fn now(&self) -> StepNow {
        self.shown.clone()
    }

    /// The answer's stream had `ev` at `now`. True when what shows changed.
    pub fn see(&mut self, ev: &ChatEvent, now: i64) -> bool {
        let special = matches!(self.step, Step::Compacting | Step::Retrying);
        match ev {
            ChatEvent::Init { .. } => {
                self.running.clear();
                self.step = Step::Thinking;
            }
            // HT-187: a later turn of the same process, which may have no init line
            ChatEvent::TurnStart if self.step == Step::Starting => self.step = Step::Thinking,
            ChatEvent::ThinkingStart if self.running.is_empty() => self.step = Step::Thinking,
            ChatEvent::BlockStart if self.running.is_empty() => self.step = Step::Writing,
            ChatEvent::Delta { .. } | ChatEvent::Text { .. } if special && self.running.is_empty() => self.step = Step::Writing,
            // the next output after compacting or a retry, while a tool call runs (a subagent's)
            ChatEvent::ThinkingStart | ChatEvent::BlockStart | ChatEvent::Delta { .. } | ChatEvent::Text { .. } if special => self.step = Step::Tool,
            ChatEvent::ToolStart { id, name } | ChatEvent::ToolUse { id, name, .. } => {
                if !self.running.iter().any(|(i, _)| i == id) {
                    self.running.push((id.clone(), name.clone()));
                }
                self.step = Step::Tool;
            }
            ChatEvent::ToolResult { tool_use_id, .. } => {
                self.running.retain(|(i, _)| i != tool_use_id);
                self.step = self.base();
            }
            ChatEvent::Compacting => self.step = Step::Compacting,
            ChatEvent::Compacted if self.step == Step::Compacting => self.step = self.base(),
            ChatEvent::Retrying => self.step = Step::Retrying,
            ChatEvent::PermissionAsk { request_id, tool, .. } => self.asks.push((request_id.clone(), tool.clone())),
            _ => {}
        }
        self.show(now)
    }

    /// The question `request_id` was answered (or denied when nobody answered in time) at `now`. True when what shows changed.
    pub fn answered(&mut self, request_id: &str, now: i64) -> bool {
        self.asks.retain(|(r, _)| r != request_id);
        self.show(now)
    }

    /// While a tool call runs, `Step::Tool`; else `Step::Thinking`.
    fn base(&self) -> Step {
        if self.running.is_empty() { Step::Thinking } else { Step::Tool }
    }

    fn show(&mut self, now: i64) -> bool {
        let (step, tool) = match self.asks.first() {
            Some((_, tool)) => (Step::Asking, Some(tool.clone())),
            None if self.step == Step::Tool => (Step::Tool, self.running.last().map(|(_, name)| name.clone())),
            None => (self.step, None),
        };
        if step == self.shown.step && tool == self.shown.tool {
            return false;
        }
        self.shown = StepNow { step, since: now, tool };
        true
    }
}

/// An answer that failed because the Claude Code account hit a usage limit.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageLimit {
    /// Which limit, in plain words: "session limit", "weekly limit", "Opus limit", "Sonnet limit" or "usage limit".
    pub limit: String,
    /// When it resets, as Claude Code says it ("3pm (Europe/Amsterdam)", "Oct 9, 5pm (Europe/Amsterdam)"); None when it doesn't.
    pub resets: Option<String>,
    /// When it resets (Unix ms), when Claude Code gives a time stamp instead ("Claude AI usage limit reached|1751230800").
    pub resets_at: Option<i64>,
}

/// The separators Claude Code puts between the parts of a notice: "·" (2.x) and "∙" (1.x).
const SEPARATORS: [&str; 3] = [" · ", " ∙ ", " • "];

fn first_part(s: &str) -> &str {
    let end = SEPARATORS.iter().filter_map(|sep| s.find(sep)).chain(s.find('\n')).min().unwrap_or(s.len());
    &s[..end]
}

/// "resets 3pm (Europe/Amsterdam)" anywhere in `s`: the time, as written.
fn resets_in(s: &str) -> Option<String> {
    let i = s.find("resets ")?;
    let when = first_part(&s[i + "resets ".len()..]).trim().trim_end_matches('.').trim();
    (!when.is_empty()).then(|| when.to_string())
}

/// A limit's name in plain words, from how Claude Code names it ("session limit", "5-hour limit", "Opus weekly limit",
/// "Fable limit").
fn limit_name(name: &str) -> String {
    let n = name.to_lowercase();
    if n.contains("session") || n.contains("5-hour") || n.contains("five-hour") {
        "session limit".into()
    } else if n.contains("fable") {
        "Fable limit".into()
    } else if n.contains("opus") {
        "Opus limit".into()
    } else if n.contains("sonnet") {
        "Sonnet limit".into()
    } else if n.contains("weekly") || n.contains("week") {
        "weekly limit".into()
    } else {
        "usage limit".into()
    }
}

/// Claude Code's text for a subscription that hit its usage limit, which a failed answer reports as its result: what
/// 2.1.289 writes ("You've hit your session limit · resets 3pm (Europe/Amsterdam)", likewise the weekly, Opus and Sonnet
/// limits, " · progress saved" after it; "You've reached your Fable limit." for the Fable model's own weekly limit) and
/// what older versions wrote ("Claude AI usage limit reached|1751230800", "5-hour limit reached ∙ resets 3pm", "Weekly
/// limit reached ∙ resets Oct 9, 5pm"). None for any other text, also for spend limits, budgets and fast mode: those
/// aren't solved by another account.
pub fn usage_limit(text: &str) -> Option<UsageLimit> {
    let text = text.trim();
    // ASCII only, so its byte positions are the text's.
    let lower = text.to_ascii_lowercase();
    // 2.x: "You've hit your <name> · resets <when>", "You've reached your <name>. …".
    for lead in ["you've hit your ", "you’ve hit your ", "you have hit your ", "you've reached your ", "you’ve reached your "] {
        if let Some(i) = lower.find(lead) {
            let rest = &text[i + lead.len()..];
            let part = first_part(rest);
            let name = part.split(". ").next().unwrap_or(part).trim().trim_end_matches('.');
            let n = name.to_lowercase();
            let usage = n.ends_with("limit") && !["fast", "spend", "credit", "budget", "monthly"].iter().any(|w| n.contains(w));
            if usage {
                return Some(UsageLimit { limit: limit_name(name), resets: resets_in(rest), resets_at: None });
            }
        }
    }
    // 1.x: "Claude AI usage limit reached|<unix seconds>".
    if let Some(i) = lower.find("usage limit reached|") {
        let digits: String = text[i + "usage limit reached|".len()..].chars().take_while(char::is_ascii_digit).collect();
        let at = digits.parse::<i64>().ok().map(|n| if n < 100_000_000_000 { n * 1000 } else { n });
        return Some(UsageLimit { limit: "usage limit".into(), resets: None, resets_at: at });
    }
    // 1.x after the weekly limits came: "<name> limit reached ∙ resets <when>".
    if let Some(i) = lower.find("limit reached") {
        let start = lower[..i].rfind(['\n', '.', '·', '∙']).map(|j| j + lower[j..].chars().next().map_or(1, char::len_utf8)).unwrap_or(0);
        let name = text[start..i + "limit".len()].trim();
        let n = name.to_lowercase();
        let usage = ["usage", "session", "5-hour", "weekly", "opus", "sonnet"].iter().any(|w| n.contains(w))
            && !["fast", "spend", "credit", "budget", "context", "monthly"].iter().any(|w| n.contains(w));
        if usage {
            return Some(UsageLimit { limit: limit_name(name), resets: resets_in(&text[i..]), resets_at: None });
        }
    }
    None
}
