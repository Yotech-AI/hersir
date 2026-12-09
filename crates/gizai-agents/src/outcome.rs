//! The agent's verdict: the last `HERSIR_RESULT: {json}` line of its final message (`GIZAI_RESULT:` before GA-434, which
//! still counts).
use serde::{Deserialize, Deserializer, Serialize};

pub const OUTCOMES: [&str; 5] = ["ready_for_testing", "qa_pass", "qa_fail", "needs_decision", "deployed"];

/// What a result line starts with: `HERSIR_RESULT:`, which agents are told to end with since GA-434, and `GIZAI_RESULT:`,
/// which they were told before. Both count, so a run whose instructions still say the older name, and the runs before,
/// keep their outcome.
pub const RESULT_PREFIXES: [&str; 2] = ["HERSIR_RESULT:", "GIZAI_RESULT:"];

/// The JSON of `line` (after any spaces at its start) when it is a result line, either name (`RESULT_PREFIXES`), trimmed.
pub fn result_json(line: &str) -> Option<&str> {
    let line = line.trim_start();
    RESULT_PREFIXES.into_iter().find_map(|prefix| line.strip_prefix(prefix)).map(str::trim)
}

/// Whether `line` (after any spaces at its start) is a result line, either name.
pub fn is_result_line(line: &str) -> bool {
    result_json(line).is_some()
}

/// Whether `text` has a result line anywhere, either name.
pub fn has_result_line(text: &str) -> bool {
    RESULT_PREFIXES.iter().any(|prefix| text.contains(prefix))
}

/// The JSON of the last result line in `text`, either name, or None without one.
fn last_result_json(text: &str) -> Option<&str> {
    text.lines().rev().find_map(result_json)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub outcome: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub issues: Vec<String>,
    /// "Run this for me" (GA-31): on a `needs_decision`, the commands the agent may not run (sudo, an install, one its
    /// list refuses) that it asks the user to run, each exactly as it is to be typed. Optional: older result lines have
    /// none. A single command as a string counts as a list of one; anything else, and blank entries, are left out.
    #[serde(default, deserialize_with = "commands", skip_serializing_if = "Vec::is_empty")]
    pub run_for_me: Vec<String>,
}

/// `run_for_me` as the agent wrote it: a list of commands, or one command as a string. A value of another kind
/// doesn't spoil the result line; it only asks for nothing.
fn commands<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let list = match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => vec![s],
        serde_json::Value::Array(items) => items.into_iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => vec![],
    };
    Ok(list.into_iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect())
}

/// None when there is no result line, the last one isn't valid JSON, or its outcome is unknown.
pub fn parse(final_text: &str) -> Option<Outcome> {
    let o: Outcome = serde_json::from_str(last_result_json(final_text)?).ok()?;
    OUTCOMES.contains(&o.outcome.as_str()).then_some(o)
}

/// Docs (devdocs): the optional `changelog` on the last result line that `parse` accepts, the card's line in its project's
/// changelog as its builder wrote it: `{"type": "Fixed", "text": "Search finds names"}` gives ("Fixed", "Search finds
/// names"). None without it, or with either part missing or blank. Apart from `Outcome`, like `learned`.
pub fn changelog(final_text: &str) -> Option<(String, String)> {
    parse(final_text)?;
    let v: serde_json::Value = serde_json::from_str(last_result_json(final_text)?).ok()?;
    let entry = v.get("changelog")?;
    let (kind, text) = (entry.get("type")?.as_str()?.trim(), entry.get("text")?.as_str()?.trim());
    (!kind.is_empty() && !text.is_empty()).then(|| (kind.to_string(), text.to_string()))
}

/// At most this many `learned` lines are kept from one result.
pub const MAX_LEARNED: usize = 20;

/// Memory (GA-19): the optional `learned` list on the last result line that `parse` accepts, the short lines the agent
/// wants kept in its own notes. A single string counts as a list of one; blank entries, other values and a result line
/// without the list give nothing. Apart from `Outcome`, so a result line parses as it always did.
pub fn learned(final_text: &str) -> Vec<String> {
    if parse(final_text).is_none() {
        return vec![];
    }
    let Some(json) = last_result_json(final_text) else { return vec![] };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let list = match v.get("learned") {
        Some(serde_json::Value::String(s)) => vec![s.clone()],
        Some(serde_json::Value::Array(items)) => items.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => vec![],
    };
    list.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).take(MAX_LEARNED).collect()
}
