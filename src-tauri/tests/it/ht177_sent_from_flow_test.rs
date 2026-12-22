// Linux and macOS only: the Chief's turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-177 QA: the host keeps which device a message of yours came from. A device's `send_chat` and `message_coordinator`
//! go through the host's `dispatch`, which sets `fromDevice` to the caller (its id, lower case, and its name), whatever the
//! device sent itself; the message's meta keeps it as `device: {id, name}`. The window's own message has none. Other
//! commands' arguments stay as they are. The Chief is the fake Claude Code (never a real one), in a data folder of the
//! test's own.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_core::chat::{self, SentFrom};
use gizai_core::model::*;
use gizai_core::{projects, settings, team};
use gizai_lib::remote::{Caller, Handler, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const PHONE: &str = "2222222F-2222-4222-8222-222222222222";

fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

struct H {
    st: AppState,
    device: Handler,
    server: tokio::task::JoinHandle<()>,
    _app: tauri::App<tauri::test::MockRuntime>,
}

fn start(dir: &Path) -> H {
    let mut st = gizai_lib::test_state(dir);
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let server = mcp::start(&st).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let device = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    H { st, device, server, _app: app }
}

impl H {
    async fn call(&self, device_id: &str, name: &str, cmd: &str, args: Value) -> Result<Value, (String, String)> {
        let (handler, st, cmd) = (self.device.clone(), self.st.clone(), cmd.to_string());
        let caller = Caller { device_id: device_id.into(), name: name.into(), scope: "full".into() };
        tokio::task::spawn_blocking(move || handler(&st, &caller, &cmd, &args)).await.unwrap()
    }
    async fn idle(&self) {
        for _ in 0..600 {
            if app_chat::live(&self.st).is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("still answering");
    }
    /// Your messages in `thread`, oldest first: their text and the device their meta names.
    fn yours(&self, thread: &str) -> Vec<(String, Option<SentFrom>)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "user")
            .map(|m| (m.body_md.clone().unwrap_or_default(), chat::sent_from(m.meta.as_ref()))).collect()
    }
}

fn from(id: &str, name: &str) -> Option<SentFrom> {
    Some(SentFrom { id: id.into(), name: name.into() })
}

#[test]
fn dispatch_names_the_caller_as_from_device_on_a_message_whatever_the_device_sent_and_leaves_other_commands_alone() {
    assert_eq!(dispatch::SENT_FROM, ["send_chat", "message_coordinator"]);
    let caller = Caller { device_id: "ABC-1".into(), name: "linux pc".into(), scope: "board".into() };
    let me = json!({"id": "abc-1", "name": "linux pc"});
    // a device that names another device (or this computer) is replaced by itself
    let spoofed = json!({"threadId": "c1", "text": "Hi", "fromDevice": {"id": "this", "name": "laptop"}});
    let got = dispatch::sent_from("send_chat", &caller, spoofed);
    assert_eq!(got, json!({"threadId": "c1", "text": "Hi", "fromDevice": me}));
    let got = dispatch::sent_from("message_coordinator", &caller, json!({"projectId": "p1", "text": "Hi", "fromDevice": null}));
    assert_eq!(got["fromDevice"], me);
    assert_eq!(dispatch::sent_from("send_chat", &caller, Value::Null), json!({"fromDevice": me}));
    // another command, even with a fromDevice, stays as it was
    for cmd in ["send_chat_queue", "add_files", "chat_messages", "edit_queued_chat"] {
        let args = json!({"threadId": "c1", "fromDevice": {"id": "x", "name": "y"}});
        assert_eq!(dispatch::sent_from(cmd, &caller, args.clone()), args, "{cmd}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_devices_message_keeps_that_device_and_the_windows_own_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let h = start(dir.path());
    // the phone's message, which names this computer as its device: the host keeps the phone
    let sent = h.call(PHONE, "iPhone", "send_chat",
                      json!({"threadId": null, "text": "From the phone", "cli": null, "files": null, "fromDevice": {"id": "this", "name": "PC"}})).await;
    let main = sent.unwrap().as_str().unwrap().to_string();
    h.idle().await;
    // another computer's
    h.call("linux-pc", "linux pc", "send_chat", json!({"threadId": main, "text": "From linux", "cli": null, "files": null})).await.unwrap();
    h.idle().await;
    // the window's own
    let (id, done) = app_chat::send_on(&h.st, Some(main.clone()), "Typed here".into(), None, None).await.unwrap();
    assert_eq!(id, main);
    tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    h.idle().await;
    assert_eq!(h.yours(&main), [
        ("From the phone".to_string(), from(&PHONE.to_ascii_lowercase(), "iPhone")),
        ("From linux".to_string(), from("linux-pc", "linux pc")),
        ("Typed here".to_string(), None),
    ]);
    // what a device reads back: meta.device, camelCase like the rest
    let msgs = h.call(PHONE, "iPhone", "chat_messages", json!({"threadId": main})).await.unwrap();
    let text = msgs.to_string();
    assert!(text.contains(r#""device":{"id":"linux-pc","name":"linux pc"}"#), "{text}");
    h.server.abort();
}
