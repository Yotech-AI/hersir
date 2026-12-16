// Linux and macOS only: the Coordinators' turns run a Python script as a fake Claude Code, over the Unix socket.
#![cfg(unix)]
//! HT-71 QA: a Coordinator's conversation gets the Chief chat's text box. The backend its box and its pill call, in the app,
//! with the fake Claude Code only (never the real one), in a data folder of the test's own:
//! - A message with a file from its box (`message_coordinator` with `files`, `coordinator::send_yours_with`) reaches the
//!   Coordinator with the file: its Claude Code reads it ("Read: <the file's text>"), and the message in its thread names it.
//!   With a file the text may be empty; a folder is refused, naming it, and nothing is sent.
//! - Its pill's pick (`set_coordinator_runs_on`, `runs_on::set_coordinator`) changes only that Coordinator's next turn: its
//!   conversation's own Runs on is cleared, `thread_runs_on` (what the pill shows) says the pick, another Coordinator and the
//!   coordinators line stay as they were. Default (None) puts it back on the coordinators line. An Other CLI (Crush), and a project
//!   without a Coordinator, are refused, changing nothing.
//! - The queue under its conversation offers Send now once its messages wait (ChatQueue, `sendChatQueue` on its thread):
//!   that sends them.
//! - Over Use from other devices: `set_coordinator_runs_on` is the host's only; `message_coordinator` takes a device's
//!   uploads (`remote:` paths) as `send_chat` does, and refuses another path.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::clis::{self, Cli};
use gizai_core::model::*;
use gizai_core::runs_on::{self, Defaults, RunsOn};
use gizai_core::{chat, coordinator, projects, settings, team};
use gizai_lib::coordinator::{send_yours, send_yours_with};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

fn opus_max() -> RunsOn {
    line("claude_code", Some("opus"), Some("max"))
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
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// What one start of the fake Claude Code got: `--model`, `--effort`, and its account (CLAUDE_CONFIG_DIR).
#[derive(Debug, PartialEq)]
struct Start {
    model: Option<String>,
    effort: Option<String>,
    account: String,
}

fn on(model: &str, effort: &str, account: &str) -> Start {
    Start { model: Some(model.into()), effort: Some(effort.into()), account: account.into() }
}

/// Hersir with the fake Claude Code, the Chief, Hersir's MCP server, an Other CLI (Crush) and a second Claude Code account in Settings →
/// Coding CLIs, and the coordinators line on Opus, Max.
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
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { chief: line("claude_code", Some("opus"), Some("high")),
        coordinators: opus_max(), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { crush: id("Crush"), claude2: id("Claude 2"), acct2, st, chief, dir, _server: server }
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
    fn chat_dir(&self) -> PathBuf {
        self.st.data_dir.join("chat")
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.chat_dir().join("fake-calls.jsonl")).unwrap_or_default()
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
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("the turn finished in 30 s").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        let calls = self.calls();
        assert_eq!(calls.len(), n + 1, "one start of Claude Code");
        Self::start_of(calls.last().unwrap())
    }
    fn live(&self, thread: &str) -> bool {
        app_chat::live(&self.st).iter().any(|l| l.thread_id == thread)
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    /// Until the thread's turn is done and nothing waits in its queue.
    async fn idle(&self, thread: &str) {
        self.until("the Coordinator to be done", || !self.live(thread) && chat::queue(&self.st.db, thread).unwrap().is_empty()).await;
    }
    fn said(&self, thread: &str) -> Vec<(String, String)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().map(|m| (m.role, m.body_md.unwrap_or_default())).collect()
    }
    fn fresh_wait(&self) {
        let _ = std::fs::remove_file(self.chat_dir().join("fake-waiting"));
        let _ = std::fs::remove_file(self.chat_dir().join("fake-go"));
    }
}

// ---- a message with a file ----

#[tokio::test(flavor = "multi_thread")]
async fn a_message_with_a_file_from_its_box_reaches_the_coordinator_with_the_file() {
    let t = setup().await;
    let ht = t.project("HT").await;
    let notes = t.dir.path().join("export-columns.txt");
    std::fs::write(&notes, "id, name, total").unwrap();

    // the box's Send: the text and the file's path (as checkFiles answered it)
    let thread = send_yours_with(&t.st, &ht, "FAKE_READ_FILES which columns?", vec![notes.display().to_string()]).await.unwrap();
    assert_eq!(Some(thread.clone()), coordinator::thread_id(&t.st.db, &ht).unwrap(), "its own thread");
    t.until("its answer", || t.said(&thread).iter().any(|(r, _)| r == "agent")).await;
    t.idle(&thread).await;
    // its Claude Code read the file: the answer is the file's text
    assert!(t.said(&thread).iter().any(|(r, b)| r == "agent" && b == "Read: id, name, total"), "{:?}", t.said(&thread));
    // your message in its thread, by you, has the file
    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    let mine = msgs.iter().find(|m| m.role == "user").expect("your message");
    assert_eq!(mine.author_id.as_deref(), Some(t.st.you_id.as_str()));
    assert_eq!(mine.body_md.as_deref(), Some("FAKE_READ_FILES which columns?"));
    assert_eq!(mine.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), vec!["export-columns.txt"]);
    // the prompt named it under the Coordinators' line (attach_file takes these paths), at a copy of its own
    let prompt = t.calls().last().unwrap()["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains(app_chat::FILES_COORDINATOR), "{prompt}");
    let named = prompt.lines().find_map(|l| l.strip_prefix("- export-columns.txt: ")).expect("the file's line");
    assert_ne!(named, notes.display().to_string(), "a copy, not your file");
    assert_eq!(std::fs::read_to_string(named).unwrap(), "id, name, total");

    // with a file the text may be empty
    let sheet = t.dir.path().join("totals.txt");
    std::fs::write(&sheet, "42").unwrap();
    send_yours_with(&t.st, &ht, "  ", vec![sheet.display().to_string()]).await.unwrap();
    t.until("the message with only a file", || chat::messages(&t.st.db, &thread).unwrap().iter()
        .any(|m| m.role == "user" && m.files.iter().any(|f| f.name == "totals.txt"))).await;
    t.idle(&thread).await;
    // with neither, it is refused
    assert_eq!(send_yours_with(&t.st, &ht, " ", vec![]).await.unwrap_err(), "Write the message first");

    // a folder is refused, naming it, and nothing is sent
    let before = chat::messages(&t.st.db, &thread).unwrap().len();
    let folder = t.dir.path().join("a-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let e = send_yours_with(&t.st, &ht, "and this folder", vec![folder.display().to_string()]).await.unwrap_err();
    assert!(e.contains("a-folder"), "{e}");
    assert_eq!(chat::messages(&t.st.db, &thread).unwrap().len(), before);
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());
}

// ---- its own pill ----

#[tokio::test(flavor = "multi_thread")]
async fn its_pill_changes_only_that_coordinators_next_turn_and_default_puts_it_back_on_the_coordinators_line() {
    let t = setup().await;
    let home = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let (ht, dso) = (t.project("HT").await, t.project("DSO").await);
    let ht_thread = coordinator::thread(&t.st.db, &t.st.you_id, &ht).unwrap();
    let dso_thread = coordinator::thread(&t.st.db, &t.st.you_id, &dso).unwrap();
    // HT's conversation with a Runs on of its own: the built-in Claude Code account
    app_chat::set_cli(&t.st, &ht_thread, Some("claude_code")).unwrap();
    assert_eq!(t.turn(&ht, "hello HT").await, on("opus", "max", &home));
    assert_eq!(t.turn(&dso, "hello DSO").await, on("opus", "max", &home));
    // the pill shows the coordinators line (thread_runs_on)
    assert_eq!(runs_on::thread(&t.st.db, &ht_thread).unwrap(), opus_max());

    // HT's pill: Claude 2, Sonnet, High
    let pick = line(&t.claude2, Some("sonnet"), Some("high"));
    assert_eq!(runs_on::set_coordinator(&t.st.db, &t.st.you_id, &ht, Some(pick.clone())).unwrap(), pick);
    let c = t.coordinator(&ht);
    assert!(!c.runs_on_default, "HT's Coordinator has a line of its own");
    assert_eq!((c.adapter.as_deref(), c.model.as_deref(), c.effort.as_deref()), (Some(t.claude2.as_str()), Some("sonnet"), Some("high")));
    assert_eq!(chat::get_thread(&t.st.db, &ht_thread).unwrap().cli, None, "its conversation's own Runs on is cleared");
    assert_eq!(runs_on::thread(&t.st.db, &ht_thread).unwrap(), pick, "its pill shows the pick");
    // only HT's: DSO's Coordinator and the coordinators line stay
    assert!(t.coordinator(&dso).runs_on_default);
    assert_eq!(runs_on::thread(&t.st.db, &dso_thread).unwrap(), opus_max());
    assert_eq!(runs_on::defaults(&t.st.db).unwrap().coordinators, opus_max(), "Settings → Defaults unchanged");
    assert_eq!(runs_on::coordinators(&t.st.db).unwrap().line, None, "the Coordinators' pill says mixed");
    // HT's next turn runs on the pick, DSO's on the coordinators line
    assert_eq!(t.turn(&ht, "and now, HT?").await, on("sonnet", "high", &t.acct2));
    assert_eq!(t.turn(&dso, "and now, DSO?").await, on("opus", "max", &home));

    // Default · Opus 5.5 · Max: back on the coordinators line
    assert_eq!(runs_on::set_coordinator(&t.st.db, &t.st.you_id, &ht, None).unwrap(), opus_max());
    assert!(t.coordinator(&ht).runs_on_default);
    assert_eq!(runs_on::thread(&t.st.db, &ht_thread).unwrap(), opus_max());
    assert_eq!(runs_on::coordinators(&t.st.db).unwrap().line, Some(opus_max()));
    assert_eq!(t.turn(&ht, "back on Default?").await, on("opus", "max", &home));

    // an Other CLI (HT-102: Codex runs the chat now): refused with chat_problem's words, and nothing changes
    let e = runs_on::set_coordinator(&t.st.db, &t.st.you_id, &ht, Some(line(&t.crush, None, None))).unwrap_err().to_string();
    assert!(e.contains("the chat runs on Claude Code only"), "{e}");
    assert!(t.coordinator(&ht).runs_on_default);
    assert_eq!(runs_on::thread(&t.st.db, &ht_thread).unwrap(), opus_max());
    // a CLI that isn't in Settings → Coding CLIs: refused too
    assert!(runs_on::set_coordinator(&t.st.db, &t.st.you_id, &ht, Some(line("gone-cli", None, None))).is_err());
    assert!(t.coordinator(&ht).runs_on_default);
    // a project without a Coordinator, and one that isn't there
    let bare = projects::create(&t.st.db, &t.st.you_id, ProjectInput { name: "Bare".into(), key: "BA".into(), ..Default::default() }).unwrap();
    let e = runs_on::set_coordinator(&t.st.db, &t.st.you_id, &bare, Some(opus_max())).unwrap_err().to_string();
    assert!(e.contains("BA has no Coordinator"), "{e}");
    assert!(runs_on::set_coordinator(&t.st.db, &t.st.you_id, "no-such-project", None).is_err());
}

// ---- Send now on its queue ----

#[tokio::test(flavor = "multi_thread")]
async fn send_now_on_its_queue_sends_the_messages_that_wait_there() {
    let t = setup().await;
    let ht = t.project("HT").await;
    t.fresh_wait();
    let thread = send_yours(&t.st, &ht, "FAKE_CHAT_WAIT a long job").await.unwrap();
    t.until("its turn to start and wait", || t.chat_dir().join("fake-waiting").exists()).await;
    // the Chief hands on more meanwhile: it waits in the queue under the conversation
    let sent = gizai_lib::coordinator::send(&t.st, &ht, "Also the totals row", &t.chief).await.unwrap();
    assert!(sent.queued);
    // Stop in its box
    app_chat::stop(&t.st, &thread);
    t.until("its turn to stop", || !t.live(&thread)).await;
    let q = chat::queue(&t.st.db, &thread).unwrap();
    assert_eq!(q.iter().map(|m| m.body_md.as_str()).collect::<Vec<_>>(), vec!["Also the totals row"],
               "it waits: the queue shows Send now");

    // Send now (ChatQueue: sendChatQueue on its thread)
    let n = t.calls().len();
    let done = app_chat::send_queue(&t.st, &thread, None).await.expect("Send now on a Coordinator's queue sends it");
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("its turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());
    assert_eq!(t.calls().len(), n + 1, "one turn for it");
    let said = t.said(&thread);
    let at = said.iter().position(|(r, b)| r == "user" && b == "Also the totals row").expect("it went, in its thread");
    assert!(said[at..].iter().any(|(r, _)| r == "agent"), "and was answered there: {said:?}");
}

// ---- other devices ----

/// A device's calls run the real Tauri commands (`tauri_runner` over Tauri's mock app, as `remote_dispatch_test` does).
#[test]
fn a_device_may_not_set_a_coordinators_line_and_names_only_its_uploads_in_a_message_to_a_coordinator() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    st.db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'PC' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    runs_on::set_defaults(&st.db, &st.you_id, Defaults { coordinators: opus_max(), ..Default::default() }).unwrap();
    let p = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let ht = coordinator::ensure(&st.db, &st.you_id, &p).unwrap().expect("its Coordinator");
    assert!(dispatch::HOST_ONLY.contains(&"set_coordinator_runs_on"));
    assert!(!dispatch::ALLOWED.contains(&"set_coordinator_runs_on"));
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let mac = Caller { device_id: "0198c0de-0000-7000-8000-00000000a11c".into(), name: "MacBook".into(), scope: "full".into() };
    let call = |cmd: &str, args: Value| handler(&st, &mac, cmd, &args);

    // the pill is the host's: refused before its arguments are read, and nothing changes
    let r = call("set_coordinator_runs_on", json!({"projectId": p, "runsOn": {"cli": "claude_code", "model": "haiku", "effort": null}}));
    assert_eq!(r, Err(("This can only be done on PC itself.".to_string(), "host_only".to_string())));
    assert!(team::agent(&st.db, &ht).unwrap().runs_on_default);

    // a message with a path of the host's own (not an upload) is refused, and nothing reaches the Coordinator
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "x").unwrap();
    let r = call("message_coordinator", json!({"projectId": p, "text": "look", "files": [secret.display().to_string()]}));
    assert!(r.is_err(), "{r:?}");
    assert!(coordinator::thread_id(&st.db, &p).unwrap().is_none_or(|th| chat::messages(&st.db, &th).unwrap().is_empty()));
}
