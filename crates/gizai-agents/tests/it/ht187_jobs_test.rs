//! HT-187 QA: the background jobs of a chat answer's Claude Code, below the chat (which is
//! src-tauri/tests/it/ht187_background_jobs_test.rs): the lines it writes about them (`chat_stream`, as `sdk.d.ts` of the npm
//! package @anthropic-ai/claude-agent-sdk has them), the list kept from those (`Jobs`), where its turns end and start
//! (`TurnLines`), the line that stops one job, and the clock of a process that stays for a job (`process::spawn_kept`, with
//! fake-claude-jobs.py, Linux and macOS).
use gizai_agents::chat_stream::{ChatEvent, Job, JobLine, Jobs, TurnLines, parse_line};
use gizai_agents::wires::claude::stop_job_line;
use serde_json::{Value, json};

fn one(v: Value) -> ChatEvent {
    let evs = parse_line(&v.to_string());
    assert_eq!(evs.len(), 1, "{evs:?}");
    evs.into_iter().next().unwrap()
}

fn list(ids: &[(&str, &str)]) -> Value {
    json!({"type": "system", "subtype": "background_tasks_changed", "tasks": ids.iter()
        .map(|(id, what)| json!({"task_id": id, "task_type": "local_bash", "description": what})).collect::<Vec<_>>()})
}

fn started(id: &str, use_id: &str, what: &str, background: Option<bool>) -> Value {
    let mut v = json!({"type": "system", "subtype": "task_started", "task_id": id, "tool_use_id": use_id, "description": what, "task_type": "local_bash"});
    if let Some(b) = background {
        v["is_backgrounded"] = json!(b);
    }
    v
}

fn job(id: &str, what: &str, since: i64) -> Job {
    Job { id: id.into(), what: what.into(), since }
}

#[test]
fn claude_codes_lines_about_its_jobs_are_read_and_ambient_ones_left_out() {
    let mut l = list(&[("a", "Watch CI"), ("b", "")]);
    l["tasks"].as_array_mut().unwrap().push(json!({"task_id": "c", "task_type": "local_bash", "description": "x", "ambient": true}));
    assert_eq!(one(l), ChatEvent::Jobs { jobs: vec![JobLine { id: "a".into(), what: "Watch CI".into() }, JobLine { id: "b".into(), what: String::new() }] });
    assert_eq!(one(list(&[])), ChatEvent::Jobs { jobs: vec![] });
    assert_eq!(one(started("a", "t1", "Watch CI", Some(true))), ChatEvent::JobStarted { id: "a".into(), tool_use_id: Some("t1".into()),
        what: "Watch CI".into(), task_type: "local_bash".into(), background: Some(true) });
    let updated = |patch: Value| one(json!({"type": "system", "subtype": "task_updated", "task_id": "a", "patch": patch}));
    assert_eq!(updated(json!({"is_backgrounded": true})), ChatEvent::JobUpdated { id: "a".into(), background: Some(true), ended: false });
    for status in ["completed", "failed", "killed"] {
        assert_eq!(updated(json!({"status": status})), ChatEvent::JobUpdated { id: "a".into(), background: None, ended: true }, "{status}");
    }
    assert_eq!(updated(json!({"status": "running"})), ChatEvent::JobUpdated { id: "a".into(), background: None, ended: false });
    assert_eq!(one(json!({"type": "system", "subtype": "task_notification", "task_id": "a", "status": "completed"})), ChatEvent::JobEnded { id: "a".into() });
}

#[test]
fn the_list_replaces_the_one_before_and_a_job_keeps_since_when_it_runs() {
    let mut j = Jobs::default();
    assert!(!j.any() && !j.ever(), "nothing is known at the start");
    assert!(j.see(&one(list(&[("a", "One")])), 10));
    assert!(j.see(&one(list(&[("b", "Two"), ("a", "One")])), 20));
    assert_eq!(j.running(), [job("a", "One", 10), job("b", "Two", 20)], "the oldest first");
    assert!(!j.see(&one(list(&[("b", "Two"), ("a", "One")])), 30), "no change");
    // with the list, a single task's lines say nothing more
    assert!(!j.see(&one(json!({"type": "system", "subtype": "task_notification", "task_id": "a", "status": "completed"})), 30));
    assert!(j.see(&one(list(&[("b", "Two")])), 40));
    assert_eq!(j.running(), [job("b", "Two", 20)]);
    assert!(j.see(&one(list(&[])), 50));
    assert!(!j.any() && j.ever());
}

#[test]
fn without_the_list_its_tasks_starts_and_ends_say_what_runs() {
    let mut j = Jobs::default();
    j.see(&ChatEvent::ToolUse { id: "t2".into(), name: "Bash".into(), input: json!({"command": "\n watch.sh\necho 2", "run_in_background": true}) }, 1);
    // one in the foreground isn't a job, until it moves to the background
    assert!(!j.see(&one(started("a", "t1", "Build", Some(false))), 10));
    assert!(j.see(&one(json!({"type": "system", "subtype": "task_updated", "task_id": "a", "patch": {"is_backgrounded": true}})), 20));
    // one that doesn't say: its tool use asked for the background; without a description it is its command's first line
    assert!(j.see(&one(started("b", "t2", "", None)), 30));
    assert_eq!(j.running(), [job("a", "Build", 20), job("b", "watch.sh", 30)]);
    assert!(j.see(&one(json!({"type": "system", "subtype": "task_notification", "task_id": "a", "status": "completed"})), 40));
    assert!(j.see(&one(json!({"type": "system", "subtype": "task_updated", "task_id": "b", "patch": {"status": "killed"}})), 40));
    assert!(!j.any());
}

#[test]
fn a_turn_ends_with_its_last_message_and_the_next_one_starts_with_the_first_line_of_its_own() {
    let mut t = TurnLines::default();
    let mut kinds = |v: Value| t.add(&v.to_string(), vec![]);
    let ev = |e: Value| json!({"type": "stream_event", "event": e, "parent_tool_use_id": null});
    let start = || ev(json!({"type": "message_start", "message": {"usage": {"input_tokens": 3, "cache_read_input_tokens": 7}}}));
    let stop = |why: &str| ev(json!({"type": "message_delta", "delta": {"stop_reason": why}, "usage": {"output_tokens": 5}}));
    let text = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "x"}], "stop_reason": null}, "parent_tool_use_id": null});
    let used = ChatEvent::Usage { input_tokens: 10, output_tokens: 5 };
    assert_eq!(kinds(start()), []);
    assert_eq!(kinds(stop("tool_use")), [used.clone()], "a tool call is no end");
    assert_eq!(kinds(start()), []);
    assert_eq!(kinds(text.clone()), []);
    assert_eq!(kinds(stop("end_turn")), [used.clone(), ChatEvent::TurnEnd]);
    // a subagent's lines in between are no turn
    let mut sub = text.clone();
    sub["parent_tool_use_id"] = json!("t1");
    assert_eq!(kinds(sub), []);
    // a turn by itself, while the result of the one before is held back
    assert_eq!(kinds(start()), [ChatEvent::TurnStart]);
    assert_eq!(kinds(text), []);
    assert_eq!(kinds(stop("end_turn")), [used, ChatEvent::TurnEnd]);
    // the result names what it answers
    assert_eq!(kinds(json!({"type": "result", "user_message_uuid": "u1"})), [ChatEvent::ResultOf { uuids: vec!["u1".into()] }]);
    assert_eq!(kinds(start()), [ChatEvent::TurnStart]);
}

#[test]
fn stopping_a_job_is_one_stop_task_request_with_an_id_of_its_own() {
    let (a, b) = (stop_job_line("j1"), stop_job_line("j1"));
    assert!(a.ends_with('\n') && a.matches('\n').count() == 1);
    let (a, b): (Value, Value) = (serde_json::from_str(&a).unwrap(), serde_json::from_str(&b).unwrap());
    assert_eq!((a["type"].as_str(), &a["request"]), (Some("control_request"), &json!({"subtype": "stop_task", "task_id": "j1"})));
    assert!(a["request_id"].as_str().is_some_and(|i| !i.is_empty()) && a["request_id"] != b["request_id"]);
}

#[cfg(unix)]
mod with_the_fake {
    use super::*;
    use gizai_agents::claude::ClaudeArgs;
    use gizai_agents::process::{Answer, Caps, RunHandle, spawn_kept};
    use gizai_agents::wire::{Out, Wire};
    use gizai_agents::wires::claude::ClaudeWire;
    use std::path::Path;
    use std::time::{Duration, Instant};

    const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-claude-jobs.py");

    /// Claude Code's wire with its turns, as a chat answer reads it.
    struct Lines(ClaudeWire, TurnLines);
    impl Wire for Lines {
        fn open(&mut self) -> Vec<String> { vec![] }
        fn line(&mut self, line: &str) -> Out {
            let mut out: Out = self.0.line(line);
            out.events = self.1.add(line, out.events);
            out
        }
        fn answer(&mut self, id: &str, a: Answer) -> Option<String> { Wire::<ChatEvent>::answer(&mut self.0, id, a) }
        fn say(&mut self, uuid: &str, text: &str) -> Option<String> { Wire::<ChatEvent>::say(&mut self.0, uuid, text) }
        fn stop_job(&mut self, id: &str) -> Option<String> { Wire::<ChatEvent>::stop_job(&mut self.0, id) }
        fn stop(&mut self) -> Vec<String> { vec![] }
        fn finish(&mut self) -> Vec<ChatEvent> { vec![] }
    }

    fn caps(secs: u64) -> Caps {
        Caps { max_time: Duration::from_secs(secs), max_tool_calls: 80, after_result: Duration::from_secs(1) }
    }

    fn start(prompt: &str, dir: &Path, caps: Caps) -> RunHandle<ChatEvent> {
        let args = ClaudeArgs { bin: FAKE.into(), prompt: prompt.into(), session_id: "S".into(), permission_mode: "default".into(),
                                partial_messages: true, permission_prompt: true, replay_user_messages: true, ..Default::default() };
        spawn_kept(&args.exec(), dir, &dir.join("r.jsonl"), caps, Lines(ClaudeWire::new(), TurnLines::default())).unwrap()
    }

    /// The events up to the first for which `last` holds.
    async fn upto(h: &mut RunHandle<ChatEvent>, last: impl Fn(&ChatEvent) -> bool) -> Vec<ChatEvent> {
        let mut seen = vec![];
        loop {
            let e = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await.unwrap_or_else(|_| panic!("nothing in 20 s after {seen:?}"))
                .unwrap_or_else(|| panic!("it ended after {seen:?}"));
            seen.push(e.clone());
            if last(&e) {
                return seen;
            }
        }
    }

    fn other(e: &ChatEvent, starts: &str) -> bool {
        matches!(e, ChatEvent::Other { raw_type } if raw_type.starts_with(starts))
    }

    #[tokio::test]
    async fn waiting_for_a_job_uses_no_time_and_each_answer_has_its_own() {
        for held in ["", " HELD"] {
            let dir = tempfile::tempdir().unwrap();
            let mut h = start(&format!("JOB ci{held}"), dir.path(), caps(3));
            upto(&mut h, |e| *e == ChatEvent::TurnEnd).await;
            // longer than the answer may take, and than it may be quiet
            let quiet = tokio::time::timeout(Duration::from_secs(4), upto(&mut h, |e| other(e, "cap_") || other(e, "exit:"))).await;
            assert!(quiet.is_err(), "{held}: {quiet:?}");
            // two more answers that together take longer than one may
            for text in ["SLOW 2 one", "SLOW 2 two"] {
                h.answers.say_next("u", text).unwrap();
                h.pace.begin(caps(3));
                let evs = upto(&mut h, |e| *e == ChatEvent::TurnEnd).await;
                assert!(!evs.iter().any(|e| other(e, "cap_")), "{held}: {text}: {evs:?}");
            }
            // and one that takes too long
            h.answers.say_next("u", "SLOW 15").unwrap();
            h.pace.begin(caps(3));
            let t0 = Instant::now();
            let evs = upto(&mut h, |e| other(e, "exit:")).await;
            assert!(evs.iter().any(|e| other(e, "cap_exceeded:time")), "{held}: {evs:?}");
            assert!((Duration::from_millis(2500)..Duration::from_secs(10)).contains(&t0.elapsed()), "{held}: {:?}", t0.elapsed());
        }
    }

    #[tokio::test]
    async fn without_a_job_it_ends_as_any_run_as_stdin_closes_at_the_result_line() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = start("hello", dir.path(), caps(60));
        let evs = upto(&mut h, |e| other(e, "exit:")).await;
        assert!(other(evs.last().unwrap(), "exit:0"), "{evs:?}");
        assert!(h.answers.say("u", "more").is_err() && !h.answers.reads());
    }

    #[tokio::test]
    async fn no_line_goes_in_with_say_while_it_rests_and_one_job_can_be_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = start("JOB a JOB b", dir.path(), caps(60));
        upto(&mut h, |e| e_is_result(e)).await;
        assert!(h.answers.rest());
        assert!(h.answers.say("u", "x").is_err(), "the answer is done");
        h.answers.stop_job("a").unwrap();
        let evs = upto(&mut h, |e| matches!(e, ChatEvent::Jobs { .. })).await;
        assert_eq!(evs.last(), Some(&ChatEvent::Jobs { jobs: vec![JobLine { id: "b".into(), what: "Watch b".into() }] }));
        h.answers.go_on();
        h.answers.say("u", "and now").unwrap();
        upto(&mut h, |e| matches!(e, ChatEvent::Replayed { text, .. } if text == "and now")).await;
        h.stop.stop();
        upto(&mut h, |e| other(e, "exit:")).await;
    }

    fn e_is_result(e: &ChatEvent) -> bool {
        matches!(e, ChatEvent::Result { .. })
    }
}
