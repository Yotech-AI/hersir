//! Claude Code `--output-format stream-json` lines → a few event kinds the Run panel shows.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunEvent {
    Init { session_id: String, model: String },
    Text { text: String },
    ToolUse { name: String, summary: String },
    ToolResult { is_error: bool, preview: String },
    /// `input_tokens` counts cache reads and writes too; HT-11: `cache_read_tokens` is the part read from the prompt cache
    /// (0 when the CLI doesn't say, and in a run log from before).
    Result { is_error: bool, subtype: String, text: String, cost_usd: Option<f64>, input_tokens: i64, output_tokens: i64, num_turns: i64,
             #[serde(default)] cache_read_tokens: i64 },
    Other { raw_type: String },
    /// A note from Gizai in the run log, such as a folder the run goes without (`cli::note_line`).
    Note { text: String },
    /// A tool call the CLI refused because it needed an approval nobody can give in a headless run: the tool, what it
    /// asked for (the command, the file) and why, when the CLI said. Claude Code lists them in its result line
    /// (`permission_denials`, without a reason); `cli::Parser` also shows each one as it happens, with its reason.
    Refused { tool: String, input: String, reason: String },
    /// The MCP servers Claude Code's init line names (Gizai's own `gizai` left out): each one's name and status, like
    /// connected, failed or needs-auth (`cli::Claude`).
    McpServers { servers: Vec<McpState> },
    /// Claude Code's `rate_limit_event`: what it last heard of the account's subscription limits (`rate_limit_info`, as it
    /// wrote it). Gizai keeps it for the run's coding CLI (`gizai_core::limits`); the Run panel doesn't show it.
    Limits { info: Value },
    /// HT-16: Claude Code asks whether a tool may run (a `control_request` with subtype `can_use_tool`, only with
    /// `ClaudeArgs::permission_prompt`): the question's id, the tool, its input and Claude Code's own suggestions for
    /// "Always allow" (`permission_suggestions`, as it wrote them). The run waits until `process::Answers::answer` replies.
    PermissionAsk { request_id: String, tool: String, input: Value, suggestions: Vec<Value> },
}

/// HT-16: a `control_request` line that asks whether a tool may run (subtype `can_use_tool`): its request id, the tool,
/// its input and the CLI's suggestions (none when it gave none).
pub(crate) fn permission_ask(v: &Value) -> Option<(String, String, Value, Vec<Value>)> {
    let r = v.get("request")?;
    if v.get("type")?.as_str()? != "control_request" || r.get("subtype")?.as_str()? != "can_use_tool" {
        return None;
    }
    let id = v.get("request_id")?.as_str()?.to_string();
    let suggestions = r.get("permission_suggestions").and_then(Value::as_array).cloned().unwrap_or_default();
    Some((id, s(&r["tool_name"]), r.get("input").cloned().unwrap_or(Value::Null), suggestions))
}

/// One MCP server in a run's init line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpState {
    pub name: String,
    pub status: String,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// At most `n` characters, never splitting one.
pub(crate) fn cut(text: &str, n: usize) -> String {
    match text.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

/// What a refused tool call asked for: its command, file, URL or query, else its input, at most 300 characters.
pub fn refused_input(input: &Value) -> String {
    for k in ["command", "file_path", "path", "notebook_path", "url", "query", "pattern"] {
        if let Some(v) = input.get(k).and_then(Value::as_str) {
            return cut(v, 300);
        }
    }
    cut(&input.to_string(), 300)
}

/// The refused tool calls in a Claude Code result line (`permission_denials`: tool_name, tool_use_id, tool_input).
fn refusals(v: &Value) -> Vec<RunEvent> {
    v.get("permission_denials").and_then(Value::as_array).into_iter().flatten()
        .map(|d| RunEvent::Refused { tool: s(&d["tool_name"]), input: refused_input(&d["tool_input"]), reason: String::new() })
        .collect()
}

/// What a tool call is about: its file, command, pattern or URL, else the start of its input.
pub(crate) fn summarize(input: &Value) -> String {
    for k in ["file_path", "path", "command", "pattern", "url", "notebook_path", "description"] {
        if let Some(v) = input.get(k).and_then(Value::as_str) {
            return cut(v, 120);
        }
    }
    cut(&input.to_string(), 120)
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(t) => t.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// One line of stream-json → zero or more events. Blank → none; broken JSON → `Other{invalid}`; never panics.
pub fn parse_line(line: &str) -> Vec<RunEvent> {
    let line = line.trim();
    if line.is_empty() {
        return vec![];
    }
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![RunEvent::Other { raw_type: "invalid".into() }];
    };
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("unknown");
    let blocks = || v.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
    match ty {
        "system" if v.get("subtype").and_then(Value::as_str) == Some("init") => {
            vec![RunEvent::Init { session_id: s(&v["session_id"]), model: s(&v["model"]) }]
        }
        "assistant" => {
            let out: Vec<RunEvent> = blocks().iter().map(|b| match b.get("type").and_then(Value::as_str).unwrap_or("") {
                "text" => RunEvent::Text { text: s(&b["text"]) },
                "tool_use" => RunEvent::ToolUse { name: s(&b["name"]), summary: summarize(&b["input"]) },
                other => RunEvent::Other { raw_type: if other.is_empty() { "assistant".into() } else { other.into() } },
            }).collect();
            if out.is_empty() { vec![RunEvent::Other { raw_type: "assistant".into() }] } else { out }
        }
        "user" => {
            let out: Vec<RunEvent> = blocks().iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
                .map(|b| RunEvent::ToolResult {
                    is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                    preview: cut(&result_text(&b["content"]), 200),
                }).collect();
            if out.is_empty() { vec![RunEvent::Other { raw_type: "user".into() }] } else { out }
        }
        "result" => {
            let subtype = s(&v["subtype"]);
            let u = &v["usage"];
            let n = |k: &str| u.get(k).and_then(Value::as_i64).unwrap_or(0);
            // What was refused, then the result.
            let mut out = refusals(&v);
            out.push(RunEvent::Result {
                is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(subtype != "success"),
                text: s(&v["result"]),
                cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
                // Cached input is still input: count it, so token totals match what the run used.
                input_tokens: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"),
                output_tokens: n("output_tokens"),
                num_turns: v.get("num_turns").and_then(Value::as_i64).unwrap_or(0),
                cache_read_tokens: n("cache_read_input_tokens"),
                subtype,
            });
            out
        }
        "gizai_note" => vec![RunEvent::Note { text: s(&v["text"]) }],
        "control_request" => match permission_ask(&v) {
            Some((request_id, tool, input, suggestions)) => vec![RunEvent::PermissionAsk { request_id, tool, input, suggestions }],
            None => vec![RunEvent::Other { raw_type: "control_request".into() }],
        },
        "rate_limit_event" if v.get("rate_limit_info").is_some_and(Value::is_object) => vec![RunEvent::Limits { info: v["rate_limit_info"].clone() }],
        other => vec![RunEvent::Other { raw_type: other.into() }],
    }
}

/// HT-101: a card's run on a new wire (`wires::acp::RunWire`) reads the chat's events (`ChatEvent`) as the Run panel's: the
/// session, every finished text, a tool call with what it is about, its result's start, the result, a question whether a tool
/// may run and your plan's limits. What only the chat shows (text as it is written, what the answer does now, how full the
/// context is) is left out. Claude Code's card runs keep their own parser (`parse_line`).
pub fn run_events(ev: &crate::chat_stream::ChatEvent) -> Vec<RunEvent> {
    use crate::chat_stream::ChatEvent as C;
    match ev {
        C::Init { session_id, model, .. } => vec![RunEvent::Init { session_id: session_id.clone(), model: model.clone() }],
        C::Text { text } if !text.trim().is_empty() => vec![RunEvent::Text { text: text.clone() }],
        C::ToolUse { name, input, .. } => vec![RunEvent::ToolUse { name: name.clone(), summary: summarize(input) }],
        C::ToolResult { is_error, text, .. } => vec![RunEvent::ToolResult { is_error: *is_error, preview: cut(text, 200) }],
        C::Result { is_error, subtype, text, cost_usd, input_tokens, output_tokens, num_turns, cache_read_tokens, .. } => vec![RunEvent::Result {
            is_error: *is_error, subtype: subtype.clone(), text: text.clone(), cost_usd: *cost_usd, input_tokens: *input_tokens,
            output_tokens: *output_tokens, num_turns: *num_turns, cache_read_tokens: *cache_read_tokens,
        }],
        C::Limits { info } => vec![RunEvent::Limits { info: info.clone() }],
        C::PermissionAsk { request_id, tool, input, suggestions } => vec![RunEvent::PermissionAsk {
            request_id: request_id.clone(), tool: tool.clone(), input: input.clone(), suggestions: suggestions.clone(),
        }],
        C::Other { raw_type } => vec![RunEvent::Other { raw_type: raw_type.clone() }],
        C::Text { .. } | C::BlockStart | C::Delta { .. } | C::Context { .. } | C::ThinkingStart | C::ToolStart { .. } | C::Compacting
        | C::Compacted | C::Retrying | C::Replayed { .. } | C::Jobs { .. } | C::JobStarted { .. } | C::JobUpdated { .. } | C::JobEnded { .. }
        | C::TurnStart | C::TurnEnd | C::Usage { .. } | C::ResultOf { .. } => vec![],
    }
}
