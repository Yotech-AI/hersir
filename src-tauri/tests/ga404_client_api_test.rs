//! GA-404 QA: Hersir's client API (contract C1, `hersir-client/1`) on the socket its MCP server listens on (the named pipe
//! on Windows), end to end: a Hersir of its own ("PC") with its MCP server, whose terminal calls run the real commands over
//! Tauri's mock app (`dispatch::terminal_handler(dispatch::terminal_runner(app))`, as `lib.rs`'s setup sets it), and a
//! client that speaks C1 over the socket as `hersir-tui` will.
//!
//! - The hello: the terminal key gets `{"ok": true, "version", "host", "you_id", "min_client"}`; a wrong key, a chat turn's
//!   key, Claude Desktop's key, an unknown protocol or a too old hersir-tui gets `{"ok": false, "error"}` and the
//!   connection closes. MCP's hellos, a turn's and Claude Desktop's, work as before beside it.
//! - `call`: an allowed command (`list_tasks`, `move_task`, `create_task`) answers as the window gets it; this computer's
//!   own (`update_agent`, `terminal_open`) run; the window's own get `host_only` and an unknown one `unknown`, each with
//!   Hersir's sentence; a command's own error is `failed`. The writes go in `remote_log` under the terminal.
//! - `watch`: C1's events with the window's payloads; `run-events` and `chat-events` at most once per run or chat every
//!   250 ms, in order; a second `watch` replaces the list.
//! - `attach`: a terminal's output as `terminal-output` with rising `seq`; `terminal_input`, `terminal_resize`,
//!   `terminal_ack` and `detach`.
//! - `open_file` and `screenshot_bytes` answer `{"path", "mime"}`, nothing copied.
//! - The terminal key: made once, in the keychain under `terminal:<data dir key>`; the database keeps its fingerprint
//!   only; `terminal_client_new_key` refuses the old key at once and ends its connections.
//! - `hersir --background`: the start's argument, `--help`, and the single-instance callback.
//!
//! Its own test program: it sets SHELL to /bin/sh (the terminals it opens never run your own shell) and starts every
//! Hersir with its agents paused (HERSIR_PAUSE_AGENTS), for the whole process.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant};

use base64::Engine;
use gizai_core::model::{AgentInput, ProjectInput, TaskFilter, TaskInput};
use gizai_core::{projects, tasks, team, tokens};
use gizai_lib::remote::dispatch;
use gizai_lib::runs::{Note, SeqEvent};
use gizai_lib::{AppState, client, mcp, terminal_client};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

static ENV: Once = Once::new();

/// Before any Hersir starts: the terminals' shell is /bin/sh, and the agents are paused.
fn env_once() {
    ENV.call_once(|| {
        // SAFETY: the first thing every test does, before any of them starts a thread of its own or reads the environment.
        unsafe {
            std::env::set_var("SHELL", "/bin/sh");
            std::env::set_var(gizai_lib::runs::PAUSE_ENV, "1");
        }
    });
}

// ---- PC, a Hersir with its socket ----

struct Hersir {
    st: AppState,
    key: String,
    dir: tempfile::TempDir,
    rt: Option<tokio::runtime::Runtime>,
    _app: tauri::App<tauri::test::MockRuntime>,
}

impl Drop for Hersir {
    fn drop(&mut self) {
        if let Some(rt) = self.rt.take() {
            rt.shutdown_timeout(Duration::from_secs(5));
        }
    }
}

impl Hersir {
    /// Runs `f` on PC's runtime, where its socket serves.
    fn on<F: std::future::Future>(&self, f: F) -> F::Output {
        self.rt.as_ref().unwrap().block_on(f)
    }
}

/// A temp folder by its real path.
fn real_tempdir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

/// PC: a Hersir of its own, named PC, with its terminal key made as at its first start and its socket serving MCP and the
/// client API, whose calls run the real commands as the app does.
fn hersir() -> Hersir {
    env_once();
    let dir = real_tempdir();
    let st = gizai_lib::test_state(dir.path());
    st.db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'PC' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    st.clients.set_handler(dispatch::terminal_handler(dispatch::terminal_runner(app.handle().clone())));
    assert_eq!(terminal_client::ensure(&st), Ok(true), "the first start makes the key");
    let key = st.terminal_keychain.get(&terminal_client::account(&st)).unwrap().expect("the key, in the keychain");
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    {
        let _in = rt.enter();
        // the server runs on `rt` until the test drops PC
        drop(mcp::start(&st).unwrap());
    }
    Hersir { st, key, dir, rt: Some(rt), _app: app }
}

// ---- a client of C1 ----

type Rd = Box<dyn AsyncRead + Send + Unpin>;
type Wr = Box<dyn AsyncWrite + Send + Unpin>;

#[cfg(unix)]
async fn open(path: &Path) -> (Rd, Wr) {
    let s = tokio::net::UnixStream::connect(path).await.unwrap();
    let (r, w) = tokio::io::split(s);
    (Box::new(r), Box::new(w))
}

#[cfg(windows)]
async fn open(path: &Path) -> (Rd, Wr) {
    let s = tokio::net::windows::named_pipe::ClientOptions::new().open(path).unwrap();
    let (r, w) = tokio::io::split(s);
    (Box::new(r), Box::new(w))
}

/// What a read got.
#[derive(Debug)]
enum Got {
    Line(Value),
    Closed,
    Quiet,
}

struct Client {
    lines: tokio::io::Lines<BufReader<Rd>>,
    w: Wr,
    /// What came besides the answers waited for (events, a terminal's output), with when it came.
    seen: Vec<(Instant, Value)>,
    next_id: i64,
}

/// C1's hello with `key`, from a hersir-tui of now.
fn hello(key: &str) -> Value {
    json!({"token": key, "protocol": "hersir-client/1", "app": "hersir-tui 0.23.0"})
}

impl Client {
    /// Connects to PC's socket, sends `hello` and reads its answer.
    async fn connect(h: &Hersir, hello: &Value) -> (Client, Got) {
        let (r, w) = open(&h.st.mcp_socket).await;
        let mut c = Client { lines: BufReader::new(r).lines(), w, seen: vec![], next_id: 1 };
        c.send(hello).await;
        let welcome = c.read(Duration::from_secs(10)).await;
        (c, welcome)
    }

    /// Connects with the terminal key, welcomed.
    async fn welcomed(h: &Hersir) -> Client {
        let (c, welcome) = Client::connect(h, &hello(&h.key)).await;
        assert!(matches!(&welcome, Got::Line(v) if v["ok"] == true), "{welcome:?}");
        c
    }

    async fn send(&mut self, v: &Value) {
        let _ = self.w.write_all(format!("{v}\n").as_bytes()).await;
        let _ = self.w.flush().await;
    }

    async fn read(&mut self, within: Duration) -> Got {
        match tokio::time::timeout(within, self.lines.next_line()).await {
            Ok(Ok(Some(l))) => Got::Line(serde_json::from_str(&l).unwrap_or_else(|e| panic!("not one JSON object: {l:?} ({e})"))),
            Ok(_) => Got::Closed,
            Err(_) => Got::Quiet,
        }
    }

    /// A JSON-RPC request; its answer, keeping what else came meanwhile.
    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await;
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            match self.read(end.saturating_duration_since(Instant::now())).await {
                Got::Line(v) if v.get("id") == Some(&json!(id)) => {
                    assert_eq!(v["jsonrpc"], "2.0", "{v}");
                    return v;
                }
                Got::Line(v) => self.seen.push((Instant::now(), v)),
                Got::Closed => panic!("the connection closed before answering {method} {id}"),
                Got::Quiet => panic!("no answer to {method} {id} in 30 s"),
            }
        }
    }

    /// `call` of `cmd` with `args`: its whole answer.
    async fn call(&mut self, cmd: &str, args: Value) -> Value {
        self.request("call", json!({"cmd": cmd, "args": args})).await
    }

    /// `call`'s result; fails on an error.
    async fn ok(&mut self, cmd: &str, args: Value) -> Value {
        let a = self.call(cmd, args).await;
        assert!(a.get("error").is_none() && a.get("result").is_some(), "{cmd}: {a}");
        a["result"].clone()
    }

    /// Keeps what comes for `d`; false when the connection closed meanwhile.
    async fn gather(&mut self, d: Duration) -> bool {
        let end = Instant::now() + d;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            match self.read(left).await {
                Got::Line(v) => self.seen.push((Instant::now(), v)),
                Got::Closed => return false,
                Got::Quiet => return true,
            }
        }
    }

    /// Waits up to `secs` for a message that passes `ok`, keeping all it reads.
    async fn wait_for(&mut self, what: &str, secs: u64, ok: impl Fn(&[(Instant, Value)]) -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while !ok(&self.seen) {
            let left = end.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out after {secs} s: {what}; got {:#?}", self.seen.iter().map(|(_, v)| v).collect::<Vec<_>>());
            match self.read(left.min(Duration::from_millis(200))).await {
                Got::Line(v) => self.seen.push((Instant::now(), v)),
                Got::Closed => panic!("the connection closed while waiting for {what}"),
                Got::Quiet => {}
            }
        }
    }

    /// Whether the connection closes within `within`, whatever comes before.
    async fn closes(&mut self, within: Duration) -> bool {
        let end = Instant::now() + within;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            match self.read(left).await {
                Got::Line(v) => self.seen.push((Instant::now(), v)),
                Got::Closed => return true,
                Got::Quiet => return false,
            }
        }
    }

    /// The events that came, in order: (name, payload).
    fn events(&self) -> Vec<(String, Value)> {
        self.seen.iter().filter(|(_, v)| v["method"] == "event")
            .map(|(_, v)| (v["params"]["name"].as_str().unwrap().to_string(), v["params"]["payload"].clone())).collect()
    }
}

/// A call's error: (code, message, kind).
fn error_of(answer: &Value) -> (i64, String, String) {
    let e = &answer["error"];
    assert!(answer.get("result").is_none(), "{answer}");
    (e["code"].as_i64().unwrap(), e["message"].as_str().unwrap().to_string(), e["data"]["kind"].as_str().unwrap_or_default().to_string())
}

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().unwrap_or_else(|| panic!("not an object: {v}")).keys().cloned().collect()
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn until<T>(what: &str, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---- PC's board: a project with a repository (one of the Editor's folders), and a card nobody is on ----

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git").args(["-c", "user.email=t@t", "-c", "user.name=t"]).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// Project KADE on a new repository: its id and its folder.
fn project(h: &Hersir) -> (String, PathBuf) {
    let repo = h.dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("README.md"), "# Kade\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let id = projects::create(&h.st.db, &h.st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(),
        repo_path: Some(repo.display().to_string()), ..Default::default() }).unwrap();
    (id, repo)
}

/// A card on KADE that no agent is on.
fn card(h: &Hersir, project: &str, title: &str) -> String {
    tasks::create(&h.st.db, &h.st.you_id, TaskInput { project_id: project.into(), title: title.into(), ..Default::default() }).unwrap()
}

fn state_of(h: &Hersir, category: &str) -> String {
    let team_id = team::list(&h.st.db).unwrap()[0].id.clone();
    team::get(&h.st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

/// The terminal's writes in `remote_log`, newest first: (command, what it was about).
fn terminal_log(h: &Hersir) -> Vec<(String, Option<String>)> {
    dispatch::device_log(&h.st, "Terminal").unwrap().into_iter().map(|a| (a.cmd, a.target)).collect()
}

// ---- the hello ----

#[test]
fn the_terminal_key_gets_hersirs_welcome_with_its_version_this_computers_name_you_id_and_min_client() {
    let h = hersir();
    h.on(async {
        assert_eq!(terminal_client::status(&h.st).unwrap().last_used_at, None, "not used yet");
        let (mut c, welcome) = Client::connect(&h, &hello(&h.key)).await;
        let Got::Line(welcome) = welcome else { panic!("{welcome:?}") };
        assert_eq!(welcome, json!({"ok": true, "version": env!("CARGO_PKG_VERSION"), "host": "PC", "you_id": h.st.you_id, "min_client": client::MIN_CLIENT}));
        assert_eq!(client::PROTOCOL, "hersir-client/1");
        assert_eq!(gizai_mcp::CLIENT_PROTOCOL, "hersir-client/1");
        // then JSON-RPC: the connection stays open and answers
        assert_eq!(c.request("watch", json!({"events": []})).await, json!({"jsonrpc": "2.0", "id": 1, "result": {}}));
        // a hello with no app, and one from the oldest hersir-tui Hersir serves, are welcome too
        for app in [None, Some(format!("hersir-tui {}", client::MIN_CLIENT))] {
            let mut hi = hello(&h.key);
            match app {
                Some(a) => hi["app"] = json!(a),
                None => drop(hi.as_object_mut().unwrap().remove("app")),
            }
            let (_c, w) = Client::connect(&h, &hi).await;
            assert!(matches!(&w, Got::Line(v) if v["ok"] == true), "{hi}: {w:?}");
        }
    });
    // its use is kept: when it was last used
    let used = until("lastUsedAt", || terminal_client::status(&h.st).unwrap().last_used_at);
    assert!(used > 0);
}

#[test]
fn a_wrong_key_another_keys_scope_an_unknown_protocol_or_a_too_old_client_is_refused_with_a_sentence_and_the_connection_closes() {
    let h = hersir();
    let team_id = team::list(&h.st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&h.st.db, &h.st.you_id, &team_id, AgentInput { name: "Chief 2".into(), role_key: "lead".into(), ..Default::default() }).unwrap();
    let turn = tokens::mint(&h.st.db, &lead, json!({"chat": "T"}), 60_000).unwrap();
    let desktop = tokens::mint_lasting(&h.st.db, &h.st.you_id, gizai_lib::claude_desktop::scope()).unwrap();
    // a lasting key of the user's that isn't exactly the terminal's scope
    let near = tokens::mint_lasting(&h.st.db, &h.st.you_id, json!({"client": "terminal", "also": 1})).unwrap();
    let with = |token: Value, protocol: Value, app: Value| json!({"token": token, "protocol": protocol, "app": app});
    let cases: Vec<(&str, Value, String)> = vec![
        ("a wrong key", with(json!("nope"), json!("hersir-client/1"), json!("hersir-tui 0.23.0")), client::NOT_THE_KEY.into()),
        ("an empty key", with(json!(""), json!("hersir-client/1"), json!("hersir-tui 0.23.0")), client::NOT_THE_KEY.into()),
        ("no key", json!({"protocol": "hersir-client/1", "app": "hersir-tui 0.23.0"}), client::NOT_THE_KEY.into()),
        ("a chat turn's key", with(json!(turn), json!("hersir-client/1"), json!("hersir-tui 0.23.0")), client::NOT_THE_KEY.into()),
        ("Claude Desktop's key", with(json!(desktop), json!("hersir-client/1"), json!("hersir-tui 0.23.0")), client::NOT_THE_KEY.into()),
        ("another scope", with(json!(near), json!("hersir-client/1"), json!("hersir-tui 0.23.0")), client::NOT_THE_KEY.into()),
        ("an unknown protocol", with(json!(h.key), json!("hersir-client/2"), json!("hersir-tui 0.23.0")), client::other_protocol()),
        ("a protocol that isn't a string", with(json!(h.key), json!(1), json!("hersir-tui 0.23.0")), client::other_protocol()),
        ("a too old client", with(json!(h.key), json!("hersir-client/1"), json!("hersir-tui 0.1.0")), client::too_old()),
    ];
    h.on(async {
        for (what, hi, sentence) in cases {
            let (mut c, answer) = Client::connect(&h, &hi).await;
            let Got::Line(answer) = answer else { panic!("{what}: {answer:?}") };
            assert_eq!(answer, json!({"ok": false, "error": sentence}), "{what}");
            assert!(!sentence.is_empty() && !sentence.contains(&h.key), "{what}");
            // and the connection closes: a call after it gets nothing
            c.send(&json!({"jsonrpc": "2.0", "id": 1, "method": "call", "params": {"cmd": "list_tasks", "args": {"filter": {}}}})).await;
            assert!(c.closes(Duration::from_secs(5)).await, "{what}: the connection stays open");
            assert!(c.seen.is_empty(), "{what}: {:?}", c.seen);
        }
    });
    // the sentences say what to do
    assert_eq!(client::NOT_THE_KEY, "That isn't this Hersir's terminal key, or it was replaced by a new one.");
    assert!(client::other_protocol().contains("hersir-client/1") && client::too_old().contains(client::MIN_CLIENT));
    // nothing of it was a write
    assert!(terminal_log(&h).is_empty());
}

#[test]
fn mcp_hellos_a_chat_turns_and_claude_desktops_work_as_before_beside_the_client_api() {
    let h = hersir();
    let team_id = team::list(&h.st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&h.st.db, &h.st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let turn = tokens::mint(&h.st.db, &lead, json!({"chat": "T"}), 60_000).unwrap();
    let desktop = tokens::mint_lasting(&h.st.db, &h.st.you_id, gizai_lib::claude_desktop::scope()).unwrap();
    let mcp_session = |token: String| {
        let h = &h;
        async move {
            let (r, mut w) = open(&h.st.mcp_socket).await;
            let mut lines = BufReader::new(r).lines();
            w.write_all(gizai_mcp::hello_line(&token).as_bytes()).await.unwrap();
            // a refused hello is answered and closed at once, so these may meet a closed socket (EPIPE on Linux, error
            // 232 on Windows, as CI's runners do): what Hersir answered is what counts
            for q in [json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
                      json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                      json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})] {
                let _ = w.write_all(format!("{q}\n").as_bytes()).await;
            }
            let _ = w.flush().await;
            let mut out: Vec<Value> = vec![];
            while out.len() < 2 {
                match tokio::time::timeout(Duration::from_secs(10), lines.next_line()).await {
                    Ok(Ok(Some(l))) => out.push(serde_json::from_str(&l).unwrap()),
                    _ => break,
                }
            }
            out
        }
    };
    h.on(async {
        // a chat turn's key: the Team Lead's tools, as before
        let out = mcp_session(turn.clone()).await;
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0]["result"]["serverInfo"]["name"], "hersir");
        assert!(!out[1]["result"]["tools"].as_array().unwrap().is_empty(), "{}", out[1]);
        // Claude Desktop's lasting key: the Chief's tools, as before (GA-338)
        let out = mcp_session(desktop.clone()).await;
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0]["result"]["serverInfo"]["name"], "hersir");
        assert!(!out[1]["result"]["tools"].as_array().unwrap().is_empty(), "{}", out[1]);
        // a wrong token gets MCP's own refusal, not the client API's
        let out = mcp_session("nope".into()).await;
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0]["error"].as_str().unwrap().contains("token"), "{out:?}");
        assert!(out[0].get("ok").is_none(), "{out:?}");
    });
}

// ---- call ----

#[test]
fn call_runs_an_allowed_command_and_answers_as_the_window_gets_it_and_the_terminals_writes_go_in_remote_log() {
    let h = hersir();
    let (p, _) = project(&h);
    let first = card(&h, &p, "Export invoices");
    // Review: a column no agent works in by itself
    let doing = state_of(&h, "review");
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        // list_tasks: the window's answer (`tasks::list_lean`, as JSON)
        let listed = c.call("list_tasks", json!({"filter": {}})).await;
        assert_eq!(keys(&listed), names(&["jsonrpc", "id", "result"]));
        let window = serde_json::to_value(tasks::list_lean(&h.st.db, &TaskFilter::default()).unwrap()).unwrap();
        assert_eq!(listed["result"], window);
        // move_task with the window's camelCase arguments: moved; it answers null, as the window's invoke gets it
        let moved = c.call("move_task", json!({"id": first, "stateId": doing, "sortKey": "m"})).await;
        assert_eq!(moved, json!({"jsonrpc": "2.0", "id": 2, "result": null}));
        assert_eq!(tasks::get(&h.st.db, &first).unwrap().state_id, doing);
        // create_task answers the new card's id
        let second = c.ok("create_task", json!({"input": {"projectId": p, "title": "Send reminders"}})).await;
        assert_eq!(tasks::get(&h.st.db, second.as_str().unwrap()).unwrap().identifier, "KADE-2");
        // a command's own error: failed, with its sentence; no write
        let failed = c.call("move_task", json!({"id": "no-such-card", "stateId": doing, "sortKey": "n"})).await;
        let (code, message, kind) = error_of(&failed);
        assert_eq!((code, kind.as_str()), (1, "failed"), "{failed}");
        assert!(!message.is_empty());
        // arguments the command can't read: failed too
        let (_, _, kind) = error_of(&c.call("move_task", json!({"id": first})).await);
        assert_eq!(kind, "failed");
        // a call with no args runs the command with none
        assert!(c.ok("list_clients", Value::Null).await.is_array());
        // calls side by side, each answered by its id
        let ids: Vec<i64> = (100..110).collect();
        for id in &ids {
            c.send(&json!({"jsonrpc": "2.0", "id": id, "method": "call", "params": {"cmd": "get_task", "args": {"id": first}}})).await;
        }
        c.wait_for("ten answers", 20, |seen| seen.iter().filter(|(_, v)| v["id"].as_i64().is_some_and(|i| i >= 100)).count() == 10).await;
        let answered: BTreeSet<i64> = c.seen.iter().filter_map(|(_, v)| v["id"].as_i64()).filter(|i| *i >= 100).collect();
        assert_eq!(answered, ids.iter().copied().collect());
        assert!(c.seen.iter().filter(|(_, v)| v["id"].as_i64().is_some_and(|i| i >= 100)).all(|(_, v)| v["result"]["identifier"] == "KADE-1"));
    });
    // the writes, not the reads or the failures, in remote_log under the terminal, newest first
    assert_eq!(terminal_log(&h), vec![("create_task".to_string(), Some("KADE-2".to_string())), ("move_task".to_string(), Some("KADE-1".to_string()))]);
    assert_eq!(dispatch::device_log(&h.st, dispatch::TERMINAL_ID).unwrap().len(), 2, "remote_device_log with the terminal's id lists them");
}

#[test]
fn call_runs_this_computers_own_commands_and_refuses_the_windows_own_as_host_only_and_an_unknown_one_as_unknown() {
    let h = hersir();
    let (_p, _repo) = project(&h);
    let team_id = team::list(&h.st.db).unwrap()[0].id.clone();
    let agent = team::add_agent(&h.st.db, &h.st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        // update_agent, of LOCAL: runs, with the window's arguments
        let r = c.call("update_agent", json!({"actorId": agent, "input": {"name": "Backend Agent 2", "roleKey": "backend"}})).await;
        assert_eq!(r["result"], Value::Null, "{r}");
        let renamed = team::all_agents(&h.st.db).unwrap().into_iter().any(|(_, m)| m.actor_id == agent && m.name == "Backend Agent 2");
        assert!(renamed, "update_agent ran");
        // onboarding_pending and terminal_list, LOCAL reads
        assert!(c.ok("onboarding_pending", json!({})).await.is_boolean());
        assert_eq!(c.ok("terminal_list", json!({})).await, json!([]));
        // the window's own: host_only, with Hersir's sentence
        for cmd in dispatch::HOST_ONLY.iter().filter(|c| !dispatch::LOCAL.contains(c)) {
            let a = c.call(cmd, json!({})).await;
            assert_eq!(a["error"], json!({"code": 1, "message": "This can only be done in Hersir's window.", "data": {"kind": "host_only"}}), "{cmd}: {a}");
        }
        // one Hersir doesn't know: unknown
        for cmd in ["format_disk", "brand_new_command"] {
            let a = c.call(cmd, json!({})).await;
            assert_eq!(a["error"], json!({"code": 1, "message": "Update Hersir to do this from the terminal.", "data": {"kind": "unknown"}}), "{cmd}: {a}");
        }
        // JSON-RPC's own errors: a method C1 doesn't have, a call without its cmd, a line that isn't JSON
        let a = c.request("shutdown", json!({})).await;
        assert_eq!(a["error"]["code"], -32601, "{a}");
        let a = c.request("call", json!({"args": {}})).await;
        assert_eq!(a["error"]["code"], -32602, "{a}");
        c.w.write_all(b"not json\n").await.unwrap();
        c.wait_for("the parse error", 10, |seen| seen.iter().any(|(_, v)| v["error"]["code"] == -32700)).await;
        // the connection still works
        assert_eq!(c.ok("terminal_list", json!({})).await, json!([]));
    });
    // update_agent was a write; the refusals weren't
    assert_eq!(terminal_log(&h), vec![("update_agent".to_string(), None)]);
}

/// GA-444: the terminal asks the first-time setup, so it finishes and skips it as the window does, with the window's
/// arguments: what it saves, what a window that shows its own setup hears (actors and teams, or settings), and that each
/// is a write in remote_log. Once it no longer waits, finishing again is refused and makes nothing.
#[test]
fn the_terminal_finishes_and_skips_the_first_time_setup_and_everyone_who_watches_hears_it() {
    let pending = |h: &Hersir| gizai_core::settings::set(&h.st.db, gizai_core::onboarding::KEY, &"pending").unwrap();
    let tables = |c: &Client| c.events().into_iter().filter(|(name, _)| name == "rows-changed")
        .map(|(_, p)| p["table"].as_str().or(p.as_str()).unwrap_or_default().to_string()).collect::<BTreeSet<_>>();
    // finish: no Claude Code here, so no chat, but the names are saved
    let h = hersir();
    gizai_core::settings::set(&h.st.db, "claude_bin", &"/nowhere/claude".to_string()).unwrap();
    pending(&h);
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        let a = c.request("watch", json!({"events": ["rows-changed"]})).await;
        assert!(a.get("error").is_none(), "{a}");
        assert_eq!(c.ok("onboarding_pending", json!({})).await, json!(true));
        let input = json!({"youName": "Ada Byron", "teamName": "Analytical team", "agentsCli": null, "chiefFolder": null, "autoMode": false, "firstMessage": null});
        assert_eq!(c.ok("finish_onboarding", json!({"input": input})).await, Value::Null, "no chat without Claude Code");
        c.wait_for("actors and teams changed", 10, |_| true).await;
        c.gather(Duration::from_millis(500)).await;
        let heard = tables(&c);
        assert!(heard.contains("actors") && heard.contains("teams"), "{heard:?}");
        assert_eq!(c.ok("onboarding_pending", json!({})).await, json!(false));
        let again = c.call("finish_onboarding", json!({"input": {"youName": "Someone", "teamName": "Else"}})).await;
        assert_eq!(error_of(&again), (1, "Nothing to set up".to_string(), "failed".to_string()));
    });
    let you = gizai_core::users::list(&h.st.db).unwrap().into_iter().find(|p| p.id == h.st.you_id).unwrap();
    assert_eq!(you.name, "Ada Byron");
    assert_eq!(team::list(&h.st.db).unwrap()[0].name, "Analytical team");
    assert_eq!(terminal_log(&h), vec![("finish_onboarding".to_string(), None)]);
    // skip: nothing but the setting changes
    let h = hersir();
    pending(&h);
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        let a = c.request("watch", json!({"events": ["rows-changed"]})).await;
        assert!(a.get("error").is_none(), "{a}");
        assert_eq!(c.ok("skip_onboarding", json!({})).await, Value::Null);
        c.gather(Duration::from_millis(500)).await;
        assert_eq!(tables(&c), names(&["settings"]));
        assert_eq!(c.ok("onboarding_pending", json!({})).await, json!(false));
    });
    assert_eq!(terminal_log(&h), vec![("skip_onboarding".to_string(), None)]);
}

#[cfg(unix)]
#[test]
fn call_opens_renames_and_closes_a_terminal_in_one_of_the_editors_folders() {
    let h = hersir();
    let (_p, repo) = project(&h);
    let folder = gizai_lib::editor::folders(&h.st).unwrap().into_iter().find(|f| f.kind == gizai_core::editor::Kind::Project).unwrap().id;
    assert_eq!(folder, repo.display().to_string());
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        let s = c.ok("terminal_open", json!({"folder": folder, "cols": 80, "rows": 24, "name": null})).await;
        assert_eq!((s["name"].as_str(), s["folder"].as_str(), s["shell"].as_str(), s["cols"].as_u64(), s["rows"].as_u64()),
                   (Some("repo"), Some(folder.as_str()), Some("sh"), Some(80), Some(24)), "{s}");
        let id = s["id"].as_str().unwrap().to_string();
        assert_eq!(serde_json::to_value(h.st.terminals.list()).unwrap(), json!([s]), "the window's list has it");
        assert_eq!(c.ok("terminal_list", json!({})).await, json!([s]));
        let renamed = c.ok("terminal_rename", json!({"id": id, "name": "build"})).await;
        assert_eq!(renamed["name"], "build");
        assert_eq!(c.ok("terminal_close", json!({"id": id})).await, Value::Null);
        assert!(h.st.terminals.list().is_empty());
        // a folder the Editor refuses: the command's own sentence, failed
        let (_, message, kind) = error_of(&c.call("terminal_open", json!({"folder": "/etc", "cols": 80, "rows": 24, "name": null})).await);
        assert_eq!(kind, "failed");
        assert!(!message.is_empty());
    });
    assert_eq!(terminal_log(&h).into_iter().map(|(cmd, _)| cmd).collect::<Vec<_>>(), ["terminal_close", "terminal_rename", "terminal_open"]);
}

// ---- watch ----

#[test]
fn watch_sends_c1s_events_with_the_windows_payloads_and_a_second_watch_replaces_the_list() {
    let h = hersir();
    let notify = h.st.notify.clone();
    let all = ["rows-changed", "runs-changed", "run-events", "chat-changed", "chat-events", "backups-changed", "restore-changed", "update-changed",
               "terminals-changed"];
    let backups = gizai_lib::backups::status(&h.st);
    let restore = gizai_core::restore::RestoreStatus::default();
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        let mut other = Client::welcomed(&h).await;
        // the window's own events, which a device never sees, aren't C1's: asked for, they are ignored
        let mut asked: Vec<&str> = all.to_vec();
        asked.extend(["hosts-changed", "cloud-changed", "remote-changed", "editor-updated"]);
        assert_eq!(c.request("watch", json!({"events": asked})).await, json!({"jsonrpc": "2.0", "id": 1, "result": {}}));
        let notes = vec![
            Note::RowsChanged("tasks"), Note::RowsChangedInWindow("projects"), Note::RunsChanged, Note::ChatChanged, Note::UpdateChanged,
            Note::TerminalsChanged(vec![]), Note::BackupsChanged(backups.clone()), Note::RestoreChanged(restore.clone()),
            Note::HostsChanged(vec![]),
            // another computer's event, forwarded to this window: never this computer's own
            Note::Forwarded { name: "runs-changed".into(), payload: json!({"from": "MacBook"}) },
        ];
        let want: Vec<(String, Value)> = notes.iter().filter(|n| !matches!(n, Note::HostsChanged(_) | Note::Forwarded { .. }))
            .map(|n| { let (name, payload) = n.event(); (name.to_string(), payload) }).collect();
        for n in notes {
            notify(n);
        }
        c.wait_for("the eight events", 10, |seen| seen.iter().filter(|(_, v)| v["method"] == "event").count() >= 8).await;
        c.gather(Duration::from_millis(500)).await;
        assert_eq!(c.events(), want, "in order, each with the window's payload");
        assert_eq!(want[0], ("rows-changed".to_string(), json!({"table": "tasks"})));
        assert_eq!(want[5], ("terminals-changed".to_string(), json!([])));
        // each one as C1 says
        let (_, first) = c.seen.iter().find(|(_, v)| v["method"] == "event").unwrap();
        assert_eq!(*first, json!({"jsonrpc": "2.0", "method": "event", "params": {"name": "rows-changed", "payload": {"table": "tasks"}}}));
        // a connection that didn't watch gets none
        other.gather(Duration::from_millis(300)).await;
        assert!(other.events().is_empty(), "{:?}", other.events());

        // a second watch replaces the list
        c.seen.clear();
        assert_eq!(c.request("watch", json!({"events": ["runs-changed"]})).await["result"], json!({}));
        notify(Note::RowsChanged("tasks"));
        notify(Note::RunsChanged);
        notify(Note::ChatChanged);
        c.wait_for("runs-changed", 10, |seen| seen.iter().any(|(_, v)| v["params"]["name"] == "runs-changed")).await;
        c.gather(Duration::from_millis(500)).await;
        assert_eq!(c.events(), vec![("runs-changed".to_string(), Value::Null)]);
        // an empty one stops them
        c.seen.clear();
        assert_eq!(c.request("watch", json!({"events": []})).await["result"], json!({}));
        notify(Note::RunsChanged);
        c.gather(Duration::from_millis(500)).await;
        assert!(c.events().is_empty(), "{:?}", c.events());
        // a real write by a call is heard too: save_project's rows-changed
        assert_eq!(c.request("watch", json!({"events": ["rows-changed"]})).await["result"], json!({}));
        assert!(c.ok("save_project", json!({"id": null, "input": {"name": "Kade", "key": "KADE"}})).await.is_string());
        c.wait_for("projects' rows-changed", 10, |seen| seen.iter().any(|(_, v)| v["params"]["payload"] == json!({"table": "projects"}))).await;
    });
}

#[test]
fn run_events_and_chat_events_come_at_most_once_per_run_or_chat_every_250_ms_in_order_and_nothing_overtakes_them() {
    let h = hersir();
    let notify = h.st.notify.clone();
    const N: u64 = 40;
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        assert_eq!(c.request("watch", json!({"events": ["run-events", "chat-events", "rows-changed"]})).await["result"], json!({}));
        let started = Instant::now();
        let sender = std::thread::spawn(move || {
            for i in 0..N {
                for run in ["run-a", "run-b"] {
                    notify(Note::RunEvents { run_id: run.into(), events: vec![SeqEvent { seq: i,
                        event: gizai_agents::stream::RunEvent::Text { text: format!("{run} {i}") } }] });
                }
                notify(Note::ChatEvents { thread_id: "chat-x".into(), events: vec![gizai_lib::chat::ChatUiEvent::Delta { text: format!("x{i}"), seq: i }] });
                if i == 20 {
                    notify(Note::RowsChanged("tasks"));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        c.wait_for("every run's and chat's events", 20, |seen| {
            let last = |name: &str, key: &str, id: &str| seen.iter().any(|(_, v)| v["params"]["name"] == name && v["params"]["payload"][key] == id
                && v["params"]["payload"]["events"].as_array().unwrap().iter().any(|e| e["seq"] == N - 1));
            last("run-events", "runId", "run-a") && last("run-events", "runId", "run-b") && last("chat-events", "threadId", "chat-x")
        }).await;
        sender.join().unwrap();
        let took = started.elapsed();
        let messages = |name: &str, key: &str, id: &str| -> Vec<(Instant, Vec<Value>)> {
            c.seen.iter().filter(|(_, v)| v["params"]["name"] == name && v["params"]["payload"][key] == id)
                .map(|(at, v)| (*at, v["params"]["payload"]["events"].as_array().unwrap().clone())).collect()
        };
        for (name, key, id) in [("run-events", "runId", "run-a"), ("run-events", "runId", "run-b"), ("chat-events", "threadId", "chat-x")] {
            let got = messages(name, key, id);
            // all of them, once each, in order
            let seqs: Vec<u64> = got.iter().flat_map(|(_, events)| events.iter().map(|e| e["seq"].as_u64().unwrap())).collect();
            assert_eq!(seqs, (0..N).collect::<Vec<_>>(), "{id}");
            // at most one message every 250 ms (a little slack for the clock), so batched
            for pair in got.windows(2) {
                let gap = pair[1].0 - pair[0].0;
                assert!(gap >= Duration::from_millis(200), "{id}: two messages {gap:?} apart");
            }
            let most = (took.as_millis() / 250 + 2) as usize;
            assert!(got.len() >= 2 && got.len() <= most, "{id}: {} messages in {took:?}", got.len());
        }
        // a chat's events name their chat, as the window's do
        let (_, chat) = c.seen.iter().find(|(_, v)| v["params"]["name"] == "chat-events").unwrap();
        assert_eq!(chat["params"]["payload"]["events"][0]["threadId"], "chat-x", "{chat}");
        assert_eq!(chat["params"]["payload"]["events"][0]["text"], "x0", "{chat}");
        // GA-396: the rows-changed sent after run-a's event 20 comes after it
        let at = |ok: &dyn Fn(&Value) -> bool| c.seen.iter().position(|(_, v)| ok(v)).unwrap();
        let rows = at(&|v| v["params"]["name"] == "rows-changed");
        let twenty = at(&|v| v["params"]["payload"]["runId"] == "run-a" && v["params"]["payload"]["events"].as_array().unwrap().iter().any(|e| e["seq"] == 20));
        assert!(rows > twenty, "rows-changed at {rows}, run-a's event 20 at {twenty}");
    });
}

// ---- attach ----

/// What came of terminal `id`'s output since `from`: its text, and each message's seq.
#[cfg(unix)]
fn output(c: &Client, id: &str, from: usize) -> (String, Vec<u64>) {
    let mut bytes = vec![];
    let mut seqs = vec![];
    for (_, v) in c.seen.iter().skip(from).filter(|(_, v)| v["method"] == "terminal-output" && v["params"]["id"] == id) {
        assert_eq!(keys(&v["params"]), names(&["id", "seq", "data"]), "{v}");
        seqs.push(v["params"]["seq"].as_u64().unwrap());
        bytes.extend(base64::engine::general_purpose::STANDARD.decode(v["params"]["data"].as_str().unwrap()).unwrap());
    }
    (String::from_utf8_lossy(&bytes).into_owned(), seqs)
}

#[cfg(unix)]
#[test]
fn attach_streams_a_terminals_output_with_rising_seq_and_input_resize_ack_and_detach_work() {
    let h = hersir();
    let (_p, _repo) = project(&h);
    let folder = gizai_lib::editor::folders(&h.st).unwrap().into_iter().find(|f| f.kind == gizai_core::editor::Kind::Project).unwrap().id;
    let s = gizai_lib::terminal::open_with(&h.st, &folder, 80, 24, None, Some((PathBuf::from("/bin/sh"), vec![]))).unwrap();
    let id = s.id.clone();
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        assert_eq!(c.request("attach", json!({"id": id})).await, json!({"jsonrpc": "2.0", "id": 1, "result": {}}));
        assert_eq!(c.ok("terminal_input", json!({"id": id, "data": "echo hi-$((40+2))\n", "binary": false})).await, Value::Null);
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&c, &id, 0).0.contains("hi-42") {
            assert!(Instant::now() < end, "never showed hi-42: {:?}", output(&c, &id, 0).0);
            c.gather(Duration::from_millis(100)).await;
        }
        let (text, seqs) = output(&c, &id, 0);
        assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>(), "seq rises from 1, one by one");
        // flow control: what it showed, acknowledged
        assert_eq!(c.ok("terminal_ack", json!({"id": id, "bytes": text.len()})).await, Value::Null);
        // a new size: the shell sees it
        assert_eq!(c.ok("terminal_resize", json!({"id": id, "cols": 120, "rows": 40})).await, Value::Null);
        assert_eq!(c.ok("terminal_input", json!({"id": id, "data": "stty size\n", "binary": false})).await, Value::Null);
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&c, &id, 0).0.contains("40 120") {
            assert!(Instant::now() < end, "never showed its new size: {:?}", output(&c, &id, 0).0);
            c.gather(Duration::from_millis(100)).await;
        }
        let (_, seqs) = output(&c, &id, 0);
        assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>());
        // input sent as notifications (no id) goes in the order it came
        for part in ["echo ", "ord", "er-", "$((5", "*5))", "\n"] {
            c.send(&json!({"jsonrpc": "2.0", "method": "call", "params": {"cmd": "terminal_input", "args": {"id": id, "data": part, "binary": false}}})).await;
        }
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&c, &id, 0).0.contains("order-25") {
            assert!(Instant::now() < end, "typed in order: {:?}", output(&c, &id, 0).0);
            c.gather(Duration::from_millis(100)).await;
        }
        // detach: no more of its output here; the terminal goes on
        assert_eq!(c.request("detach", json!({"id": id})).await["result"], json!({}));
        c.gather(Duration::from_millis(300)).await;
        let from = c.seen.len();
        h.st.terminals.input(&id, "echo after-$((1+1))\n", false).unwrap();
        c.gather(Duration::from_secs(1)).await;
        assert_eq!(output(&c, &id, from), (String::new(), vec![]), "nothing after detach");
        assert_eq!(h.st.terminals.list().len(), 1, "the terminal goes on");
        // the window's terminal_attach, called: attached again, it answers null; seq from 1, with what came meanwhile
        let from = c.seen.len();
        assert_eq!(c.ok("terminal_attach", json!({"id": id})).await, Value::Null);
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&c, &id, from).0.contains("after-2") {
            assert!(Instant::now() < end, "what it kept: {:?}", output(&c, &id, from).0);
            c.gather(Duration::from_millis(100)).await;
        }
        let (_, seqs) = output(&c, &id, from);
        assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>(), "seq rises from 1 again");
        // a terminal that isn't there: failed; attach and detach without an id: invalid params
        let (_, _, kind) = error_of(&c.request("attach", json!({"id": "no-such-terminal"})).await);
        assert_eq!(kind, "failed");
        assert_eq!(c.request("attach", json!({})).await["error"]["code"], -32602);
        assert_eq!(c.request("detach", json!({})).await["error"]["code"], -32602);
    });
    h.st.terminals.close(&id).unwrap();
    // input, size, acks and attach aren't writes
    assert!(terminal_log(&h).is_empty(), "{:?}", terminal_log(&h));
}

// ---- GA-423: one place at a time ----

/// Where `terminal_list` (through C1) says terminal `id` shows: "window", "hersir-tui" or null.
#[cfg(unix)]
async fn attached_to(c: &mut Client, id: &str) -> Value {
    let list = c.ok("terminal_list", json!({})).await;
    let t = list.as_array().unwrap().iter().find(|t| t["id"] == id).unwrap_or_else(|| panic!("{id} in {list}")).clone();
    assert!(t.as_object().unwrap().contains_key("attachedTo"), "every terminal lists attachedTo: {t}");
    t["attachedTo"].clone()
}

/// The last `terminals-changed` that came, as `attachedTo` of terminal `id`.
#[cfg(unix)]
fn told_attached_to(c: &Client, id: &str) -> Option<Value> {
    c.events().iter().rev().find(|(name, _)| name == "terminals-changed")
        .and_then(|(_, list)| list.as_array()?.iter().find(|t| t["id"] == id).map(|t| t["attachedTo"].clone()))
}

/// The `terminal-taken` messages that came for `id`, and the index of the first.
#[cfg(unix)]
fn takens(c: &Client, id: &str) -> (Vec<Value>, Option<usize>) {
    let list: Vec<(usize, Value)> = c.seen.iter().enumerate()
        .filter(|(_, (_, v))| v["method"] == "terminal-taken" && v["params"]["id"] == id).map(|(i, (_, v))| (i, v.clone())).collect();
    (list.iter().map(|(_, v)| v.clone()).collect(), list.first().map(|(i, _)| *i))
}

/// The window's `terminal_attach`: its listener keeps the bytes; false once `gone` (the window closed or reloaded).
#[cfg(unix)]
fn window_attach(h: &Hersir, id: &str) -> std::sync::Arc<std::sync::Mutex<Vec<u8>>> {
    let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mine = got.clone();
    gizai_lib::terminal::attach(&h.st, id, Box::new(move |b| {
        mine.lock().unwrap().extend_from_slice(&b);
        true
    })).unwrap();
    got
}

/// A /bin/sh terminal in KADE's folder, which nothing has attached to yet: its id.
#[cfg(unix)]
fn shell_terminal(h: &Hersir) -> String {
    let folder = match gizai_lib::editor::folders(&h.st).unwrap().into_iter().find(|f| f.kind == gizai_core::editor::Kind::Project) {
        Some(f) => f.id,
        None => project(h).1.display().to_string(),
    };
    gizai_lib::terminal::open_with(&h.st, &folder, 80, 24, None, Some((PathBuf::from("/bin/sh"), vec![]))).unwrap().id
}

#[cfg(unix)]
#[test]
fn the_windows_attach_takes_a_terminal_from_a_client_which_gets_terminal_taken_by_window_and_no_more_output() {
    let h = hersir();
    let id = shell_terminal(&h);
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        assert_eq!(c.request("watch", json!({"events": ["terminals-changed"]})).await["result"], json!({}));
        assert_eq!(attached_to(&mut c, &id).await, Value::Null, "a new terminal shows nowhere");

        // the client's attach: "hersir-tui", in the list and in terminals-changed
        assert_eq!(c.request("attach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(attached_to(&mut c, &id).await, "hersir-tui");
        let end = Instant::now() + Duration::from_secs(10);
        while told_attached_to(&c, &id) != Some(json!("hersir-tui")) {
            assert!(Instant::now() < end, "terminals-changed never said hersir-tui: {:?}", c.events());
            c.gather(Duration::from_millis(100)).await;
        }
        c.ok("terminal_input", json!({"id": id, "data": "echo one-$((0+1))\n", "binary": false})).await;
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&c, &id, 0).0.contains("one-1") {
            assert!(Instant::now() < end, "never showed one-1: {:?}", output(&c, &id, 0).0);
            c.gather(Duration::from_millis(100)).await;
        }

        // the window takes it: the client hears it, word for word, once
        let window = window_attach(&h, &id);
        c.wait_for("terminal-taken", 10, |seen| seen.iter().any(|(_, v)| v["method"] == "terminal-taken")).await;
        let (taken, at) = takens(&c, &id);
        assert_eq!(taken, vec![json!({"jsonrpc": "2.0", "method": "terminal-taken", "params": {"id": id, "by": "window"}})]);
        assert_eq!(attached_to(&mut c, &id).await, "window");
        let end = Instant::now() + Duration::from_secs(10);
        while told_attached_to(&c, &id) != Some(json!("window")) {
            assert!(Instant::now() < end, "terminals-changed never said window: {:?}", c.events());
            c.gather(Duration::from_millis(100)).await;
        }

        // the window gets what it kept and what comes; the client nothing more
        h.st.terminals.input(&id, "echo two-$((1+1))\n", false).unwrap();
        until("the window shows two-2", || String::from_utf8_lossy(&window.lock().unwrap()).contains("two-2").then_some(()));
        assert!(String::from_utf8_lossy(&window.lock().unwrap()).contains("one-1"), "what the terminal kept first");
        c.gather(Duration::from_millis(500)).await;
        let (text, seqs) = output(&c, &id, at.unwrap());
        assert_eq!((text.as_str(), seqs.len()), ("", 0), "no terminal-output after terminal-taken");
        assert_eq!(takens(&c, &id).0.len(), 1, "told once");

        // the client's detach and its connection's end change nothing now: the window keeps it
        assert_eq!(c.request("detach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(attached_to(&mut c, &id).await, "window");
        drop(c);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(h.st.terminals.list()[0].attached_to, Some(gizai_agents::terminal::Place::Window), "the place that took it keeps it");
        let had = window.lock().unwrap().len();
        h.st.terminals.input(&id, "echo three-$((1+2))\n", false).unwrap();
        until("the window still shows it live", || (window.lock().unwrap().len() > had
            && String::from_utf8_lossy(&window.lock().unwrap()).contains("three-3")).then_some(()));
    });
    h.st.terminals.close(&id).unwrap();
}

#[cfg(unix)]
#[test]
fn of_two_clients_the_one_that_attached_last_has_the_terminal_the_other_hears_terminal_taken_by_hersir_tui_and_its_detach_changes_nothing() {
    let h = hersir();
    let id = shell_terminal(&h);
    h.on(async {
        let mut one = Client::welcomed(&h).await;
        let mut two = Client::welcomed(&h).await;
        assert_eq!(one.request("attach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(two.request("attach", json!({"id": id})).await["result"], json!({}));
        one.wait_for("terminal-taken", 10, |seen| seen.iter().any(|(_, v)| v["method"] == "terminal-taken")).await;
        let (taken, at) = takens(&one, &id);
        assert_eq!(taken, vec![json!({"jsonrpc": "2.0", "method": "terminal-taken", "params": {"id": id, "by": "hersir-tui"}})]);
        assert_eq!(attached_to(&mut two, &id).await, "hersir-tui");

        // two attaches again (Enter in its pane, a reconnect): it keeps the terminal and hears nothing
        assert_eq!(two.request("attach", json!({"id": id})).await["result"], json!({}));
        two.gather(Duration::from_millis(300)).await;
        assert!(takens(&two, &id).0.is_empty(), "its own attach again isn't a take: {:?}", takens(&two, &id).0);

        // one's detach: two keeps it, live
        assert_eq!(one.request("detach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(attached_to(&mut two, &id).await, "hersir-tui", "a detach of the place that lost it changes nothing");
        let from = two.seen.len();
        two.ok("terminal_input", json!({"id": id, "data": "echo live-$((2+2))\n", "binary": false})).await;
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&two, &id, from).0.contains("live-4") {
            assert!(Instant::now() < end, "two never showed live-4: {:?}", output(&two, &id, from).0);
            two.gather(Duration::from_millis(100)).await;
        }
        one.gather(Duration::from_millis(300)).await;
        assert_eq!(output(&one, &id, at.unwrap()).1.len(), 0, "one gets no output after terminal-taken");
        // one's connection ends: two keeps it too
        drop(one);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(attached_to(&mut two, &id).await, "hersir-tui");

        // two's detach frees it at once, with nothing printed
        let mut watcher = Client::welcomed(&h).await;
        assert_eq!(watcher.request("watch", json!({"events": ["terminals-changed"]})).await["result"], json!({}));
        assert_eq!(two.request("detach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(attached_to(&mut two, &id).await, Value::Null, "null at once, also when the terminal prints nothing");
        let end = Instant::now() + Duration::from_secs(10);
        while told_attached_to(&watcher, &id) != Some(Value::Null) {
            assert!(Instant::now() < end, "terminals-changed never said null: {:?}", watcher.events());
            watcher.gather(Duration::from_millis(100)).await;
        }
        assert!(takens(&two, &id).0.is_empty(), "letting go isn't being taken");

        // a connection that ends while it has the terminal frees it at once too
        assert_eq!(two.request("attach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(attached_to(&mut watcher, &id).await, "hersir-tui");
        let changes = watcher.events().len();
        drop(two);
        let end = Instant::now() + Duration::from_secs(10);
        while watcher.events().len() == changes || told_attached_to(&watcher, &id) != Some(Value::Null) {
            assert!(Instant::now() < end, "the end never freed it: {:?}", watcher.events());
            watcher.gather(Duration::from_millis(100)).await;
        }
        assert_eq!(attached_to(&mut watcher, &id).await, Value::Null);
    });
    h.st.terminals.close(&id).unwrap();
}

#[cfg(unix)]
#[test]
fn a_client_takes_a_terminal_from_the_window_and_a_window_that_closed_frees_it() {
    let h = hersir();
    let id = shell_terminal(&h);
    // the window has it
    let window = window_attach(&h, &id);
    assert_eq!(h.st.terminals.list()[0].attached_to, Some(gizai_agents::terminal::Place::Window));
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        assert_eq!(attached_to(&mut c, &id).await, "window");
        assert_eq!(c.request("attach", json!({"id": id})).await["result"], json!({}));
        assert_eq!(attached_to(&mut c, &id).await, "hersir-tui");
        tokio::time::sleep(Duration::from_millis(200)).await;
        let had = window.lock().unwrap().len();
        c.ok("terminal_input", json!({"id": id, "data": "echo here-$((3+3))\n", "binary": false})).await;
        let end = Instant::now() + Duration::from_secs(20);
        while !output(&c, &id, 0).0.contains("here-6") {
            assert!(Instant::now() < end, "never showed here-6: {:?}", output(&c, &id, 0).0);
            c.gather(Duration::from_millis(100)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(window.lock().unwrap().len(), had, "the window gets nothing more");
        assert!(takens(&c, &id).0.is_empty());
        c.ok("terminal_close", json!({"id": id})).await;
        c.gather(Duration::from_millis(300)).await;
        assert!(takens(&c, &id).0.is_empty(), "a close isn't a take");
    });
    // a window whose listener fails (it closed or reloaded) frees what it had
    let id = shell_terminal(&h);
    gizai_lib::terminal::attach(&h.st, &id, Box::new(|_| false)).unwrap();
    h.st.terminals.input(&id, "echo bye\n", false).unwrap();
    until("the window's failing listener frees it", || {
        (h.st.terminals.list().iter().find(|t| t.id == id)?.attached_to.is_none()).then_some(())
    });
    h.st.terminals.close(&id).unwrap();
}

// ---- files ----

/// Every file under `dir` but the database's own journals.
fn files_under(dir: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                todo.push(p);
            } else if !name.ends_with("-wal") && !name.ends_with("-shm") && !name.ends_with("-journal") {
                out.insert(p);
            }
        }
    }
    out
}

#[test]
fn open_file_and_screenshot_bytes_answer_the_files_path_and_type_and_copy_nothing() {
    let h = hersir();
    let (p, _) = project(&h);
    let task = card(&h, &p, "Export invoices");
    let csv = h.dir.path().join("invoice.csv");
    std::fs::write(&csv, "id,total\n1,42\n").unwrap();
    let row = gizai_core::files::add_from_path(&h.st.db, &h.st.you_id, &h.st.data_dir, "task", &task, &csv).unwrap();
    // a run's screenshot on the card
    let team_id = team::list(&h.st.db).unwrap()[0].id.clone();
    let agent = team::add_agent(&h.st.db, &h.st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let run = gizai_core::runs::create(&h.st.db, &agent, &task, "qa", "s1", "/x", "/x", "b", "/x/log").unwrap();
    let png = b"\x89PNG\r\n\x1a\n not really a picture".to_vec();
    let blob = gizai_core::files::store_bytes(&h.st.data_dir, "home.png", &png).unwrap();
    let shot = h.st.db.write(Some(&agent), |w| gizai_core::files::insert_evidence(w, &agent, &task, &blob, &gizai_core::files::Evidence {
        run_id: &run, caption: "Home", mime: "image/png", width: 1, height: 1 })).unwrap();
    let before = files_under(h.dir.path());
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        let f = c.ok("open_file", json!({"id": row.id})).await;
        assert_eq!(keys(&f), names(&["path", "mime"]), "{f}");
        assert_eq!(f["mime"], "text/csv");
        let path = PathBuf::from(f["path"].as_str().unwrap());
        assert!(path.is_absolute(), "{}", path.display());
        assert_eq!(std::fs::canonicalize(&path).unwrap(), std::fs::canonicalize(gizai_core::files::blob_path(&h.st.data_dir, &row.sha256)).unwrap(),
                   "the file Hersir keeps");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "id,total\n1,42\n");

        let s = c.ok("screenshot_bytes", json!({"fileId": shot.id})).await;
        assert_eq!(keys(&s), names(&["path", "mime"]), "{s}");
        assert_eq!(s["mime"], "image/png");
        let path = PathBuf::from(s["path"].as_str().unwrap());
        assert!(path.is_absolute());
        assert_eq!(std::fs::read(&path).unwrap(), png);

        // as in the window: only a run's screenshot, and a file that is there
        let (_, message, kind) = error_of(&c.call("screenshot_bytes", json!({"fileId": row.id})).await);
        assert!(kind == "failed" && message.contains("isn't a run's screenshot"), "{message}");
        let (_, _, kind) = error_of(&c.call("open_file", json!({"id": "no-such-file"})).await);
        assert_eq!(kind, "failed");
        let (_, message, kind) = error_of(&c.call("open_file", json!({})).await);
        assert!(kind == "failed" && message.contains("id"), "{message}");
    });
    // nothing was copied
    assert_eq!(files_under(h.dir.path()), before);
    assert!(!h.st.data_dir.join("remote-files").exists());
    assert!(terminal_log(&h).is_empty(), "reading a file isn't a write");
}

// ---- the terminal key ----

/// Every file under `dir` that holds `secret`.
fn holding(dir: &Path, secret: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(bytes) = std::fs::read(&p)
                && bytes.windows(secret.len()).any(|w| w == secret.as_bytes())
            {
                out.push(p);
            }
        }
    }
    out
}

/// The valid rows of `api_tokens` with the terminal's scope: (sha256, created_at).
fn terminal_rows(st: &AppState) -> Vec<(String, i64)> {
    st.db.read(|c| {
        let mut q = c.prepare("SELECT token_sha256, created_at FROM api_tokens WHERE scopes_json = ?1 AND revoked_at IS NULL")?;
        let rows = q.query_map([terminal_client::scope().to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }).unwrap()
}

#[test]
fn the_key_is_made_once_in_the_keychain_and_the_database_keeps_only_its_fingerprint() {
    let h = hersir();
    // the keychain's entry: service Hersir, account terminal:<data dir key>
    assert_eq!(gizai_mcp::paths::TERMINAL_KEY_SERVICE, "Hersir");
    let account = format!("terminal:{}", gizai_mcp::data_dir_key(&h.st.data_dir));
    assert_eq!(terminal_client::account(&h.st), account);
    assert_eq!(gizai_mcp::paths::terminal_key_account(&h.st.data_dir), account);
    assert_eq!(h.st.terminal_keychain.get(&account).unwrap().as_deref(), Some(h.key.as_str()));
    assert!(h.key.len() == 64 && h.key.chars().all(|c| c.is_ascii_hexdigit()), "a 32-byte random key");
    assert_eq!(terminal_client::scope(), json!({"client": "terminal"}));
    // made once: the next start keeps it
    assert_eq!(terminal_client::ensure(&h.st), Ok(false));
    assert_eq!(terminal_client::ensure(&h.st), Ok(false));
    assert_eq!(h.st.terminal_keychain.get(&account).unwrap().as_deref(), Some(h.key.as_str()));
    // the database: its sha256 only, with when it was made
    let rows = terminal_rows(&h.st);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, tokens::sha256_hex(&h.key));
    // the key itself nowhere in the data folder (the database, its journal, the logs) nor in the environment
    let found = holding(h.dir.path(), &h.key);
    assert!(found.is_empty(), "the key is in {found:?}");
    assert!(std::env::vars().all(|(_, v)| !v.contains(&h.key)));
    // its status: the fingerprint and the times, never the key
    let status = terminal_client::status(&h.st).unwrap();
    assert_eq!(status.fingerprint.as_deref(), Some(&tokens::sha256_hex(&h.key)[..16]));
    assert_eq!(status.made_at, Some(rows[0].1));
    h.on(async {
        let mut c = Client::welcomed(&h).await;
        let s = c.ok("terminal_client_status", json!({})).await;
        assert_eq!(keys(&s), names(&["fingerprint", "madeAt", "lastUsedAt"]), "{s}");
        assert_eq!(s["fingerprint"], json!(status.fingerprint));
        assert_eq!(s["madeAt"], json!(status.made_at));
        assert!(!s.to_string().contains(&h.key));
    });
    // its use is kept, and still not the key
    until("lastUsedAt", || terminal_client::status(&h.st).unwrap().last_used_at);
    let found = holding(h.dir.path(), &h.key);
    assert!(found.is_empty(), "the key is in {found:?}");
    // the status isn't a write; asking for it is the terminal's own
    assert!(terminal_log(&h).is_empty());
}

#[test]
fn a_start_makes_a_new_key_when_the_keychain_lost_it_or_the_database_doesnt_know_it() {
    let h = hersir();
    let account = terminal_client::account(&h.st);
    // a restore brought another computer's database: it doesn't know this key
    tokens::revoke(&h.st.db, &h.key).unwrap();
    assert_eq!(terminal_client::ensure(&h.st), Ok(true));
    let second = h.st.terminal_keychain.get(&account).unwrap().unwrap();
    assert_ne!(second, h.key);
    assert!(terminal_client::is_key(&h.st, &second) && !terminal_client::is_key(&h.st, &h.key));
    // the keychain lost it
    h.st.terminal_keychain.delete(&account).unwrap();
    assert_eq!(terminal_client::ensure(&h.st), Ok(true));
    let third = h.st.terminal_keychain.get(&account).unwrap().unwrap();
    assert!(third != second && terminal_client::is_key(&h.st, &third) && !terminal_client::is_key(&h.st, &second));
    assert_eq!(terminal_rows(&h.st).len(), 1, "one valid terminal key");
}

#[test]
fn a_new_key_refuses_the_old_one_at_once_and_ends_the_connections_that_used_it() {
    let h = hersir();
    let account = terminal_client::account(&h.st);
    let old_fingerprint = terminal_client::status(&h.st).unwrap().fingerprint.unwrap();
    h.on(async {
        let mut asker = Client::welcomed(&h).await;
        let mut other = Client::welcomed(&h).await;
        assert_eq!(other.request("watch", json!({"events": ["rows-changed"]})).await["result"], json!({}));
        let s = asker.ok("terminal_client_new_key", json!({})).await;
        let new = h.st.terminal_keychain.get(&account).unwrap().unwrap();
        assert_ne!(new, h.key);
        assert_eq!(keys(&s), names(&["fingerprint", "madeAt", "lastUsedAt"]), "{s}");
        assert_eq!(s["fingerprint"], &tokens::sha256_hex(&new)[..16]);
        assert_ne!(s["fingerprint"], old_fingerprint.as_str());
        assert!(!s.to_string().contains(&new) && !s.to_string().contains(&h.key), "never the key");
        // the one that asked ends after its answer; the other at once
        assert!(asker.closes(Duration::from_secs(5)).await, "the asker's connection ends");
        assert!(other.closes(Duration::from_secs(5)).await, "the other connection ends");
        // the old key is refused from now on; the new one, from the keychain, works
        let (_c, refused) = Client::connect(&h, &hello(&h.key)).await;
        assert!(matches!(&refused, Got::Line(v) if *v == json!({"ok": false, "error": client::NOT_THE_KEY})), "{refused:?}");
        let (mut c, welcome) = Client::connect(&h, &hello(&new)).await;
        assert!(matches!(&welcome, Got::Line(v) if v["ok"] == true), "{welcome:?}");
        // replaced from the window (Settings, card 14): this connection ends at once too
        terminal_client::new_key(&h.st).unwrap();
        assert!(c.closes(Duration::from_secs(5)).await, "a connection with a replaced key ends");
        let newest = h.st.terminal_keychain.get(&account).unwrap().unwrap();
        let (_c, refused) = Client::connect(&h, &hello(&new)).await;
        assert!(matches!(&refused, Got::Line(v) if v["ok"] == false), "{refused:?}");
        let (_c, welcome) = Client::connect(&h, &hello(&newest)).await;
        assert!(matches!(&welcome, Got::Line(v) if v["ok"] == true), "{welcome:?}");
    });
    assert_eq!(terminal_rows(&h.st).len(), 1, "one valid terminal key");
    // a new key is a write the terminal made
    assert_eq!(terminal_log(&h), vec![("terminal_client_new_key".to_string(), None)]);
}

// ---- hersir --background ----

#[test]
fn hersir_background_is_a_start_option_and_help_lists_it() {
    assert_eq!(gizai_lib::BACKGROUND, "--background");
    assert!(gizai_lib::background_start(&["--background"]));
    assert!(gizai_lib::background_start(&["hersir", "--background"]));
    assert!(!gizai_lib::background_start::<&str>(&[]));
    assert!(!gizai_lib::background_start(&["hersir"]));
    assert!(!gizai_lib::background_start(&["--backgrounds", "background"]));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_hersir")).arg("--help").output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    // GA-417: the usage line names --window and, beside Windows, hersir chief too (ga417_terminal_app_test checks it all)
    assert!(help.contains("hersir [--window | --background | --backup [name] | --version | --help]"), "{help}");
    assert!(help.lines().any(|l| l.starts_with("--background") && l.contains("without showing its window")), "{help}");
}

#[test]
fn a_second_start_with_background_changes_nothing_and_a_normal_one_shows_the_window() {
    // the single-instance callbacks (Linux, and macOS and Windows) call started_again with the second start's arguments,
    // which shows the window unless they ask for --background; a --background start makes the main window hidden
    let lib = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    assert_eq!(lib.matches(".callback(|app, args, _cwd| started_again(app, &args))").count(), 2, "both single-instance callbacks");
    assert!(!lib.contains(".callback(|app, _args, _cwd| show_main(app))"));
    let again = &lib[lib.find("fn started_again(").unwrap()..];
    let again = &again[..again.find("\n}\n").unwrap()];
    assert!(again.contains("if !background_start(args) {") && again.contains("show_main(app);"), "{again}");
    let run = &lib[lib.find("pub fn run(background: bool)").unwrap()..];
    let hide = &run[..run.find(".build(context)").expect("the app is built with the context whose window is hidden")];
    assert!(hide.contains("if background {") && hide.contains("w.label == \"main\"") && hide.contains("w.visible = false;"), "{hide}");
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    assert!(main.contains("gizai_lib::run(gizai_lib::background_start(&args))"));
}
