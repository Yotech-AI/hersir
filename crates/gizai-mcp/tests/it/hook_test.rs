//! GA-408 QA: `hersir-mcp --hook <config>`, the PreToolUse hook of the Chief's Claude Code in a terminal (`gizai_mcp::hook`).
//!
//! - Its parts: which of Hersir's tools act (by name, `mcp__hersir__<tool>`), the hello it sends, the answers of Hersir's it
//!   passes on, and what it prints for Claude Code: `ask` with a reason, or nothing. Never `allow`, never `deny`.
//! - The program itself (Linux and macOS, against a fake Hersir on a Unix socket): it reads Claude Code's hook input on
//!   stdin, sends one hello with the session's key from the MCP config, prints Hersir's answer, and always exits 0. When
//!   Hersir doesn't answer (not running, holding the line, too slow, a refusal, an answer it may not give) it answers
//!   within 2 seconds: `ask` for Hersir's tools that act, nothing for the rest.
use gizai_mcp::hook::{self, Decision, Question};
use serde_json::{Value, json};

/// Every answer the hook can print parses as Claude Code's hook output, and none is `allow` or `deny`.
fn assert_never_allow_or_deny(out: &str) {
    for word in ["\"allow\"", "\"deny\"", "\"block\"", "\"approve\"", "\"continue\":false", "\"decision\""] {
        assert!(!out.contains(word), "{word} in the hook's output: {out}");
    }
    if out.trim().is_empty() {
        return;
    }
    let v: Value = serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("not JSON ({e}): {out}"));
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse", "{out}");
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "ask", "{out}");
    assert!(v["hookSpecificOutput"]["permissionDecisionReason"].as_str().is_some_and(|r| !r.is_empty()), "{out}");
    assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["hookSpecificOutput"], "nothing else: {out}");
}

#[test]
fn hersirs_tools_that_act_go_by_their_names_and_nothing_else_is_hersirs() {
    for t in ["create_task", "move_task", "update_task", "comment", "memory_write", "memory_append", "archive_tasks", "ask_you", "start_chat",
              "update_agent", "attach_file"] {
        assert!(hook::acts(&format!("mcp__hersir__{t}")), "{t} acts");
        assert!(!hook::reads_only(t), "{t}");
    }
    for t in ["list_tasks", "get_task", "read_file", "check_board", "memory_list", "memory_search", "memory_read"] {
        assert!(!hook::acts(&format!("mcp__hersir__{t}")), "{t} only reads");
        assert!(hook::reads_only(t), "{t}");
        assert_eq!(hook::hersir_tool(&format!("mcp__hersir__{t}")), Some(t));
    }
    // not Hersir's: Claude Code's own tools, another server's (also one named like Hersir's), a name that only looks like it.
    // GA-433: nor the old name, mcp__gizai__<tool>: in the terminal a server of your own called gizai is from outside Hersir.
    for name in ["Read", "Glob", "Grep", "Bash", "WebFetch", "WebSearch", "Edit", "mcp__otus__create_task", "mcp__hersirx__create_task",
                 "mcp__HERSIR__create_task", "mcp__Hersir__create_task", "mcp__hersir___create_task", "mcp__hersir__notes__create_task",
                 "mcp__hersir__a__x", "mcp__hersir___x", "mcp__hersir__", "hersir__create_task", "mcp__hersir_create_task",
                 "mcp__gizai__create_task", "mcp__gizai__move_task", "mcp__gizaix__create_task", "mcp__GIZAI__create_task", "create_task", ""] {
        assert!(!hook::acts(name), "{name:?} isn't one of Hersir's tools");
        assert_eq!(hook::hersir_tool(name), None, "{name:?}");
    }
    assert_eq!(hook::PREFIX, "mcp__hersir__");
}

#[test]
fn the_hook_prints_ask_with_its_reason_or_nothing() {
    let reason = "This session used fetching a web page, a tool from outside Hersir: OK this call yourself.";
    let out = hook::output(&Decision::Ask(reason.into()));
    assert_never_allow_or_deny(&out);
    assert!(out.ends_with('\n'), "one line: {out:?}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v, json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": reason}}));
    assert_eq!(hook::output(&Decision::None), "", "no decision: nothing at all, so the CLI's own rules and prompts apply");
}

#[test]
fn without_hersir_it_asks_for_hersirs_tools_that_act_and_decides_nothing_else() {
    for t in ["mcp__hersir__create_task", "mcp__hersir__move_task", "mcp__hersir__memory_write"] {
        assert_eq!(hook::without_hersir(t), Decision::Ask(hook::NO_ANSWER.into()), "{t}");
    }
    for t in ["mcp__hersir__list_tasks", "mcp__hersir__get_task", "Read", "Glob", "Grep", "Bash", "WebFetch", "mcp__otus__create_task",
              "mcp__hersir___create_task", "mcp__hersir__a__x", "mcp__gizai__create_task"] {
        assert_eq!(hook::without_hersir(t), Decision::None, "{t}");
    }
    assert!(hook::NO_ANSWER.ends_with("OK this call yourself."), "{}", hook::NO_ANSWER);
    // well within the 2 seconds it may hold Claude Code up, with room to start and to print
    assert!(hook::ANSWER_WITHIN <= std::time::Duration::from_millis(1600), "{:?}", hook::ANSWER_WITHIN);
}

#[test]
fn it_passes_on_only_no_decision_or_ask_from_hersir() {
    assert_eq!(hook::parse_answer("{\"decision\":null}\n"), Some(Decision::None));
    assert_eq!(hook::parse_answer(&hook::answer_line(&Decision::None)), Some(Decision::None));
    let ask = Decision::Ask("This session used running a command, a tool from outside Hersir: OK this call yourself.".into());
    assert_eq!(hook::parse_answer(&hook::answer_line(&ask)), Some(ask));
    // an ask without a reason gets the one for no answer, so Claude Code's prompt never shows an empty reason
    assert_eq!(hook::parse_answer("{\"decision\":\"ask\"}"), Some(Decision::Ask(hook::NO_ANSWER.into())));
    assert_eq!(hook::parse_answer("{\"decision\":\"ask\",\"reason\":\"  \"}"), Some(Decision::Ask(hook::NO_ANSWER.into())));
    // anything else isn't an answer: allow and deny are never passed on, nor a refusal or rubbish
    for line in ["{\"decision\":\"allow\"}", "{\"decision\":\"deny\",\"reason\":\"no\"}", "{\"decision\":\"block\"}", "{\"decision\":true}",
                 "{\"decision\":\"ASK\"}", "{\"error\":\"This key doesn't work any more.\"}", "{}", "", "not json", "[]",
                 "{\"hookSpecificOutput\":{\"permissionDecision\":\"allow\"}}"] {
        assert_eq!(hook::parse_answer(line), None, "{line}");
    }
}

#[test]
fn the_question_goes_from_claude_codes_hook_input_into_the_hello_and_back() {
    let input = json!({"session_id": "0198-s", "transcript_path": "/x.jsonl", "cwd": "/data/lead", "hook_event_name": "PreToolUse",
                       "tool_name": "mcp__hersir__create_task", "tool_input": {"project": "KADE", "title": "A"}});
    let q = Question::from_hook_input(&input).unwrap();
    assert_eq!(q, Question { tool: "mcp__hersir__create_task".into(), input: json!({"project": "KADE", "title": "A"}), session: "0198-s".into() });
    let hello = hook::hello("tok-1", &q);
    assert!(hello.ends_with('\n') && hello.matches('\n').count() == 1, "one line: {hello:?}");
    let v: Value = serde_json::from_str(&hello).unwrap();
    assert_eq!(v, json!({"token": "tok-1", "hook": {"tool": "mcp__hersir__create_task", "input": {"project": "KADE", "title": "A"}, "session": "0198-s"}}));
    assert_eq!(gizai_mcp::parse_hello(&hello).as_deref(), Some("tok-1"), "Hersir reads its key as any hello's");
    assert_eq!(hook::question_of(&v), Some(q));
    // no tool input, no session: Null and empty
    let bare = Question::from_hook_input(&json!({"tool_name": "Bash"})).unwrap();
    assert_eq!(bare, Question { tool: "Bash".into(), input: Value::Null, session: String::new() });
    // no tool name: no question
    for bad in [json!({}), json!({"tool_name": ""}), json!({"tool_name": 3}), json!("Bash")] {
        assert_eq!(Question::from_hook_input(&bad), None, "{bad}");
    }
    // an MCP hello isn't a question
    assert_eq!(hook::question_of(&json!({"token": "t"})), None);
}

#[test]
fn the_key_comes_from_the_sessions_mcp_config_as_the_shim_gets_it() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, v: Value| {
        let p = dir.path().join(name);
        std::fs::write(&p, v.to_string()).unwrap();
        p
    };
    // GA-433: Hersir writes its server as hersir
    assert_eq!((hook::SERVER, hook::SERVER_BEFORE), ("hersir", "gizai"));
    let hersir = write("h.json", json!({"mcpServers": {"hersir": {"command": "/x/hersir-mcp", "env": {"HERSIR_SOCKET": "/s.sock", "HERSIR_TOKEN": "tok-h"}}}}));
    assert_eq!(hook::key_in(&hersir), Some(("/s.sock".into(), "tok-h".into())));
    // a config written before GA-433 names it gizai: still read
    let before = write("gb.json", json!({"mcpServers": {"gizai": {"command": "/x/hersir-mcp", "env": {"HERSIR_SOCKET": "/s.sock", "HERSIR_TOKEN": "tok-b"}}}}));
    assert_eq!(hook::key_in(&before), Some(("/s.sock".into(), "tok-b".into())));
    // with both, hersir's (the one Hersir writes now) counts
    let two = write("2.json", json!({"mcpServers": {"gizai": {"env": {"HERSIR_SOCKET": "/g.sock", "HERSIR_TOKEN": "tok-g"}},
                                                    "hersir": {"env": {"HERSIR_SOCKET": "/h.sock", "HERSIR_TOKEN": "tok-h"}}}}));
    assert_eq!(hook::key_in(&two), Some(("/h.sock".into(), "tok-h".into())));
    let old = write("g.json", json!({"mcpServers": {"hersir": {"env": {"GIZAI_SOCKET": "/g.sock", "GIZAI_TOKEN": "tok-g"}}}}));
    assert_eq!(hook::key_in(&old), Some(("/g.sock".into(), "tok-g".into())));
    let both = write("b.json", json!({"mcpServers": {"hersir": {"env": {"HERSIR_SOCKET": "", "GIZAI_SOCKET": "/g.sock", "HERSIR_TOKEN": "tok-h", "GIZAI_TOKEN": "tok-g"}}}}));
    assert_eq!(hook::key_in(&both), Some(("/g.sock".into(), "tok-h".into())), "an empty HERSIR_ name gives way to its GIZAI_ one");
    let other = write("o.json", json!({"mcpServers": {"otus": {"env": {"HERSIR_SOCKET": "/s.sock", "HERSIR_TOKEN": "t"}}}}));
    assert_eq!(hook::key_in(&other), None, "only Hersir's own server's");
    let no_token = write("n.json", json!({"mcpServers": {"hersir": {"env": {"HERSIR_SOCKET": "/s.sock"}}}}));
    assert_eq!(hook::key_in(&no_token), None);
    assert_eq!(hook::key_in(&dir.path().join("missing.json")), None);
}

// ---- the program, against a fake Hersir ----

#[cfg(unix)]
mod program {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::assert_never_allow_or_deny;

    const SHIM: &str = env!("CARGO_BIN_EXE_hersir-mcp");
    /// What the card allows the hook to hold Claude Code up for, start to exit.
    const LIMIT: Duration = Duration::from_millis(2000);

    /// How the fake Hersir answers the hook's hello.
    #[derive(Clone)]
    enum Hersir {
        /// One line, then it closes.
        Says(String),
        /// After a wait, one line.
        SaysLate(Duration, String),
        /// Reads the hello and holds the line open without answering.
        Holds,
        /// Closes at once without a word.
        Closes,
    }

    /// A fake Hersir on `sock` for one hook: the hello line it got (sent back on the channel).
    fn fake_hersir(sock: &Path, how: Hersir) -> mpsc::Receiver<String> {
        let listener = UnixListener::bind(sock).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut hello = String::new();
            let _ = reader.read_line(&mut hello);
            let _ = tx.send(hello);
            let mut w = stream;
            match how {
                Hersir::Says(line) => {
                    let _ = w.write_all(line.as_bytes());
                }
                Hersir::SaysLate(wait, line) => {
                    std::thread::sleep(wait);
                    let _ = w.write_all(line.as_bytes());
                }
                Hersir::Holds => std::thread::sleep(Duration::from_secs(10)),
                Hersir::Closes => {}
            }
        });
        rx
    }

    /// The session's MCP config as Hersir writes it, naming `sock` and the key `token`.
    fn config(dir: &Path, sock: &Path, token: &str) -> PathBuf {
        let p = dir.join("run-1.mcp.json");
        std::fs::write(&p, json!({"mcpServers": {"hersir": {"command": SHIM, "env": {"HERSIR_SOCKET": sock, "HERSIR_TOKEN": token}}}}).to_string()).unwrap();
        p
    }

    fn input(tool: &str, tool_input: Value) -> String {
        json!({"session_id": "0198-sess", "transcript_path": "/t.jsonl", "cwd": "/data/lead", "permission_mode": "default",
               "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": tool_input}).to_string()
    }

    struct Ran {
        out: String,
        took: Duration,
        ok: bool,
    }

    /// Runs `hersir-mcp <args>` with `stdin` on its stdin (closed after it unless `keep_open`), as Claude Code runs a hook.
    fn run(args: &[&std::ffi::OsStr], stdin: &str, keep_open: bool) -> Ran {
        let started = Instant::now();
        let mut child = Command::new(SHIM).args(args).env_remove("HERSIR_SOCKET").env_remove("HERSIR_TOKEN")
            .env_remove("GIZAI_SOCKET").env_remove("GIZAI_TOKEN")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut w = child.stdin.take().unwrap();
        w.write_all(stdin.as_bytes()).unwrap();
        let held = keep_open.then_some(w);
        let mut out = String::new();
        child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
        let status = child.wait().unwrap();
        let took = started.elapsed();
        drop(held);
        Ran { out, took, ok: status.success() && status.code() == Some(0) }
    }

    fn hook(config: &Path, stdin: &str) -> Ran {
        run(&["--hook".as_ref(), config.as_os_str()], stdin, false)
    }

    fn ask(reason: &str) -> String {
        format!("{}\n", json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": reason}}))
    }

    #[test]
    fn it_sends_one_hello_with_the_key_and_the_question_and_prints_hersirs_ask() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("h.sock");
        let reason = "This session used fetching a web page, a tool from outside Hersir: OK this call yourself.";
        let hello = fake_hersir(&sock, Hersir::Says(format!("{}\n", json!({"decision": "ask", "reason": reason}))));
        let r = hook(&config(dir.path(), &sock, "tok-sess"), &input("mcp__hersir__create_task", json!({"project": "KADE", "title": "A"})));
        assert!(r.ok, "exit code 0");
        assert_eq!(r.out, ask(reason));
        assert_never_allow_or_deny(&r.out);
        let h: Value = serde_json::from_str(&hello.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
        assert_eq!(h, json!({"token": "tok-sess", "hook": {"tool": "mcp__hersir__create_task", "input": {"project": "KADE", "title": "A"}, "session": "0198-sess"}}));
        assert!(r.took < Duration::from_millis(1000), "a few milliseconds when Hersir answers: {:?}", r.took);
    }

    #[test]
    fn hersirs_no_decision_prints_nothing_for_any_tool() {
        for tool in ["WebFetch", "Bash", "Read", "mcp__hersir__create_task", "mcp__hersir__list_tasks", "mcp__otus__search"] {
            let dir = tempfile::tempdir().unwrap();
            let sock = dir.path().join("h.sock");
            let hello = fake_hersir(&sock, Hersir::Says("{\"decision\":null}\n".into()));
            let r = hook(&config(dir.path(), &sock, "tok"), &input(tool, json!({"x": 1})));
            assert!(r.ok, "{tool}");
            assert_eq!(r.out, "", "{tool}: no decision, so the CLI's own rules and prompts apply");
            assert!(hello.recv_timeout(Duration::from_secs(5)).unwrap().contains(tool), "Hersir hears about {tool}");
        }
    }

    /// A Hersir that answers allow or deny (it never does), refuses the key, or says nothing: the hook passes none of it on.
    #[test]
    fn an_answer_hersir_may_not_give_is_never_passed_on() {
        let answers = ["{\"decision\":\"allow\"}\n", "{\"decision\":\"deny\",\"reason\":\"no\"}\n",
                       "{\"error\":\"This key doesn't work any more.\"}\n", "{\"hookSpecificOutput\":{\"permissionDecision\":\"allow\"}}\n", "rubbish\n"];
        for answer in answers {
            for (tool, want) in [("mcp__hersir__create_task", ask(gizai_mcp::hook::NO_ANSWER)), ("WebFetch", String::new()), ("mcp__hersir__list_tasks", String::new())] {
                let dir = tempfile::tempdir().unwrap();
                let sock = dir.path().join("h.sock");
                let _hello = fake_hersir(&sock, Hersir::Says(answer.into()));
                let r = hook(&config(dir.path(), &sock, "tok"), &input(tool, json!({})));
                assert!(r.ok);
                assert_never_allow_or_deny(&r.out);
                assert_eq!(r.out, want, "{tool} after {answer}");
            }
        }
    }

    #[test]
    fn with_hersir_holding_the_line_it_answers_within_2_seconds_ask_for_hersirs_acting_tools_nothing_for_the_rest() {
        for (tool, want) in [("mcp__hersir__create_task", ask(gizai_mcp::hook::NO_ANSWER)), ("mcp__hersir__move_task", ask(gizai_mcp::hook::NO_ANSWER)),
                             ("WebFetch", String::new()), ("Bash", String::new()), ("Read", String::new()), ("mcp__hersir__list_tasks", String::new()),
                             ("mcp__otus__create_task", String::new())] {
            let dir = tempfile::tempdir().unwrap();
            let sock = dir.path().join("h.sock");
            let hello = fake_hersir(&sock, Hersir::Holds);
            let r = hook(&config(dir.path(), &sock, "tok"), &input(tool, json!({"a": 1})));
            assert!(r.ok, "{tool}");
            assert!(r.took < LIMIT, "{tool}: {:?}", r.took);
            assert_never_allow_or_deny(&r.out);
            assert_eq!(r.out, want, "{tool}");
            // the question was sent before the wait, so a Hersir that answers late still hears it
            assert!(hello.recv_timeout(Duration::from_secs(5)).unwrap().contains(tool));
        }
    }

    #[test]
    fn an_answer_after_the_wait_counts_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("h.sock");
        let _hello = fake_hersir(&sock, Hersir::SaysLate(Duration::from_millis(1800), "{\"decision\":null}\n".into()));
        let r = hook(&config(dir.path(), &sock, "tok"), &input("mcp__hersir__create_task", json!({})));
        assert!(r.took < LIMIT, "{:?}", r.took);
        assert_eq!(r.out, ask(gizai_mcp::hook::NO_ANSWER));
    }

    #[test]
    fn with_hersir_not_running_or_closing_at_once_it_answers_at_once() {
        let dir = tempfile::tempdir().unwrap();
        // no one at the socket
        let missing = config(dir.path(), &dir.path().join("none.sock"), "tok");
        for (tool, want) in [("mcp__hersir__create_task", ask(gizai_mcp::hook::NO_ANSWER)), ("WebFetch", String::new())] {
            let r = hook(&missing, &input(tool, json!({})));
            assert!(r.ok && r.took < LIMIT, "{tool}: {:?}", r.took);
            assert_eq!(r.out, want, "{tool}");
        }
        // a Hersir that closes without a word
        let sock = dir.path().join("c.sock");
        let _hello = fake_hersir(&sock, Hersir::Closes);
        let r = hook(&config(dir.path(), &sock, "tok"), &input("mcp__hersir__move_task", json!({})));
        assert!(r.ok && r.took < LIMIT, "{:?}", r.took);
        assert_eq!(r.out, ask(gizai_mcp::hook::NO_ANSWER));
    }

    #[test]
    fn without_a_config_or_a_readable_key_it_asks_for_hersirs_acting_tools_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "{not json").unwrap();
        let missing = dir.path().join("missing.json");
        let cases: [Vec<&std::ffi::OsStr>; 4] = [vec!["--hook".as_ref()], vec!["--hook".as_ref(), "".as_ref()],
                                                 vec!["--hook".as_ref(), missing.as_os_str()], vec!["--hook".as_ref(), bad.as_os_str()]];
        for args in &cases {
            let r = run(args, &input("mcp__hersir__create_task", json!({})), false);
            assert!(r.ok && r.took < LIMIT, "{args:?}: {:?}", r.took);
            assert_eq!(r.out, ask(gizai_mcp::hook::NO_ANSWER), "{args:?}");
            let r = run(args, &input("Bash", json!({"command": "ls"})), false);
            assert!(r.ok);
            assert_eq!(r.out, "", "{args:?}");
        }
    }

    #[test]
    fn input_it_cant_read_gives_no_decision_exit_code_0_and_no_hang() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = config(dir.path(), &dir.path().join("none.sock"), "tok");
        for stdin in ["", "not json", "{}", "{\"tool_name\": \"\"}", "[1,2]"] {
            let r = hook(&cfg, stdin);
            assert!(r.ok, "{stdin:?}");
            assert_eq!(r.out, "", "{stdin:?}");
            assert!(r.took < LIMIT, "{stdin:?}: {:?}", r.took);
        }
        // Claude Code's input, but stdin left open: it still ends within 2 seconds, and never with allow or deny
        let r = run(&["--hook".as_ref(), cfg.as_os_str()], &input("mcp__hersir__create_task", json!({})), true);
        assert!(r.ok);
        assert!(r.took < LIMIT, "{:?}", r.took);
        assert_never_allow_or_deny(&r.out);
    }

    /// GA-433: a session's MCP config written before the rename names Hersir's server gizai: the hook still reads its key
    /// and asks Hersir. And with Hersir away, mcp__gizai__<tool> (now another server's name) and a look-alike of the new
    /// name get nothing, while mcp__hersir__create_task gets the ask.
    #[test]
    fn ga433_a_config_from_before_still_reaches_hersir_and_only_mcp_hersir_tools_are_hersirs() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("h.sock");
        let reason = "This session used running a command, a tool from outside Hersir: OK this call yourself.";
        let hello = fake_hersir(&sock, Hersir::Says(format!("{}\n", json!({"decision": "ask", "reason": reason}))));
        let before = dir.path().join("before.mcp.json");
        std::fs::write(&before, json!({"mcpServers": {"gizai": {"command": SHIM, "env": {"HERSIR_SOCKET": &sock, "HERSIR_TOKEN": "tok-before"}}}}).to_string()).unwrap();
        let r = hook(&before, &input("mcp__hersir__create_task", json!({"project": "KADE"})));
        assert!(r.ok);
        assert_eq!(r.out, ask(reason));
        let h: Value = serde_json::from_str(&hello.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
        assert_eq!(h["token"], "tok-before");
        assert_eq!(h["hook"]["tool"], "mcp__hersir__create_task");

        let away = config(dir.path(), &dir.path().join("none.sock"), "tok");
        for (tool, want) in [("mcp__hersir__create_task", ask(gizai_mcp::hook::NO_ANSWER)), ("mcp__hersir__update_task", ask(gizai_mcp::hook::NO_ANSWER)),
                             ("mcp__gizai__create_task", String::new()), ("mcp__hersir___x", String::new()), ("mcp__hersir__a__x", String::new()),
                             ("mcp__hersir__list_tasks", String::new())] {
            let r = hook(&away, &input(tool, json!({})));
            assert!(r.ok && r.took < LIMIT, "{tool}: {:?}", r.took);
            assert_eq!(r.out, want, "{tool}");
        }
    }
}

/// GA-435: Claude Code's own tools that list or read MCP resources count as Hersir's reads only for Hersir's own server, by
/// its exact name; another server's, every server's (no `server`), the old name `gizai` and look-alikes are from outside.
#[test]
fn reading_hersirs_resources_is_hersirs_only_for_its_own_server() {
    assert_eq!(hook::RESOURCE_TOOLS, ["ListMcpResourcesTool", "ReadMcpResourceTool", "ReadMcpResourceDirTool"]);
    for tool in hook::RESOURCE_TOOLS {
        assert!(hook::reads_hersir_resources(tool, &json!({"server": "hersir", "uri": "task://GA-12"})), "{tool}");
        assert!(hook::reads_hersir_resources(tool, &json!({"server": "hersir"})), "{tool}");
        for input in [json!({}), json!({"server": "otus"}), json!({"server": "gizai"}), json!({"server": "Hersir"}),
                      json!({"server": "hersir "}), json!({"server": "hersirx"}), json!({"server": null}), json!({"server": ["hersir"]})] {
            assert!(!hook::reads_hersir_resources(tool, &input), "{tool} {input}");
        }
    }
    for tool in ["mcp__hersir__get_task", "Read", "WebFetch", "ListMcpResources", "readmcpresourcetool", "mcp__hersir__ReadMcpResourceTool"] {
        assert!(!hook::reads_hersir_resources(tool, &json!({"server": "hersir"})), "{tool}");
    }
}
