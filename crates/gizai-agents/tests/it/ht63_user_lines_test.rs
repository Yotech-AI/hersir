//! HT-63 QA: a message written into a chat answer while it runs. The command line (`ClaudeArgs::replay_user_messages`:
//! `--replay-user-messages` after `--include-partial-messages`, only with `permission_prompt`), the user line
//! (`claude::user_line`), the echo the chat stream reads (`ChatEvent::Replayed`), and, with a fake Claude Code that takes in
//! user lines (fake-claude-said.py, Linux and macOS), `process::Answers::say` and `taken`: a line it echoes is taken in, one
//! echoed after the result line too (stdin stays open for it), and stdin closes `ECHO_WAIT` after the result when the line
//! still waits; no line goes in once the answer is done, or into a run that doesn't ask.
use gizai_agents::chat_stream::{self, ChatEvent};
use gizai_agents::claude::{user_line, ClaudeArgs};
use gizai_agents::process::Answers;
use serde_json::{json, Value};

fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }

fn chat_turn() -> ClaudeArgs {
    ClaudeArgs { bin: "/x/claude".into(), prompt: "hi".into(), session_id: "S".into(), permission_mode: "default".into(),
                 partial_messages: true, permission_prompt: true, replay_user_messages: true, ..Default::default() }
}

#[test]
fn the_flag_follows_include_partial_messages_only_in_a_run_that_reads_stream_json() {
    let argv = chat_turn().argv();
    assert_eq!(argv[..10], s(&["-p", "--output-format", "stream-json", "--verbose", "--input-format", "stream-json",
                               "--permission-prompt-tool", "stdio", "--include-partial-messages", "--replay-user-messages"]));
    assert_eq!(argv[10..12], s(&["--session-id", "S"]));
    assert_eq!(argv.iter().filter(|a| *a == "--replay-user-messages").count(), 1);
    // without partial messages it still comes right after the stream-json flags
    let plain = ClaudeArgs { partial_messages: false, ..chat_turn() }.argv();
    assert_eq!(plain[8], "--replay-user-messages", "{plain:?}");
    // a run that doesn't read stream-json on stdin (a board check, a look at a question) doesn't get it: it only works there
    let off = ClaudeArgs { permission_prompt: false, ..chat_turn() }.argv();
    assert!(!off.contains(&"--replay-user-messages".to_string()), "{off:?}");
    // off, the command line is as it was
    let without = ClaudeArgs { replay_user_messages: false, ..chat_turn() }.argv();
    let mut with = chat_turn().argv();
    with.retain(|a| a != "--replay-user-messages");
    assert_eq!(without, with);
    assert!(!ClaudeArgs::default().replay_user_messages, "off by default");
}

#[test]
fn a_user_line_is_one_stream_json_user_message_with_the_messages_uuid() {
    let text = "Line one\nline \"two\"\t\\ ünïcode 🚀\r\n{\"type\":\"x\"}";
    let line = user_line("0190-abc", text);
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1, "one line, whatever the message holds: {line:?}");
    let v: Value = serde_json::from_str(line.trim_end()).unwrap();
    assert_eq!(v, json!({"type": "user", "uuid": "0190-abc", "message": {"role": "user", "content": [{"type": "text", "text": text}]}}));
}

#[test]
fn the_chat_stream_reads_the_echo_of_a_user_line_with_its_uuid_and_text() {
    let echo = |extra: Value| {
        let mut v = json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": "also PINEAPPLE"}]},
                           "session_id": "S", "parent_tool_use_id": null, "isReplay": true});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        chat_stream::parse_line(&v.to_string())
    };
    assert_eq!(echo(json!({"uuid": "u-1"})), [ChatEvent::Replayed { uuid: Some("u-1".into()), text: "also PINEAPPLE".into() }]);
    // the prompt's own echo, without a uuid, or with an empty one
    assert_eq!(echo(json!({})), [ChatEvent::Replayed { uuid: None, text: "also PINEAPPLE".into() }]);
    assert_eq!(echo(json!({"uuid": ""})), [ChatEvent::Replayed { uuid: None, text: "also PINEAPPLE".into() }]);
    // content as a plain string, and several text blocks
    let plain = json!({"type": "user", "isReplay": true, "uuid": "u-2", "message": {"role": "user", "content": "just text"}});
    assert_eq!(chat_stream::parse_line(&plain.to_string()), [ChatEvent::Replayed { uuid: Some("u-2".into()), text: "just text".into() }]);
    let two = json!({"type": "user", "isReplay": true, "uuid": "u-3", "message": {"role": "user",
                     "content": [{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]}});
    assert_eq!(chat_stream::parse_line(&two.to_string()), [ChatEvent::Replayed { uuid: Some("u-3".into()), text: "a\nb".into() }]);
}

#[test]
fn a_tools_result_and_a_user_line_that_isnt_an_echo_read_as_before() {
    let result = json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1",
                        "content": "ok", "is_error": false}]}, "session_id": "S"});
    let evs = chat_stream::parse_line(&result.to_string());
    assert!(matches!(evs.as_slice(), [ChatEvent::ToolResult { .. }]), "{evs:?}");
    // isReplay false: not an echo
    let not = json!({"type": "user", "isReplay": false, "uuid": "u", "message": {"role": "user", "content": [{"type": "text", "text": "x"}]}});
    assert!(!chat_stream::parse_line(&not.to_string()).iter().any(|e| matches!(e, ChatEvent::Replayed { .. })));
}

#[test]
fn a_run_that_doesnt_ask_takes_no_message() {
    let e = Answers::default().say("u", "hi").unwrap_err().to_string();
    assert!(e.contains("takes no messages"), "{e}");
    assert!(Answers::default().taken().is_empty());
}

#[cfg(unix)]
mod with_the_fake {
    use super::*;
    use gizai_agents::process::{spawn, Caps, RunHandle, AFTER_RESULT, ECHO_WAIT};
    use std::path::Path;
    use std::time::{Duration, Instant};

    const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-claude-said.py");

    fn args(mode: &str, replay: bool) -> ClaudeArgs {
        ClaudeArgs { bin: FAKE.into(), prompt: mode.into(), session_id: "S".into(), permission_mode: "default".into(),
                     partial_messages: true, permission_prompt: true, replay_user_messages: replay, ..Default::default() }
    }

    fn caps() -> Caps { Caps { max_time: Duration::from_secs(60), max_tool_calls: 80, after_result: AFTER_RESULT } }

    fn start(mode: &str, replay: bool, dir: &Path) -> RunHandle<ChatEvent> {
        spawn::<ChatEvent>(&args(mode, replay), dir, &dir.join("r.jsonl"), caps()).unwrap()
    }

    async fn until_init(h: &mut RunHandle<ChatEvent>) {
        loop {
            let e = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await.expect("init within 20 s").expect("the run ended before init");
            if matches!(e, ChatEvent::Init { .. }) {
                return;
            }
        }
    }

    async fn until_file(p: &Path) {
        let t0 = Instant::now();
        while !p.exists() {
            assert!(t0.elapsed() < Duration::from_secs(20), "no {} within 20 s", p.display());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The rest of the run's events, each with when it came.
    async fn rest(h: &mut RunHandle<ChatEvent>) -> Vec<(Instant, ChatEvent)> {
        let mut evs = vec![];
        while let Some(e) = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await.expect("the run ends") {
            evs.push((Instant::now(), e));
        }
        evs
    }

    fn results(evs: &[(Instant, ChatEvent)]) -> Vec<String> {
        evs.iter().filter_map(|(_, e)| match e { ChatEvent::Result { text, .. } => Some(text.clone()), _ => None }).collect()
    }

    fn exit(evs: &[(Instant, ChatEvent)]) -> String {
        match evs.last().map(|(_, e)| e) { Some(ChatEvent::Other { raw_type }) => raw_type.clone(), other => panic!("no exit line last: {other:?}") }
    }

    fn stderr(dir: &Path) -> String { std::fs::read_to_string(dir.join("r.stderr.log")).unwrap_or_default() }

    #[tokio::test]
    async fn a_line_said_during_the_answer_reaches_the_cli_and_its_echo_marks_it_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = start("take", true, tmp.path());
        until_init(&mut h).await;
        h.answers.say("u-1", "also end with PINEAPPLE").unwrap();
        let evs = rest(&mut h).await;
        assert!(evs.iter().any(|(_, e)| *e == ChatEvent::Replayed { uuid: Some("u-1".into()), text: "also end with PINEAPPLE".into() }), "{evs:?}");
        assert_eq!(results(&evs), ["took: also end with PINEAPPLE"], "{}", stderr(tmp.path()));
        assert_eq!(exit(&evs), "exit:0");
        assert_eq!(h.answers.taken(), ["u-1"]);
        // the answer is done: no line goes in any more
        assert!(h.answers.say("u-2", "too late").unwrap_err().to_string().contains("done"));
    }

    #[tokio::test]
    async fn without_its_echo_a_line_the_cli_read_doesnt_count_as_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = start("take", false, tmp.path());
        until_init(&mut h).await;
        h.answers.say("u-1", "hello").unwrap();
        let evs = rest(&mut h).await;
        assert!(!evs.iter().any(|(_, e)| matches!(e, ChatEvent::Replayed { .. })));
        assert_eq!(results(&evs), ["took: hello"]);
        assert!(h.answers.taken().is_empty(), "no echo, so the chat sends it as the next answer");
    }

    #[tokio::test]
    async fn stdin_stays_open_after_the_result_for_a_line_that_waits_and_its_late_turn_is_read_to_the_end() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = start("late", true, tmp.path());
        until_init(&mut h).await;
        until_file(&tmp.path().join("waiting")).await;
        h.answers.say("u-late", "a late one").unwrap();
        std::fs::write(tmp.path().join("go"), "").unwrap();
        let evs = rest(&mut h).await;
        assert_eq!(results(&evs), ["first", "late: a late one"], "{evs:?} {}", stderr(tmp.path()));
        let first = evs.iter().position(|(_, e)| matches!(e, ChatEvent::Result { text, .. } if text == "first")).unwrap();
        let echo = evs.iter().position(|(_, e)| matches!(e, ChatEvent::Replayed { .. })).expect("its echo");
        assert!(echo > first, "echoed after the first result line: {evs:?}");
        assert_eq!(exit(&evs), "exit:0");
        assert_eq!(h.answers.taken(), ["u-late"]);
    }

    #[tokio::test]
    async fn a_line_that_isnt_echoed_keeps_stdin_open_for_the_echo_wait_after_the_result_then_it_closes() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = start("ignore", true, tmp.path());
        until_init(&mut h).await;
        until_file(&tmp.path().join("waiting")).await;
        h.answers.say("u-3", "unread").unwrap();
        std::fs::write(tmp.path().join("go"), "").unwrap();
        let evs = rest(&mut h).await;
        assert_eq!(results(&evs), ["first"]);
        assert_eq!(exit(&evs), "exit:0", "{}", stderr(tmp.path()));
        let after: f64 = std::fs::read_to_string(tmp.path().join("closed-after")).unwrap().parse().unwrap();
        let wait = ECHO_WAIT.as_secs_f64();
        assert!(after >= wait - 0.3 && after < wait + 5.0, "stdin closed {after} s after the result; ECHO_WAIT is {wait} s");
        assert!(h.answers.taken().is_empty());
        assert!(h.answers.say("u-4", "and now?").is_err(), "closed");
    }

    #[tokio::test]
    async fn with_no_line_waiting_stdin_closes_at_the_result_line() {
        let tmp = tempfile::tempdir().unwrap();
        let mut h = start("ignore", true, tmp.path());
        until_init(&mut h).await;
        until_file(&tmp.path().join("waiting")).await;
        std::fs::write(tmp.path().join("go"), "").unwrap();
        let evs = rest(&mut h).await;
        assert_eq!(exit(&evs), "exit:0", "{}", stderr(tmp.path()));
        let after: f64 = std::fs::read_to_string(tmp.path().join("closed-after")).unwrap().parse().unwrap();
        assert!(after < 1.0, "stdin closed {after} s after the result");
    }
}
