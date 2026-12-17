// Linux and macOS only: the Coordinators' turns run a Python script as a fake Claude Code, over the Unix socket.
#![cfg(unix)]
//! HT-59 QA, in the app, with the fake Claude Code only (never the real one), in a data folder of the test's own:
//! - The Coordinators' pill's pick (`set_coordinators_runs_on`, which calls `runs_on::set_coordinators`) of Claude 2, Sonnet
//!   and High makes every Coordinator's next turn start Claude 2's Claude Code with `--model sonnet --effort high`: also one
//!   that had its own line, and one whose conversation had its own Runs on. Settings → Defaults shows the Coordinators' line
//!   changed; `coordinators_runs_on` (`runs_on::coordinators`) says so.
//! - A Coordinator answering during the pick finishes on the line it started on; its next turn runs on the pick.
//! - A pick of an Other CLI (Crush; HT-102: Codex runs the chat) is refused with "the chat runs on Claude Code only" and changes nothing.
//! - Over Use from other devices (the phone app): `coordinators_runs_on` is a read a device may call, answering the card's
//!   shape `{ line, counts: [{ line, n }] }`; `set_coordinators_runs_on` is the host's only.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::clis::{self, Cli};
use gizai_core::model::*;
use gizai_core::runs_on::{self, Defaults, RunsOn};
use gizai_core::{chat, coordinator, settings, team};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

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

struct T {
    st: AppState,
    chief: String,
    crush: String,
    /// The second Claude Code account ("Claude 2"), and its CLAUDE_CONFIG_DIR.
    claude2: String,
    acct2: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// What one start of the fake Claude Code got: `--model`, `--effort`, and its account (CLAUDE_CONFIG_DIR).
#[derive(Debug, PartialEq)]
struct Start {
    model: Option<String>,
    effort: Option<String>,
    account: String,
}

async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let acct2 = st.data_dir.join("acct-2").display().to_string();
    let saved = clis::save(&st.db, vec![
        Cli { name: "Crush".into(), kind: "other".into(), command: "crush".into(), ..Default::default() },
        Cli { name: "Claude 2".into(), kind: "claude_code".into(), command: FAKE.into(),
              env: vec![format!("CLAUDE_CONFIG_DIR={acct2}"), "FAKE_HAS_USAGE=1".into()], ..Default::default() },
    ]).unwrap();
    let id = |n: &str| saved.iter().find(|c| c.name == n).unwrap().id.clone();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    // the Coordinators' line: Opus, Max
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { chief: line("claude_code", Some("opus"), Some("high")),
        coordinators: line("claude_code", Some("opus"), Some("max")), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { crush: id("Crush"), claude2: id("Claude 2"), acct2, st, chief, _dir: dir, _server: server }
}

impl T {
    /// A project the Chief makes with create_project, which makes its Coordinator: the project's id.
    async fn project(&self, key: &str) -> String {
        let v = tools::call(&self.st, &self.chief, "create_project", json!({"name": format!("Project {key}"), "key": key})).await.unwrap();
        let p = v["project"]["id"].as_str().unwrap().to_string();
        assert!(coordinator::of(&self.st.db, &p).unwrap().is_some(), "{key} has its Coordinator");
        p
    }
    fn coordinator(&self, project: &str) -> team::Member {
        coordinator::of(&self.st.db, project).unwrap().unwrap()
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn start_of(call: &Value) -> Start {
        let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
        let flag = |name: &str| argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1).cloned());
        Start { model: flag("--model"), effort: flag("--effort"), account: call["account"].as_str().unwrap_or_default().to_string() }
    }
    /// The Chief's message to `project`'s Coordinator: its turn, which succeeded, and what the fake was started with.
    async fn turn(&self, project: &str, text: &str) -> Start {
        let n = self.calls().len();
        let sent = gizai_lib::coordinator::send(&self.st, project, text, &self.chief).await.unwrap();
        assert!(!sent.queued, "nothing ran in the thread");
        let Ok(s) = tokio::time::timeout(Duration::from_secs(30), sent.done).await else {
            let said: Vec<String> = chat::messages(&self.st.db, &sent.thread_id).unwrap().into_iter()
                .map(|m| format!("{}: {}", m.role, m.body_md.unwrap_or_default())).collect();
            panic!("{project}: the turn didn't finish in 30 s; the fake's starts: {:?}; the conversation: {said:?}", self.calls());
        };
        let s = s.unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        let calls = self.calls();
        assert_eq!(calls.len(), n + 1, "one start of Claude Code");
        Self::start_of(calls.last().unwrap())
    }
    /// The CLI and model the last turn in `thread` recorded (`runs.adapter`, `runs.model`), and its status.
    fn last_run(&self, thread: &str) -> (String, Option<String>, String) {
        self.st.db.read(|c| Ok(c.query_row(
            "SELECT adapter, model, status FROM runs WHERE chat_thread_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 1", [thread],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)).unwrap()
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn on(model: &str, effort: &str, account: &str) -> Start {
    Start { model: Some(model.into()), effort: Some(effort.into()), account: account.into() }
}

#[tokio::test(flavor = "multi_thread")]
async fn picking_claude_2_sonnet_and_high_makes_every_coordinators_next_turn_run_on_them_and_one_answering_finishes_on_its_old_line() {
    let t = setup().await;
    let home = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let (ht, ga, un) = (t.project("HT").await, t.project("GA").await, t.project("UN").await);
    let ht_thread = coordinator::thread(&t.st.db, &t.st.you_id, &ht).unwrap();
    let ga_thread = coordinator::thread(&t.st.db, &t.st.you_id, &ga).unwrap();
    // GA's Coordinator on a line of its own (its form): Haiku, Low
    let g = t.coordinator(&ga);
    team::update_agent(&t.st.db, &t.st.you_id, &g.actor_id, AgentInput { name: g.name.clone(), role_key: g.role_key.clone(), adapter: "claude_code".into(),
        model: Some("haiku".into()), effort: Some("low".into()), instructions_md: g.instructions_md.clone(), runs_on_default: Some(false),
        ..Default::default() }).unwrap();
    // HT's conversation with a Runs on of its own: the built-in Claude Code account
    app_chat::set_cli(&t.st, &ht_thread, Some("claude_code")).unwrap();
    assert_eq!(chat::get_thread(&t.st.db, &ht_thread).unwrap().cli.as_deref(), Some("claude_code"));

    // before: each on its own line; the pill says mixed
    assert_eq!(t.turn(&ht, "hello HT").await, on("opus", "max", &home));
    assert_eq!(t.turn(&ga, "hello GA").await, on("haiku", "low", &home));
    assert_eq!(t.turn(&un, "hello UN").await, on("opus", "max", &home));
    let before = runs_on::coordinators(&t.st.db).unwrap();
    assert_eq!(before.line, None);
    assert_eq!(before.counts.iter().map(|c| c.n).collect::<Vec<_>>(), vec![2, 1]);

    // GA's Coordinator is answering when the pick comes
    std::fs::remove_file(t.st.data_dir.join("chat/fake-waiting")).ok();
    std::fs::remove_file(t.st.data_dir.join("chat/fake-go")).ok();
    let n = t.calls().len();
    let sent = gizai_lib::coordinator::send(&t.st, &ga, "FAKE_CHAT_WAIT a long one", &t.chief).await.unwrap();
    t.until("GA's answer to start", || t.st.data_dir.join("chat/fake-waiting").exists()).await;
    assert_eq!(T::start_of(&t.calls()[n]), on("haiku", "low", &home), "it started on its own line");

    // the pill's pick: Claude 2, Sonnet, High
    let pick = line(&t.claude2, Some("sonnet"), Some("high"));
    assert_eq!(runs_on::set_coordinators(&t.st.db, &t.st.you_id, pick.clone()).unwrap(), pick);
    assert_eq!(runs_on::defaults(&t.st.db).unwrap().coordinators, pick, "Settings → Defaults shows the Coordinators' line changed");
    for p in [&ht, &ga, &un] {
        assert!(t.coordinator(p).runs_on_default, "every Coordinator on Default");
    }
    assert_eq!(chat::get_thread(&t.st.db, &ht_thread).unwrap().cli, None, "HT's conversation's own Runs on is cleared");
    let after = runs_on::coordinators(&t.st.db).unwrap();
    assert_eq!((after.line, after.counts.len(), after.counts[0].n), (Some(pick.clone()), 1, 3), "coordinators_runs_on says so");

    // GA's answer finishes on the line it started on
    std::fs::write(t.st.data_dir.join("chat/fake-go"), "").unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("GA's answer finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert_eq!(t.calls().len(), n + 1, "no second start for it");
    assert_eq!(t.last_run(&ga_thread), ("claude_code".into(), Some("haiku".into()), "succeeded".into()), "recorded on its old line");
    // fake-go stays: GA's hand-over to Claude 2 below carries that message's words (FAKE_CHAT_WAIT) into the new session

    // every Coordinator's next turn: Claude 2's account, Sonnet, High; also GA's (its own line) and HT's (its own Runs on)
    for (p, key) in [(&ht, "HT"), (&ga, "GA"), (&un, "UN")] {
        assert_eq!(t.turn(p, &format!("and now, {key}?")).await, on("sonnet", "high", &t.acct2), "{key}'s next turn runs on the pick");
        // on another Claude Code account, its conversation is handed over there (as the Chief's is, HT-65)
        let thread = coordinator::thread(&t.st.db, &t.st.you_id, p).unwrap();
        let notes: Vec<String> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "system")
            .map(|m| m.body_md.unwrap_or_default()).collect();
        assert!(notes.iter().any(|n| n.starts_with("Now on Claude 2.")), "{key}: {notes:?}");
    }
    assert_eq!(t.last_run(&ga_thread), (t.claude2.clone(), Some("sonnet".into()), "succeeded".into()));

    // an Other CLI (HT-102: Codex runs the chat now): refused with chat_problem's words, and nothing changes
    let e = runs_on::set_coordinators(&t.st.db, &t.st.you_id, line(&t.crush, None, None)).unwrap_err().to_string();
    assert!(e.contains("the chat runs on Claude Code only"), "{e}");
    assert_eq!(runs_on::defaults(&t.st.db).unwrap().coordinators, pick);
    assert_eq!(t.turn(&ht, "still there?").await, on("sonnet", "high", &t.acct2), "the next turn runs on what it did");
}

/// A device's calls run the real Tauri commands (`tauri_runner` over Tauri's mock app, as `remote_dispatch_test` does), so
/// this test has no async runtime of its own; the Coordinators are made in core.
#[test]
fn a_device_may_read_coordinators_runs_on_in_the_cards_shape_and_only_the_host_sets_it() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    // the host is "PC", as its refusals name it
    st.db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'PC' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { coordinators: line("claude_code", Some("opus"), Some("max")), ..Default::default() }).unwrap();
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let mac = Caller { device_id: "0198c0de-0000-7000-8000-00000000a11c".into(), name: "MacBook".into(), scope: "full".into() };
    let call = |cmd: &str, args: Value| handler(&st, &mac, cmd, &args);
    let project = |key: &str| {
        let p = gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: format!("Project {key}"), key: key.into(), ..Default::default() }).unwrap();
        let c = coordinator::ensure(&st.db, &st.you_id, &p).unwrap().expect("its Coordinator");
        (p, c)
    };

    // no Coordinator yet: the coordinators line, no counts
    let opus_max = json!({"cli": "claude_code", "model": "opus", "effort": "max"});
    assert_eq!(call("coordinators_runs_on", json!({})).unwrap(), json!({"line": opus_max, "counts": []}));
    let ((_, ht), (_, ga)) = (project("HT"), project("GA"));
    assert_eq!(call("coordinators_runs_on", json!({})).unwrap(), json!({"line": opus_max, "counts": [{"line": opus_max, "n": 2}]}));
    // GA's on Sonnet, High of its own: mixed
    let g = team::agent(&st.db, &ga).unwrap();
    team::update_agent(&st.db, &st.you_id, &ga, AgentInput { name: g.name.clone(), role_key: g.role_key.clone(), adapter: "claude_code".into(),
        model: Some("sonnet".into()), effort: Some("high".into()), instructions_md: g.instructions_md.clone(), runs_on_default: Some(false),
        ..Default::default() }).unwrap();
    assert_eq!(call("coordinators_runs_on", json!({})).unwrap(), json!({"line": null, "counts": [
        {"line": opus_max, "n": 1}, {"line": {"cli": "claude_code", "model": "sonnet", "effort": "high"}, "n": 1}]}));

    // setting it is the host's: refused before its arguments are read, and nothing changes
    let r = call("set_coordinators_runs_on", json!({"runsOn": {"cli": "claude_code", "model": "haiku", "effort": null}}));
    assert_eq!(r, Err(("This can only be done on PC itself.".to_string(), "host_only".to_string())));
    assert_eq!(runs_on::defaults(&st.db).unwrap().coordinators, line("claude_code", Some("opus"), Some("max")));
    assert!(!team::agent(&st.db, &ga).unwrap().runs_on_default);
    assert!(team::agent(&st.db, &ht).unwrap().runs_on_default);
}
