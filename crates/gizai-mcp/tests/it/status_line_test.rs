//! GA-408 QA: `hersir-mcp --status-line <config>`, the status line of the Chief's Claude Code in a terminal
//! (`gizai_mcp::status`).
//!
//! - The report it sends Hersir (the session and its cost so far), and the short line: the model, the context used and
//!   the cost.
//! - Your own status line: the first `statusLine` command of the project's `.claude/settings.local.json`, its
//!   `.claude/settings.json`, then `settings.json` in your account folder; Hersir's own is never run from there.
//! - The program (Linux and macOS): it prints your own status line, run with the same input, else the short line; it
//!   reports to Hersir with the session's key at the same time; a Hersir that isn't there changes nothing on screen; it
//!   always exits 0.
use gizai_mcp::status;
use serde_json::{Value, json};

/// Claude Code's status line input, as it documents it.
fn status_input(project: &str) -> Value {
    json!({"hook_event_name": "Status", "session_id": "0198-sess", "transcript_path": "/t.jsonl", "cwd": project,
           "model": {"id": "claude-opus-4-5", "display_name": "Opus 4.5"}, "workspace": {"current_dir": project, "project_dir": project},
           "version": "2.0.0", "output_style": {"name": "default"},
           "cost": {"total_cost_usd": 0.4237, "total_duration_ms": 45000, "total_lines_added": 3, "total_lines_removed": 1},
           "context_window": {"total_input_tokens": 46000, "total_output_tokens": 1200, "context_window_size": 200000, "used_percentage": 23.0}})
}

#[test]
fn the_report_holds_the_key_the_session_and_its_cost() {
    let line = status::report("tok-1", &status_input("/data/lead"));
    assert!(line.ends_with('\n') && line.matches('\n').count() == 1, "{line:?}");
    let v: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v, json!({"token": "tok-1", "usage": {"session": "0198-sess", "cost_usd": 0.4237}}));
    assert_eq!(gizai_mcp::parse_hello(&line).as_deref(), Some("tok-1"));
    assert_eq!(status::usage_of(&v), Some(status::Usage { session: "0198-sess".into(), cost_usd: Some(0.4237) }));
    // no cost yet, or one that can't be: none
    let none: Value = serde_json::from_str(&status::report("t", &json!({"session_id": "s"}))).unwrap();
    assert_eq!(status::usage_of(&none), Some(status::Usage { session: "s".into(), cost_usd: None }));
    assert_eq!(status::usage_of(&json!({"usage": {"session": "s", "cost_usd": -1.0}})).unwrap().cost_usd, None);
    // a hook's question or an MCP hello isn't a report
    assert_eq!(status::usage_of(&json!({"token": "t", "hook": {"tool": "Bash"}})), None);
    assert_eq!(status::usage_of(&json!({"token": "t"})), None);
    assert_eq!(serde_json::from_str::<Value>(&status::noted_line()).unwrap(), json!({"noted": true}));
}

#[test]
fn the_short_line_is_the_model_the_context_used_and_the_cost() {
    assert_eq!(status::short_line(&status_input("/p")), "Opus 4.5 · 23% context · $0.42");
    // the context from the tokens when Claude Code gives no percentage; the model's id without a display name
    let v = json!({"model": {"id": "claude-sonnet-4-5"}, "context_window": {"total_input_tokens": 50000, "context_window_size": 200000},
                   "cost": {"total_cost_usd": 0.0}});
    assert_eq!(status::short_line(&v), "claude-sonnet-4-5 · 25% context · $0.00");
    // what it lacks is left out
    assert_eq!(status::short_line(&json!({"model": {"display_name": "Opus 4.5"}})), "Opus 4.5");
    assert_eq!(status::short_line(&json!({"cost": {"total_cost_usd": 1.239}})), "$1.24");
    assert_eq!(status::short_line(&json!({"context_window": {"total_input_tokens": 5, "context_window_size": 0}})), "");
    assert_eq!(status::short_line(&json!({})), "");
}

#[test]
fn your_own_status_line_is_the_projects_first_then_your_accounts_never_hersirs() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    let account = dir.path().join("account");
    std::fs::create_dir_all(project.join(".claude")).unwrap();
    std::fs::create_dir_all(&account).unwrap();
    let set = |p: &std::path::Path, v: Value| std::fs::write(p, v.to_string()).unwrap();
    assert_eq!(status::own_command(Some(&project), Some(&account)), None, "no settings at all");

    set(&account.join("settings.json"), json!({"statusLine": {"type": "command", "command": "~/.claude/line.sh"}, "model": "opus"}));
    assert_eq!(status::own_command(Some(&project), Some(&account)).as_deref(), Some("~/.claude/line.sh"));
    assert_eq!(status::own_command(None, Some(&account)).as_deref(), Some("~/.claude/line.sh"));
    set(&project.join(".claude").join("settings.json"), json!({"statusLine": {"type": "command", "command": "  ./project-line  "}}));
    assert_eq!(status::own_command(Some(&project), Some(&account)).as_deref(), Some("./project-line"), "the project's wins, trimmed");
    set(&project.join(".claude").join("settings.local.json"), json!({"statusLine": {"command": "./local-line"}}));
    assert_eq!(status::own_command(Some(&project), Some(&account)).as_deref(), Some("./local-line"), "its local settings win");

    // Hersir's own (as its --settings would have it) is skipped, so it never runs itself
    set(&project.join(".claude").join("settings.local.json"), json!({"statusLine": {"type": "command", "command": "'/opt/Hersir/hersir-mcp' --status-line '/d/c.json'"}}));
    assert_eq!(status::own_command(Some(&project), Some(&account)).as_deref(), Some("./project-line"));
    // not a command, empty, or no JSON: skipped
    set(&project.join(".claude").join("settings.json"), json!({"statusLine": {"type": "static", "command": "x"}}));
    assert_eq!(status::own_command(Some(&project), Some(&account)).as_deref(), Some("~/.claude/line.sh"));
    std::fs::write(project.join(".claude").join("settings.json"), "{not json").unwrap();
    assert_eq!(status::own_command(Some(&project), Some(&account)).as_deref(), Some("~/.claude/line.sh"));
    set(&account.join("settings.json"), json!({"statusLine": {"type": "command", "command": ""}}));
    assert_eq!(status::own_command(Some(&project), Some(&account)), None);
}

#[cfg(unix)]
mod program {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::status_input;

    const SHIM: &str = env!("CARGO_BIN_EXE_hersir-mcp");

    /// A fake Hersir on `sock` that takes one report and answers that it noted it: the hello line it got.
    fn fake_hersir(sock: &Path) -> mpsc::Receiver<String> {
        let listener = UnixListener::bind(sock).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else { return };
            let mut hello = String::new();
            let _ = BufReader::new(stream.try_clone().unwrap()).read_line(&mut hello);
            let _ = tx.send(hello);
            let _ = (&stream).write_all(gizai_mcp::status::noted_line().as_bytes());
        });
        rx
    }

    fn config(dir: &Path, sock: &Path, token: &str) -> PathBuf {
        let p = dir.join("run-1.mcp.json");
        std::fs::write(&p, json!({"mcpServers": {"hersir": {"command": SHIM, "env": {"HERSIR_SOCKET": sock, "HERSIR_TOKEN": token}}}}).to_string()).unwrap();
        p
    }

    /// Runs the status line as Claude Code does, with `home` as the home folder and `account` as CLAUDE_CONFIG_DIR (none of
    /// the real user's settings): what it printed, how long it took, and whether it exited 0.
    fn status_line(config: &Path, home: &Path, account: Option<&Path>, input: &Value) -> (String, Duration, bool) {
        let started = Instant::now();
        let mut cmd = Command::new(SHIM);
        cmd.arg("--status-line").arg(config).env("HOME", home).env("USERPROFILE", home).env_remove("CLAUDE_CONFIG_DIR");
        if let Some(a) = account {
            cmd.env("CLAUDE_CONFIG_DIR", a);
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
        let mut out = String::new();
        child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
        let ok = child.wait().unwrap().code() == Some(0);
        (out, started.elapsed(), ok)
    }

    struct Dirs {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        home: PathBuf,
        account: PathBuf,
        project: PathBuf,
    }

    fn dirs() -> Dirs {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let (home, account, project) = (root.join("home"), root.join("account"), root.join("project"));
        for d in [&home, &account, &project] {
            std::fs::create_dir_all(d).unwrap();
        }
        Dirs { _tmp: tmp, root, home, account, project }
    }

    #[test]
    fn without_your_own_it_prints_the_short_line_and_reports_the_cost_to_hersir() {
        let d = dirs();
        let sock = d.root.join("h.sock");
        let report = fake_hersir(&sock);
        let input = status_input(&d.project.display().to_string());
        let (out, took, ok) = status_line(&config(&d.root, &sock, "tok-sess"), &d.home, Some(&d.account), &input);
        assert!(ok);
        assert_eq!(out, "Opus 4.5 · 23% context · $0.42\n");
        let r: Value = serde_json::from_str(&report.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
        assert_eq!(r, json!({"token": "tok-sess", "usage": {"session": "0198-sess", "cost_usd": 0.4237}}));
        assert!(took < Duration::from_secs(2), "{took:?}");
    }

    #[test]
    fn your_own_status_line_runs_with_the_same_input_in_the_project_and_shows_instead() {
        let d = dirs();
        let got = d.root.join("got.json");
        let wd = d.root.join("wd.txt");
        // your own, in CLAUDE_CONFIG_DIR's settings.json: it reads Claude Code's input and prints two lines of its own
        std::fs::write(d.account.join("settings.json"), json!({"statusLine": {"type": "command",
            "command": format!("cat > '{}'; pwd > '{}'; printf 'MINE line\\nsecond\\n'", got.display(), wd.display())}}).to_string()).unwrap();
        let sock = d.root.join("h.sock");
        let report = fake_hersir(&sock);
        let input = status_input(&d.project.display().to_string());
        let (out, _, ok) = status_line(&config(&d.root, &sock, "tok"), &d.home, Some(&d.account), &input);
        assert!(ok);
        assert_eq!(out, "MINE line\nsecond\n", "your own status line, as it printed it");
        let seen: Value = serde_json::from_str(&std::fs::read_to_string(&got).unwrap()).unwrap();
        assert_eq!(seen, input, "your command got the same input");
        assert_eq!(std::fs::read_to_string(&wd).unwrap().trim(), d.project.display().to_string(), "run in the project");
        assert!(report.recv_timeout(Duration::from_secs(5)).unwrap().contains("\"usage\""), "and Hersir still got the report");

        // without CLAUDE_CONFIG_DIR: ~/.claude/settings.json
        let d = dirs();
        std::fs::create_dir_all(d.home.join(".claude")).unwrap();
        std::fs::write(d.home.join(".claude").join("settings.json"), json!({"statusLine": {"type": "command", "command": "echo FROM HOME"}}).to_string()).unwrap();
        let (out, _, _) = status_line(&config(&d.root, &d.root.join("none.sock"), "tok"), &d.home, None, &status_input(&d.project.display().to_string()));
        assert_eq!(out, "FROM HOME\n");
        // the project's own wins over it
        std::fs::create_dir_all(d.project.join(".claude")).unwrap();
        std::fs::write(d.project.join(".claude").join("settings.json"), json!({"statusLine": {"type": "command", "command": "echo FROM PROJECT"}}).to_string()).unwrap();
        let (out, _, _) = status_line(&config(&d.root, &d.root.join("none.sock"), "tok"), &d.home, None, &status_input(&d.project.display().to_string()));
        assert_eq!(out, "FROM PROJECT\n");
    }

    #[test]
    fn hersirs_own_status_line_in_your_settings_isnt_run_again() {
        let d = dirs();
        let ran = d.root.join("ran");
        std::fs::write(d.account.join("settings.json"), json!({"statusLine": {"type": "command",
            "command": format!("touch '{}'; '{SHIM}' --status-line '/x.json'", ran.display())}}).to_string()).unwrap();
        let (out, took, ok) = status_line(&config(&d.root, &d.root.join("none.sock"), "tok"), &d.home, Some(&d.account), &status_input("/nowhere"));
        assert!(ok && took < Duration::from_secs(3), "{took:?}");
        assert_eq!(out, "Opus 4.5 · 23% context · $0.42\n");
        assert!(!ran.exists(), "never run");
    }

    #[test]
    fn with_hersir_not_running_the_screen_is_the_same_and_it_exits_0() {
        let d = dirs();
        let cfg = config(&d.root, &d.root.join("none.sock"), "tok");
        let (out, took, ok) = status_line(&cfg, &d.home, Some(&d.account), &status_input("/nowhere"));
        assert!(ok);
        assert_eq!(out, "Opus 4.5 · 23% context · $0.42\n");
        assert!(took < Duration::from_secs(2), "{took:?}");
        // no config at all, or input it can't read: still exit 0
        let (out, _, ok) = status_line(&d.root.join("missing.json"), &d.home, Some(&d.account), &status_input("/nowhere"));
        assert!(ok);
        assert_eq!(out, "Opus 4.5 · 23% context · $0.42\n");
        let mut child = Command::new(SHIM).args(["--status-line"]).env("CLAUDE_CONFIG_DIR", &d.account).env("HOME", &d.home)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(b"not json").unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(0));
    }

    #[test]
    fn your_own_status_line_that_hangs_gives_way_to_the_short_line() {
        let d = dirs();
        std::fs::write(d.account.join("settings.json"), json!({"statusLine": {"type": "command", "command": "sleep 30"}}).to_string()).unwrap();
        let (out, took, ok) = status_line(&config(&d.root, &d.root.join("none.sock"), "tok"), &d.home, Some(&d.account), &status_input("/nowhere"));
        assert!(ok);
        assert_eq!(out, "Opus 4.5 · 23% context · $0.42\n");
        assert!(took < Duration::from_secs(10), "{took:?}");
    }
}
