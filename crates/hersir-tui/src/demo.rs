//! The demo data (`hersir-tui --demo`): sample answers to the window's commands, kept in `demo/` and built into the
//! program, so it needs no Hersir. `demo/make-demo.mjs` makes them from the window's browser preview
//! (`src/browser/fixtures.json`), in its format: a command's answer, or `{"$by": <argument>, "$answers": {<value>: …}}`
//! for an answer per value of one argument.
use crate::source::{Answer, Connection, Source, SourceError};
use serde_json::{Map, Value};
use std::time::{SystemTime, UNIX_EPOCH};

/// One file per command.
const ANSWERS: &[(&str, &str)] = &[
    ("you_id", include_str!("../demo/you_id.json")),
    ("list_teams", include_str!("../demo/list_teams.json")),
    ("get_team", include_str!("../demo/get_team.json")),
    ("list_projects", include_str!("../demo/list_projects.json")),
    ("list_tasks", include_str!("../demo/list_tasks.json")),
    ("get_task", include_str!("../demo/get_task.json")),
    ("get_builds_on", include_str!("../demo/get_builds_on.json")),
    ("list_comments", include_str!("../demo/list_comments.json")),
    ("list_runs", include_str!("../demo/list_runs.json")),
    ("list_files", include_str!("../demo/list_files.json")),
    ("live_runs", include_str!("../demo/live_runs.json")),
    ("run_events", include_str!("../demo/run_events.json")),
    ("card_changes", include_str!("../demo/card_changes.json")),
    ("run_changes", include_str!("../demo/run_changes.json")),
    ("card_file_diff", include_str!("../demo/card_file_diff.json")),
    ("list_screenshots", include_str!("../demo/list_screenshots.json")),
    ("open_file", include_str!("../demo/open_file.json")),
];

/// Every demo screenshot's picture: a board, as a PNG.
const PICTURE: &[u8] = include_bytes!("../demo/shot.png");

/// When the demo's times were written (ms).
const WRITTEN_AT: &str = include_str!("../demo/writtenAt.json");

pub struct DemoSource {
    answers: Map<String, Value>,
}

impl DemoSource {
    /// The demo data with its times moved to now: what was 2 hours before it was written is 2 hours ago.
    pub fn new() -> DemoSource {
        DemoSource::at(now_ms())
    }

    /// The demo data with its times moved so that it was written at `now` (ms).
    pub fn at(now: i64) -> DemoSource {
        let written: i64 = WRITTEN_AT.trim().parse().expect("demo/writtenAt.json holds a number");
        let mut answers = Map::new();
        for (cmd, text) in ANSWERS {
            let mut value: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("demo/{cmd}.json isn't JSON: {e}"));
            shift_times(&mut value, now - written);
            answers.insert((*cmd).to_string(), value);
        }
        DemoSource { answers }
    }
}

impl Default for DemoSource {
    fn default() -> Self {
        DemoSource::new()
    }
}

impl Source for DemoSource {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        // as Hersir answers the terminal: where the file is on this computer (written for the demo)
        if cmd == "screenshot_bytes" {
            let id = args.get("fileId").and_then(Value::as_str).unwrap_or("shot");
            return demo_file(id, PICTURE).map(|path| serde_json::json!({ "path": path, "mime": "image/png" }));
        }
        if cmd == "open_file" {
            let file = self.answer(cmd, &args)?;
            let id = args.get("id").and_then(Value::as_str).unwrap_or("file");
            let bytes = if file.get("picture").and_then(Value::as_bool) == Some(true) {
                PICTURE.to_vec()
            } else {
                file.get("text").and_then(Value::as_str).unwrap_or("").as_bytes().to_vec()
            };
            return demo_file(id, &bytes).map(|path| serde_json::json!({ "path": path, "mime": file.get("mime") }));
        }
        self.answer(cmd, &args)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Demo data".into(), problem: false }
    }
}

/// Writes a demo file where Hersir would keep it (`hersir-tui-demo` in the temporary folder, named by its id, without
/// an extension, as Hersir's stored files are) and gives its path.
fn demo_file(id: &str, bytes: &[u8]) -> Answer<String> {
    let fail = |e: std::io::Error| SourceError(format!("The demo couldn't write its file: {e}"));
    let dir = std::env::temp_dir().join("hersir-tui-demo");
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let name: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let path = dir.join(name);
    if std::fs::metadata(&path).map(|m| m.len() != bytes.len() as u64).unwrap_or(true) {
        std::fs::write(&path, bytes).map_err(fail)?;
    }
    Ok(path.to_string_lossy().into_owned())
}

impl DemoSource {
    fn answer(&self, cmd: &str, args: &Value) -> Answer<Value> {
        let Some(answer) = self.answers.get(cmd) else {
            return Err(SourceError(format!("The demo data has no answer to {cmd}")));
        };
        let Some(by) = answer.get("$by").and_then(Value::as_str) else {
            return Ok(answer.clone());
        };
        let key = match args.get(by) {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => "null".to_string(),
        };
        answer
            .get("$answers")
            .and_then(|a| a.get(&key))
            .cloned()
            .ok_or_else(|| SourceError(format!("The demo data has no answer to {cmd} for {by} {key}")))
    }
}

/// Moves every time (a field named `at` or ending in `At`, above 0) by `delta` ms, as the browser preview does.
fn shift_times(v: &mut Value, delta: i64) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(|x| shift_times(x, delta)),
        Value::Object(fields) => {
            for (k, x) in fields.iter_mut() {
                match x.as_i64() {
                    Some(t) if t > 0 && (k == "at" || k.ends_with("At")) => *x = Value::from(t + delta),
                    _ => shift_times(x, delta),
                }
            }
        }
        _ => {}
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
