// Linux and macOS only: the turns run a Python script (and a board check a node script) as a fake Claude Code.
#![cfg(unix)]
//! HT-17 QA: the Chief and the Coordinators answer on your CLI's own setup, end to end with the fake Claude Code (never
//! the real one).
//! - The Chief's command line, and a Coordinator's, never holds `--permission-mode`, `--strict-mcp-config`,
//!   `--setting-sources`, `--dangerously-skip-permissions`, `--tools`, `--restricted`, `--permission-prompts`,
//!   `--disable-slash-commands` or the hook switch; it keeps `--allowedTools=mcp__hersir`, the model and effort, the session
//!   flags, `--append-system-prompt`, `--add-dir` read only, Claude Code's memory off, and asks through stdio. Its
//!   `--mcp-config` names `hersir` and no other server, also with the Chief's own servers and Web on in its form. A
//!   Coordinator's turn reads only its own project's code copy.
//! - A question of the Chief's CLI waits under Waiting for you ("The Chief asks to run a command", `npm test`), and Allow,
//!   Always allow and Deny each reach the CLI as Claude Code's control_response (Always allow with the CLI's own
//!   suggestions), with a line in the chat. The same for a Coordinator's, with its project's key, its line in the main chat.
//! - A question nobody answers is denied "No answer in time"; when that is, by default.
//! - A board check and the Chief's look at an agent's question deny at once and say so in their summary.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::model::*;
use gizai_core::{chat, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::asks::{self, Asks};
use gizai_lib::waiting::{self, Waiting};
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
/// fake-claude.sh: with --permission-prompt-tool stdio it is fake-claude-ask.cjs, which asks for Write.
const ASKING_FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const MIN: i64 = 60_000;

/// Flags Hersir no longer gives the Chief's or a Coordinator's CLI: your own setup decides.
const NEVER: &[&str] = &["--permission-mode", "--strict-mcp-config", "--setting-sources", "--dangerously-skip-permissions", "--tools",
                         "--restricted", "--permission-prompts", "--disable-slash-commands", "--settings"];

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

fn git_repo(dir: &Path, name: &str) -> PathBuf {
    let d = dir.join(name);
    std::fs::create_dir_all(&d).unwrap();
    let git = |args: &[&str]| assert!(Command::new("git").args(["-c", "user.name=QA", "-c", "user.email=qa@example.com", "-c", "init.defaultBranch=main"])
        .args(args).current_dir(&d).status().unwrap().success(), "git {args:?}");
    git(&["init", "-q"]);
    std::fs::write(d.join("README.md"), format!("{name}\n")).unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    d
}

struct T {
    st: AppState,
    /// The Chief's agent id.
    chief: String,
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, a Chief on Opus with high effort, Hersir's MCP server and the main chat.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), model: Some("claude-opus-4-1".into()),
        effort: Some("high".into()), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    app_chat::main_chat(&st).unwrap();
    T { st, chief, dir, _server: server }
}

impl T {
    fn main(&self) -> String {
        app_chat::main_chat(&self.st).unwrap().id
    }
    /// What the fake Claude Code was started with, oldest first: {argv, prompt, auto_memory, servers, …}.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// The answers the fake read on stdin, oldest first: {request_id, tool, line}.
    fn answers(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-answers.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// The `permission` entries under Waiting for you.
    fn asks(&self) -> Vec<Waiting> {
        waiting::entries(&self.st, true).unwrap().into_iter().filter(|w| w.kind == "permission").collect()
    }
    /// Waits (at most 20 s) until a question of the CLI waits for you, and returns it.
    async fn asked(&self) -> Waiting {
        let t0 = Instant::now();
        loop {
            if let Some(w) = self.asks().into_iter().next() {
                return w;
            }
            assert!(t0.elapsed() < Duration::from_secs(20), "no question came under Waiting for you");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    /// The chat's note lines on answered questions: (text, answer, project key).
    fn permission_lines(&self, thread: &str) -> Vec<(String, String, Option<String>)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter()
            .filter(|m| m.role == "system" && m.meta.as_ref().is_some_and(|x| x["kind"] == "permission"))
            .map(|m| { let x = m.meta.unwrap(); (m.body_md.unwrap_or_default(), x["answer"].as_str().unwrap_or_default().to_string(), x["project"].as_str().map(str::to_string)) })
            .collect()
    }
    fn last_agent_text(&self, thread: &str) -> String {
        chat::messages(&self.st.db, thread).unwrap().into_iter().rev().find(|m| m.role == "agent").and_then(|m| m.body_md).unwrap_or_default()
    }
}

fn argv_of(call: &Value) -> Vec<String> {
    serde_json::from_value(call["argv"].clone()).unwrap()
}

fn flag<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1)).map(String::as_str)
}

/// The command line of a turn on your CLI's own setup: none of `NEVER`, and what it keeps.
fn assert_own_setup(call: &Value, what: &str) {
    let argv = argv_of(call);
    for f in NEVER {
        assert!(!argv.iter().any(|a| a == f || a.starts_with(&format!("{f}="))), "{what}: {f} in {argv:?}");
    }
    assert!(!argv.iter().any(|a| a.contains("disableAllHooks")), "{what}: {argv:?}");
    // Hersir's own tools need no question, and nothing else is allowed or named by Hersir
    assert_eq!(argv.iter().filter(|a| a.starts_with("--allowedTools")).collect::<Vec<_>>(), ["--allowedTools=mcp__hersir"], "{what}: {argv:?}");
    assert_eq!(argv.iter().filter(|a| *a == "--mcp-config").count(), 1, "{what}: {argv:?}");
    assert_eq!(call["servers"], json!(["hersir"]), "{what}: the MCP config names hersir and no other");
    // kept: model, effort, the session, the prompt, the stream, and it asks through stdio
    assert_eq!((flag(&argv, "--model"), flag(&argv, "--effort")), (Some("claude-opus-4-1"), Some("high")), "{what}: {argv:?}");
    assert!(argv.contains(&"--session-id".to_string()) || argv.contains(&"--resume".to_string()), "{what}: {argv:?}");
    assert!(flag(&argv, "--append-system-prompt").is_some_and(|s| s.contains(gizai_agents::mcp_run::UNTRUSTED)), "{what}: {argv:?}");
    assert_eq!((flag(&argv, "--input-format"), flag(&argv, "--permission-prompt-tool")), (Some("stream-json"), Some("stdio")), "{what}: {argv:?}");
    assert!(argv.contains(&"--include-partial-messages".to_string()), "{what}: {argv:?}");
    // Claude Code's own memory stays off (A7)
    assert_eq!(call["auto_memory"], "1", "{what}");
}

// ---- the command line ----

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_command_line_holds_none_of_hersirs_rules_and_its_mcp_config_names_only_hersir() {
    let t = setup().await;
    let st = &t.st;
    // the Chief's own MCP server as Hersir kept it before HT-20, Web on in its form, and a folder that is read and change:
    // none of it changes this
    gizai_core::settings::set(&st.db, "mcp_servers", &serde_json::json!([{"id": "s-otus", "name": "otus", "transport": "stdio", "command": "otus-mcp"}])).unwrap();
    st.db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1",
                         rusqlite::params![t.chief, serde_json::json!({"mcp": [{"serverId": "s-otus", "on": true, "toolsOff": [], "trusted": true}]}).to_string()])?;
        Ok(())
    }).unwrap();
    gizai_lib::cli_tools::save(st, &t.chief, gizai_core::cli_tools::CliTools { web_search: true, web_fetch: true, ..Default::default() }).unwrap();
    let out = t.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let m = team::agent(&st.db, &t.chief).unwrap();
    team::update_agent(&st.db, &st.you_id, &t.chief, AgentInput { name: m.name, role_key: m.role_key, chat_enabled: Some(true),
        model: m.model, effort: m.effort, folders: Some(vec![gizai_core::folders::Folder { path: out.display().to_string(), access: "change".into() }]),
        ..Default::default() }).unwrap();

    let (thread, done) = app_chat::send(st, None, "hello".into(), None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = t.calls().pop().unwrap();
    assert_own_setup(&call, "the Chief's first turn");
    let argv = argv_of(&call);
    // HT-46: the Chief's chat turn reads no folder: its folder isn't added, and no rule names it
    let real = out.canonicalize().unwrap().display().to_string();
    assert_eq!(flag(&argv, "--add-dir"), None, "{argv:?}");
    assert!(!argv.iter().any(|a| a.contains(&real)), "{argv:?}");
    assert!(chat::messages(&st.db, &thread).unwrap().iter().all(|m| m.role != "system"), "nothing said about otus");

    // the next turn resumes its session, on the same setup
    let (_, done) = app_chat::send(st, Some(thread), "and now?".into(), None).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
    let call = t.calls().pop().unwrap();
    assert!(argv_of(&call).contains(&"--resume".to_string()), "{call}");
    assert_own_setup(&call, "the Chief's next turn");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_turn_gets_the_same_command_line_with_only_its_own_projects_code_copy() {
    let t = setup().await;
    let st = &t.st;
    let (ht_repo, ga_repo) = (git_repo(t.dir.path(), "ht-repo"), git_repo(t.dir.path(), "ga-repo"));
    // HT-22: a Coordinator on Default runs on the Coordinators' line of Settings → Defaults: here the Chief's model and effort
    gizai_core::runs_on::set_defaults(&st.db, &st.you_id, gizai_core::runs_on::Defaults { coordinators: gizai_core::runs_on::RunsOn {
        cli: "claude_code".into(), model: Some("claude-opus-4-1".into()), effort: Some("high".into()) }, ..Default::default() }).unwrap();
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Project HT".into(), key: "HT".into(),
        repo_path: Some(ht_repo.display().to_string()), ..Default::default() }).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Project GA".into(), key: "GA".into(),
        repo_path: Some(ga_repo.display().to_string()), ..Default::default() }).unwrap();
    gizai_lib::code::before_turn(st, "warm-up").await;
    let (ht_copy, ga_copy) = (gizai_lib::code::dir_of(st, "HT").display().to_string(), gizai_lib::code::dir_of(st, "GA").display().to_string());

    let sent = gizai_lib::coordinator::send(st, &ht, "What is in HT's README?", &t.chief).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = t.calls().pop().unwrap();
    // the Coordinator's model and effort are the Coordinators' line (HT-22; HT-44 gave it the Chief's)
    assert_own_setup(&call, "HT's Coordinator");
    let argv = argv_of(&call);
    assert!(flag(&argv, "--append-system-prompt").unwrap().contains("the Coordinator of HT"), "this is HT's Coordinator: {argv:?}");
    let at = argv.iter().position(|a| a == "--add-dir").expect("its code copy");
    let dirs: Vec<&String> = argv[at + 1..].iter().take_while(|a| !a.starts_with("--")).collect();
    assert_eq!(dirs, [&ht_copy], "only HT's copy, never GA's ({ga_copy}): {argv:?}");
    assert_eq!(argv.iter().find_map(|a| a.strip_prefix("--disallowedTools=")), Some(format!("Edit(/{ht_copy}/**),Write(/{ht_copy}/**)").as_str()),
               "read only: {argv:?}");
}

// ---- the Chief's questions ----

#[tokio::test(flavor = "multi_thread")]
async fn a_question_of_the_chiefs_cli_waits_for_you_and_allow_always_allow_and_deny_each_reach_the_cli() {
    let t = setup().await;
    let st = &t.st;
    let main = t.main();
    let input = json!({"command": "npm test", "description": "Run the tests"});
    let suggestions = json!([{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}], "behavior": "allow", "destination": "localSettings"}]);
    let cases = [
        ("allow", "Bash: allowed", "You allowed the Chief to run `npm test`"),
        ("always", "Bash: allowed always", "You always allowed the Chief to run `npm test`"),
        ("deny", "Bash: denied (The user denied this in Hersir's chat. Go on without it.)", "You didn't allow the Chief to run `npm test`"),
    ];
    for (n, (answer, cli_says, line)) in cases.iter().enumerate() {
        let (thread, done) = app_chat::send(st, None, "Run the tests\nFAKE_ASK Bash".into(), None).await.unwrap();
        assert_eq!(thread, main, "the main chat");
        let w = t.asked().await;
        // the block under Waiting for you, as HT-12's contract has a permission entry: permission:<run id>:<request id>,
        // the run being this chat answer
        let run_id = w.id.strip_prefix("permission:").and_then(|r| r.strip_suffix(":fake-ask-1")).unwrap_or_else(|| panic!("{w:?}")).to_string();
        let run = core_runs::get(&st.db, &run_id).unwrap();
        assert_eq!((run.trigger.as_str(), run.status.as_str()), ("chat", "running"), "{answer}");
        assert_eq!(w.title, "The Chief asks to run a command");
        assert_eq!(w.commands, Some(vec!["npm test".to_string()]));
        assert!(w.project.is_none() && w.card.is_none() && w.text.is_none(), "{w:?}");
        assert_eq!(waiting::count(st).unwrap(), 1, "the count has it");
        assert!(waiting::answer_permission(st, &run_id, "fake-ask-1", "maybe").is_err(), "only allow, always or deny");
        assert!(waiting::answer_permission(st, &run_id, "fake-ask-9", answer).is_err(), "no such question");

        waiting::answer_permission(st, &run_id, "fake-ask-1", answer).unwrap();
        assert!(t.asks().is_empty(), "{answer}: it waits no more");
        assert_eq!(waiting::answer_permission(st, &run_id, "fake-ask-1", answer).unwrap_err(), "This question was answered already");
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        assert!(waiting::answer_permission(st, &run_id, "fake-ask-1", answer).unwrap_err().contains("ended"), "the answer has ended");

        // what the CLI read on its stdin
        let got = t.answers();
        assert_eq!(got.len(), n + 1);
        let sent: Value = serde_json::from_str(got[n]["line"].as_str().unwrap()).unwrap();
        assert_eq!((sent["type"].as_str(), sent["response"]["subtype"].as_str(), sent["response"]["request_id"].as_str()),
                   (Some("control_response"), Some("success"), Some("fake-ask-1")), "{sent}");
        let res = &sent["response"]["response"];
        match *answer {
            "allow" => assert_eq!(res, &json!({"behavior": "allow", "updatedInput": input}), "{answer}"),
            "always" => assert_eq!(res, &json!({"behavior": "allow", "updatedInput": input, "updatedPermissions": suggestions}), "{answer}"),
            _ => assert_eq!(res, &json!({"behavior": "deny", "message": asks::DENIED}), "{answer}"),
        }
        assert!(t.last_agent_text(&main).starts_with(cli_says), "{answer}: {}", t.last_agent_text(&main));
        // the line that stays in the chat
        let lines = t.permission_lines(&main);
        assert_eq!(lines.len(), n + 1, "{lines:?}");
        let said = match *answer { "allow" => "allow", "always" => "always", _ => "deny" };
        assert_eq!(lines[n], (line.to_string(), said.to_string(), None));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_nobody_answers_is_denied_no_answer_in_time() {
    let t = setup().await;
    let st = &t.st;
    st.chat.asks.set_wait(Duration::from_millis(400));
    let main = t.main();
    let (_, done) = app_chat::send(st, None, "Read the docs\nFAKE_ASK WebFetch".into(), None).await.unwrap();
    let w = t.asked().await;
    assert_eq!(w.title, "The Chief asks to use WebFetch");
    assert_eq!((w.text.as_deref(), w.commands.as_ref()), (Some("WebFetch https://docs.rs"), None), "what for, not a command");
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(t.asks().is_empty());
    let line: Value = serde_json::from_str(t.answers()[0]["line"].as_str().unwrap()).unwrap();
    assert_eq!(line["response"]["response"], json!({"behavior": "deny", "message": asks::NO_ANSWER}));
    assert!(asks::NO_ANSWER.starts_with("No answer in time"));
    assert_eq!(t.permission_lines(&main), [("No answer in time, so the Chief didn't get to use WebFetch https://docs.rs".to_string(), "no_answer".to_string(), None)]);
}

#[test]
fn by_default_a_question_is_denied_a_minute_before_the_answers_time_limit_or_a_quarter_of_it_when_shorter() {
    let asks = Asks::default();
    let started = tokio::time::Instant::now();
    assert_eq!(asks.deadline(started, Duration::from_secs(20 * 60)), started + Duration::from_secs(19 * 60));
    assert_eq!(asks.deadline(started, Duration::from_secs(120)), started + Duration::from_secs(90), "a quarter of 2 min is 30 s");
    assert_eq!(asks::BEFORE_LIMIT, Duration::from_secs(60));
}

// ---- a Coordinator's questions ----

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_question_waits_in_the_main_chat_with_its_projects_key_and_each_answer_reaches_its_cli() {
    let t = setup().await;
    let st = &t.st;
    let main = t.main();
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Project HT".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let cases = [
        ("allow", "Bash: allowed", "You allowed HT's Coordinator to run `npm test`"),
        ("always", "Bash: allowed always", "You always allowed HT's Coordinator to run `npm test`"),
        ("deny", "Bash: denied (The user denied this in Hersir's chat. Go on without it.)", "You didn't allow HT's Coordinator to run `npm test`"),
    ];
    for (n, (answer, cli_says, line)) in cases.iter().enumerate() {
        let sent = gizai_lib::coordinator::send(st, &ht, "Run HT's tests\nFAKE_ASK Bash", &t.chief).await.unwrap();
        assert_ne!(sent.thread_id, main, "the Coordinator's own thread");
        let w = t.asked().await;
        let run_id = w.id.strip_prefix("permission:").and_then(|r| r.split_once(':')).map(|(r, q)| { assert_eq!(q, "fake-ask-1"); r.to_string() }).unwrap();
        assert_eq!(w.title, "HT's Coordinator asks to run a command", "its project's key");
        assert_eq!(w.project.as_ref().map(|p| (p.id.as_str(), p.name.as_str())), Some((ht.as_str(), "Project HT")));
        assert_eq!(w.commands, Some(vec!["npm test".to_string()]));
        // the status bar counts it as an ask of HT's
        assert_eq!(waiting::per_project(&waiting::entries(st, false).unwrap()).get(&ht).map(|w| w.asks), Some(1));

        waiting::answer_permission(st, &run_id, "fake-ask-1", answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        let got: Value = serde_json::from_str(t.answers()[n]["line"].as_str().unwrap()).unwrap();
        let behavior = if *answer == "deny" { "deny" } else { "allow" };
        assert_eq!(got["response"]["response"]["behavior"], behavior, "{answer}: {got}");
        assert_eq!(got["response"]["response"].get("updatedPermissions").is_some(), *answer == "always", "{answer}: {got}");
        assert!(t.last_agent_text(&sent.thread_id).starts_with(cli_says), "{answer}: {}", t.last_agent_text(&sent.thread_id));
        // the line goes in the main chat, where Waiting for you is, not in the Coordinator's thread
        let lines = t.permission_lines(&main);
        assert_eq!(lines.len(), n + 1, "{lines:?}");
        assert_eq!((lines[n].0.as_str(), lines[n].2.as_deref()), (*line, Some("HT")));
        assert!(t.permission_lines(&sent.thread_id).is_empty());
    }
}

// ---- runs nobody watches ----

#[tokio::test(flavor = "multi_thread")]
async fn a_board_check_denies_what_its_cli_asks_at_once_and_its_summary_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &ASKING_FAKE.to_string()).unwrap();
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(15), ..Default::default() }).unwrap();
    let _server = mcp::start(&st).unwrap();
    let t0 = gizai_core::ids::now_ms();
    assert!(gizai_lib::board::tick(&st, t0).await.is_none(), "an empty board");
    let todo = team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == "ready").unwrap().id;
    tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.clone(), title: "Export invoices".into(), state_id: Some(todo), ..Default::default() }).unwrap();
    let h = gizai_lib::board::tick(&st, t0 + 15 * MIN).await.expect("a check started");
    let s = tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let summary = s.summary.clone().unwrap_or_default();
    // the CLI read Deny at once, with why
    assert!(summary.starts_with(&format!("Write: denied ({})", asks::UNWATCHED)), "{summary}");
    let note = summary.rsplit("\n\n").next().unwrap();
    assert!(note.starts_with("Denied at once, as nobody watches this run: use Write ") && note.ends_with("fake-ask.txt."), "{summary}");
    // HT-47: the check is KADE's Coordinator's (the check made it), not the Chief's
    let coordinator = gizai_core::coordinator::of(&st.db, &project).unwrap().expect("KADE's Coordinator");
    assert!(core_runs::list_for_agent(&st.db, &lead, 10).unwrap().iter().all(|r| r.trigger != "board_check"));
    let run = core_runs::list_for_agent(&st.db, &coordinator.actor_id, 10).unwrap().into_iter().find(|r| r.trigger == "board_check").unwrap();
    assert_eq!(run.summary_md.as_deref(), Some(summary.as_str()), "the run keeps it");
    assert!(waiting::entries(&st, true).unwrap().iter().all(|w| w.kind != "permission"), "nothing waits for you");
    let file = note.strip_prefix("Denied at once, as nobody watches this run: use Write ").and_then(|p| p.strip_suffix('.')).unwrap();
    assert!(Path::new(file).is_absolute() && !Path::new(file).exists(), "Write didn't run: {file}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_look_at_an_agents_question_denies_what_its_cli_asks_at_once_and_its_summary_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &ASKING_FAKE.to_string()).unwrap();
    let repo = git_repo(tmp.path(), "repo");
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let (_, be) = team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    let asked = core_runs::create(&st.db, &be.actor_id, &task, "backend", "S1", "/tmp", "/tmp", "b", "/tmp/a.jsonl").unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let _server = mcp::start(&st).unwrap();
    let agent = team::agent(&st.db, &lead).unwrap();
    let q = tokio::time::timeout(Duration::from_secs(30), app_chat::question_once(&st, &agent, &asked, "The agent asks: CSV or JSON?"))
        .await.expect("the look ended");
    assert_eq!(q.status, "succeeded", "{:?}", q.error);
    assert!(q.text.starts_with(&format!("Write: denied ({})", asks::UNWATCHED)), "{}", q.text);
    let summary = core_runs::get(&st.db, &q.run_id).unwrap().summary_md.unwrap_or_default();
    let note = summary.rsplit("\n\n").next().unwrap();
    assert!(note.starts_with("Denied at once, as nobody watches this run: use Write ") && note.ends_with("fake-ask.txt."), "{summary}");
    assert!(waiting::entries(&st, true).unwrap().iter().all(|w| w.kind != "permission"), "nothing waits for you");
}
