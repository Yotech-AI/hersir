//! HT-61 QA: what an answer of the Chief or a Coordinator does, from Claude Code's stream (`--include-partial-messages`).
//! - `parse_line` tells apart a thinking block that starts, a tool call that starts (its id and tool), Claude Code compacting
//!   the conversation and being done with it, and a call the API refused that it tries again; other system lines stay
//!   `Other`.
//! - `Steps` goes starting → thinking (init) → writing → tool → thinking (its result) → compacting → … → retrying → writing,
//!   and says when what shows changed, with since when and the tool.
//! - A question that waits for your OK shows over everything, the oldest one's tool, until it is answered.
//! - A subagent's thinking and text under a running tool call keep the tool showing.
use gizai_agents::chat_stream::{ChatEvent, Step, StepNow, Steps, parse_line};
use serde_json::{Value, json};

fn line(v: Value) -> String {
    v.to_string()
}

fn block_start(index: u32, block: Value) -> String {
    line(json!({"type": "stream_event", "session_id": "S1", "event": {"type": "content_block_start", "index": index, "content_block": block}}))
}

fn text_delta(index: u32, text: &str) -> String {
    line(json!({"type": "stream_event", "session_id": "S1", "event": {"type": "content_block_delta", "index": index,
                "delta": {"type": "text_delta", "text": text}}}))
}

fn thinking_delta(index: u32, text: &str) -> String {
    line(json!({"type": "stream_event", "session_id": "S1", "event": {"type": "content_block_delta", "index": index,
                "delta": {"type": "thinking_delta", "thinking": text}}}))
}

fn tool_use(id: &str, name: &str) -> String {
    line(json!({"type": "assistant", "session_id": "S1", "message": {"role": "assistant",
                "content": [{"type": "tool_use", "id": id, "name": name, "input": {"command": "npm test"}}]}}))
}

fn tool_result(id: &str) -> String {
    line(json!({"type": "user", "session_id": "S1", "message": {"role": "user",
                "content": [{"type": "tool_result", "tool_use_id": id, "content": "ok", "is_error": false}]}}))
}

const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"S1","model":"claude-opus","mcp_servers":[]}"#;
/// Claude Code 2.x while it compacts the conversation, and once it is done (the status line without "compacting").
const COMPACTING: &str = r#"{"type":"system","subtype":"status","status":"compacting","session_id":"S1"}"#;
const STATUS_DONE: &str = r#"{"type":"system","subtype":"status","status":null,"session_id":"S1"}"#;
const BOUNDARY: &str = r#"{"type":"system","subtype":"compact_boundary","session_id":"S1","compact_metadata":{"trigger":"auto","pre_tokens":151000}}"#;
/// Claude Code's line when the API refused a call (overloaded) and it tries again.
const RETRY: &str = r#"{"type":"system","subtype":"api_retry","attempt":1,"max_retries":10,"retry_delay_ms":1200,"error_status":529,"error":"overloaded_error","session_id":"S1"}"#;

// ---- parse_line ----

#[test]
fn a_thinking_block_that_starts_is_thinking_start_also_a_redacted_one() {
    assert_eq!(parse_line(&block_start(0, json!({"type": "thinking", "thinking": "", "signature": ""}))), vec![ChatEvent::ThinkingStart]);
    assert_eq!(parse_line(&block_start(0, json!({"type": "redacted_thinking", "data": "xyz"}))), vec![ChatEvent::ThinkingStart]);
    // its words are no text of the answer
    assert_eq!(parse_line(&thinking_delta(0, "Let me look at the board")), vec![]);
}

#[test]
fn a_tool_call_that_starts_keeps_its_id_and_tool_before_its_input_is_written() {
    assert_eq!(parse_line(&block_start(1, json!({"type": "tool_use", "id": "toolu_01", "name": "Bash", "input": {}}))),
               vec![ChatEvent::ToolStart { id: "toolu_01".into(), name: "Bash".into() }]);
    assert_eq!(parse_line(&block_start(1, json!({"type": "tool_use", "id": "toolu_02", "name": "mcp__hersir__get_overview", "input": {}}))),
               vec![ChatEvent::ToolStart { id: "toolu_02".into(), name: "mcp__hersir__get_overview".into() }]);
}

#[test]
fn a_text_block_that_starts_is_still_a_block_start_and_another_block_says_nothing() {
    assert_eq!(parse_line(&block_start(0, json!({"type": "text", "text": ""}))), vec![ChatEvent::BlockStart]);
    assert_eq!(parse_line(&block_start(0, json!({"type": "server_tool_use", "id": "srvtoolu_1", "name": "web_search"}))), vec![]);
}

#[test]
fn compacting_its_end_and_a_retry_are_their_own_events() {
    assert_eq!(parse_line(COMPACTING), vec![ChatEvent::Compacting]);
    assert_eq!(parse_line(STATUS_DONE), vec![ChatEvent::Compacted]);
    assert_eq!(parse_line(BOUNDARY), vec![ChatEvent::Compacted]);
    assert_eq!(parse_line(RETRY), vec![ChatEvent::Retrying]);
}

#[test]
fn the_init_line_is_still_init_and_other_system_lines_are_other() {
    assert_eq!(parse_line(INIT), vec![ChatEvent::Init { session_id: "S1".into(), model: "claude-opus".into(), mcp_status: None }]);
    for l in [r#"{"type":"system","subtype":"hook_response","session_id":"S1"}"#, r#"{"type":"system","session_id":"S1"}"#] {
        assert!(matches!(&parse_line(l)[..], [ChatEvent::Other { raw_type }] if raw_type == "system"), "{l}");
    }
}

// ---- Steps ----

/// Feeds the lines to `Steps`, one a second from `t0 + 1000`, and gives each change of what shows.
fn walk(steps: &mut Steps, lines: &[String], t0: i64) -> Vec<StepNow> {
    let mut seen = vec![];
    for (n, l) in lines.iter().enumerate() {
        let now = t0 + 1000 * (n as i64 + 1);
        for ev in parse_line(l) {
            let before = steps.now();
            let changed = steps.see(&ev, now);
            let after = steps.now();
            assert_eq!(changed, after != before, "see() says whether what shows changed: {ev:?} {before:?} → {after:?}");
            if changed {
                assert_eq!(after.since, now, "a new step counts from now: {ev:?}");
                seen.push(after);
            } else {
                assert_eq!(after.since, before.since, "the same step keeps its time: {ev:?}");
            }
        }
    }
    seen
}

fn shown(seen: &[StepNow]) -> Vec<(Step, Option<&str>)> {
    seen.iter().map(|s| (s.step, s.tool.as_deref())).collect()
}

#[test]
fn an_answer_starts_at_starting_counted_from_its_start() {
    let s = Steps::new(5_000);
    assert_eq!(s.now(), StepNow { step: Step::Starting, since: 5_000, tool: None });
}

#[test]
fn an_answer_that_thinks_writes_runs_a_tool_compacts_and_retries_goes_through_each_step() {
    let t0 = 1_000_000;
    let mut s = Steps::new(t0);
    let lines = vec![
        INIT.to_string(),                                                                        // thinking
        block_start(0, json!({"type": "thinking", "thinking": ""})),                            // (still thinking)
        thinking_delta(0, "The board first."),
        block_start(1, json!({"type": "text", "text": ""})),                                    // writing
        text_delta(1, "Let me look."),
        block_start(2, json!({"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {}})), // tool Bash
        tool_use("toolu_1", "Bash"),                                                             // (the same call)
        tool_result("toolu_1"),                                                                  // thinking
        COMPACTING.to_string(),                                                                  // compacting
        BOUNDARY.to_string(),                                                                    // thinking
        RETRY.to_string(),                                                                       // retrying
        block_start(0, json!({"type": "text", "text": ""})),                                    // writing
        text_delta(0, "Done."),
    ];
    let seen = walk(&mut s, &lines, t0);
    assert_eq!(shown(&seen), vec![
        (Step::Thinking, None),
        (Step::Writing, None),
        (Step::Tool, Some("Bash")),
        (Step::Thinking, None),
        (Step::Compacting, None),
        (Step::Thinking, None),
        (Step::Retrying, None),
        (Step::Writing, None),
    ]);
    // each since is the second its line came
    assert_eq!(seen.iter().map(|x| (x.since - t0) / 1000).collect::<Vec<_>>(), vec![1, 4, 6, 8, 9, 10, 11, 12]);
}

#[test]
fn a_tool_call_without_partial_messages_still_shows_as_its_tool() {
    let mut s = Steps::new(0);
    let seen = walk(&mut s, &[INIT.to_string(), tool_use("toolu_9", "mcp__hersir__get_overview"), tool_result("toolu_9")], 0);
    assert_eq!(shown(&seen), vec![(Step::Thinking, None), (Step::Tool, Some("mcp__hersir__get_overview")), (Step::Thinking, None)]);
}

#[test]
fn compacting_shows_until_it_is_done_or_the_next_output() {
    // done: the status line without "compacting"
    let mut s = Steps::new(0);
    let seen = walk(&mut s, &[INIT.to_string(), COMPACTING.to_string(), STATUS_DONE.to_string()], 0);
    assert_eq!(shown(&seen), vec![(Step::Thinking, None), (Step::Compacting, None), (Step::Thinking, None)]);
    // the next output: text, or a thinking block
    let mut s = Steps::new(0);
    let seen = walk(&mut s, &[INIT.to_string(), COMPACTING.to_string(), text_delta(0, "Where were we")], 0);
    assert_eq!(shown(&seen).last(), Some(&(Step::Writing, None)), "{seen:?}");
    let mut s = Steps::new(0);
    let seen = walk(&mut s, &[INIT.to_string(), COMPACTING.to_string(), block_start(0, json!({"type": "thinking", "thinking": ""}))], 0);
    assert_eq!(shown(&seen).last(), Some(&(Step::Thinking, None)), "{seen:?}");
    // a compact_boundary without compacting before it changes nothing
    let mut s = Steps::new(0);
    let seen = walk(&mut s, &[INIT.to_string(), block_start(0, json!({"type": "text", "text": ""})), BOUNDARY.to_string()], 0);
    assert_eq!(shown(&seen), vec![(Step::Thinking, None), (Step::Writing, None)]);
}

#[test]
fn a_retry_shows_until_the_next_output() {
    for (next, then) in [
        (text_delta(0, "Here"), (Step::Writing, None)),
        (block_start(0, json!({"type": "text", "text": ""})), (Step::Writing, None)),
        (block_start(0, json!({"type": "thinking", "thinking": ""})), (Step::Thinking, None)),
        (block_start(0, json!({"type": "tool_use", "id": "toolu_r", "name": "Read", "input": {}})), (Step::Tool, Some("Read"))),
    ] {
        let mut s = Steps::new(0);
        let seen = walk(&mut s, &[INIT.to_string(), RETRY.to_string(), RETRY.to_string(), next.clone()], 0);
        assert_eq!(shown(&seen), vec![(Step::Thinking, None), (Step::Retrying, None), then], "{next}");
        assert_eq!(seen[1].since, 2000, "a second retry keeps the first one's time: {next}");
    }
}

#[test]
fn a_subagents_thinking_and_text_under_a_running_tool_keep_the_tool_showing() {
    let mut s = Steps::new(0);
    let lines = vec![
        INIT.to_string(),
        block_start(0, json!({"type": "tool_use", "id": "toolu_task", "name": "Task", "input": {}})),
        block_start(0, json!({"type": "thinking", "thinking": ""})),                              // the subagent thinks
        block_start(1, json!({"type": "text", "text": ""})),                                      // and writes
        block_start(2, json!({"type": "tool_use", "id": "toolu_grep", "name": "Grep", "input": {}})), // and runs a tool
        tool_result("toolu_grep"),                                                                 // back to Task
        RETRY.to_string(),                                                                         // a retry under it
        text_delta(1, "found it"),                                                                 // its next output: Task again
        tool_result("toolu_task"),                                                                 // done: thinking
    ];
    let seen = walk(&mut s, &lines, 0);
    assert_eq!(shown(&seen), vec![
        (Step::Thinking, None),
        (Step::Tool, Some("Task")),
        (Step::Tool, Some("Grep")),
        (Step::Tool, Some("Task")),
        (Step::Retrying, None),
        (Step::Tool, Some("Task")),
        (Step::Thinking, None),
    ]);
}

#[test]
fn a_question_that_waits_shows_over_everything_with_the_oldest_ones_tool_until_it_is_answered() {
    let mut s = Steps::new(0);
    walk(&mut s, &[INIT.to_string(), block_start(0, json!({"type": "tool_use", "id": "toolu_b", "name": "Bash", "input": {}}))], 0);
    assert_eq!((s.now().step, s.now().tool.as_deref()), (Step::Tool, Some("Bash")));
    let ask = |id: &str, tool: &str| ChatEvent::PermissionAsk { request_id: id.into(), tool: tool.into(), input: json!({}), suggestions: vec![] };
    assert!(s.see(&ask("req-1", "Bash"), 10_000));
    assert_eq!(s.now(), StepNow { step: Step::Asking, since: 10_000, tool: Some("Bash".into()) });
    // a second question, and output meanwhile, keep the first one showing, with its time
    assert!(!s.see(&ask("req-2", "WebFetch"), 11_000));
    assert!(!s.see(&ChatEvent::Retrying, 12_000));
    assert!(!s.see(&ChatEvent::Compacting, 12_500));
    assert_eq!(s.now(), StepNow { step: Step::Asking, since: 10_000, tool: Some("Bash".into()) });
    // a question it doesn't know changes nothing
    assert!(!s.answered("req-9", 13_000));
    // the newer one answered first: the oldest still shows
    assert!(!s.answered("req-2", 14_000));
    assert_eq!(s.now().tool.as_deref(), Some("Bash"));
    // the last one answered: what the stream shows again, counted from now
    assert!(s.answered("req-1", 15_000));
    assert_eq!(s.now(), StepNow { step: Step::Compacting, since: 15_000, tool: None });
}

#[test]
fn a_question_answered_while_its_tool_still_runs_shows_the_tool_again() {
    let mut s = Steps::new(0);
    walk(&mut s, &[INIT.to_string(), tool_use("toolu_w", "Write")], 0);
    assert!(s.see(&ChatEvent::PermissionAsk { request_id: "r".into(), tool: "Write".into(), input: json!({}), suggestions: vec![] }, 5_000));
    assert_eq!(s.now().step, Step::Asking);
    assert!(s.answered("r", 9_000));
    assert_eq!(s.now(), StepNow { step: Step::Tool, since: 9_000, tool: Some("Write".into()) });
    assert!(s.see(&parse_line(&tool_result("toolu_w"))[0], 10_000));
    assert_eq!(s.now(), StepNow { step: Step::Thinking, since: 10_000, tool: None });
}

#[test]
fn steps_serialize_as_the_contracts_words() {
    let words: Vec<String> = [Step::Starting, Step::Thinking, Step::Writing, Step::Tool, Step::Compacting, Step::Asking, Step::Retrying]
        .iter().map(|s| serde_json::to_value(s).unwrap().as_str().unwrap().to_string()).collect();
    assert_eq!(words, ["starting", "thinking", "writing", "tool", "compacting", "asking", "retrying"]);
}
