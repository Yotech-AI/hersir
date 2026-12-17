//! HT-108: Codex in the flow tests of a card's run, on Linux and macOS: the node fake of its app server
//! (crates/gizai-agents/tests/fake-codex-app-server.cjs, started by fake-codex.sh), as a card's run on Codex goes through its app
//! server since `codex exec` and fake-cli.sh's part for it went. Shared by the tests beside it.
#![allow(dead_code)] // on Windows the tests that use these are left out

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The program of a Codex CLI saved in Settings → Coding CLIs.
pub const FAKE_CODEX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-codex.sh");

/// The fake's own folder in `tmp`, made: its threads and what each process heard are kept there, not in the run's temp folder,
/// which Hersir empties when a run ends (a stopped run's thread must still be there to continue).
pub fn folder(tmp: &Path) -> PathBuf {
    let dir = tmp.join("fake-codex");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The environment line that gives the fake its folder `dir` (`folder`).
pub fn dir_line(dir: &Path) -> String {
    format!("FAKE_CODEX_DIR={}", dir.display())
}

/// What each app server the fake was started as heard (fake-codex-calls.jsonl in `dir`), oldest first: {argv, cwd, requests:
/// [{method, params}], prompts, answers, thread, config, effort, model, …}.
pub fn calls(dir: &Path) -> Vec<Value> {
    std::fs::read_to_string(dir.join("fake-codex-calls.jsonl")).unwrap_or_default().lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect()
}

/// The last app server's call (`calls`).
pub fn last(dir: &Path) -> Value {
    calls(dir).pop().unwrap_or_else(|| panic!("the fake Codex never ran in {}", dir.display()))
}

/// The params of the request `method` in `call`.
pub fn request<'a>(call: &'a Value, method: &str) -> &'a Value {
    &call["requests"].as_array().unwrap().iter().find(|r| r["method"] == method).unwrap_or_else(|| panic!("no {method}: {call}"))["params"]
}

/// Whether `call` has a request `method`.
pub fn asked(call: &Value, method: &str) -> bool {
    call["requests"].as_array().is_some_and(|r| r.iter().any(|r| r["method"] == method))
}

/// The thread's request in `call`: `thread/start`, or `thread/resume` for a run that continues.
pub fn thread_request(call: &Value) -> &Value {
    if asked(call, "thread/resume") { request(call, "thread/resume") } else { request(call, "thread/start") }
}

/// The writable roots of the turn's sandbox policy in `call` (`sandboxPolicy` in `turn/start`).
pub fn roots(call: &Value) -> Vec<String> {
    let policy = &request(call, "turn/start")["sandboxPolicy"];
    serde_json::from_value(policy["writableRoots"].clone()).unwrap_or_else(|e| panic!("{e}: {policy}"))
}

/// The first prompt `call` was given (the card's prompt, which went in through the wire).
pub fn prompt(call: &Value) -> String {
    call["prompts"][0].as_str().unwrap_or_else(|| panic!("no prompt: {call}")).to_string()
}
