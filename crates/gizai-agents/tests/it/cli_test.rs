// The coding CLIs an agent can run on (GA-3): each kind's command line, and how its output becomes RunEvents.
// HT-108: a card's run on Codex runs Codex's app server (`codex app-server`, no `-c`): what it sets goes through the wire.
use std::collections::BTreeMap;

use gizai_agents::cli::{self, CliSpec, Kind, Parser, TaskRun};
use gizai_agents::stream::RunEvent;
use gizai_agents::wire::Wire;
use gizai_agents::wires::codex::{ID_INITIALIZE, ID_RESUME, ID_START, ID_TURN};
use serde_json::{Value, json};

fn spec(kind: Kind, args: &str) -> CliSpec {
    CliSpec { kind, bin: "/bin/fake".into(), env: vec![("CODEX_HOME".into(), "/home/u/.codex-2".into())], args: args.into() }
}

fn run() -> TaskRun {
    TaskRun { prompt: "Do the card".into(), session_id: "S-1".into(), ..Default::default() }
}

/// The worktree of the card's runs on Codex here.
const CWD: &str = "/w/KADE-1";

/// HT-108: the app server's first answers to a card's run `run` on Codex, as Codex 0.175.0 gives them: `initialize`, then the
/// thread (`thread/start`'s new one, or the run's own again with `thread/resume` when it continues).
fn codex_opens(run: &TaskRun) -> Vec<String> {
    let (id, thread) = if run.resume { (ID_RESUME, run.session_id.clone()) } else { (ID_START, "019a-thread".to_string()) };
    vec![json!({"id": ID_INITIALIZE, "result": {"userAgent": "hersir/0.175.0 (Fake; x86_64) fake"}}).to_string(),
         json!({"id": id, "result": {"thread": {"id": thread}, "model": "gpt-5-codex"}}).to_string()]
}

/// HT-108: what a card's run `run` on Codex writes to Codex's app server up to its turn, as (method, params), in order, while the
/// app server answers as `codex_opens` does.
pub fn codex_requests(run: &TaskRun) -> Vec<(String, Value)> {
    let mut w = Parser::for_run(&spec(Kind::Codex, ""), run, std::path::Path::new(CWD));
    let mut lines = Wire::open(&mut w);
    for l in codex_opens(run) {
        lines.extend(Wire::line(&mut w, &l).write);
    }
    lines.iter().filter(|l| !l.trim().is_empty()).map(|l| {
        let v: Value = serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"));
        (v["method"].as_str().unwrap_or_default().to_string(), v["params"].clone())
    }).collect()
}

/// The params of the request `method` in `codex_requests`' list.
pub fn params<'a>(requests: &'a [(String, Value)], method: &str) -> &'a Value {
    &requests.iter().find(|(m, _)| m == method).unwrap_or_else(|| panic!("no {method} in {requests:?}")).1
}

/// The methods of `codex_requests`' list, in order.
fn methods(requests: &[(String, Value)]) -> Vec<&str> {
    requests.iter().map(|(m, _)| m.as_str()).collect()
}

/// HT-108: a card's run on Codex, its app server's lines `lines` after `codex_opens` (a new thread): the run's events, from the
/// first after the app server's answers on (`Parser::for_run`, as a live run reads them), and what is still due at the end. A
/// JSON string in `lines` is a line as it is (one that isn't JSON).
fn feed_codex(lines: &[Value]) -> Vec<RunEvent> {
    let mut w = Parser::for_run(&spec(Kind::Codex, ""), &run(), std::path::Path::new(CWD));
    Wire::open(&mut w);
    let mut out = vec![];
    let raw = lines.iter().map(|l| match l { Value::String(s) => s.clone(), l => l.to_string() });
    for l in codex_opens(&run()).into_iter().chain(raw) {
        out.extend(Wire::line(&mut w, &l).events);
    }
    out.extend(Wire::finish(&mut w));
    out
}

/// A notification of Codex's app server.
fn note(method: &str, params: Value) -> Value {
    json!({"method": method, "params": params})
}

fn feed(kind: Kind, lines: &[&str]) -> Vec<RunEvent> {
    let mut p = Parser::new(kind);
    let mut out: Vec<RunEvent> = lines.iter().flat_map(|l| p.line(l)).collect();
    out.extend(p.finish());
    out
}

fn result_of(evs: &[RunEvent]) -> Option<(bool, String, String, i64, i64)> {
    evs.iter().rev().find_map(|e| match e {
        RunEvent::Result { is_error, subtype, text, input_tokens, output_tokens, cost_usd, .. } => {
            assert_eq!(*cost_usd, None, "only Claude Code reports cost");
            Some((*is_error, subtype.clone(), text.clone(), *input_tokens, *output_tokens))
        }
        _ => None,
    })
}

#[test]
fn kinds_round_trip_and_only_other_cannot_resume() {
    for k in [Kind::ClaudeCode, Kind::Codex, Kind::Other] {
        assert_eq!(Kind::parse(k.key()), Some(k));
    }
    assert_eq!(Kind::parse("cursor"), None);
    assert!(Kind::ClaudeCode.can_resume() && Kind::Codex.can_resume());
    assert!(!Kind::Other.can_resume());
}

#[test]
fn claude_code_runs_as_before_with_its_accounts_environment() {
    let mut s = spec(Kind::ClaudeCode, "");
    s.env = vec![("CLAUDE_CONFIG_DIR".into(), "/home/u/.claude-2".into())];
    let e = cli::task_exec(&s, &TaskRun { model: Some("opus".into()), effort: Some("max".into()), ..run() });
    assert_eq!(e.bin, std::path::PathBuf::from("/bin/fake"));
    // GA-85: then Claude Code's own memory off, after the account's lines
    assert_eq!(e.env, vec![("CLAUDE_CONFIG_DIR".to_string(), "/home/u/.claude-2".to_string()),
                           ("CLAUDE_CODE_DISABLE_AUTO_MEMORY".to_string(), "1".to_string())]);
    // HT-19: it asks before a tool its settings don't allow, so the prompt goes in on stdin as Claude Code's stream-json input
    assert_eq!(e.stdin, gizai_agents::claude::user_message("Do the card"), "the prompt goes in on stdin");
    assert!(e.answers, "stdin stays open for the answers");
    let a = e.args.join(" ");
    for want in ["-p", "--session-id S-1", "--permission-mode acceptEdits", "--setting-sources user,project,local", "--model opus", "--effort max",
                 "--input-format stream-json --permission-prompt-tool stdio"] {
        assert!(a.contains(want), "{want} missing in {a}");
    }
    // HT-19: on your CLI's own setup, so your hooks, skills and slash commands come with it
    for gone in ["--disable-slash-commands", "disableAllHooks", "--strict-mcp-config"] {
        assert!(!a.contains(gone), "{gone} in {a}");
    }
}

/// HT-108: a card's run on Codex starts `codex app-server` without one `-c`, and the prompt and all Hersir sets go through its
/// wire: a new thread with `approvalPolicy: "on-request"` (what the sandbox doesn't allow asks in the chat), the
/// `workspace-write` sandbox and web search as a dotted key of its `config`; then the turn with the prompt and the
/// `workspaceWrite` sandbox policy with the run's writable roots and the network.
#[test]
fn codex_runs_its_app_server_without_c_and_the_prompt_and_its_sandbox_go_through_the_wire() {
    let r = TaskRun { writable_dirs: vec!["/repo/.git".into()], ..run() };
    let e = cli::task_exec(&spec(Kind::Codex, ""), &r);
    assert_eq!(e.args, ["app-server"], "Codex's app server, and not one -c");
    assert_eq!(e.stdin, "", "the prompt goes in through the wire, not on stdin");
    assert_eq!(e.env, vec![("CODEX_HOME".to_string(), "/home/u/.codex-2".to_string())], "a second Codex account");
    let q = codex_requests(&r);
    assert_eq!(methods(&q), ["initialize", "initialized", "thread/start", "turn/start", "account/rateLimits/read"]);
    let start = params(&q, "thread/start");
    assert_eq!(start["cwd"], CWD);
    assert_eq!(start["approvalPolicy"], "on-request", "what the sandbox doesn't allow asks in the chat: {start}");
    assert_eq!(start["sandbox"], "workspace-write", "{start}");
    // GA-55: web search is off until the agent's Web switch is on, so a run says so.
    assert_eq!(start["config"], json!({"web_search": "disabled"}), "{start}");
    for gone in ["model", "developerInstructions", "ephemeral"] {
        assert!(start.get(gone).is_none(), "{gone} in {start}");
    }
    let turn = params(&q, "turn/start");
    assert_eq!(turn["threadId"], "019a-thread", "Codex picks the thread's id");
    assert_eq!(turn["input"], json!([{"type": "text", "text": "Do the card"}]));
    assert_eq!(turn["sandboxPolicy"], json!({"type": "workspaceWrite", "writableRoots": ["/repo/.git"], "networkAccess": true}));
    assert!(turn.get("effort").is_none(), "{turn}");
    let all = serde_json::to_string(&q).unwrap();
    assert!(!all.contains("S-1"), "a new run doesn't name a session: Codex picks its thread id: {all}");
    assert!(!all.contains("dangerously") && !all.contains("\"never\""), "{all}");
}

/// HT-21: Hersir has no tool rules of its own, so a Codex run always works in its workspace-write sandbox: a read-only or
/// danger-full-access saved before HT-21 is no longer read. HT-108: and what that sandbox doesn't allow asks in the chat.
#[test]
fn codex_takes_model_and_effort_and_always_runs_in_its_workspace_write_sandbox() {
    let q = codex_requests(&TaskRun { model: Some("gpt-5-codex".into()), effort: Some("high".into()), permission_mode: "read-only".into(), ..run() });
    assert_eq!(params(&q, "thread/start")["model"], "gpt-5-codex");
    assert_eq!(params(&q, "turn/start")["effort"], "high");
    // HT-102: minimal, which Codex's models no longer take, runs as low
    assert_eq!(params(&codex_requests(&TaskRun { effort: Some("minimal".into()), ..run() }), "turn/start")["effort"], "low");

    for mode in ["danger-full-access", "read-only", "workspace-write", "", "bypassPermissions"] {
        let r = TaskRun { permission_mode: mode.into(), writable_dirs: vec!["/r/.git".into()], ..run() };
        assert_eq!(cli::task_exec(&spec(Kind::Codex, ""), &r).args, ["app-server"], "{mode}");
        let q = codex_requests(&r);
        let start = params(&q, "thread/start");
        assert_eq!((start["approvalPolicy"].as_str(), start["sandbox"].as_str()), (Some("on-request"), Some("workspace-write")), "{mode}: {start}");
        assert_eq!(params(&q, "turn/start")["sandboxPolicy"], json!({"type": "workspaceWrite", "writableRoots": ["/r/.git"], "networkAccess": true}),
                   "{mode}");
        let all = serde_json::to_string(&q).unwrap();
        assert!(!all.contains("dangerously") && !all.contains("danger-full-access") && !all.contains("read-only"), "{mode}: {all}");
    }
}

/// HT-108: the writable roots are JSON strings now, each path as it is (GA-3 wrote them as TOML strings for `-c`).
#[test]
fn codex_writable_roots_are_json_strings() {
    let q = codex_requests(&TaskRun { writable_dirs: vec![r#"/a "b"\c"#.into(), "/d".into()], ..run() });
    assert_eq!(params(&q, "turn/start")["sandboxPolicy"]["writableRoots"], json!([r#"/a "b"\c"#, "/d"]));
}

/// HT-108: Continue resumes the run's own thread (`thread/resume`), with the same settings and sandbox as a new run.
#[test]
fn codex_continue_resumes_its_thread() {
    let r = TaskRun { resume: true, session_id: "019a-thread".into(), writable_dirs: vec!["/r/.git".into()], ..run() };
    let e = cli::task_exec(&spec(Kind::Codex, ""), &r);
    assert_eq!((e.args.clone(), e.stdin.as_str()), (vec!["app-server".to_string()], ""), "a continued run starts the app server the same way");
    let q = codex_requests(&r);
    assert_eq!(methods(&q), ["initialize", "initialized", "thread/resume", "turn/start", "account/rateLimits/read"]);
    let resume = params(&q, "thread/resume");
    assert_eq!(resume["threadId"], "019a-thread");
    assert_eq!((resume["approvalPolicy"].as_str(), resume["sandbox"].as_str()), (Some("on-request"), Some("workspace-write")), "{resume}");
    assert_eq!(resume["config"], json!({"web_search": "disabled"}), "{resume}");
    let turn = params(&q, "turn/start");
    assert_eq!(turn["threadId"], "019a-thread");
    assert_eq!(turn["input"], json!([{"type": "text", "text": "Do the card"}]));
    assert_eq!(turn["sandboxPolicy"], json!({"type": "workspaceWrite", "writableRoots": ["/r/.git"], "networkAccess": true}),
               "a continued run keeps its sandbox");
}

#[test]
fn other_cli_arguments_follow_the_template() {
    // {prompt} as an argument: nothing on stdin
    let e = cli::task_exec(&spec(Kind::Other, "run -m {model} {prompt}"), &TaskRun { model: Some("anthropic/x".into()), ..run() });
    assert_eq!(e.args, ["run", "-m", "anthropic/x", "Do the card"]);
    assert_eq!(e.stdin, "");
    // no model: {model} and the option before it are left out
    let e = cli::task_exec(&spec(Kind::Other, "run -m {model} {prompt}"), &run());
    assert_eq!(e.args, ["run", "Do the card"]);
    // --model={model} is one argument: only it goes
    assert_eq!(cli::other_args("-p --model={model} {prompt}", "P", None).0, ["-p", "P"]);
    // without {prompt} the prompt goes in on stdin
    let e = cli::task_exec(&spec(Kind::Other, "run --quiet"), &run());
    assert_eq!((e.args.clone(), e.stdin.as_str()), (vec!["run".to_string(), "--quiet".to_string()], "Do the card"));
    // a prompt with spaces and quotes stays one argument
    let (a, stdin) = cli::other_args("ask --text='{prompt}'", "say \"hi\" now", None);
    assert_eq!((a, stdin), (vec!["ask".to_string(), "--text=say \"hi\" now".to_string()], false));
}

#[test]
fn other_cli_without_a_model_loses_only_the_model_argument_and_its_own_option() {
    let args = |t: &str, m: Option<&str>| cli::other_args(t, "P", m).0;
    // --model={model}: with a model it is one argument; without, the -p before it stays
    assert_eq!(args("-p --model={model} {prompt}", Some("x")), ["-p", "--model=x", "P"]);
    assert_eq!(args("-p --model={model} {prompt}", None), ["-p", "P"]);
    // Cursor Agent: only --model goes, the options before it and their values stay
    assert_eq!(args("-p --force --output-format text --model {model} {prompt}", None), ["-p", "--force", "--output-format", "text", "P"]);
    assert_eq!(args("-p --force --output-format text --model {model} {prompt}", Some("gpt-5")),
               ["-p", "--force", "--output-format", "text", "--model", "gpt-5", "P"]);
    // -m{model} holds it itself: it goes alone
    assert_eq!(args("run -m{model} {prompt}", None), ["run", "P"]);
    assert_eq!(args("-q -m{model} {prompt}", None), ["-q", "P"]);
    assert_eq!(args("run -m{model} {prompt}", Some("x")), ["run", "-mx", "P"]);
    // a value around {model} still belongs to the option before it
    assert_eq!(args("run --model openai/{model} {prompt}", None), ["run", "P"]);
    assert_eq!(args("run --model openai/{model} {prompt}", Some("x")), ["run", "--model", "openai/x", "P"]);
    // {model} first, or after a value: only itself
    assert_eq!(args("{model} {prompt}", None), ["P"]);
    assert_eq!(args("--format text {model} {prompt}", None), ["--format", "text", "P"]);
    // an option with its own value (--x=y) is never taken along
    assert_eq!(args("--quiet=yes {model} {prompt}", None), ["--quiet=yes", "P"]);
    // a prompt with spaces or quotes stays one argument, and no stdin
    let (a, stdin) = cli::other_args("-p --model={model} {prompt}", "fix 'a' and \"b\" now", None);
    assert_eq!((a, stdin), (vec!["-p".to_string(), "fix 'a' and \"b\" now".to_string()], false));
}

#[test]
fn arguments_split_like_a_shell_for_words_and_quotes() {
    assert_eq!(cli::split_args(r#"a  'b c' "d \"e\"" f\ g ''"#), ["a", "b c", "d \"e\"", "f g", ""]);
    assert!(cli::split_args("   ").is_empty());
}

/// HT-108: a card's run reads Codex's app server as the chat does (`wires::codex`), as the Run panel's events: the thread is the
/// session Continue resumes, a command is a Shell tool, a file change an Edit, each counted once, and `turn/completed` is the
/// result, with the last message as its text and the turn's own tokens.
#[test]
fn codex_app_server_lines_become_run_events() {
    let item = |started: bool, item: Value| note(if started { "item/started" } else { "item/completed" }, json!({"threadId": "019a-thread", "turnId": "turn_1", "item": item}));
    let evs = feed_codex(&[
        json!({"id": ID_TURN, "result": {"turn": {"id": "turn_1", "items": [], "status": "inProgress", "error": null}}}),
        note("turn/started", json!({"threadId": "019a-thread", "turn": {"id": "turn_1", "status": "inProgress"}})),
        item(true, json!({"type": "reasoning", "id": "rs_1", "summary": [], "content": []})),
        item(false, json!({"type": "reasoning", "id": "rs_1", "summary": ["thinking"], "content": []})),
        item(true, json!({"type": "commandExecution", "id": "c1", "command": "bash -lc ls", "cwd": CWD, "status": "inProgress"})),
        item(false, json!({"type": "commandExecution", "id": "c1", "command": "bash -lc ls", "cwd": CWD, "status": "completed", "aggregatedOutput": "a\nb\n", "exitCode": 0})),
        item(false, json!({"type": "commandExecution", "id": "c2", "command": "false", "cwd": CWD, "status": "failed", "aggregatedOutput": "", "exitCode": 1})),
        item(false, json!({"type": "fileChange", "id": "f1", "status": "completed",
                           "changes": [{"path": "src/a.rs", "kind": {"type": "update"}, "diff": ""}, {"path": "b.rs", "kind": {"type": "add"}, "diff": ""}]})),
        item(false, json!({"type": "agentMessage", "id": "m1", "text": "Done.\nHERSIR_RESULT: {\"outcome\":\"ready_for_testing\",\"summary\":\"ok\",\"issues\":[]}"})),
        note("thread/tokenUsage/updated", json!({"threadId": "019a-thread", "turnId": "turn_1", "tokenUsage": {
            "last": {"inputTokens": 1200, "cachedInputTokens": 100, "outputTokens": 340, "reasoningOutputTokens": 0, "totalTokens": 1540},
            "total": {"inputTokens": 1200, "cachedInputTokens": 100, "outputTokens": 340, "reasoningOutputTokens": 0, "totalTokens": 1540},
            "modelContextWindow": 200000}})),
        note("turn/completed", json!({"threadId": "019a-thread", "turn": {"id": "turn_1", "items": [], "status": "completed", "error": null}})),
        json!("not json"),
    ]);
    assert_eq!(evs[0], RunEvent::Init { session_id: "019a-thread".into(), model: "gpt-5-codex".into() }, "{evs:?}");
    let tools: Vec<String> = evs.iter().filter_map(|e| match e { RunEvent::ToolUse { name, .. } => Some(name.clone()), _ => None }).collect();
    assert_eq!(tools, ["Shell", "Shell", "Edit"], "a started command counts once when it completes: {evs:?}");
    let summaries: Vec<String> = evs.iter().filter_map(|e| match e { RunEvent::ToolUse { summary, .. } => Some(summary.clone()), _ => None }).collect();
    assert_eq!(summaries[..2], ["bash -lc ls".to_string(), "false".to_string()]);
    let results: Vec<(bool, String)> = evs.iter().filter_map(|e| match e { RunEvent::ToolResult { is_error, preview } => Some((*is_error, preview.clone())), _ => None }).collect();
    assert_eq!(results, [(false, "a\nb\n".to_string()), (true, "exit code 1".to_string()), (false, "Changed src/a.rs\nChanged b.rs".to_string())]);
    let (is_error, subtype, text, input, output) = result_of(&evs).expect("turn/completed is the result");
    assert_eq!((is_error, subtype.as_str(), input, output), (false, "success", 1200, 340));
    assert!(text.contains("HERSIR_RESULT"), "the last message is the result: {text}");
    assert_eq!(evs.iter().filter(|e| matches!(e, RunEvent::Result { .. })).count(), 1, "{evs:?}");
    assert!(matches!(evs.last(), Some(RunEvent::Other { raw_type }) if raw_type == "invalid"), "{evs:?}");
}

#[test]
fn codex_failures_become_an_error_result() {
    let failed = |error: Value| note("turn/completed", json!({"threadId": "019a-thread", "turn": {"id": "turn_1", "items": [], "status": "failed", "error": error}}));
    let evs = feed_codex(&[
        note("error", json!({"threadId": "019a-thread", "turnId": "turn_1", "error": {"message": "stream disconnected"}, "willRetry": false})),
        failed(json!({"message": "You've hit your usage limit."})),
    ]);
    let (is_error, subtype, text, ..) = result_of(&evs).unwrap();
    assert_eq!((is_error, subtype.as_str(), text.as_str()), (true, "error", "You've hit your usage limit."));
    assert_eq!(evs.iter().filter(|e| matches!(e, RunEvent::Result { .. })).count(), 1, "finish adds no second result");

    // the turn failed without an error of its own: the error it reported before is the result
    let evs = feed_codex(&[note("error", json!({"error": {"message": "sandbox denied"}, "willRetry": false})), failed(Value::Null)]);
    assert_eq!(result_of(&evs).map(|r| (r.0, r.2)), Some((true, "sandbox denied".into())));
    // not signed in: the sign-in line, which names `codex login`
    let evs = feed_codex(&[failed(json!({"message": "Not logged in: run `codex login`", "codexErrorInfo": "unauthorized"}))]);
    let (is_error, _, text, ..) = result_of(&evs).unwrap();
    assert!(is_error && text.contains("codex login"), "{text}");
    assert_eq!(text, gizai_agents::wires::codex::sign_in_line());
    // Stop: the turn was interrupted
    let evs = feed_codex(&[note("turn/completed", json!({"turn": {"id": "turn_1", "status": "interrupted"}}))]);
    assert_eq!(result_of(&evs).map(|r| (r.0, r.1)), Some((true, "cancelled".into())));
    // nothing after the thread: no result (the exit code tells)
    assert_eq!(result_of(&feed_codex(&[])), None);
}

#[test]
fn plain_text_output_is_shown_and_its_end_is_the_result() {
    let evs = feed(Kind::Other, &[
        "\u{1b}[32mStarting\u{1b}[0m",
        "",
        "working 10%\rworking 100%",
        "GIZAI_RESULT: {\"outcome\":\"ready_for_testing\",\"summary\":\"s\",\"issues\":[]}",
    ]);
    assert_eq!(evs[..3], [RunEvent::Text { text: "Starting".into() }, RunEvent::Text { text: "working 100%".into() },
        RunEvent::Text { text: "GIZAI_RESULT: {\"outcome\":\"ready_for_testing\",\"summary\":\"s\",\"issues\":[]}".into() }]);
    let (is_error, _, text, ..) = result_of(&evs).unwrap();
    assert!(!is_error && text.starts_with("Starting") && text.ends_with("\"issues\":[]}"), "{text}");
    assert_eq!(cli::plain("\u{1b}[1;31mred\u{1b}[0m\ttab\u{7}"), "red\ttab");
}

#[test]
fn a_long_plain_text_run_keeps_the_end_where_the_result_line_is() {
    let mut p = Parser::new(Kind::Other);
    let line = "é".repeat(500);
    for _ in 0..400 {
        p.line(&line);
    }
    p.line("GIZAI_RESULT: {\"outcome\":\"ready_for_testing\"}");
    let evs = p.finish();
    let (_, _, text, ..) = result_of(&evs).unwrap();
    assert!(text.len() <= 32 * 1024 && text.ends_with("{\"outcome\":\"ready_for_testing\"}"), "{}", text.len());
}

#[test]
fn a_finished_runs_log_is_read_with_its_clis_parser() {
    // Claude Code's logs have no header: read as before
    let claude = r#"{"type":"system","subtype":"init","session_id":"S","model":"opus"}"#;
    assert_eq!(cli::parse_log(claude), [RunEvent::Init { session_id: "S".into(), model: "opus".into() }]);
    // other CLIs: Gizai's header line names the kind
    let header = cli::log_header(Kind::Codex);
    assert!(header.contains("gizai_cli") && header.contains("codex"), "{header}");
    // HT-108: Codex's app server, read again as its wire reads it, without writing anything
    let log = format!("{header}\n{}\n{}\n{}\n", json!({"id": ID_INITIALIZE, "result": {"userAgent": "hersir/0.175.0 (Fake; x86_64) fake"}}),
                      json!({"id": ID_START, "result": {"thread": {"id": "T"}, "model": "gpt-5-codex"}}),
                      note("turn/completed", json!({"threadId": "T", "turn": {"id": "turn_1", "status": "failed", "error": {"message": "boom"}}})));
    let evs = cli::parse_log(&log);
    assert_eq!(evs[0], RunEvent::Init { session_id: "T".into(), model: "gpt-5-codex".into() });
    assert_eq!(result_of(&evs).map(|r| (r.0, r.2)), Some((true, "boom".into())), "{evs:?}");
    // HT-108: the log of a card's run on Codex from before, on `codex exec --json`, reads as plain text: it still shows what Codex wrote
    let old = r#"{"type":"thread.started","thread_id":"T"}"#;
    let evs = cli::parse_log(&format!("{header}\n{old}\n{}\n", r#"{"type":"turn.completed","usage":{"input_tokens":1,"output_tokens":2}}"#));
    assert_eq!(evs[0], RunEvent::Text { text: old.into() }, "{evs:?}");
    assert!(!evs.iter().any(|e| matches!(e, RunEvent::Init { .. })), "{evs:?}");
    let evs = cli::parse_log(&format!("{}\nhello\n", cli::log_header(Kind::Other)));
    assert_eq!(evs[0], RunEvent::Text { text: "hello".into() });
    // HT-99: a kind Hersir no longer has (an older run's log) reads as plain text, so the log still shows what it wrote
    let evs = cli::parse_log("{\"type\":\"gizai_cli\",\"kind\":\"gone\"}\nhello\n");
    assert_eq!(evs[0], RunEvent::Text { text: "hello".into() });
    assert!(cli::parse_log("").is_empty());
}

#[test]
fn every_cli_gets_the_runs_temp_folder_as_tmpdir_tmp_and_temp_after_its_own_environment() {
    // GA-48: the CLI's own lines first, then the temp folder, so a CLI's TMPDIR line can't send the run back to /tmp
    let temp = "/w/KADE-1/.gizai-tmp";
    let want: Vec<(String, String)> = ["TMPDIR", "TMP", "TEMP"].iter().map(|k| (k.to_string(), temp.to_string())).collect();
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Other] {
        let mut s = spec(kind, "");
        s.env.push(("TMPDIR".into(), "/tmp".into()));
        // GA-85: Claude Code also gets its own memory off, after the CLI's own lines; the others nothing more
        let own: Vec<(String, String)> = s.env.iter().cloned()
            .chain((kind == Kind::ClaudeCode).then(|| ("CLAUDE_CODE_DISABLE_AUTO_MEMORY".to_string(), "1".to_string()))).collect();
        let e = cli::task_exec(&s, &TaskRun { temp_dir: Some(temp.into()), ..run() });
        assert_eq!(&e.env[..own.len()], &own[..], "{kind:?}: the CLI's own lines stay");
        assert_eq!(&e.env[own.len()..], &want[..], "{kind:?}");
        // without a temp folder (Gizai couldn't make it), the environment is the CLI's own
        assert_eq!(cli::task_exec(&s, &run()).env, own, "{kind:?}");
    }
}

#[test]
fn every_cli_gets_the_git_settings_of_its_own_push_after_its_own_environment_and_the_temp_folder() {
    // GA-92: the CLI's own lines first (a GIT_CONFIG_COUNT of its own is overruled), then TMPDIR, TMP and TEMP, then git's
    let temp = "/w/KADE-1/.gizai-tmp";
    let settings = vec![("url.git@github.com:acme/shop.git.pushInsteadOf".to_string(), "https://github.com/acme/shop".to_string()),
                        ("credential.https://github.com.helper".to_string(), String::new()),
                        ("credential.https://github.com.helper".to_string(), "!'/opt/g h/gh' auth git-credential".to_string())];
    let git: Vec<(String, String)> = [("GIT_CONFIG_COUNT", "3"),
        ("GIT_CONFIG_KEY_0", "url.git@github.com:acme/shop.git.pushInsteadOf"), ("GIT_CONFIG_VALUE_0", "https://github.com/acme/shop"),
        ("GIT_CONFIG_KEY_1", "credential.https://github.com.helper"), ("GIT_CONFIG_VALUE_1", ""),
        ("GIT_CONFIG_KEY_2", "credential.https://github.com.helper"), ("GIT_CONFIG_VALUE_2", "!'/opt/g h/gh' auth git-credential")]
        .iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let temps: Vec<(String, String)> = ["TMPDIR", "TMP", "TEMP"].iter().map(|k| (k.to_string(), temp.to_string())).collect();
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Other] {
        let mut s = spec(kind, "");
        s.env.push(("GIT_CONFIG_COUNT".into(), "0".into()));
        for resume in [false, true] {
            let r = TaskRun { temp_dir: Some(temp.into()), git_config: settings.clone(), resume, ..run() };
            let e = cli::task_exec(&s, &r);
            let n = e.env.len();
            assert_eq!(&e.env[n - git.len()..], &git[..], "{kind:?} resume={resume}");
            assert_eq!(&e.env[n - git.len() - 3..n - git.len()], &temps[..], "{kind:?}");
            assert_eq!(&e.env[..s.env.len()], &s.env[..], "{kind:?}: the CLI's own lines stay first");
            assert!(!e.args.iter().any(|a| a.contains("shell_environment_policy")), "{kind:?}: {:?}", e.args);
            if kind == Kind::Codex {
                // Codex also gets them in its shell environment policy (HT-108: dotted keys of the thread's `config` on its app
                // server, JSON strings), on a new thread and on the one it resumes
                let q = codex_requests(&r);
                let thread = params(&q, if resume { "thread/resume" } else { "thread/start" });
                let policy: BTreeMap<String, Value> = thread["config"].as_object().unwrap_or_else(|| panic!("no config: {thread}")).iter()
                    .filter(|(k, _)| k.starts_with("shell_environment_policy.")).map(|(k, v)| (k.clone(), v.clone())).collect();
                let want: BTreeMap<String, Value> = git.iter().map(|(k, v)| (format!("shell_environment_policy.set.{k}"), json!(v))).collect();
                assert_eq!(policy, want, "resume={resume}");
                assert_eq!(e.args, ["app-server"], "not one -c");
                if resume {
                    assert_eq!(params(&q, "thread/resume")["threadId"], "S-1");
                }
            }
        }
        // no settings (no link, or Push over HTTPS without gh): nothing of git's is added
        let r = TaskRun { temp_dir: Some(temp.into()), ..run() };
        let e = cli::task_exec(&s, &r);
        assert_eq!(e.env.iter().filter(|(k, _)| k.starts_with("GIT_CONFIG_")).count(), 1, "{kind:?}: only the CLI's own line: {:?}", e.env);
        assert!(!e.args.iter().any(|a| a.contains("shell_environment_policy")), "{kind:?}");
        if kind == Kind::Codex {
            let all = serde_json::to_string(&codex_requests(&r)).unwrap();
            assert!(!all.contains("shell_environment_policy"), "{all}");
        }
    }
}

#[test]
fn claude_codes_refusals_show_as_they_happen_with_their_reason_and_the_result_line_adds_only_new_ones() {
    let lines: Vec<&str> = include_str!("../fixtures/run-refused.jsonl").lines().collect();
    let refused = |evs: &[RunEvent]| -> Vec<(String, String, String)> {
        evs.iter().filter_map(|e| match e {
            RunEvent::Refused { tool, input, reason } => Some((tool.clone(), input.clone(), reason.clone())),
            _ => None,
        }).collect()
    };
    let evs = feed(Kind::ClaudeCode, &lines);
    let got = refused(&evs);
    assert_eq!(got.iter().map(|(t, i, _)| (t.as_str(), i.as_str())).collect::<Vec<_>>(), [
        ("Bash", "cat <<EOF\nhello\nEOF"), ("Bash", "ls /tmp"), ("Bash", "git status --short > /tmp/ga48-check-b.txt"),
        ("Write", "/tmp/ga48-check-write.txt")]);
    assert_eq!(got[0].2, "Heredoc with unquoted delimiter undergoes shell expansion");
    assert_eq!(got[3].2, "Path is outside allowed working directories", "decision_reason before the message");
    assert!(got[1].2.starts_with("ls in '/tmp' was blocked"), "only a message: {}", got[1].2);
    // each one where it happened: right after the call that asked for it
    let at = evs.iter().position(|e| matches!(e, RunEvent::Refused { .. })).unwrap();
    assert!(matches!(&evs[at - 1], RunEvent::ToolUse { name, summary } if name == "Bash" && summary.contains("cat <<EOF")), "{:?}", &evs[at - 1]);
    assert!(matches!(evs.last(), Some(RunEvent::Result { is_error: false, .. })), "{:?}", evs.last());

    // stopped before its result line (Stop, a limit): the refusals so far stay
    assert_eq!(refused(&feed(Kind::ClaudeCode, &lines[..lines.len() - 1])), got);
    // only the result line (no permission_denied lines): every denial, without a reason
    let only = refused(&feed(Kind::ClaudeCode, &[lines[lines.len() - 1]]));
    assert_eq!(only.iter().map(|(t, i, r)| (t.as_str(), i.as_str(), r.as_str())).collect::<Vec<_>>(), [
        ("Bash", "cat <<EOF\nhello\nEOF", ""), ("Bash", "ls /tmp", ""), ("Bash", "git status --short > /tmp/ga48-check-b.txt", ""),
        ("Write", "/tmp/ga48-check-write.txt", "")]);
    // a log read back gives the same as the live run
    assert_eq!(refused(&cli::parse_log(include_str!("../fixtures/run-refused.jsonl"))), got);
}
