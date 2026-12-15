//! Claude Code `stream-json` lines with `--include-partial-messages` → what the Chat page needs: text as it is
//! written (deltas), finished text blocks, tool calls with their id and full input, tool results, the end. HT-61: also
//! what the answer does now (`Step`, kept by `Steps`): a thinking block or a tool call that starts, Claude Code compacting
//! the conversation, and a call the API refused that it tries again.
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
    Other { raw_type: String },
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
