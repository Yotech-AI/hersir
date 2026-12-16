// Linux and macOS only: the Chief's turns run a Python script as a fake Claude Code, over the Unix socket.
#![cfg(unix)]
//! HT-65 QA, in the app, with the fake Claude Code only (never the real one), in a data folder of the test's own:
//! - The pill's pick (`set_chief_runs_on`, which calls `runs_on::set_chief`) of Sonnet and Medium makes the Chief's next
//!   answer start Claude Code with `--model sonnet --effort medium`; Settings → Defaults shows the Chief's line changed, the
//!   Chief is on Default, and the main chat's own Runs on is cleared. `thread_runs_on` (`runs_on::thread`) says so first.
//! - A pick of an Other CLI (Crush; HT-102: Codex runs the chat) is refused with "the chat runs on Claude Code only" and changes nothing: the next answer runs on what
//!   it did.
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use gizai_core::clis::{self, Cli};
use gizai_core::model::*;
use gizai_core::runs_on::{self, Defaults, RunsOn};
use gizai_core::{chat, settings, team};
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::Value;

const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// The value after `name` in the last start of the fake chat CLI.
fn last_flag(st: &AppState, name: &str) -> Option<String> {
    let calls = std::fs::read_to_string(st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default();
    let last: Value = serde_json::from_str(calls.lines().last().expect("a start of Claude Code")).unwrap();
    let argv: Vec<String> = serde_json::from_value(last["argv"].clone()).unwrap();
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1).cloned())
}

/// A message in the main chat; the `--model` and `--effort` the fake Claude Code got for its answer.
async fn answer(st: &AppState, main: &str, text: &str) -> (Option<String>, Option<String>) {
    let (_, done) = app_chat::send(st, Some(main.to_string()), text.into(), None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    (last_flag(st, "--model"), last_flag(st, "--effort"))
}

fn some(m: &str, e: &str) -> (Option<String>, Option<String>) {
    (Some(m.into()), Some(e.into()))
}

#[tokio::test(flavor = "multi_thread")]
async fn picking_sonnet_and_medium_in_the_pill_makes_the_chiefs_next_answer_run_on_them_and_an_other_cli_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    let saved = clis::save(&st.db, vec![Cli { name: "Crush".into(), kind: "other".into(), command: "crush".into(), ..Default::default() }]).unwrap();
    let crush = saved.iter().find(|c| c.name == "Crush").unwrap().id.clone();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    // the Chief on a line of its own, the chief line another one
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        adapter: "claude_code".into(), model: Some("haiku".into()), effort: Some("low".into()), runs_on_default: Some(false), ..Default::default() }).unwrap();
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { chief: line("claude_code", Some("opus"), Some("high")), ..Default::default() }).unwrap();
    assert!(!team::agent(&st.db, &chief).unwrap().runs_on_default);
    let _server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    // the main chat with a Runs on of its own
    app_chat::set_cli(&st, &main, Some("claude_code")).unwrap();
    assert_eq!(chat::get_thread(&st.db, &main).unwrap().cli.as_deref(), Some("claude_code"));
    assert_eq!(runs_on::thread(&st.db, &main).unwrap(), line("claude_code", Some("haiku"), Some("low")));
    assert_eq!(answer(&st, &main, "hello").await, some("haiku", "low"), "the Chief's own line first");

    // an Other CLI (HT-102: Codex runs the chat now): refused with chat_problem's words, and nothing changes
    let e = runs_on::set_chief(&st.db, &st.you_id, line(&crush, None, None)).unwrap_err().to_string();
    assert!(e.contains("the chat runs on Claude Code only"), "{e}");
    assert_eq!(runs_on::defaults(&st.db).unwrap().chief, line("claude_code", Some("opus"), Some("high")));
    assert!(!team::agent(&st.db, &chief).unwrap().runs_on_default);
    assert_eq!(chat::get_thread(&st.db, &main).unwrap().cli.as_deref(), Some("claude_code"));
    assert_eq!(answer(&st, &main, "still there?").await, some("haiku", "low"), "the next answer runs on what it did");

    // the pill's pick: Sonnet and Medium
    let pick = line("claude_code", Some("sonnet"), Some("medium"));
    assert_eq!(runs_on::set_chief(&st.db, &st.you_id, pick.clone()).unwrap(), pick);
    assert_eq!(runs_on::defaults(&st.db).unwrap().chief, pick, "Settings → Defaults shows the Chief's line changed");
    assert!(team::agent(&st.db, &chief).unwrap().runs_on_default, "the Chief is on Default");
    assert_eq!(chat::get_thread(&st.db, &main).unwrap().cli, None, "the main chat's own Runs on is cleared");
    assert_eq!(runs_on::thread(&st.db, &main).unwrap(), pick, "thread_runs_on says what the next answer runs on");
    assert_eq!(answer(&st, &main, "and now?").await, some("sonnet", "medium"), "the Chief's next answer runs on the pick");
}
