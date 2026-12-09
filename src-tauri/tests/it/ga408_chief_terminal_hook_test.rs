// Linux and macOS only: a Python script stands in for Claude Code and Codex in a pseudo-terminal.
#![cfg(unix)]
//! GA-408 QA: the Chief in the terminal on Claude Code, with Hersir's PreToolUse hook and status line, end to end. A fake
//! CLI (a Python script, `FAKE_CLI`) stands in for Claude Code: Hersir starts it in a real Hersir terminal, and before each
//! tool it runs the hooks of the `--settings` Hersir gave it (the real `hersir-mcp --hook`, with `sh -c`, Claude Code's hook
//! input on stdin), as Claude Code does. An `ask` stands for Claude Code's own prompt, answered yes or no by the test; a
//! call of Hersir's tools then goes through the real shim from `--mcp-config`. Its status line is the real
//! `hersir-mcp --status-line`. It also stands in for Codex, which gets no hook.
//!
//! - A new session: acting calls run at once; Read, Glob, Grep, Hersir's reading tools and a server on Allow mark nothing.
//! - WebFetch, Bash, or a server not on Allow: the thread gets its note, the next acting call gets `ask` with the card's
//!   reason; yes runs it once, no runs nothing. A call the hook didn't ask about (the same a second time, one sent straight
//!   to the socket) waits for Approve.
//! - The hook's output is never `allow` and never `deny`, and takes well under 2 seconds when Hersir answers.
//! - A continued session stays marked; `fresh` starts unmarked; `/clear` in a marked terminal stays marked.
//! - Auto (GA-418): no note, no ask, acting calls run at once; back on Ask the session's mark counts again.
//! - Codex: every acting call waits for Approve, reading calls run at once; with Auto they run.
//! - Usage: the terminal's cost (status line) and tokens (transcript; Codex: its session log) count on the Usage page
//!   under the Chief and in its spend; a continued session counts only its own part. Your own status line still shows.
//!
//! Not covered here: the 10 minutes after which an asked call no longer runs (no test clock), and the hook on Windows.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_core::clis::{self, Cli};
use gizai_core::mcp_servers::{AgentServer, AgentTools, CliTools, McpServer};
use gizai_core::model::{AgentInput, ProjectInput, TaskFilter};
use gizai_core::{chat, projects, tasks, team};
use gizai_lib::chief_terminal::{self, Opened};
use gizai_lib::mcp_servers::ServerInput;
use gizai_lib::runs::Note;
use gizai_lib::{AppState, chat as app_chat, mcp, pending};
use serde_json::{Value, json};

pub(super) const CLAUDE: &str = "Claude Code (test)";
pub(super) const CODEX: &str = "Codex (test)";

/// Stands in for `claude` and `codex` (FAKE_KIND). Writes its start to FAKE_OUT, says it is ready on its screen, then reads
/// lines typed in the terminal, each `<id> <command> …`, and writes one record `{"id": <id>, …}` for each:
///   use <yes|no> <tool> <json>  Claude Code using a tool: first Hersir's PreToolUse hooks from --settings (the hook's
///                               output, exit code and time in `hook`); an `ask` is Claude Code's prompt, answered yes or
///                               no; then, unless no, a tool of Hersir's (mcp__hersir__<tool>) is called through the shim
///   direct <tool> <json>        a call of Hersir's tool through the shim, without the hook
///   status <json>               Claude Code drawing its status line: the statusLine command from --settings, the json
///                               (with the session's id) on stdin; its output in `out`
///   transcript <msg> <in> <out> an answer in the session's transcript (CLAUDE_CONFIG_DIR/projects/…/<session>.jsonl)
///   clear                       /clear: a new session in the same CLI
///   save                        saves the session (Claude Code: its transcript; Codex: an interactive session log)
///   tokens <in> <out>           Codex: a token_count event in its session log
///   exit                        exits 0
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

session = flag("--resume") or flag("--session-id") or ""
settings = json.loads(flag("--settings")) if flag("--settings") else {}
codex_log = None
write({"start": True, "kind": kind, "argv": argv, "session": session})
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

def mcp(tool, args):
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

def run_hooks(tool, tool_input):
    runs = []
    for entry in settings.get("hooks", {}).get("PreToolUse", []):
        if entry.get("matcher") not in ("*", "", None, tool):
            continue
        for h in entry.get("hooks", []):
            data = json.dumps({"session_id": session, "transcript_path": "", "cwd": os.getcwd(), "permission_mode": "default",
                               "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": tool_input})
            t0 = time.time()
            p = subprocess.run(["sh", "-c", h["command"]], input=data, capture_output=True, text=True, timeout=h.get("timeout", 60))
            runs.append({"out": p.stdout, "code": p.returncode, "ms": int((time.time() - t0) * 1000)})
    return runs

def decision_of(runs):
    for r in runs:
        if r["out"].strip():
            o = json.loads(r["out"])["hookSpecificOutput"]
            return o.get("permissionDecision"), o.get("permissionDecisionReason")
    return None, None

def transcript_path():
    d = os.path.join(os.environ["CLAUDE_CONFIG_DIR"], "projects", os.getcwd().replace("/", "-"))
    os.makedirs(d, exist_ok=True)
    return os.path.join(d, session + ".jsonl")

def handle(cmd, rest):
    global session, codex_log
    if cmd == "use":
        answer, tool, args = rest.split(" ", 2)
        args = json.loads(args)
        hooks = run_hooks(tool, args)
        decision, reason = decision_of(hooks)
        r = {"tool": tool, "hooks": hooks, "decision": decision, "reason": reason}
        if decision == "ask" and answer == "no":
            r["ran"] = False
            return r
        r["ran"] = True
        if tool.startswith("mcp__hersir__"):
            r["answer"] = mcp(tool[len("mcp__hersir__"):], args)
        return r
    if cmd == "direct":
        tool, args = rest.split(" ", 1)
        return {"answer": mcp(tool, json.loads(args))}
    if cmd == "status":
        data = json.loads(rest)
        data["session_id"] = session
        line = settings["statusLine"]
        p = subprocess.run(["sh", "-c", line["command"]], input=json.dumps(data), capture_output=True, text=True, timeout=30)
        return {"out": p.stdout, "code": p.returncode}
    if cmd == "transcript":
        msg, i, o = rest.split(" ")
        with open(transcript_path(), "a") as f:
            for out in (int(o) // 2, int(o)):
                f.write(json.dumps({"type": "assistant", "message": {"id": msg, "usage": {"input_tokens": int(i), "cache_read_input_tokens": 0,
                                    "cache_creation_input_tokens": 0, "output_tokens": out}}}) + "\n")
        return {}
    if cmd == "clear":
        session = str(uuid.uuid4())
        return {"session": session}
    if cmd == "save":
        if kind == "claude":
            with open(transcript_path(), "a") as f:
                f.write('{"type":"user"}\n')
            return {"saved": session}
        sid = argv[1] if argv[:1] == ["resume"] else str(uuid.uuid4())
        d = os.path.join(os.environ["CODEX_HOME"], "sessions", time.strftime("%Y/%m/%d"))
        os.makedirs(d, exist_ok=True)
        codex_log = os.path.join(d, "rollout-%s-%s.jsonl" % (time.strftime("%Y-%m-%dT%H-%M-%S"), sid))
        meta = {"type": "session_meta", "payload": {"id": sid, "cwd": os.getcwd(), "source": "cli", "instructions": "x"}}
        with open(codex_log, "a") as f:
            f.write(json.dumps(meta) + "\n")
        return {"saved": sid}
    if cmd == "tokens":
        i, o = rest.split(" ")
        ev = {"type": "event_msg", "payload": {"type": "token_count", "info": {"total_token_usage": {"input_tokens": int(i),
              "cached_input_tokens": 0, "output_tokens": int(o), "total_tokens": int(i) + int(o)}}}}
        with open(codex_log, "a") as f:
            f.write(json.dumps(ev) + "\n")
        return {}
    return {"error": "unknown command " + cmd}

while True:
    line = sys.stdin.readline()
    if not line:
        break
    line = line.strip()
    if not line:
        continue
    parts = line.split(" ", 2)
    if parts[0] == "exit":
        sys.exit(0)
    rid, cmd, rest = parts[0], parts[1], (parts[2] if len(parts) > 2 else "")
    r = handle(cmd, rest)
    r["id"] = rid
    write(r)
    print("DONE " + rid, flush=True)
"#;

/// The shim binary, target/debug/hersir-mcp, built from this tree once per test program (a stale one has no `--hook`).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp", "--bin", "hersir-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// The fake CLI in `dir`, executable, started once first (ETXTBSY while another test's fork holds it open).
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

pub(super) struct T {
    pub(super) st: AppState,
    pub(super) dir: tempfile::TempDir,
    out: PathBuf,
    pub(super) lead: String,
    pub(super) notes: Arc<Mutex<Vec<String>>>,
    ids: AtomicUsize,
    _server: tokio::task::JoinHandle<()>,
}

impl Drop for T {
    fn drop(&mut self) {
        self.st.terminals.close_all();
    }
}

/// A Hersir with project KADE and the Chief (Team Lead, Chat on) on the test's Claude Code, Codex beside it. In Settings →
/// MCP servers: otus, on and on Allow for the Chief, and jira, on and on Ask. Web is on and on Ask.
pub(super) async fn setup() -> T {
    let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let notes: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = notes.clone();
    st.notify = Arc::new(move |n: Note| {
        let s = match n {
            Note::ChatChanged => "chat-changed".to_string(),
            Note::RowsChanged(t) => format!("rows:{t}"),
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
    std::fs::create_dir_all(dir.path().join("claude-account")).unwrap();
    let claude_id = saved.iter().find(|c| c.name == CLAUDE).unwrap().id.clone();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
                                                                          chat_enabled: Some(true), adapter: claude_id, ..Default::default() }).unwrap();
    let server = |name: &str| gizai_lib::mcp_servers::save(&st, ServerInput {
        server: McpServer { name: name.into(), transport: "stdio".into(), command: format!("/opt/{name}/{name}-mcp"), ..Default::default() },
        env: vec![], headers: vec![],
    }).unwrap().server.id;
    let (otus, jira) = (server("otus"), server("jira"));
    gizai_lib::mcp_servers::save_agent(&st, &lead, AgentTools { mcp: vec![
        AgentServer { server_id: otus, on: true, tools_off: vec![], trusted: true },
        AgentServer { server_id: jira, on: true, tools_off: vec![], trusted: false }] }).unwrap();
    gizai_lib::mcp_servers::save_cli_tools(&st, &lead, CliTools { web_search: true, web_fetch: true, ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, dir, out, lead, notes, ids: AtomicUsize::new(0), _server: server }
}

/// Waits up to 30 s for `ok`.
pub(super) async fn until<X>(what: &str, mut ok: impl FnMut() -> Option<X>) -> X {
    let end = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(x) = ok() {
            return x;
        }
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// What the CLI did with a tool (`use`): the hook's decision and reason, whether the tool ran, Hersir's answer.
pub(super) struct Used {
    pub(super) decision: Option<String>,
    pub(super) reason: Option<String>,
    pub(super) ran: bool,
    pub(super) answer: Value,
}

impl T {
    async fn open(&self, runs_on: Option<&str>, fresh: bool) -> Opened {
        let (st, r) = (self.st.clone(), runs_on.map(String::from));
        tokio::task::spawn_blocking(move || chief_terminal::open(&st, 120, 40, r.as_deref(), fresh)).await.unwrap().unwrap()
    }

    pub(super) fn records(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.out).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// Waits for the `n`th start of the fake CLI (1 is the first).
    pub(super) async fn started(&self, n: usize) -> Value {
        until(&format!("start {n}"), || self.records().into_iter().filter(|r| r["start"] == true).nth(n - 1)).await
    }

    /// Types `<id> <line>` in the terminal and waits for its record.
    pub(super) async fn send(&self, terminal: &str, line: &str) -> Value {
        let id = format!("c{}", self.ids.fetch_add(1, Ordering::SeqCst));
        self.st.terminals.input(terminal, &format!("{id} {line}\r"), false).unwrap();
        until(&format!("the fake CLI's answer to {line}"), || self.records().into_iter().find(|r| r["id"] == id.as_str())).await
    }

    /// The CLI uses `tool` with `args`; `yes`: the answer to Claude Code's prompt, when there is one.
    pub(super) async fn using(&self, terminal: &str, yes: bool, tool: &str, args: Value) -> Used {
        let r = self.send(terminal, &format!("use {} {tool} {args}", if yes { "yes" } else { "no" })).await;
        let hooks = r["hooks"].as_array().cloned().unwrap_or_default();
        assert_eq!(hooks.len(), 1, "Hersir's one hook ran for {tool}: {r}");
        for h in &hooks {
            let out = h["out"].as_str().unwrap();
            assert_never_allow_or_deny(out);
            assert_eq!(h["code"], 0, "exit code 0: {h}");
            assert!(h["ms"].as_u64().unwrap() < 1500, "Hersir answered, so the hook is quick: {h}");
        }
        Used { decision: r["decision"].as_str().map(String::from), reason: r["reason"].as_str().map(String::from), ran: r["ran"] == true,
               answer: r["answer"].clone() }
    }

    pub(super) async fn direct(&self, terminal: &str, tool: &str, args: Value) -> Value {
        self.send(terminal, &format!("direct {tool} {args}")).await["answer"].clone()
    }

    async fn exit(&self, terminal: &str) {
        self.st.terminals.input(terminal, "exit\r", false).unwrap();
        until("the session ended", || chief_terminal::thread(&self.st).unwrap().terminal_id.is_none().then_some(())).await;
    }

    pub(super) fn tasks(&self) -> Vec<gizai_core::model::Task> {
        tasks::list(&self.st.db, &TaskFilter::default()).unwrap()
    }

    pub(super) fn titled(&self, title: &str) -> usize {
        self.tasks().iter().filter(|t| t.title == title).count()
    }

    /// The thread's notes about a tool from outside Hersir that a session used (`chat::outside_note`).
    pub(super) fn outside_notes(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter_map(|m| m.body_md)
            .filter(|b| b.starts_with("This chat used ")).collect()
    }

    pub(super) fn waiting(&self, thread: &str) -> Vec<(String, String)> {
        pending::list(&self.st, thread).unwrap().into_iter().map(|p| (p.action.tool, p.action.outside_tool)).collect()
    }

    /// The agent form's switch for the Chief: Auto (true) or Ask for my OK.
    fn auto(&self, on: bool) {
        let lead = team::chat_agent(&self.st.db).unwrap().unwrap();
        let tools = CliTools { outside_auto: on, ..lead.cli_tools.tools.clone() };
        assert_eq!(gizai_lib::mcp_servers::save_cli_tools(&self.st, &lead.actor_id, tools).unwrap().outside_auto, on);
        assert_eq!(app_chat::outside_auto(&self.st), on);
    }
}

fn assert_never_allow_or_deny(out: &str) {
    for word in ["\"allow\"", "\"deny\"", "\"block\"", "\"approve\""] {
        assert!(!out.contains(word), "{word} in the hook's output: {out}");
    }
    if !out.trim().is_empty() {
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "ask", "{out}");
    }
}

/// A tool call's answer: whether it is an error, and its text.
pub(super) fn answer_text(a: &Value) -> (bool, String) {
    if let Some(r) = a.get("result") {
        let text = r["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
        return (r["isError"] == true, text);
    }
    (true, a["error"].as_str().map(String::from).unwrap_or_else(|| a["error"].to_string()))
}

pub(super) fn ran(a: &Value) -> bool {
    let (err, text) = answer_text(a);
    !err && !text.contains("wasn't run")
}

pub(super) fn kept(a: &Value, tool: &str) -> bool {
    let (err, text) = answer_text(a);
    err && text.contains(&format!("{tool} wasn't run"))
}

pub(super) fn after(argv: &Value, flag: &str) -> Option<String> {
    let a: Vec<String> = serde_json::from_value(argv.clone()).unwrap();
    a.iter().position(|x| x == flag).and_then(|i| a.get(i + 1)).cloned()
}

pub(super) fn reason(tool_in_words: &str) -> String {
    format!("This session used {tool_in_words}, a tool from outside Hersir: OK this call yourself.")
}

pub(super) fn note(tool_in_words: &str) -> String {
    format!("This chat used {tool_in_words}, a tool from outside Hersir: from now on, what the Chief does here waits for your Approve.")
}

pub(super) fn create(title: &str) -> Value {
    json!({"project": "KADE", "title": title})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_runs_acting_calls_at_once_and_read_glob_grep_hersirs_reads_and_a_server_on_allow_mark_nothing() {
    let t = setup().await;
    let o = t.open(None, false).await;
    let start = t.started(1).await;
    let settings: Value = serde_json::from_str(&after(&start["argv"], "--settings").expect("Hersir's --settings")).unwrap();
    assert!(settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().contains("--hook"), "{settings}");
    let thread = o.thread_id.clone();

    // before the hook ever asked, a call straight to Hersir waits, as on Codex (GA-407)
    let a = t.direct(&o.id, "create_task", create("Before the hook")).await;
    assert!(kept(&a, "create_task"), "{a}");
    let w = pending::list(&t.st, &thread).unwrap();
    pending::discard(&t.st, &w[0].action.id).unwrap();

    // create_task and move_task run at once: no prompt, no Approve
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("At once")).await;
    assert_eq!((u.decision.as_deref(), u.ran), (None, true));
    assert!(ran(&u.answer), "{}", u.answer);
    let made = t.tasks().into_iter().find(|x| x.title == "At once").expect("made at once");
    let u = t.using(&o.id, true, "mcp__hersir__move_task", json!({"task": made.identifier, "column": "In progress"})).await;
    assert_eq!(u.decision, None);
    assert!(ran(&u.answer), "{}", u.answer);
    assert_ne!(t.tasks().into_iter().find(|x| x.title == "At once").unwrap().state_id, made.state_id, "moved at once");
    assert!(t.waiting(&thread).is_empty());

    // Read, Glob and Grep, Hersir's tools that read, and a tool of a server on Allow (otus): no decision, no mark
    for (tool, args) in [("Read", json!({"file_path": "/etc/hosts"})), ("Glob", json!({"pattern": "*"})), ("Grep", json!({"pattern": "x"})),
                         ("mcp__hersir__list_tasks", json!({})), ("mcp__otus__search", json!({"q": "kade"}))] {
        let u = t.using(&o.id, true, tool, args).await;
        assert_eq!(u.decision, None, "{tool}");
    }
    assert!(t.outside_notes(&thread).is_empty(), "nothing marked the session: {:?}", t.outside_notes(&thread));
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Still at once")).await;
    assert_eq!(u.decision, None);
    assert!(ran(&u.answer), "{}", u.answer);
    assert_eq!(t.titled("Still at once"), 1);

    // a call the hook didn't tell Hersir about (straight to the socket) waits for Approve, even in a session that isn't marked
    let a = t.direct(&o.id, "create_task", create("Straight to Hersir")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.waiting(&thread), [("create_task".to_string(), chief_terminal::TERMINAL_TOOLS.to_string())]);
    assert_eq!(t.titled("Straight to Hersir"), 0);
    // one the hook told Hersir about runs once: a second call of it straight to Hersir waits
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Once")).await;
    assert!(ran(&u.answer));
    let a = t.direct(&o.id, "create_task", create("Once")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.titled("Once"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_webfetch_the_thread_gets_its_note_and_each_acting_call_asks_yes_runs_it_once_no_runs_nothing() {
    let t = setup().await;
    let o = t.open(None, false).await;
    t.started(1).await;
    let thread = o.thread_id.clone();
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Before")).await;
    assert!(ran(&u.answer));

    // WebFetch (Web on Ask): no decision from the hook, so the CLI's own rules apply; the thread gets its note
    t.notes.lock().unwrap().clear();
    let u = t.using(&o.id, true, "WebFetch", json!({"url": "https://example.com", "prompt": "read"})).await;
    assert_eq!(u.decision, None, "the hook never decides an outside tool");
    assert_eq!(t.outside_notes(&thread), [note("fetching a web page")]);
    assert!(t.notes.lock().unwrap().iter().any(|n| n == "chat-changed"), "with chat-changed (C2)");

    // the next acting call: Claude Code's own prompt with the card's reason; no runs nothing
    let u = t.using(&o.id, false, "mcp__hersir__create_task", create("Said no")).await;
    assert_eq!(u.decision.as_deref(), Some("ask"));
    assert_eq!(u.reason, Some(reason("fetching a web page")));
    assert!(!u.ran);
    assert_eq!(t.titled("Said no"), 0);
    assert!(t.waiting(&thread).is_empty(), "nothing waits: you said no in Claude Code");

    // yes runs it, once
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Said yes")).await;
    assert_eq!((u.decision.as_deref(), u.reason.clone()), (Some("ask"), Some(reason("fetching a web page"))));
    assert!(ran(&u.answer), "{}", u.answer);
    assert_eq!(t.titled("Said yes"), 1);
    assert!(t.waiting(&thread).is_empty());
    // the same call a second time, without the hook asking: waits for Approve, kept under the session's tool
    let a = t.direct(&o.id, "create_task", create("Said yes")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.titled("Said yes"), 1, "ran once");
    let w = pending::list(&t.st, &thread).unwrap();
    assert_eq!(w.iter().map(|p| (p.action.tool.as_str(), p.action.outside_tool.as_str())).collect::<Vec<_>>(), [("create_task", "WebFetch")]);
    // Approve runs it once
    assert_eq!(pending::approve(&t.st, &w[0].action.id).await.unwrap().status, "approved");
    assert_eq!(t.titled("Said yes"), 2);

    // move_task asks too; one sent straight to the socket waits
    let made = t.tasks().into_iter().find(|x| x.title == "Before").unwrap();
    let u = t.using(&o.id, true, "mcp__hersir__move_task", json!({"task": made.identifier, "column": "In progress"})).await;
    assert_eq!(u.decision.as_deref(), Some("ask"));
    assert!(ran(&u.answer), "{}", u.answer);
    let a = t.direct(&o.id, "move_task", json!({"task": made.identifier, "column": "Done"})).await;
    assert!(kept(&a, "move_task"), "{a}");
    // a call asked with other input doesn't let a different one run
    let u = t.using(&o.id, false, "mcp__hersir__create_task", create("Asked A")).await;
    assert_eq!(u.decision.as_deref(), Some("ask"));
    let a = t.direct(&o.id, "create_task", create("Sent B")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.titled("Sent B"), 0);

    // reading calls still run at once and get no prompt; another outside tool adds no second note, and the reason keeps
    // the first tool
    let u = t.using(&o.id, true, "mcp__hersir__list_tasks", json!({})).await;
    assert_eq!(u.decision, None);
    assert!(ran(&u.answer));
    t.using(&o.id, true, "Bash", json!({"command": "ls"})).await;
    assert_eq!(t.outside_notes(&thread).len(), 1);
    let u = t.using(&o.id, false, "mcp__hersir__create_task", create("x")).await;
    assert_eq!(u.reason, Some(reason("fetching a web page")));
}

#[tokio::test(flavor = "multi_thread")]
async fn bash_and_a_server_not_on_allow_mark_the_session_and_fresh_starts_unmarked() {
    let t = setup().await;
    let o = t.open(None, false).await;
    t.started(1).await;
    let thread = o.thread_id.clone();
    let u = t.using(&o.id, true, "Bash", json!({"command": "curl example.com"})).await;
    assert_eq!(u.decision, None);
    assert_eq!(t.outside_notes(&thread), [note("Bash")]);
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("After Bash")).await;
    assert_eq!((u.decision.as_deref(), u.reason), (Some("ask"), Some(reason("Bash"))));
    assert!(ran(&u.answer));
    t.exit(&o.id).await;

    // fresh: a new session, unmarked
    let o = t.open(None, true).await;
    t.started(2).await;
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Fresh")).await;
    assert_eq!(u.decision, None, "fresh starts unmarked");
    assert!(ran(&u.answer));
    // a tool of a server that isn't on Allow (jira) marks it: the thread gets the note for this session
    let u = t.using(&o.id, true, "mcp__jira__create_issue", json!({"title": "x"})).await;
    assert_eq!(u.decision, None);
    assert_eq!(t.outside_notes(&thread), [note("Bash"), note("create issue on the jira server")]);
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("After jira")).await;
    assert_eq!((u.decision.as_deref(), u.reason), (Some("ask"), Some(reason("create issue on the jira server"))));
    assert!(ran(&u.answer));
    // a tool of a server whose name only looks like otus's (on Allow) marks nothing new, and isn't trusted
    let u = t.using(&o.id, false, "mcp__otusx__search", json!({})).await;
    assert_eq!(u.decision, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn web_on_allow_marks_nothing_but_bash_still_does() {
    let t = setup().await;
    let lead = team::chat_agent(&t.st.db).unwrap().unwrap();
    gizai_lib::mcp_servers::save_cli_tools(&t.st, &lead.actor_id, CliTools { web_trusted: true, ..lead.cli_tools.tools.clone() }).unwrap();
    let o = t.open(None, false).await;
    t.started(1).await;
    for tool in ["WebFetch", "WebSearch"] {
        assert_eq!(t.using(&o.id, true, tool, json!({"url": "https://example.com", "query": "q"})).await.decision, None);
    }
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Web on Allow")).await;
    assert_eq!(u.decision, None);
    assert!(ran(&u.answer));
    assert!(t.outside_notes(&o.thread_id).is_empty());
    t.using(&o.id, true, "Bash", json!({"command": "ls"})).await;
    assert_eq!(t.outside_notes(&o.thread_id), [note("Bash")]);
    assert_eq!(t.using(&o.id, false, "mcp__hersir__create_task", create("x")).await.decision.as_deref(), Some("ask"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_continued_session_stays_marked_also_after_clear_and_fresh_starts_unmarked() {
    let t = setup().await;
    let o = t.open(None, false).await;
    let first = t.started(1).await["session"].as_str().unwrap().to_string();
    t.using(&o.id, true, "WebFetch", json!({"url": "https://example.com"})).await;
    assert_eq!(t.send(&o.id, "save").await["saved"], first.as_str());
    t.exit(&o.id).await;

    // continued: still marked (its context still has what WebFetch read), and no second note
    let o = t.open(None, false).await;
    let s = t.started(2).await;
    assert_eq!(after(&s["argv"], "--resume"), Some(first.clone()));
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Continued")).await;
    assert_eq!((u.decision.as_deref(), u.reason), (Some("ask"), Some(reason("fetching a web page"))));
    assert!(ran(&u.answer));
    assert_eq!(t.outside_notes(&o.thread_id).len(), 1);
    // /clear starts a new session in the same CLI: still marked
    let cleared = t.send(&o.id, "clear").await["session"].as_str().unwrap().to_string();
    assert_ne!(cleared, first);
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("After clear")).await;
    assert_eq!(u.decision.as_deref(), Some("ask"));
    t.exit(&o.id).await;

    // fresh: unmarked
    let o = t.open(None, true).await;
    let s = t.started(3).await;
    assert!(after(&s["argv"], "--resume").is_none());
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Fresh")).await;
    assert_eq!(u.decision, None);
    assert!(ran(&u.answer));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_auto_the_hook_never_asks_no_note_and_acting_calls_run_back_on_ask_the_mark_counts_again() {
    let t = setup().await;
    t.auto(true);
    let o = t.open(None, false).await;
    t.started(1).await;
    let thread = o.thread_id.clone();
    let u = t.using(&o.id, true, "WebFetch", json!({"url": "https://example.com"})).await;
    assert_eq!(u.decision, None);
    assert!(t.outside_notes(&thread).is_empty(), "no note on Auto");
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Auto 1")).await;
    assert_eq!(u.decision, None, "the hook never asks on Auto");
    assert!(ran(&u.answer), "{}", u.answer);
    let made = t.tasks().into_iter().find(|x| x.title == "Auto 1").unwrap();
    let u = t.using(&o.id, true, "mcp__hersir__move_task", json!({"task": made.identifier, "column": "In progress"})).await;
    assert_eq!(u.decision, None);
    assert!(ran(&u.answer), "{}", u.answer);
    // also straight to the socket: the chat's own rules, nothing waits on Auto
    let a = t.direct(&o.id, "create_task", create("Auto direct")).await;
    assert!(ran(&a), "{a}");
    assert!(t.waiting(&thread).is_empty());

    // back on Ask, while it runs: the session used WebFetch, so the next acting call asks again
    t.auto(false);
    let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Ask again")).await;
    assert_eq!((u.decision.as_deref(), u.reason), (Some("ask"), Some(reason("fetching a web page"))));
    assert!(ran(&u.answer));
    let a = t.direct(&o.id, "create_task", create("Not asked")).await;
    assert!(kept(&a, "create_task"), "{a}");
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_gets_no_hook_its_acting_calls_wait_reading_calls_run_and_with_auto_they_run() {
    let t = setup().await;
    let o = t.open(Some(CODEX), false).await;
    let s = t.started(1).await;
    let args: Vec<String> = serde_json::from_value(s["argv"].clone()).unwrap();
    assert!(!args.iter().any(|a| a.contains("--settings") || a.contains("--hook") || a.contains("--status-line")), "{args:?}");
    let a = t.direct(&o.id, "list_tasks", json!({})).await;
    assert!(ran(&a), "{a}");
    let a = t.direct(&o.id, "create_task", create("Codex")).await;
    assert!(kept(&a, "create_task"), "{a}");
    assert_eq!(t.waiting(&o.thread_id), [("create_task".to_string(), chief_terminal::TERMINAL_TOOLS.to_string())]);
    // with Auto its acting calls run at once; back on Ask they wait again
    t.auto(true);
    let a = t.direct(&o.id, "create_task", create("Codex on Auto")).await;
    assert!(ran(&a), "{a}");
    assert_eq!(t.titled("Codex on Auto"), 1);
    t.auto(false);
    let a = t.direct(&o.id, "create_task", create("Codex back on Ask")).await;
    assert!(kept(&a, "create_task"), "{a}");
}

/// The Chief's line on the Usage page today.
fn chief_usage(t: &T) -> gizai_core::usage::UsageTotals {
    let u = gizai_core::usage::for_period(&t.st.db, "today", gizai_core::ids::now_ms()).unwrap();
    u.agents.into_iter().find(|a| a.name == "Team Lead").map(|a| a.totals).unwrap_or_default()
}

pub(super) fn status_input(cost: f64) -> Value {
    json!({"model": {"id": "claude-opus-4-5", "display_name": "Opus 4.5"}, "cost": {"total_cost_usd": cost},
           "context_window": {"total_input_tokens": 20000, "context_window_size": 200000}, "workspace": {"project_dir": "/nowhere"}})
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_codes_cost_and_tokens_count_under_the_chief_and_a_continued_session_counts_its_own_part() {
    let t = setup().await;
    let o = t.open(None, false).await;
    let first = t.started(1).await["session"].as_str().unwrap().to_string();
    assert_eq!(chief_usage(&t).runs, 0);

    // an answer in the transcript (written as two lines of one message), then the status line with the session's cost
    t.send(&o.id, "transcript msg_1 1000 40").await;
    let shown = t.send(&o.id, &format!("status {}", status_input(0.5))).await;
    assert_eq!(shown["out"], "Opus 4.5 · 10% context · $0.50\n", "no status line of your own: the short one");
    let u = until("the terminal's use on the Usage page", || Some(chief_usage(&t)).filter(|u| u.runs == 1)).await;
    assert_eq!((u.chat_turns, u.cost_usd_micros, u.input_tokens, u.output_tokens), (1, 500_000, 1000, 40), "{u:?}");
    assert!(gizai_core::runs::agent_spend_since(&t.st.db, &t.lead, 0).unwrap() >= 500_000, "in the Chief's spend");
    let usage = gizai_core::usage::for_period(&t.st.db, "today", gizai_core::ids::now_ms()).unwrap();
    assert_eq!(usage.chat.cost_usd_micros, 500_000, "on the chat line, as its chat turns");

    // more, then it ends: counted once more
    t.send(&o.id, "transcript msg_2 1200 60").await;
    t.send(&o.id, &format!("status {}", status_input(0.75))).await;
    t.exit(&o.id).await;
    let u = until("counted as it ended", || Some(chief_usage(&t)).filter(|u| u.cost_usd_micros == 750_000)).await;
    assert_eq!((u.runs, u.input_tokens, u.output_tokens), (1, 2200, 100), "{u:?}");

    // continued: its own part only, as Claude Code counts on from the session's earlier cost
    let o = t.open(None, false).await;
    let s = t.started(2).await;
    assert_eq!(after(&s["argv"], "--resume"), Some(first));
    t.send(&o.id, "transcript msg_3 3000 10").await;
    t.send(&o.id, &format!("status {}", status_input(1.0))).await;
    let u = until("the second terminal", || Some(chief_usage(&t)).filter(|u| u.runs == 2)).await;
    assert_eq!((u.cost_usd_micros, u.input_tokens, u.output_tokens), (1_000_000, 5200, 110), "{u:?}");
    t.exit(&o.id).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn your_own_status_line_still_shows_with_the_same_input() {
    let t = setup().await;
    let got = t.dir.path().join("own-line-input.json");
    std::fs::write(t.dir.path().join("claude-account").join("settings.json"), json!({"statusLine": {"type": "command",
        "command": format!("cat > '{}'; echo MY OWN LINE", got.display())}}).to_string()).unwrap();
    let o = t.open(None, false).await;
    let session = t.started(1).await["session"].as_str().unwrap().to_string();
    let shown = t.send(&o.id, &format!("status {}", status_input(0.1))).await;
    assert_eq!(shown["out"], "MY OWN LINE\n");
    let input: Value = serde_json::from_str(&std::fs::read_to_string(&got).unwrap()).unwrap();
    assert_eq!(input["session_id"], session.as_str());
    assert_eq!(input["cost"]["total_cost_usd"], 0.1);
    // and its cost still counts
    until("counted", || Some(chief_usage(&t)).filter(|u| u.cost_usd_micros == 100_000)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn codexs_tokens_count_under_the_chief_from_its_session_log() {
    let t = setup().await;
    let o = t.open(Some(CODEX), false).await;
    t.started(1).await;
    t.send(&o.id, "save").await;
    t.send(&o.id, "tokens 1200 80").await;
    let u = until("Codex's tokens on the Usage page", || Some(chief_usage(&t)).filter(|u| u.runs == 1 && u.input_tokens == 1200)).await;
    assert_eq!((u.chat_turns, u.output_tokens, u.cost_usd_micros), (1, 80, 0), "Codex reports no cost: {u:?}");
    assert_eq!(u.unknown_cost_runs, 1);
    t.send(&o.id, "tokens 2000 150").await;
    t.exit(&o.id).await;
    let u = until("counted as it ended", || Some(chief_usage(&t)).filter(|u| u.input_tokens == 2000)).await;
    assert_eq!((u.runs, u.output_tokens), (1, 150), "{u:?}");
}
