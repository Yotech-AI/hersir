//! HT-16: a run that asks before a tool runs (`ClaudeArgs::permission_prompt`, Claude Code's `--permission-prompt-tool
//! stdio`): its command line and stdin, the questions the stream parsers give (`PermissionAsk`), the answer lines
//! (`process::answer_line`) and, with the fake Claude Code that asks (fake-claude-ask.cjs, Linux and macOS), whole runs
//! answered with Allow, Always allow and Deny.
use gizai_agents::{chat_stream::{self, ChatEvent}, claude::{user_message, ClaudeArgs}, process::{answer_line, Answer, Answers},
                   stream::{self, RunEvent}};
use serde_json::{json, Value};

/// Every option that adds to the command line on, so a change anywhere in it shows.
fn full() -> ClaudeArgs {
    ClaudeArgs {
        bin: "/x/claude".into(), prompt: "Fix the \"login\"\npage".into(), session_id: "S".into(), permission_mode: "acceptEdits".into(),
        allowed_tools: vec!["Bash(npm test:*)".into()], append_system_prompt: Some("Be brief.".into()), model: Some("sonnet".into()),
        max_budget_usd: Some(2.5), resume: true, mcp_config: Some("/tmp/mcp.json".into()), partial_messages: true, restricted: false,
        tools: Some(vec!["Read".into(), "Write".into()]), permission_prompts_none: true, add_dirs: vec!["/a".into(), "/b".into()],
        disallowed_tools: vec!["Edit(//x/**)".into()], no_session_persistence: true, disable_hooks: true, disable_skills: true,
        disable_auto_memory: true, effort: Some("high".into()), env: vec![("CLAUDE_CONFIG_DIR".into(), "/c".into())],
        permission_prompt: false, typed: None, own_setup: false,
        // HT-17: off, so the command line is as before
        cli_setup: false,
        // HT-63: off, so the command line is as before
        replay_user_messages: false,
    }
}

fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }

/// `full()`'s command line as main built it before HT-16 (`ClaudeArgs::argv` at d354b112), written out by hand.
fn before_ht16() -> Vec<String> {
    s(&["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--resume", "S",
        "--permission-mode", "acceptEdits", "--setting-sources", "user", "--strict-mcp-config", "--mcp-config", "/tmp/mcp.json",
        "--tools", "Read,Write", "--permission-prompts", "none", "--no-session-persistence",
        "--settings", r#"{"disableAllHooks":true}"#, "--disable-slash-commands", "--model", "sonnet", "--effort", "high",
        "--max-budget-usd", "2.50", "--append-system-prompt", "Be brief.", "--add-dir", "/a", "/b",
        "--allowedTools=Bash(npm test:*)", "--disallowedTools=Edit(//x/**)"])
}

#[test]
fn off_the_command_line_and_stdin_are_as_before() {
    let a = full();
    assert_eq!(a.argv(), before_ht16());
    let restricted = ClaudeArgs { restricted: true, resume: false, ..full() }.argv();
    assert!(restricted.windows(2).any(|w| w == ["--session-id", "S"]) && restricted.contains(&"--restricted".to_string()));
    assert!(!restricted.iter().any(|x| x == "--input-format" || x == "--permission-prompt-tool"), "{restricted:?}");
    let e = a.exec();
    assert_eq!(e.stdin, "Fix the \"login\"\npage", "the prompt goes in as it is, not as JSON");
    assert!(!e.answers, "stdin closes once the prompt is written");
    assert_eq!(e.args, before_ht16());
    // the default is off
    let d = ClaudeArgs::default();
    assert!(!d.permission_prompt && !d.exec().answers && !d.argv().iter().any(|x| x == "--permission-prompt-tool"));
}

#[test]
fn on_the_two_flags_follow_verbose_and_nothing_else_changes() {
    let on = ClaudeArgs { permission_prompt: true, ..full() };
    let mut want = before_ht16();
    want.splice(4..4, s(&["--input-format", "stream-json", "--permission-prompt-tool", "stdio"]));
    assert_eq!(on.argv(), want);
    let e = on.exec();
    assert!(e.answers, "stdin stays open for the answers");
    assert_eq!(e.args, want);
    assert_eq!(e.stdin, user_message("Fix the \"login\"\npage"));
    // the rest of the program is the same as off
    let off = full().exec();
    assert_eq!((e.bin, e.env, e.kind, e.mcp_config), (off.bin, off.env, off.kind, off.mcp_config));
    assert!(e.slice.is_none() && off.slice.is_none());
}

#[test]
fn the_prompt_goes_in_as_one_stream_json_user_message() {
    let prompt = "Line one\nline \"two\"\t\\ and ünïcode 🚀\r\n{\"type\":\"x\"}";
    let line = user_message(prompt);
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1, "one line, whatever the prompt holds: {line:?}");
    let v: Value = serde_json::from_str(line.trim_end()).unwrap();
    assert_eq!(v, json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": prompt}]}}));
    // key order as the card names it
    assert_eq!(user_message("hi"), "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n");
    assert_eq!(serde_json::from_str::<Value>(user_message("").trim_end()).unwrap()["message"]["content"][0]["text"], "");
}

/// A question as Claude Code asks it (Agent SDK control protocol).
fn ask_line(suggestions: Option<Value>) -> String {
    let mut request = json!({"subtype": "can_use_tool", "tool_name": "Write", "input": {"file_path": "/w/a.txt", "content": "x"},
                             "tool_use_id": "toolu_1"});
    if let Some(s) = suggestions {
        request["permission_suggestions"] = s;
    }
    json!({"type": "control_request", "request_id": "req-1", "request": request}).to_string()
}

fn write_suggestions() -> Value {
    json!([{"type": "addRules", "rules": [{"toolName": "Write", "ruleContent": "//w/**"}], "behavior": "allow", "destination": "session"},
           {"type": "setMode", "mode": "acceptEdits", "destination": "session"}])
}

#[test]
fn both_parsers_give_the_question_with_its_suggestions_as_they_came() {
    let line = ask_line(Some(write_suggestions()));
    let sugg: Vec<Value> = write_suggestions().as_array().unwrap().clone();
    assert_eq!(stream::parse_line(&line), vec![RunEvent::PermissionAsk { request_id: "req-1".into(), tool: "Write".into(),
        input: json!({"file_path": "/w/a.txt", "content": "x"}), suggestions: sugg.clone() }]);
    assert_eq!(chat_stream::parse_line(&line), vec![ChatEvent::PermissionAsk { request_id: "req-1".into(), tool: "Write".into(),
        input: json!({"file_path": "/w/a.txt", "content": "x"}), suggestions: sugg }]);
}

#[test]
fn a_task_runs_parser_lets_the_question_through() {
    // Task runs read Claude Code with `cli::Parser`, not `ClaudeLines` (HT-19 builds on this).
    let mut p = gizai_agents::cli::Parser::new(gizai_agents::cli::Kind::ClaudeCode);
    let evs = p.line(&ask_line(Some(write_suggestions())));
    assert!(matches!(&evs[..], [RunEvent::PermissionAsk { request_id, tool, suggestions, .. }]
        if request_id == "req-1" && tool == "Write" && Value::Array(suggestions.clone()) == write_suggestions()), "{evs:?}");
}

#[test]
fn a_question_without_suggestions_has_none() {
    let line = ask_line(None);
    assert!(matches!(&stream::parse_line(&line)[..], [RunEvent::PermissionAsk { suggestions, .. }] if suggestions.is_empty()));
    assert!(matches!(&chat_stream::parse_line(&line)[..], [ChatEvent::PermissionAsk { suggestions, .. }] if suggestions.is_empty()));
}

#[test]
fn other_control_requests_stay_other() {
    for line in [
        json!({"type": "control_request", "request_id": "r", "request": {"subtype": "hook_callback", "callback_id": "c"}}).to_string(),
        json!({"type": "control_request", "request_id": "r", "request": {"subtype": "mcp_message", "server_name": "s"}}).to_string(),
        // no request id: nothing could answer it
        json!({"type": "control_request", "request": {"subtype": "can_use_tool", "tool_name": "Write", "input": {}}}).to_string(),
        json!({"type": "control_request", "request_id": "r"}).to_string(),
    ] {
        assert_eq!(stream::parse_line(&line), vec![RunEvent::Other { raw_type: "control_request".into() }], "{line}");
        assert_eq!(chat_stream::parse_line(&line), vec![ChatEvent::Other { raw_type: "control_request".into() }], "{line}");
    }
}

fn parsed(line: &str) -> Value {
    assert!(line.ends_with('\n') && line.matches('\n').count() == 1, "one line: {line:?}");
    serde_json::from_str(line.trim_end()).unwrap()
}

#[test]
fn allow_sends_the_input_back_unchanged() {
    let input = json!({"file_path": "/w/a.txt", "content": "x"});
    assert_eq!(parsed(&answer_line("req-1", &input, Answer::Allow { updated_permissions: vec![] })),
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": "req-1",
               "response": {"behavior": "allow", "updatedInput": {"file_path": "/w/a.txt", "content": "x"}}}}));
}

#[test]
fn always_allow_sends_the_clis_own_suggestion_back_unchanged() {
    let input = json!({"file_path": "/w/a.txt", "content": "x"});
    let sugg = write_suggestions().as_array().unwrap().clone();
    let v = parsed(&answer_line("req-1", &input, Answer::Allow { updated_permissions: sugg }));
    assert_eq!(v["response"]["response"]["updatedPermissions"], write_suggestions());
    assert_eq!(v["response"]["response"]["updatedInput"], input);
    assert_eq!(v["response"]["response"]["behavior"], "allow");
}

#[test]
fn deny_sends_the_message() {
    let v = parsed(&answer_line("req-9", &json!({"command": "rm -rf /"}), Answer::Deny { message: "Not \"this\" one\nplease".into() }));
    assert_eq!(v, json!({"type": "control_response", "response": {"subtype": "success", "request_id": "req-9",
                         "response": {"behavior": "deny", "message": "Not \"this\" one\nplease"}}}));
}

#[test]
fn a_run_that_doesnt_ask_takes_no_answer() {
    let a = Answers::default();
    let e = a.answer("req-1", Answer::Allow { updated_permissions: vec![] }).unwrap_err();
    assert!(e.to_string().contains("doesn't ask"), "{e}");
    assert!(a.waiting().is_empty());
}

/// Whole runs with the fake Claude Code that asks (a node script behind fake-claude.sh).
#[cfg(unix)]
mod with_the_fake {
    use super::*;
    use gizai_agents::process::{spawn, Caps, RunHandle, StreamEvent, AFTER_RESULT};
    use std::path::Path;
    use std::time::Duration;

    const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-claude.sh");

    fn args(prompt: &str, permission_prompt: bool) -> ClaudeArgs {
        ClaudeArgs { bin: FAKE.into(), prompt: prompt.into(), session_id: "S".into(), permission_mode: "default".into(),
                     permission_prompt, ..Default::default() }
    }

    fn caps() -> Caps { Caps { max_time: Duration::from_secs(60), max_tool_calls: 80, after_result: AFTER_RESULT } }

    async fn next<E: StreamEvent + std::fmt::Debug>(h: &mut RunHandle<E>, what: &str, pick: impl Fn(&E) -> bool) -> (E, Vec<E>) {
        let mut seen = vec![];
        loop {
            let e = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await
                .unwrap_or_else(|_| panic!("no {what} within 20 s; saw {seen:?}"))
                .unwrap_or_else(|| panic!("the run ended before {what}; saw {seen:?}"));
            if pick(&e) {
                return (e, seen);
            }
            seen.push(e);
        }
    }

    async fn rest<E>(h: &mut RunHandle<E>) -> Vec<E> {
        let mut evs = vec![];
        while let Some(e) = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await.expect("the run ends") {
            evs.push(e);
        }
        evs
    }

    fn stderr(dir: &Path) -> String { std::fs::read_to_string(dir.join("r.stderr.log")).unwrap_or_default() }

    fn ask(e: &RunEvent) -> (String, String, Value, Vec<Value>) {
        match e {
            RunEvent::PermissionAsk { request_id, tool, input, suggestions } => (request_id.clone(), tool.clone(), input.clone(), suggestions.clone()),
            _ => unreachable!(),
        }
    }

    fn is_ask(e: &RunEvent) -> bool { matches!(e, RunEvent::PermissionAsk { .. }) }

    fn result_text(evs: &[RunEvent]) -> String {
        evs.iter().find_map(|e| match e { RunEvent::Result { text, .. } => Some(text.clone()), _ => None }).expect("a result line")
    }

    fn exit(evs: &[RunEvent]) -> &str {
        match evs.last() { Some(RunEvent::Other { raw_type }) => raw_type, other => panic!("no exit line last: {other:?}") }
    }

    #[tokio::test]
    async fn allow_lets_the_run_go_on() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<RunEvent>(&args("write it", true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q, before) = next(&mut h, "the question", is_ask).await;
        assert!(matches!(before.first(), Some(RunEvent::Init { .. })), "{before:?}");
        let (id, tool, input, suggestions) = ask(&q);
        assert_eq!((id.as_str(), tool.as_str()), ("fake-ask-1", "Write"));
        // the CLI's own folder, as it sees it: on macOS the temp folder /var/… is a link to /private/var/…
        assert_eq!(input["file_path"].as_str().map(Path::new), Some(tmp.path().canonicalize().unwrap().join("fake-ask.txt").as_path()));
        assert!(!suggestions.is_empty());
        assert_eq!(h.answers.waiting(), vec!["fake-ask-1".to_string()]);
        assert!(!tmp.path().join("fake-ask.txt").exists(), "the tool waits for the answer");

        h.answer("fake-ask-1", Answer::Allow { updated_permissions: vec![] }).unwrap();
        assert!(h.answers.waiting().is_empty());
        let evs = rest(&mut h).await;
        assert!(evs.iter().any(|e| matches!(e, RunEvent::ToolResult { is_error: false, .. })), "{evs:?}");
        assert_eq!(result_text(&evs), "Write: allowed");
        assert_eq!(std::fs::read_to_string(tmp.path().join("fake-ask.txt")).unwrap(), "Written after the answer.\n");
        // stdin closed after the result line, so the CLI ended by itself
        assert_eq!(exit(&evs), "exit:0", "{evs:?}");
        let err = stderr(tmp.path());
        assert!(err.contains("--input-format stream-json --permission-prompt-tool stdio"), "{err}");
        assert!(err.contains("prompt: \"write it\""), "the prompt came as a user message: {err}");
        assert!(err.contains("stdin closed") && !err.contains("after the result:"), "{err}");
        // the question and its answer are in the run log as the CLI wrote the question
        let log = std::fs::read_to_string(tmp.path().join("r.jsonl")).unwrap();
        assert!(log.lines().any(|l| l.contains("\"control_request\"") && l.contains("fake-ask-1")), "{log}");
    }

    #[tokio::test]
    async fn deny_makes_the_tool_fail_with_the_message() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<RunEvent>(&args("write it", true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q, _) = next(&mut h, "the question", is_ask).await;
        let (id, ..) = ask(&q);
        h.answer(&id, Answer::Deny { message: "Not in this folder".into() }).unwrap();
        let evs = rest(&mut h).await;
        assert!(evs.iter().any(|e| matches!(e, RunEvent::ToolResult { is_error: true, preview } if preview.contains("Not in this folder"))), "{evs:?}");
        assert_eq!(result_text(&evs), "Write: denied (Not in this folder)");
        assert!(!tmp.path().join("fake-ask.txt").exists(), "a denied Write writes nothing");
        assert_eq!(exit(&evs), "exit:0", "{evs:?}");
        let err = stderr(tmp.path());
        let answer = err.lines().find_map(|l| l.strip_prefix("answer: ")).expect("the fake got an answer");
        assert_eq!(serde_json::from_str::<Value>(answer).unwrap()["response"]["response"],
                   json!({"behavior": "deny", "message": "Not in this folder"}));
    }

    #[tokio::test]
    async fn always_allow_sends_the_suggestion_back_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<RunEvent>(&args("write it", true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q, _) = next(&mut h, "the question", is_ask).await;
        let (id, _, input, suggestions) = ask(&q);
        h.answer(&id, Answer::Allow { updated_permissions: suggestions.clone() }).unwrap();
        let evs = rest(&mut h).await;
        // the fake compares them with what it asked with, as JSON
        assert_eq!(result_text(&evs), "Write: allowed always");
        assert_eq!(exit(&evs), "exit:0");
        let err = stderr(tmp.path());
        let answer: Value = serde_json::from_str(err.lines().find_map(|l| l.strip_prefix("answer: ")).unwrap()).unwrap();
        assert_eq!(answer["response"]["response"]["updatedPermissions"], Value::Array(suggestions));
        assert_eq!(answer["response"]["response"]["updatedInput"], input);
        assert!(tmp.path().join("fake-ask.txt").exists());
    }

    #[tokio::test]
    async fn several_questions_each_take_their_own_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let prompt = "Do two things\nFAKE_ASK Write\nFAKE_ASK Bash";
        let mut h = spawn::<RunEvent>(&args(prompt, true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q1, _) = next(&mut h, "the first question", is_ask).await;
        let (id1, tool1, ..) = ask(&q1);
        assert_eq!((id1.as_str(), tool1.as_str()), ("fake-ask-1", "Write"));
        // an id no question has, and the next question's id before it was asked
        assert!(h.answer("fake-ask-2", Answer::Deny { message: "x".into() }).is_err());
        assert!(h.answer("nope", Answer::Deny { message: "x".into() }).unwrap_err().to_string().contains("no question nope"));
        h.answer(&id1, Answer::Allow { updated_permissions: vec![] }).unwrap();
        // one answer per question
        assert!(h.answer(&id1, Answer::Deny { message: "again".into() }).is_err());
        let (q2, _) = next(&mut h, "the second question", is_ask).await;
        let (id2, tool2, input2, _) = ask(&q2);
        assert_eq!((id2.as_str(), tool2.as_str()), ("fake-ask-2", "Bash"));
        assert_eq!(input2["command"], "npm test");
        h.answer(&id2, Answer::Deny { message: "No tests now".into() }).unwrap();
        let evs = rest(&mut h).await;
        assert_eq!(result_text(&evs), "Write: allowed\nBash: denied (No tests now)");
        assert_eq!(exit(&evs), "exit:0");
        // the result line lists the denied call, as Claude Code does
        let refused: Vec<&str> = evs.iter().filter_map(|e| match e { RunEvent::Refused { tool, .. } => Some(tool.as_str()), _ => None }).collect();
        assert_eq!(refused, vec!["Bash"], "{evs:?}");
        assert_eq!(stderr(tmp.path()).lines().filter(|l| l.starts_with("answer: ")).count(), 2);
    }

    #[tokio::test]
    async fn after_the_run_no_answer_goes_in() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<RunEvent>(&args("write it", true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q, _) = next(&mut h, "the question", is_ask).await;
        let (id, ..) = ask(&q);
        let kept = h.answers.clone();
        h.answer(&id, Answer::Allow { updated_permissions: vec![] }).unwrap();
        let evs = rest(&mut h).await;
        assert_eq!(exit(&evs), "exit:0");
        assert!(kept.answer(&id, Answer::Allow { updated_permissions: vec![] }).is_err());
        assert!(kept.waiting().is_empty());
    }

    #[tokio::test]
    async fn a_stopped_run_waiting_for_its_answer_ends_and_takes_no_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<RunEvent>(&args("write it", true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q, _) = next(&mut h, "the question", is_ask).await;
        let (id, ..) = ask(&q);
        h.stop.stop();
        let evs = rest(&mut h).await;
        assert!(exit(&evs).starts_with("exit:"), "{evs:?}");
        assert!(h.answer(&id, Answer::Allow { updated_permissions: vec![] }).is_err());
        assert!(h.answers.waiting().is_empty());
        assert!(!tmp.path().join("fake-ask.txt").exists());
    }

    #[tokio::test]
    async fn a_chat_turn_asks_the_same_way() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<ChatEvent>(&args("write it", true), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let (q, _) = next(&mut h, "the question", |e| matches!(e, ChatEvent::PermissionAsk { .. })).await;
        let ChatEvent::PermissionAsk { request_id, tool, suggestions, .. } = q else { unreachable!() };
        assert_eq!((request_id.as_str(), tool.as_str()), ("fake-ask-1", "Write"));
        h.answer(&request_id, Answer::Allow { updated_permissions: suggestions }).unwrap();
        let evs = rest(&mut h).await;
        assert!(evs.iter().any(|e| matches!(e, ChatEvent::Result { text, .. } if text == "Write: allowed always")), "{evs:?}");
        assert!(matches!(evs.last(), Some(ChatEvent::Other { raw_type }) if raw_type == "exit:0"), "{evs:?}");
    }

    #[tokio::test]
    async fn off_the_fake_runs_as_before_and_takes_no_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = spawn::<RunEvent>(&args("p", false), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
        let evs = rest(&mut h).await;
        assert!(!evs.iter().any(is_ask));
        assert_eq!(exit(&evs), "exit:0");
        assert!(stderr(tmp.path()).contains("fake claude done"), "the plain fake ran");
        assert!(h.answer("fake-ask-1", Answer::Allow { updated_permissions: vec![] }).unwrap_err().to_string().contains("doesn't ask"));
    }
}
