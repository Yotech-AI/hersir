// Linux and macOS only: a Python script stands in for Claude Code and Codex in a pseudo-terminal.
#![cfg(unix)]
//! GA-407 QA: the Chief in a terminal end to end (contract C2). A fake CLI (a Python script, `FAKE_CLI`) stands in for
//! Claude Code and for Codex, each added in Settings → Coding CLIs with an account folder of the test's own; Hersir starts
//! it in a real Hersir terminal, and it starts the real `hersir-mcp` shim as the CLI would (from `--mcp-config`, or from
//! Codex's `-c mcp_servers.hersir…` settings), which calls Hersir's tools over the test's own socket.
//!
//! - `chief_terminal_thread` and `chief_terminal_open` through `LOCAL`, as the terminal app calls them, answer C2's JSON;
//!   the terminal is "Chief" in `terminal_list`, runs in `<data>/lead` with the PATH runs get and TERM=xterm-256color,
//!   streams its screen to `attach` and gets `terminal_input`; `terminal_close` ends its session.
//! - The CLI's arguments: no bypass, no `--strict-mcp-config`, no `--allowedTools`, no permission mode; the Chief's
//!   system prompt with the terminal's lines. GA-408: Claude Code's one `--settings` holds only Hersir's hook, its
//!   status line and `disableAgentView` (GA-439). This fake never runs the hook (as a Claude Code whose hooks are off):
//!   each acting call still waits for Approve.
//! - Its key works only from the CLI's process tree; another process with it is refused, and it ends with the terminal
//!   (closed, or Hersir quitting).
//! - A reading call runs at once; an acting one (`create_task`, `move_task`) waits in the thread's `pending_actions`:
//!   Approve runs it once, Discard runs nothing; the thread has its one note; a name that is no tool is unknown.
//! - A second open answers the same terminal (`resumed`); another CLI or `fresh` gets C2's sentence. After the CLI exits
//!   the next open continues its last session (Claude Code `--resume`, Codex `resume`), `fresh` starts a new one.
//! - `send_chat`, `send_chat_queue` and `answer_chat_on` on its thread are refused with C2's sentence; the thread is on
//!   the Chat page with its waiting calls.
//! - A Remote device gets `host_only` for both commands.
//! - GA-418's Auto (After the Chief uses a tool from outside Hersir): its acting calls run at once and the Chat page shows
//!   no mark, as in any chat; an agent change that needs OK still waits (with chat-changed); a chat made on Auto has no
//!   note and the prompt no line on kept calls; calls kept before still wait; back on Ask they wait again, from the next call.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_core::clis::{self, Cli};
use gizai_core::model::{AgentInput, ProjectInput, TaskFilter};
use gizai_core::{chat, projects, tasks, team, tokens};
use gizai_lib::chief_terminal::{self, Opened};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, chat as app_chat, mcp, pending, terminal};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

const CLAUDE: &str = "Claude Code (test)";
const CODEX: &str = "Codex (test)";

/// Stands in for `claude` and `codex` (FAKE_KIND says which) in the Chief's terminal. Writes what it started with to
/// FAKE_OUT (one JSON line), says it is ready on its screen, then reads the lines typed in the terminal:
///   call <tool> <json>  starts Hersir's MCP server as the CLI does (Claude Code: from --mcp-config; Codex: from its -c
///                       mcp_servers.hersir settings, passing on only env_vars from its own environment), calls the tool,
///                       and writes {"call", "answer"} to FAKE_OUT
///   save                saves its session as the CLI does once something was said (Claude Code: a file in its
///                       projects folder; Codex: an interactive session log in the Chief's folder, then a codex exec
///                       run's log there, written after it)
///   exit                exits 0
const FAKE_CLI: &str = r#"#!/usr/bin/env python3
import json, os, subprocess, sys, time, uuid

argv = sys.argv[1:]
if argv == ["--fake-probe"]:
    sys.exit(0)
kind = os.environ.get("FAKE_KIND", "claude")
out_path = os.environ["FAKE_OUT"]

def write(obj):
    with open(out_path, "a") as f:
        f.write(json.dumps(obj) + "\n")

def flag(name):
    if name in argv:
        i = argv.index(name)
        return argv[i + 1] if i + 1 < len(argv) else ""
    return None

def setting(key):
    for i, a in enumerate(argv):
        if a == "-c" and i + 1 < len(argv) and argv[i + 1].startswith(key + "="):
            return argv[i + 1][len(key) + 1:]
    return None

keep = ["TERM", "PATH", "HERSIR_SOCKET", "HERSIR_TOKEN", "GIZAI_SOCKET", "GIZAI_TOKEN", "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
        "CLAUDE_CONFIG_DIR", "CODEX_HOME"]
write({"start": True, "kind": kind, "argv": argv, "cwd": os.getcwd(), "pid": os.getpid(), "sid": os.getsid(0),
       "env": {k: os.environ.get(k) for k in keep}})
print("FAKE CHIEF READY " + kind, flush=True)

def server():
    if kind == "claude":
        s = json.load(open(flag("--mcp-config")))["mcpServers"]["hersir"]
        env = dict(os.environ)
        env.update(s.get("env", {}))
        return [s["command"], *s.get("args", [])], env
    command = json.loads(setting("mcp_servers.hersir.command"))
    env = {k: os.environ[k] for k in ("PATH", "HOME") if k in os.environ}
    for name in json.loads(setting("mcp_servers.hersir.env_vars")):
        if name in os.environ:
            env[name] = os.environ[name]
    return [command], env

def call(tool, args):
    cmd, env = server()
    p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, text=True)
    def rpc(i, method, params):
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
        p.stdin.flush()
        line = p.stdout.readline()
        return json.loads(line) if line.strip() else {"error": "no answer"}
    try:
        init = rpc(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake-" + kind, "version": "0"}})
        if "error" in init:
            return init
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        p.stdin.flush()
        return rpc(2, "tools/call", {"name": tool, "arguments": args})
    except (BrokenPipeError, ValueError) as e:
        return {"error": "the shim ended: " + str(e)}
    finally:
        try:
            p.stdin.close()
        except Exception:
            pass
        try:
            p.wait(timeout=5)
        except Exception:
            p.kill()

def save():
    if kind == "claude":
        sid = flag("--resume") or flag("--session-id")
        d = os.path.join(os.environ["CLAUDE_CONFIG_DIR"], "projects", os.getcwd().replace("/", "-"))
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, sid + ".jsonl"), "a") as f:
            f.write('{"type":"user"}\n')
        return sid
    sid = argv[1] if argv[:1] == ["resume"] else str(uuid.uuid4())
    d = os.path.join(os.environ["CODEX_HOME"], "sessions", time.strftime("%Y/%m/%d"))
    os.makedirs(d, exist_ok=True)
    stamp = time.strftime("%Y-%m-%dT%H-%M-%S")
    meta = {"type": "session_meta", "payload": {"id": sid, "cwd": os.getcwd(), "source": "cli", "instructions": "x"}}
    with open(os.path.join(d, "rollout-%s-%s.jsonl" % (stamp, sid)), "a") as f:
        f.write(json.dumps(meta) + "\n")
    time.sleep(0.05)
    other = str(uuid.uuid4())
    meta = {"type": "session_meta", "payload": {"id": other, "cwd": os.getcwd(), "source": "exec"}}
    with open(os.path.join(d, "rollout-%s-%s.jsonl" % (stamp, other)), "w") as f:
        f.write(json.dumps(meta) + "\n")
    return sid

while True:
    line = sys.stdin.readline()
    if not line:
        break
    line = line.strip()
    if line.startswith("call "):
        parts = line.split(" ", 2)
        args = json.loads(parts[2]) if len(parts) > 2 else {}
        write({"call": parts[1], "answer": call(parts[1], args)})
        print("CALLED " + parts[1], flush=True)
    elif line == "save":
        write({"saved": save()})
        print("SAVED", flush=True)
    elif line == "exit":
        sys.exit(0)
"#;

/// The shim binary: target/debug/hersir-mcp (built by `cargo test --workspace`; built here when missing).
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

/// The fake CLI in `dir`, executable. Started once here first: a program just written can't start (ETXTBSY) while
/// another test thread's fork still holds it open for a moment.
fn fake_cli(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("bin").join("fake-chief");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, FAKE_CLI).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    for i in 0.. {
        match std::process::Command::new(&p).arg("--fake-probe").status() {
            Ok(s) => {
                assert!(s.success(), "the fake CLI: {s}");
                break;
            }
            Err(e) if e.raw_os_error() == Some(26) && i < 100 => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the fake CLI doesn't start: {e}"),
        }
    }
    p
}

struct T {
    st: AppState,
    dir: tempfile::TempDir,
    out: PathBuf,
    notes: Arc<Mutex<Vec<String>>>,
    _server: tokio::task::JoinHandle<()>,
}

impl Drop for T {
    fn drop(&mut self) {
        self.st.terminals.close_all();
    }
}

/// A Hersir with project KADE, the Chief (Team Lead, Chat on) on the test's Claude Code, and the two fake CLIs.
async fn setup() -> T {
    let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let notes: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = notes.clone();
    st.notify = Arc::new(move |n: Note| {
        let s = match n {
            Note::ChatChanged => "chat-changed".to_string(),
            Note::RowsChanged(t) => format!("rows:{t}"),
            Note::TerminalsChanged(_) => "terminals-changed".into(),
            Note::ChatEvents { .. } => "chat-events".into(),
            _ => "other".into(),
        };
        seen.lock().unwrap().push(s);
    });
    st.mcp_shim = Some(shim());
    let fake = fake_cli(dir.path()).display().to_string();
    let out = dir.path().join("fake-chief.jsonl");
    let saved = clis::save(&st.db, vec![
        Cli { name: CLAUDE.into(), kind: "claude_code".into(), command: fake.clone(), env: vec!["FAKE_KIND=claude".into(),
              format!("FAKE_OUT={}", out.display()), format!("CLAUDE_CONFIG_DIR={}", dir.path().join("claude-account").display())],
              ..Default::default() },
        Cli { name: CODEX.into(), kind: "codex".into(), command: fake, env: vec!["FAKE_KIND=codex".into(),
              format!("FAKE_OUT={}", out.display()), format!("CODEX_HOME={}", dir.path().join("codex-home").display())],
              ..Default::default() },
    ]).unwrap();
    let claude_id = saved.iter().find(|c| c.name == CLAUDE).unwrap().id.clone();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
                                                               adapter: claude_id, ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, dir, out, notes, _server: server }
}

/// Waits up to 30 s for `ok`.
async fn until<X>(what: &str, mut ok: impl FnMut() -> Option<X>) -> X {
    let end = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(x) = ok() {
            return x;
        }
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

impl T {
    fn lead(&self) -> PathBuf {
        self.st.data_dir.join("lead")
    }

    async fn open(&self, runs_on: Option<&str>, fresh: bool) -> Result<Opened, String> {
        let (st, r) = (self.st.clone(), runs_on.map(String::from));
        tokio::task::spawn_blocking(move || chief_terminal::open(&st, 120, 40, r.as_deref(), fresh)).await.unwrap()
    }

    fn thread(&self) -> chief_terminal::ChiefThread {
        chief_terminal::thread(&self.st).unwrap()
    }

    fn records(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.out).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// The fake CLI's starts, in order.
    fn starts(&self) -> Vec<Value> {
        self.records().into_iter().filter(|r| r["start"] == true).collect()
    }

    /// Waits for the `n`th start of the fake CLI (1 is the first); returns it.
    async fn started(&self, n: usize) -> Value {
        until(&format!("start {n}"), || self.starts().get(n - 1).cloned()).await
    }

    /// Types `line` in the terminal `id` and waits for the fake CLI's answer to the `call` in it.
    async fn call(&self, id: &str, tool: &str, args: Value) -> Value {
        let before = self.records().iter().filter(|r| r.get("call").is_some()).count();
        self.st.terminals.input(id, &format!("call {tool} {args}\r"), false).unwrap();
        until(&format!("the answer to {tool}"), || self.records().into_iter().filter(|r| r.get("call").is_some()).nth(before))
            .await["answer"].clone()
    }

    async fn save(&self, id: &str) -> String {
        let before = self.records().iter().filter(|r| r.get("saved").is_some()).count();
        self.st.terminals.input(id, "save\r", false).unwrap();
        until("saved", || self.records().into_iter().filter(|r| r.get("saved").is_some()).nth(before)).await["saved"].as_str().unwrap().to_string()
    }

    /// Types exit; waits until Hersir has ended the Chief's terminal session.
    async fn exit(&self, id: &str) {
        self.st.terminals.input(id, "exit\r", false).unwrap();
        until("the session ended", || self.thread().terminal_id.is_none().then_some(())).await;
    }

    async fn close(&self, id: &str) {
        self.st.terminals.close(id).unwrap();
        until("the session ended", || self.thread().terminal_id.is_none().then_some(())).await;
    }

    fn tasks(&self) -> Vec<gizai_core::model::Task> {
        tasks::list(&self.st.db, &TaskFilter::default()).unwrap()
    }
}

/// A tool call's answer: whether it is an error, and its text (the MCP result's, or a refusal's).
fn answer_text(a: &Value) -> (bool, String) {
    if let Some(r) = a.get("result") {
        let text = r["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
        return (r["isError"] == true, text);
    }
    (true, a["error"].as_str().map(String::from).unwrap_or_else(|| a["error"].to_string()))
}

/// The value after `flag` in `argv`.
fn after(argv: &Value, flag: &str) -> Option<String> {
    let a: Vec<String> = serde_json::from_value(argv.clone()).unwrap();
    a.iter().position(|x| x == flag).and_then(|i| a.get(i + 1)).cloned()
}

fn argv(start: &Value) -> Vec<String> {
    serde_json::from_value(start["argv"].clone()).unwrap()
}

/// Nothing that skips the CLI's permission prompts, narrows its tools or sets a permission mode (card item 3). The Chief's
/// system prompt is text, not a flag (its rules name bypassPermissions as what it may not give an agent): left out.
/// GA-408: Claude Code's one `--settings` is Hersir's, checked apart (`assert_hersirs_settings_only`).
fn assert_no_bypass(argv: &[String]) {
    let prompt_at = argv.iter().position(|a| a == "--append-system-prompt").map(|i| i + 1);
    let settings_at = argv.iter().position(|a| a == "--settings").map(|i| i + 1);
    if let Some(i) = settings_at {
        assert_hersirs_settings_only(&argv[i]);
        assert_eq!(argv.iter().filter(|a| a.starts_with("--settings")).count(), 1, "{argv:?}");
    }
    for (i, a) in argv.iter().enumerate() {
        if Some(i) == prompt_at || Some(i) == settings_at || a == "--settings" || a.starts_with("developer_instructions=") {
            continue;
        }
        for b in gizai_agents::chief_terminal::BYPASS {
            assert!(!a.contains(b), "{b} in {argv:?}");
        }
        for f in ["--strict-mcp-config", "--allowedTools", "--allowed-tools", "--setting-sources", "--settings", "--permission-mode",
                  "--disable-slash-commands", "--restricted", "-p", "--print", "--output-format", "exec", "approval_policy", "sandbox_mode"] {
            assert!(!(a == f || a.starts_with(&format!("{f}="))), "{f} in {argv:?}");
        }
        assert!(!a.contains("disableAllHooks"), "{argv:?}");
    }
}

/// GA-408: Hersir's `--settings` for Claude Code: only `hooks.PreToolUse` (one hook for every tool, the shim's `--hook`),
/// `statusLine` (the shim's `--status-line`) and `disableAgentView` (GA-439: `←` and `/bg` can't move the session out of
/// Hersir's terminal); no permission, allow rule or anything that turns hooks off.
pub(super) fn assert_hersirs_settings_only(json: &str) {
    let v: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("--settings isn't JSON ({e}): {json}"));
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["disableAgentView", "hooks", "statusLine"], "{json}");
    assert_eq!(v["disableAgentView"], json!(true), "{json}");
    assert_eq!(v["hooks"].as_object().unwrap().keys().collect::<Vec<_>>(), ["PreToolUse"], "{json}");
    assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 1, "{json}");
    assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"].as_array().unwrap().len(), 1, "{json}");
    assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "*", "{json}");
    assert!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().contains("--hook"), "{json}");
    assert!(v["statusLine"]["command"].as_str().unwrap().contains("--status-line"), "{json}");
    for b in gizai_agents::chief_terminal::BYPASS {
        assert!(!json.contains(b), "{b} in {json}");
    }
    for word in ["permissions", "disableAllHooks", "defaultMode", "\"allow\"", "\"deny\""] {
        assert!(!json.contains(word), "{word} in {json}");
    }
}

// ---- a connection from outside the CLI's process tree ----

const PING: &str = r#"{"jsonrpc": "2.0", "id": 9, "method": "ping"}"#;

/// The first line the socket answers this test process (not in the CLI's tree) with.
async fn from_outside(path: &Path, token: &str) -> Value {
    let stream = UnixStream::connect(path).await.unwrap();
    let (r, mut w) = stream.into_split();
    w.write_all(format!("{}{PING}\n", gizai_mcp::hello_line(token)).as_bytes()).await.unwrap();
    shut_down(w.shutdown().await);
    let mut lines = BufReader::new(r).lines();
    let line = tokio::time::timeout(Duration::from_secs(30), lines.next_line()).await.unwrap().unwrap().unwrap();
    serde_json::from_str(&line).unwrap()
}

/// GA-427: what `from_outside`'s shutdown of its write half may answer. macOS answers NotConnected (os error 57) when
/// Hersir has already answered and closed the socket; the answer line is in the buffer either way. Any other error fails.
fn shut_down(r: std::io::Result<()>) {
    if let Err(e) = r {
        assert_eq!(e.kind(), std::io::ErrorKind::NotConnected, "shutdown of the write half: {e}");
    }
}

/// GA-427: `shut_down` takes Ok and NotConnected, and fails on any other error.
#[test]
fn shutdown_of_the_write_half_takes_not_connected_and_fails_on_any_other_error() {
    use std::io::{Error, ErrorKind};
    shut_down(Ok(()));
    shut_down(Err(Error::new(ErrorKind::NotConnected, "Socket is not connected (os error 57)")));
    for kind in [ErrorKind::BrokenPipe, ErrorKind::ConnectionReset, ErrorKind::PermissionDenied, ErrorKind::Other] {
        let failed = std::panic::catch_unwind(|| shut_down(Err(Error::new(kind, "test"))));
        assert!(failed.is_err(), "{kind:?} passed");
    }
}

fn not_its_turn(v: &Value) -> bool {
    v["error"].as_str().is_some_and(|e| e.contains("works only for the turn it was made for"))
}

/// The key in Claude Code's MCP config (`--mcp-config`).
fn claude_key(start: &Value) -> (PathBuf, String) {
    let config = PathBuf::from(after(&start["argv"], "--mcp-config").expect("--mcp-config"));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    let key = v["mcpServers"]["hersir"]["env"]["HERSIR_TOKEN"].as_str().unwrap().to_string();
    (config, key)
}

// ---- the terminal app's calls (LOCAL) and a device's ----

struct Mock {
    _app: tauri::App<tauri::test::MockRuntime>,
    terminal: dispatch::TerminalHandler,
    device: gizai_lib::remote::Handler,
}

fn mock(st: &AppState) -> Mock {
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let terminal = dispatch::terminal_handler(dispatch::terminal_runner(app.handle().clone()));
    let device = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    Mock { _app: app, terminal, device }
}

/// The terminal app's call, as Hersir runs it for its connection (off the async runtime).
fn local(m: &Mock, st: &AppState, cmd: &str, args: Value) -> Result<Value, (String, String)> {
    let (handler, st, cmd) = (m.terminal.clone(), st.clone(), cmd.to_string());
    std::thread::spawn(move || handler(&st, &cmd, &args)).join().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_terminal_app_opens_the_chief_on_its_runs_on_in_its_folder_named_chief_with_its_screen_input_and_full_tools() {
    let t = setup().await;
    let m = mock(&t.st);
    // chief_terminal_thread before anything ran: the chat is made, no terminal
    let before = local(&m, &t.st, "chief_terminal_thread", json!({})).unwrap();
    let thread_id = before["threadId"].as_str().unwrap().to_string();
    assert_eq!(before, json!({"threadId": thread_id, "terminalId": null, "runsOn": null, "name": null}));
    let th = chat::get_thread(&t.st.db, &thread_id).unwrap();
    assert_eq!(th.title, "Chief in the terminal");
    assert!(chat::list_threads(&t.st.db).unwrap().iter().any(|c| c.id == thread_id), "on the Chat page like any chat");

    // chief_terminal_open with C2's arguments: the Chief's own Runs on
    let opened = local(&m, &t.st, "chief_terminal_open", json!({"cols": 120, "rows": 40, "runsOn": null, "fresh": false})).unwrap();
    let id = opened["id"].as_str().unwrap().to_string();
    assert_eq!(opened, json!({"id": id, "threadId": thread_id, "runsOn": CLAUDE, "resumed": false, "name": null}));
    let list = local(&m, &t.st, "terminal_list", json!({})).unwrap();
    let listed = list.as_array().unwrap().iter().find(|x| x["id"] == id.as_str()).expect("in terminal_list");
    assert_eq!(listed["name"], "Chief");
    // GA-423: the terminal app attaches next; until then it shows there already, so the window doesn't take it first
    assert_eq!(listed["attachedTo"], "hersir-tui", "{listed}");
    assert_eq!(local(&m, &t.st, "chief_terminal_thread", json!({})).unwrap(), json!({"threadId": thread_id, "terminalId": id, "runsOn": CLAUDE, "name": null}));

    // its screen streams to attach, and terminal_input reaches it
    let screen: Arc<Mutex<Vec<u8>>> = Arc::default();
    let (seen, terms, id2) = (screen.clone(), t.st.terminals.clone(), id.clone());
    terminal::attach(&t.st, &id, Box::new(move |b| {
        let _ = terms.ack(&id2, b.len() as u32);
        seen.lock().unwrap().extend_from_slice(&b);
        true
    })).unwrap();
    let shows = |want: &'static str| { let s = screen.clone(); move || String::from_utf8_lossy(&s.lock().unwrap()).contains(want).then_some(()) };
    until("the CLI's screen", shows("FAKE CHIEF READY claude")).await;
    // another client attaches and gets the screen: as C1's attach, one place at a time, it takes the terminal over
    let second: Arc<Mutex<Vec<u8>>> = Arc::default();
    let (seen2, terms2, id3) = (second.clone(), t.st.terminals.clone(), id.clone());
    terminal::attach(&t.st, &id, Box::new(move |b| {
        let _ = terms2.ack(&id3, b.len() as u32);
        seen2.lock().unwrap().extend_from_slice(&b);
        true
    })).unwrap();
    until("the second client's screen", || String::from_utf8_lossy(&second.lock().unwrap()).contains("FAKE CHIEF READY").then_some(())).await;

    // started in <data>/lead with the PATH runs get, TERM=xterm-256color, and the Chief's memory kept in Hersir
    let start = t.started(1).await;
    assert_eq!(PathBuf::from(start["cwd"].as_str().unwrap()), t.lead().canonicalize().unwrap());
    assert_eq!(start["env"]["TERM"], "xterm-256color");
    assert_eq!(start["env"]["PATH"].as_str().unwrap(), gizai_lib::runs::command_path().to_string_lossy());
    assert_eq!(start["env"]["CLAUDE_CODE_DISABLE_AUTO_MEMORY"], "1");
    assert_eq!(PathBuf::from(start["env"]["CLAUDE_CONFIG_DIR"].as_str().unwrap()), t.dir.path().join("claude-account"));
    for k in ["HERSIR_TOKEN", "GIZAI_TOKEN"] {
        assert!(start["env"][k].is_null(), "Claude Code's key is in its MCP config only, not in its environment: {k}");
    }
    // the session's own process: the terminal's first program leads a session of its own
    assert_eq!(start["sid"], start["pid"]);

    // its arguments: a new session with an id Hersir keeps, Hersir's MCP config beside your own, the Chief's prompt
    let args = argv(&start);
    assert_no_bypass(&args);
    let session = after(&start["argv"], "--session-id").expect("--session-id");
    assert_eq!(chat::get_thread(&t.st.db, &thread_id).unwrap().session_id.as_deref(), Some(session.as_str()), "the thread keeps it");
    let (config, _) = claude_key(&start);
    assert!(config.starts_with(t.st.data_dir.join("chat")), "{config:?}");
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&config).unwrap().permissions().mode() & 0o777, 0o600, "user-only");
    }
    let system = after(&start["argv"], "--append-system-prompt").expect("--append-system-prompt");
    for want in ["Team Lead", "## In the terminal", "Chief in the terminal", "approve"] {
        assert!(system.contains(want), "{want} not in the system prompt: {system}");
    }

    // Hersir's tools answer in that session (list_tasks), through the shim its MCP config names
    let a = t.call(&id, "list_tasks", json!({})).await;
    let (err, text) = answer_text(&a);
    assert!(!err, "list_tasks: {a}");
    assert!(!text.is_empty(), "{a}");
    until("CALLED on its screen", || String::from_utf8_lossy(&second.lock().unwrap()).contains("CALLED list_tasks").then_some(())).await;

    // terminal_close ends its session: its key and its MCP config go
    let (_, key) = claude_key(&start);
    local(&m, &t.st, "terminal_close", json!({"id": id})).unwrap();
    until("the session ended", || t.thread().terminal_id.is_none().then_some(())).await;
    assert!(!config.exists(), "its MCP config is removed when it ends");
    assert!(tokens::verify(&t.st.db, &key).unwrap().is_none(), "its key is revoked");
    assert_eq!(local(&m, &t.st, "chief_terminal_thread", json!({})).unwrap(), json!({"threadId": thread_id, "terminalId": null, "runsOn": null, "name": null}));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sessions_key_works_only_from_the_clis_process_tree_and_ends_with_its_terminal() {
    let t = setup().await;
    let o = t.open(None, false).await.unwrap();
    let start = t.started(1).await;
    let (_, key) = claude_key(&start);
    // the CLI's own shim gets the tools
    let (err, _) = answer_text(&t.call(&o.id, "get_overview", json!({})).await);
    assert!(!err);
    // this test process, with the same valid key: refused
    let v = from_outside(&t.st.mcp_socket, &key).await;
    assert!(not_its_turn(&v), "{v}");
    assert!(tokens::verify(&t.st.db, &key).unwrap().is_some(), "the key itself is still valid while the terminal runs");
    // Hersir quitting ends the terminal, and the key with it
    terminal::end_all(&t.st);
    until("the session ended", || t.thread().terminal_id.is_none().then_some(())).await;
    assert!(tokens::verify(&t.st.db, &key).unwrap().is_none(), "revoked at quit");
    let v = from_outside(&t.st.mcp_socket, &key).await;
    assert!(v["error"].is_string(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn acting_calls_wait_for_approve_reading_calls_run_at_once_and_the_thread_has_its_one_note() {
    let t = setup().await;
    let o = t.open(None, false).await.unwrap();
    t.started(1).await;
    let thread = o.thread_id.clone();

    // a reading call runs at once
    let (err, _) = answer_text(&t.call(&o.id, "list_tasks", json!({})).await);
    assert!(!err);
    // an acting call waits for your Approve, and nothing changed yet
    let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "From the terminal"})).await);
    assert!(err && text.contains("create_task wasn't run"), "{text}");
    assert!(t.tasks().is_empty(), "nothing made before Approve");
    let waiting = pending::list(&t.st, &thread).unwrap();
    assert_eq!(waiting.iter().map(|p| p.action.tool.as_str()).collect::<Vec<_>>(), ["create_task"]);
    assert_eq!(waiting[0].action.outside_tool, chief_terminal::TERMINAL_TOOLS);
    // on the Chat page with its waiting call
    let listed = chat::list_threads(&t.st.db).unwrap().into_iter().find(|c| c.id == thread).unwrap();
    assert_eq!(listed.pending_actions, 1);
    assert_eq!(listed.outside_tool.as_deref(), Some(chief_terminal::TERMINAL_TOOLS));

    // Approve runs it once
    let a = pending::approve(&t.st, &waiting[0].action.id).await.unwrap();
    assert_eq!(a.status, "approved");
    let made = t.tasks();
    assert_eq!(made.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["From the terminal"]);
    assert_eq!(pending::approve(&t.st, &waiting[0].action.id).await.unwrap_err(), "It was approved already, so it doesn't run again.");
    assert_eq!(t.tasks().len(), 1, "it ran once");
    // the reading call now sees it
    let (_, text) = answer_text(&t.call(&o.id, "list_tasks", json!({})).await);
    assert!(text.contains("From the terminal"), "{text}");

    // move_task waits too; Discard runs nothing
    let column = made[0].state_id.clone();
    let (err, text) = answer_text(&t.call(&o.id, "move_task", json!({"task": made[0].identifier, "column": "In progress"})).await);
    assert!(err && text.contains("move_task wasn't run"), "{text}");
    let waiting = pending::list(&t.st, &thread).unwrap();
    assert_eq!(waiting.iter().map(|p| p.action.tool.as_str()).collect::<Vec<_>>(), ["move_task"]);
    let d = pending::discard(&t.st, &waiting[0].action.id).unwrap();
    assert_eq!(d.status, "discarded");
    assert_eq!(t.tasks()[0].state_id, column, "Discard ran nothing");
    assert!(pending::list(&t.st, &thread).unwrap().is_empty());

    // a name that is no tool is unknown, and nothing waits for it
    let (err, text) = answer_text(&t.call(&o.id, "no_such_tool", json!({})).await);
    assert!(err && text.contains("unknown tool"), "{text}");
    assert!(pending::list(&t.st, &thread).unwrap().is_empty());

    // the thread has its one note, also after the terminal opened again; no "send a message to go on" note
    t.close(&o.id).await;
    t.open(None, false).await.unwrap();
    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    let notes = msgs.iter().filter(|m| m.body_md.as_deref() == Some(chief_terminal::NOTE)).count();
    assert_eq!(notes, 1, "{:?}", msgs.iter().map(|m| m.body_md.clone()).collect::<Vec<_>>());
    assert_eq!(chief_terminal::NOTE, "The Chief in the terminal has its CLI's full tools: what it does in Hersir waits for your Approve.");
    assert!(!msgs.iter().any(|m| m.body_md.as_deref() == Some(pending::ANSWER_DONE)), "nobody sends a message in this chat");
}

/// C2: "Its calls of Hersir's tools that wait for Approve are that thread's pending_actions … they come with chat-changed."
#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_waits_for_approve_comes_with_chat_changed() {
    let t = setup().await;
    let o = t.open(None, false).await.unwrap();
    t.started(1).await;
    t.notes.lock().unwrap().clear();
    let (err, _) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "Waits"})).await);
    assert!(err);
    assert_eq!(pending::list(&t.st, &o.thread_id).unwrap().len(), 1);
    let kept = t.notes.lock().unwrap().clone();
    assert!(kept.iter().any(|n| n == "rows:pending_actions"), "{kept:?}");
    // and when it is approved or discarded
    let id = pending::list(&t.st, &o.thread_id).unwrap()[0].action.id.clone();
    t.notes.lock().unwrap().clear();
    pending::approve(&t.st, &id).await.unwrap();
    let approved = t.notes.lock().unwrap().clone();
    t.call(&o.id, "create_task", json!({"project": "KADE", "title": "Waits too"})).await;
    let id = pending::list(&t.st, &o.thread_id).unwrap()[0].action.id.clone();
    t.notes.lock().unwrap().clear();
    pending::discard(&t.st, &id).unwrap();
    let discarded = t.notes.lock().unwrap().clone();
    let without: Vec<(&str, &Vec<String>)> = [("kept", &kept), ("approved", &approved), ("discarded", &discarded)].into_iter()
        .filter(|(_, n)| !n.iter().any(|x| x == "chat-changed")).collect();
    assert!(without.is_empty(), "C2: the calls that wait come with chat-changed; without it: {without:?}");
}

/// C2: approve_pending_actions, as the terminal app calls it (C1, `LOCAL`), on two calls that wait in the thread: each runs
/// once, and each change of a waiting call comes with chat-changed, as rows-changed pending_actions does.
#[tokio::test(flavor = "multi_thread")]
async fn approve_pending_actions_on_two_waiting_calls_runs_each_once_each_with_chat_changed() {
    let t = setup().await;
    let m = mock(&t.st);
    let o = t.open(None, false).await.unwrap();
    t.started(1).await;
    for title in ["First from the terminal", "Second from the terminal"] {
        let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": title})).await);
        assert!(err && text.contains("create_task wasn't run"), "{text}");
    }
    let ids: Vec<String> = pending::list(&t.st, &o.thread_id).unwrap().into_iter().map(|p| p.action.id).collect();
    assert_eq!(ids.len(), 2);
    assert!(t.tasks().is_empty(), "nothing made before Approve");

    t.notes.lock().unwrap().clear();
    let done = local(&m, &t.st, "approve_pending_actions", json!({"ids": ids})).unwrap();
    assert_eq!(done.as_array().unwrap().iter().map(|a| a["status"].as_str().unwrap()).collect::<Vec<_>>(), ["approved", "approved"]);
    let mut titles: Vec<String> = t.tasks().into_iter().map(|x| x.title).collect();
    titles.sort();
    assert_eq!(titles, ["First from the terminal", "Second from the terminal"], "each ran once");
    assert!(pending::list(&t.st, &o.thread_id).unwrap().is_empty());

    let notes = t.notes.lock().unwrap().clone();
    let count = |what: &str| notes.iter().filter(|n| *n == what).count();
    assert!(count("rows:pending_actions") >= 2, "{notes:?}");
    assert_eq!(count("chat-changed"), count("rows:pending_actions"), "each change of a waiting call comes with chat-changed: {notes:?}");
    // approving them again runs nothing
    let again = local(&m, &t.st, "approve_pending_actions", json!({"ids": ids}));
    assert!(again.is_err(), "{again:?}");
    assert_eq!(t.tasks().len(), 2);
}

/// The fix for C2's chat-changed is the terminal's chat's only: a normal chat's call that waits after a tool from outside
/// Hersir (GA-102), kept, approved and discarded, sends rows-changed as before and no chat-changed for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_normal_chats_waiting_calls_send_no_chat_changed_for_being_kept_approved_or_discarded() {
    let t = setup().await;
    let lead = team::chat_agent(&t.st.db).unwrap().unwrap().actor_id;
    let thread = chat::create_thread(&t.st.db, &t.st.you_id, &lead, "Plan the export").unwrap();
    app_chat::mark_outside(&t.st, &thread, "mcp__otus__search");
    assert!(!chief_terminal::is_its_chat(&t.st, &thread));

    // memory_write is in NOT_AFTER_OUTSIDE: kept in a marked chat (create_task in Backlog would run there)
    let keep = |path: &'static str| {
        let (st, lead, thread) = (t.st.clone(), lead.clone(), thread.clone());
        async move {
            let e = gizai_lib::tools::call_in(&st, &lead, Some(&thread), "memory_write", json!({"path": path, "body_md": "Kept in a chat."}))
                .await.unwrap_err();
            assert!(e.contains("memory_write wasn't run"), "{e}");
        }
    };
    t.notes.lock().unwrap().clear();
    keep("Lessons/Waits in a chat").await;
    let kept = t.notes.lock().unwrap().clone();
    let id = pending::list(&t.st, &thread).unwrap()[0].action.id.clone();
    t.notes.lock().unwrap().clear();
    assert_eq!(pending::approve(&t.st, &id).await.unwrap().status, "approved");
    let approved = t.notes.lock().unwrap().clone();
    keep("Lessons/Waits again").await;
    let id = pending::list(&t.st, &thread).unwrap()[0].action.id.clone();
    t.notes.lock().unwrap().clear();
    assert_eq!(pending::discard(&t.st, &id).unwrap().status, "discarded");
    let discarded = t.notes.lock().unwrap().clone();

    for (what, notes) in [("kept", &kept), ("approved", &approved), ("discarded", &discarded)] {
        assert!(notes.iter().any(|n| n == "rows:pending_actions"), "{what}: {notes:?}");
        assert!(!notes.iter().any(|n| n == "chat-changed"), "{what} in a normal chat: no chat-changed for it: {notes:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_open_answers_the_same_terminal_and_another_cli_or_fresh_gets_c2s_sentence() {
    let t = setup().await;
    let first = t.open(None, false).await.unwrap();
    assert!(!first.resumed);
    t.started(1).await;
    let again = t.open(None, false).await.unwrap();
    assert_eq!(again, Opened { resumed: true, ..first.clone() });
    assert_eq!(t.open(Some(CLAUDE), false).await.unwrap(), Opened { resumed: true, ..first.clone() });
    let sentence = "The Chief already runs in a terminal on Claude Code (test): end that session first.";
    assert_eq!(chief_terminal::already_runs(CLAUDE), sentence);
    assert_eq!(t.open(None, true).await.unwrap_err(), sentence);
    assert_eq!(t.open(Some(CODEX), false).await.unwrap_err(), sentence);
    // nothing else started
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(t.starts().len(), 1);
    assert_eq!(t.st.terminals.list().iter().filter(|x| x.name == chief_terminal::NAME).count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_claude_code_exits_the_next_open_resumes_its_session_and_fresh_starts_a_new_one() {
    let t = setup().await;
    let o = t.open(None, false).await.unwrap();
    let first = after(&t.started(1).await["argv"], "--session-id").expect("a new session");
    assert_eq!(t.save(&o.id).await, first);
    t.notes.lock().unwrap().clear();
    t.exit(&o.id).await;
    assert!(t.st.terminals.list().iter().all(|x| x.id != o.id), "the CLI exited 0: the terminal left the list");
    assert!(t.notes.lock().unwrap().iter().any(|n| n == "terminals-changed"), "the CLI exiting ends the terminal as any other");

    // continues the last session
    let o2 = t.open(None, false).await.unwrap();
    assert!(!o2.resumed, "a new terminal");
    assert_ne!(o2.id, o.id);
    let s2 = t.started(2).await;
    assert_eq!(after(&s2["argv"], "--resume").as_deref(), Some(first.as_str()));
    assert!(after(&s2["argv"], "--session-id").is_none());
    assert_no_bypass(&argv(&s2));
    t.exit(&o2.id).await;

    // fresh: a new session
    let o3 = t.open(None, true).await.unwrap();
    let s3 = t.started(3).await;
    let fresh = after(&s3["argv"], "--session-id").expect("a new session");
    assert_ne!(fresh, first);
    assert!(after(&s3["argv"], "--resume").is_none());
    assert_eq!(chat::get_thread(&t.st.db, &o3.thread_id).unwrap().session_id.as_deref(), Some(fresh.as_str()));
    // nothing was said in it: Claude Code didn't keep it, so the next one starts anew
    t.exit(&o3.id).await;
    t.open(None, false).await.unwrap();
    let s4 = t.started(4).await;
    assert!(after(&s4["argv"], "--resume").is_none(), "{:?}", s4["argv"]);
    assert!(after(&s4["argv"], "--session-id").is_some_and(|s| s != fresh && s != first));
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_opens_with_its_shim_its_key_from_its_environment_and_continues_its_interactive_session_after_exit() {
    let t = setup().await;
    let o = t.open(Some(CODEX), false).await.unwrap();
    assert_eq!(o.runs_on, CODEX);
    let s1 = t.started(1).await;
    assert_eq!(s1["kind"], "codex");
    let args = argv(&s1);
    assert_no_bypass(&args);
    assert_ne!(args.first().map(String::as_str), Some("resume"), "{args:?}");
    assert!(args.contains(&format!("mcp_servers.hersir.command={}", gizai_agents::chief_terminal::toml_string(&shim().display().to_string()))), "{args:?}");
    assert!(args.contains(&"mcp_servers.hersir.env_vars=[\"HERSIR_SOCKET\",\"HERSIR_TOKEN\"]".to_string()), "{args:?}");
    let system = args.iter().find_map(|a| a.strip_prefix("developer_instructions=")).expect("developer_instructions");
    let system: String = serde_json::from_str(system).unwrap();
    assert!(system.contains("## In the terminal") && system.contains("Team Lead"), "{system}");
    assert!(!args.iter().any(|a| a == "--model" || a == "-m"), "a Claude model means nothing to Codex: {args:?}");
    // in <data>/lead, with the socket and its key in its environment (never in its arguments)
    assert_eq!(PathBuf::from(s1["cwd"].as_str().unwrap()), t.lead().canonicalize().unwrap());
    assert_eq!(s1["env"]["HERSIR_SOCKET"].as_str().map(PathBuf::from), Some(t.st.mcp_socket.clone()));
    let key = s1["env"]["HERSIR_TOKEN"].as_str().expect("the key").to_string();
    assert!(!args.iter().any(|a| a.contains(&key)), "the key isn't in its command line");
    assert!(!t.st.data_dir.join("chat").read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".mcp.json")),
            "Codex gets no MCP config file");
    // Hersir's tools through the shim; the key from another process is refused
    let (err, _) = answer_text(&t.call(&o.id, "list_tasks", json!({})).await);
    assert!(!err);
    let v = from_outside(&t.st.mcp_socket, &key).await;
    assert!(not_its_turn(&v), "{v}");
    // the acting call waits here too
    let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "Codex card"})).await);
    assert!(err && text.contains("wasn't run"), "{text}");
    assert!(t.tasks().is_empty());

    // its interactive session is kept when it exits (not the codex exec run's written after it in the same folder)
    let session = t.save(&o.id).await;
    t.exit(&o.id).await;
    assert!(tokens::verify(&t.st.db, &key).unwrap().is_none(), "revoked when it ended");
    let th = chat::get_thread(&t.st.db, &o.thread_id).unwrap();
    assert_eq!(th.session_id.as_deref(), Some(session.as_str()));
    let o2 = t.open(Some(CODEX), false).await.unwrap();
    assert!(!o2.resumed);
    let s2 = t.started(2).await;
    assert_eq!(&argv(&s2)[..2], ["resume".to_string(), session.clone()]);
    t.exit(&o2.id).await;
    // fresh: a new one
    t.open(Some(CODEX), true).await.unwrap();
    let s3 = t.started(3).await;
    assert!(!argv(&s3).iter().any(|a| a == "resume"), "{:?}", s3["argv"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn send_chat_send_chat_queue_and_answer_chat_on_are_refused_in_its_thread_with_c2s_sentence() {
    let t = setup().await;
    let thread = t.thread().thread_id;
    let sentence = "This chat is the Chief in the terminal: answer there (hersir chief).";
    assert_eq!(chief_terminal::ANSWER_THERE, sentence);
    assert_eq!(app_chat::send(&t.st, Some(thread.clone()), "hello".into(), None).await.unwrap_err(), sentence);
    assert_eq!(app_chat::send_with_files(&t.st, Some(thread.clone()), "hello".into(), None, vec![], None).await.unwrap_err(), sentence);
    assert_eq!(app_chat::send_queue(&t.st, &thread, None).await.unwrap_err(), sentence);
    assert_eq!(app_chat::answer_on(&t.st, &thread, CODEX, "note", None).await.unwrap_err(), sentence);
    // nothing was sent or queued
    assert!(chat::messages(&t.st.db, &thread).unwrap().iter().all(|m| m.role != "user"));
    // the same from the window's commands and the terminal app (send_chat through the allowlist)
    let m = mock(&t.st);
    let refused = local(&m, &t.st, "send_chat", json!({"threadId": thread, "text": "hello", "cli": null, "files": null})).unwrap_err();
    assert_eq!(refused, (sentence.to_string(), "failed".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_remote_device_gets_host_only_for_both_commands_and_nothing_starts() {
    let t = setup().await;
    let m = mock(&t.st);
    for scope in ["full", "board"] {
        let caller = Caller { device_id: "0198c0de-0000-7000-8000-00000000a11c".into(), name: "MacBook".into(), scope: scope.into() };
        for (cmd, args) in [("chief_terminal_open", json!({"cols": 120, "rows": 40, "runsOn": null, "fresh": false})), ("chief_terminal_thread", json!({}))] {
            let r = (m.device)(&t.st, &caller, cmd, &args);
            assert_eq!(r.as_ref().map_err(|(_, kind)| kind.as_str()), Err("host_only"), "{cmd} ({scope}): {r:?}");
        }
    }
    assert!(dispatch::LOCAL.contains(&"chief_terminal_open") && dispatch::LOCAL.contains(&"chief_terminal_thread"));
    assert!(t.st.terminals.list().is_empty(), "nothing started");
    assert!(chat::terminal_thread_id(&t.st.db).unwrap().is_none(), "no chat made");
    assert!(t.starts().is_empty());
}

// ---- GA-418's Auto: After the Chief uses a tool from outside Hersir (agent form → Tools) ----

/// The agent form's switch for the Chief: Auto (true) or Ask for my OK, saved with the rest of its CLI tools as they are.
fn auto(st: &AppState, on: bool) {
    let lead = team::chat_agent(&st.db).unwrap().unwrap();
    let tools = gizai_core::mcp_servers::CliTools { outside_auto: on, ..lead.cli_tools.tools.clone() };
    assert_eq!(gizai_lib::mcp_servers::save_cli_tools(st, &lead.actor_id, tools).unwrap().outside_auto, on);
    assert_eq!(app_chat::outside_auto(st), on);
}

/// The line of the terminal's prompt on calls kept for Approve (Ask for my OK only).
const KEPT_LINE: &str = "Hersir keeps it for";

/// How the Chat page lists the thread: its mark (`outsideTool`) and how many calls wait.
fn listed(t: &T, thread: &str) -> (Option<String>, i64) {
    let c = chat::list_threads(&t.st.db).unwrap().into_iter().find(|c| c.id == thread).expect("on the Chat page");
    (c.outside_tool, c.pending_actions)
}

fn notes_in(t: &T, thread: &str) -> usize {
    chat::messages(&t.st.db, thread).unwrap().iter().filter(|m| m.body_md.as_deref() == Some(chief_terminal::NOTE)).count()
}

/// With Auto the terminal Chief's acting calls run at once (create_task, move_task), as in any chat; a reading call runs; the
/// Chat page shows no mark. A call kept on Ask before still waits (Approve runs it once). The switch counts from the next
/// call while the terminal runs: back on Ask, the next acting call waits again (Discard runs nothing) and the mark shows.
#[tokio::test(flavor = "multi_thread")]
async fn with_auto_the_terminal_chiefs_acting_calls_run_at_once_and_back_on_ask_they_wait_again() {
    let t = setup().await;
    let o = t.open(None, false).await.unwrap();
    let start = t.started(1).await;
    let thread = o.thread_id.clone();
    let system = after(&start["argv"], "--append-system-prompt").unwrap();
    assert!(system.contains(KEPT_LINE) && system.contains("## In the terminal"), "on Ask: {system}");
    assert_eq!(notes_in(&t, &thread), 1);

    // on Ask: kept
    let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "Kept on Ask"})).await);
    assert!(err && text.contains("create_task wasn't run"), "{text}");
    assert_eq!(listed(&t, &thread), (Some(chief_terminal::TERMINAL_TOOLS.to_string()), 1));

    // Auto, while the terminal runs: from the next call
    auto(&t.st, true);
    let (err, text) = answer_text(&t.call(&o.id, "list_tasks", json!({})).await);
    assert!(!err, "{text}");
    let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "Made on Auto"})).await);
    assert!(!err, "create_task runs at once on Auto: {text}");
    let made = t.tasks().into_iter().find(|x| x.title == "Made on Auto").expect("made at once");
    let (err, text) = answer_text(&t.call(&o.id, "move_task", json!({"task": made.identifier, "column": "In progress"})).await);
    assert!(!err, "move_task runs at once on Auto: {text}");
    let moved = t.tasks().into_iter().find(|x| x.title == "Made on Auto").unwrap();
    assert_ne!(moved.state_id, made.state_id, "moved");
    assert!(moved.hold.as_deref().unwrap_or("").is_empty(), "no hold that waits for your OK on Auto: {:?}", moved.hold);
    let waiting = pending::list(&t.st, &thread).unwrap();
    assert_eq!(waiting.iter().map(|p| p.action.tool.as_str()).collect::<Vec<_>>(), ["create_task"], "only the call kept on Ask waits");
    assert_eq!(listed(&t, &thread), (None, 1), "on Auto the Chat page shows no mark (outsideTool null); the kept call still shows");

    // the call kept on Ask still waits; Approve runs it once
    assert!(!t.tasks().iter().any(|x| x.title == "Kept on Ask"));
    assert_eq!(pending::approve(&t.st, &waiting[0].action.id).await.unwrap().status, "approved");
    assert!(pending::approve(&t.st, &waiting[0].action.id).await.is_err());
    assert_eq!(t.tasks().iter().filter(|x| x.title == "Kept on Ask").count(), 1, "ran once");

    // back on Ask, while the terminal still runs: the next acting call waits again; Discard runs nothing
    auto(&t.st, false);
    let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "Waits again"})).await);
    assert!(err && text.contains("create_task wasn't run"), "{text}");
    let waiting = pending::list(&t.st, &thread).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(listed(&t, &thread), (Some(chief_terminal::TERMINAL_TOOLS.to_string()), 1), "the mark shows again");
    assert_eq!(pending::discard(&t.st, &waiting[0].action.id).unwrap().status, "discarded");
    assert!(!t.tasks().iter().any(|x| x.title == "Waits again"), "Discard ran nothing");
    assert_eq!(notes_in(&t, &thread), 1, "still its one note");
}

/// With Auto an agent change that needs your OK (GA-323 a new command, GA-352 a move to Codex) still waits in the terminal
/// Chief's chat, and comes with chat-changed (C2); Approve applies it.
#[tokio::test(flavor = "multi_thread")]
async fn with_auto_an_agent_change_that_needs_ok_still_waits_in_its_chat_with_chat_changed() {
    let t = setup().await;
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    let claude = clis::list(&t.st.db).unwrap().into_iter().find(|c| c.name == CLAUDE).unwrap().id;
    let codex = clis::list(&t.st.db).unwrap().into_iter().find(|c| c.name == CODEX).unwrap().id;
    let backend = team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
                                                                                  adapter: claude.clone(), ..Default::default() }).unwrap();
    auto(&t.st, true);
    let o = t.open(None, false).await.unwrap();
    t.started(1).await;
    let before = team::agent(&t.st.db, &backend).unwrap();

    t.notes.lock().unwrap().clear();
    for args in [json!({"agent": "Backend Agent", "allowed_tools": ["Bash(make deploy-everything:*)"]}), json!({"agent": "Backend Agent", "runs_on": CODEX})] {
        let (err, text) = answer_text(&t.call(&o.id, "update_agent", args.clone()).await);
        assert!(err && text.starts_with("update_agent wasn't run: "), "{args}: {text}");
    }
    let notes = t.notes.lock().unwrap().clone();
    assert!(notes.iter().filter(|n| *n == "chat-changed").count() >= 2, "each kept call comes with chat-changed: {notes:?}");
    let w = pending::list(&t.st, &o.thread_id).unwrap();
    assert_eq!(w.iter().map(|p| (p.action.tool.as_str(), p.action.outside_tool.as_str())).collect::<Vec<_>>(),
               [("update_agent", gizai_core::pending::NEW_COMMANDS); 2], "kept for the change, not for the terminal");
    let now = team::agent(&t.st.db, &backend).unwrap();
    assert_eq!((now.allowed_tools, now.adapter), (before.allowed_tools, before.adapter), "nothing changed yet");

    let id = w.iter().find(|p| p.action.args.to_string().contains("runs_on")).unwrap().action.id.clone();
    t.notes.lock().unwrap().clear();
    assert_eq!(pending::approve(&t.st, &id).await.unwrap().status, "approved");
    assert!(t.notes.lock().unwrap().iter().any(|n| n == "chat-changed"));
    assert_eq!(team::agent(&t.st.db, &backend).unwrap().adapter.as_deref(), Some(codex.as_str()), "Approve applies it");
}

/// With Auto on before the chat exists, chief_terminal_thread makes it without its note, and the terminal's prompt leaves
/// out its line on kept calls but keeps the terminal's lines; acting calls run. Back on Ask, the next session's prompt has
/// that line again and acting calls wait (on the Chat page with its mark).
#[tokio::test(flavor = "multi_thread")]
async fn with_auto_before_the_chat_exists_it_is_made_without_its_note_and_its_prompt_has_no_line_on_kept_calls() {
    let t = setup().await;
    let m = mock(&t.st);
    auto(&t.st, true);
    let th = local(&m, &t.st, "chief_terminal_thread", json!({})).unwrap();
    let thread = th["threadId"].as_str().unwrap().to_string();
    assert_eq!(th, json!({"threadId": thread, "terminalId": null, "runsOn": null, "name": null}));
    assert_eq!(notes_in(&t, &thread), 0, "a chat made on Auto gets no note");
    assert_eq!(listed(&t, &thread), (None, 0));

    let o = t.open(None, false).await.unwrap();
    assert_eq!(o.thread_id, thread);
    let system = after(&t.started(1).await["argv"], "--append-system-prompt").unwrap();
    assert!(system.contains("## In the terminal") && system.contains("hersir chief"), "{system}");
    assert!(!system.contains(KEPT_LINE), "on Auto no line on kept calls: {system}");
    let (err, text) = answer_text(&t.call(&o.id, "create_task", json!({"project": "KADE", "title": "On Auto"})).await);
    assert!(!err, "{text}");
    assert!(pending::list(&t.st, &thread).unwrap().is_empty());
    t.close(&o.id).await;

    // back on Ask
    auto(&t.st, false);
    let o2 = t.open(None, false).await.unwrap();
    let system = after(&t.started(2).await["argv"], "--append-system-prompt").unwrap();
    assert!(system.contains(KEPT_LINE) && system.contains("## In the terminal"), "on Ask: {system}");
    let (err, text) = answer_text(&t.call(&o2.id, "create_task", json!({"project": "KADE", "title": "On Ask"})).await);
    assert!(err && text.contains("create_task wasn't run"), "{text}");
    assert_eq!(listed(&t, &thread), (Some(chief_terminal::TERMINAL_TOOLS.to_string()), 1));
    assert!(!t.tasks().iter().any(|x| x.title == "On Ask"));
    assert_eq!(notes_in(&t, &thread), 0, "no note added later");
}

// ---- GA-428 QA: Claude Code gets the copies' folder once ----

/// A git repository with one tracked file, in the test's folder.
fn git_repo(t: &T, name: &str) -> PathBuf {
    let repo = t.dir.path().join(name);
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| assert!(std::process::Command::new("git").args(args).current_dir(&repo).status().unwrap().success(), "git {args:?}");
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("README.md"), format!("# {name}\n")).unwrap();
    git(&["add", "."]);
    git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
    repo
}

/// KADE and a second project, ROTA, each with a git repository, and their copies made as at Hersir's start-up.
async fn with_two_copies(t: &T) {
    let kade = git_repo(t, "kade-repo");
    let p = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap();
    projects::update(&t.st.db, &t.st.you_id, &p.id, ProjectInput { name: p.name, key: p.key, repo_path: Some(kade.display().to_string()),
                                                                     ..Default::default() }).unwrap();
    let rota = git_repo(t, "rota-repo");
    projects::create(&t.st.db, &t.st.you_id, ProjectInput { name: "Rota".into(), key: "ROTA".into(), repo_path: Some(rota.display().to_string()),
                                                            ..Default::default() }).unwrap();
    gizai_lib::code::startup(&t.st).await;
    for key in ["KADE", "ROTA"] {
        assert!(t.code().join(key).join(".git").exists(), "the copy of {key}");
    }
    assert_eq!(gizai_lib::code::dirs(&t.st).len(), 2);
}

/// Sets the Chief's own folders (agent form → Folders): (path, "read" | "change").
fn own_folders(t: &T, list: &[(&Path, &str)]) {
    let m = team::chat_agent(&t.st.db).unwrap().unwrap();
    let folders = list.iter().map(|(p, a)| gizai_core::folders::Folder { path: p.display().to_string(), access: a.to_string() }).collect();
    team::update_agent(&t.st.db, &t.st.you_id, &m.actor_id, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(),
        chat_enabled: Some(true), adapter: m.adapter.clone().unwrap(), folders: Some(folders), ..Default::default() }).unwrap();
}

/// A folder in the test's own folder, made, as it is on disk.
fn own_dir(t: &T, name: &str) -> PathBuf {
    let p = t.dir.path().join(name);
    std::fs::create_dir_all(&p).unwrap();
    p.canonicalize().unwrap()
}

/// The values after `--add-dir`, up to the next flag; None without `--add-dir`.
fn added_dirs(args: &[String]) -> Option<Vec<String>> {
    assert!(args.iter().filter(|a| *a == "--add-dir").count() <= 1, "{args:?}");
    let at = args.iter().position(|a| a == "--add-dir")?;
    Some(args[at + 1..].iter().take_while(|a| !a.starts_with("--")).cloned().collect())
}

/// The rules of the one `--disallowedTools=…`; empty without it.
fn disallowed(args: &[String]) -> Vec<String> {
    let all: Vec<&String> = args.iter().filter(|a| a.starts_with("--disallowedTools")).collect();
    assert!(all.len() <= 1, "{args:?}");
    all.first().map(|a| a.trim_start_matches("--disallowedTools=").split(',').map(String::from).collect()).unwrap_or_default()
}

/// The deny rule of a read-only folder. GA-439: one, `Edit(//<folder>/**)`, and no `Write(…)`, which Claude Code never matches.
fn rule(p: &Path) -> String {
    format!("Edit(/{}/**)", p.display())
}

impl T {
    fn code(&self) -> PathBuf {
        gizai_lib::code::root(&self.st)
    }

    /// Opens the Chief on `runs_on` and returns its start's arguments.
    async fn start_args(&self, runs_on: &str) -> Vec<String> {
        self.open(Some(runs_on), false).await.unwrap();
        argv(&self.started(1).await)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ga428_with_two_copies_claude_code_gets_the_code_root_once_then_the_own_folder_read_only_and_no_rule_for_a_single_copy() {
    let t = setup().await;
    with_two_copies(&t).await;
    let shared = own_dir(&t, "shared");
    own_folders(&t, &[(&shared, "read")]);
    let args = t.start_args(CLAUDE).await;
    assert_no_bypass(&args);
    let code = t.code();
    assert_eq!(added_dirs(&args).unwrap(), [code.display().to_string(), shared.display().to_string()], "{args:?}");
    for key in ["KADE", "ROTA"] {
        let copy = code.join(key).display().to_string();
        assert!(!args.iter().any(|a| a == &copy), "no {copy} after --add-dir: {args:?}");
        assert!(!disallowed(&args).iter().any(|r| r.contains(&copy)), "no rule for a single copy: {args:?}");
    }
    assert_eq!(disallowed(&args), [rule(&code), rule(&shared)], "the copies stay read only, and the folder set to read");
    assert!(!args.iter().any(|a| a.starts_with("--disallowedTools") && a.contains("Write(")), "{args:?}");
    // the system prompt still names each copy
    let system = after(&json!(args), "--append-system-prompt").unwrap();
    for key in ["KADE", "ROTA"] {
        assert!(system.contains(&format!("- {key}: {}", code.join(key).display())), "{key} not in the system prompt: {system}");
    }
    // Hersir writes no Claude Code settings of its own: nothing in the account's folder (where its .claude.json would be)
    let account = t.dir.path().join("claude-account");
    assert!(!account.join(".claude.json").exists() && !account.join("settings.json").exists() && !account.join("settings.local.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn ga428_an_own_folder_set_to_read_and_change_comes_after_the_code_root_with_no_rules_of_its_own() {
    let t = setup().await;
    with_two_copies(&t).await;
    let (out, shared) = (own_dir(&t, "out"), own_dir(&t, "shared"));
    own_folders(&t, &[(&out, "change"), (&shared, "read")]);
    let args = t.start_args(CLAUDE).await;
    assert_no_bypass(&args);
    let code = t.code();
    assert_eq!(added_dirs(&args).unwrap(), [code.display().to_string(), out.display().to_string(), shared.display().to_string()]);
    assert_eq!(disallowed(&args), [rule(&code), rule(&shared)], "the folder set to read and change gets none: {args:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ga428_an_own_folder_that_is_the_code_root_or_inside_it_adds_no_entry_of_its_own_and_the_copies_stay_read_only() {
    let t = setup().await;
    with_two_copies(&t).await;
    let out = own_dir(&t, "out");
    // the agent form refuses Hersir's data folder, so these come in as saved before: straight into the database
    let code = t.code();
    let saved = json!([{"path": code.display().to_string(), "access": "change"},
                       {"path": code.join("KADE").display().to_string(), "access": "change"},
                       {"path": out.display().to_string(), "access": "change"}]).to_string();
    let lead = team::chat_agent(&t.st.db).unwrap().unwrap().actor_id;
    t.st.db.write(None, |w| { w.conn().execute("UPDATE agent_configs SET folders_json=?2 WHERE actor_id=?1", [&lead, &saved])?; Ok(()) }).unwrap();
    let args = t.start_args(CLAUDE).await;
    assert_no_bypass(&args);
    assert_eq!(added_dirs(&args).unwrap(), [code.display().to_string(), out.display().to_string()], "{args:?}");
    assert_eq!(disallowed(&args), [rule(&code)], "the code root stays read only: {args:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ga428_with_no_copies_there_is_no_code_root_and_with_no_own_folders_no_add_dir_at_all() {
    // no copies, one own folder: only that one
    let t = setup().await;
    let shared = own_dir(&t, "shared");
    own_folders(&t, &[(&shared, "read")]);
    let args = t.start_args(CLAUDE).await;
    assert_no_bypass(&args);
    assert_eq!(added_dirs(&args).unwrap(), [shared.display().to_string()], "{args:?}");
    assert!(!args.iter().any(|a| a.contains(&t.code().display().to_string())), "{args:?}");
    assert_eq!(disallowed(&args), [rule(&shared)]);
    drop(t);

    // a project with a repository but its copy not made yet (code root there, empty), and no own folders: no --add-dir
    let t = setup().await;
    let kade = git_repo(&t, "kade-repo");
    let p = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap();
    projects::update(&t.st.db, &t.st.you_id, &p.id, ProjectInput { name: p.name, key: p.key, repo_path: Some(kade.display().to_string()),
                                                                     ..Default::default() }).unwrap();
    std::fs::create_dir_all(t.code()).unwrap();
    assert!(gizai_lib::code::dirs(&t.st).is_empty());
    let args = t.start_args(CLAUDE).await;
    assert_no_bypass(&args);
    assert_eq!(added_dirs(&args), None, "{args:?}");
    assert!(disallowed(&args).is_empty(), "{args:?}");
    assert!(!args.iter().any(|a| a == &t.code().display().to_string()), "{args:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ga428_on_codex_the_terminal_chief_still_gets_no_folders() {
    let t = setup().await;
    with_two_copies(&t).await;
    let shared = own_dir(&t, "shared");
    own_folders(&t, &[(&shared, "read")]);
    let args = t.start_args(CODEX).await;
    assert_no_bypass(&args);
    assert!(!args.iter().any(|a| a == "--add-dir" || a.starts_with("--disallowedTools")), "{args:?}");
    let code = t.code().display().to_string();
    let shared = shared.display().to_string();
    // its folders appear only in its instructions (the system prompt's list of copies and folders), never as arguments
    assert!(!args.iter().filter(|a| !a.starts_with("developer_instructions=")).any(|a| a.contains(&code) || a.contains(&shared)), "{args:?}");
}
