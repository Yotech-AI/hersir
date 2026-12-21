// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
// Agents on Codex, another coding CLI or a second account (GA-3), run end to end with a fake CLI
// (crates/gizai-agents/tests/fake-cli.sh; HT-108: Codex is the fake of its app server, `fake_codex`), never the real ones.
use gizai_core::clis::Cli;
use gizai_core::model::{AgentInput, TaskPatch};

use crate::fake_codex::{self, FAKE_CODEX};

const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git_repo(dir: &std::path::Path) -> std::path::PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// Adds a CLI in Settings → Coding CLIs and returns its id.
fn add_cli(st: &gizai_lib::AppState, name: &str, kind: &str, command: &str, env: &[&str], args: &str) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.iter().map(|e| e.to_string()).collect(),
                    args: args.into(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

/// The backend agent of `test_task`, moved to the CLI `cli`.
fn put_agent_on(st: &gizai_lib::AppState, cli: &str, extra: AgentInput) -> String {
    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: cli.into(), ..extra }).unwrap();
    agent.actor_id
}

/// HT-21: the permission mode and allowed commands of an agent saved before HT-21 (the columns stay; nothing reads them).
fn saved_before_ht21(st: &gizai_lib::AppState, agent: &str, mode: &str, tools_json: &str) {
    st.db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET permission_mode=?2, allowed_tools_json=?3 WHERE actor_id=?1",
            rusqlite::params![agent, mode, tools_json])?;
        Ok(())
    }).unwrap();
}

/// Makes In progress Manual. A run stopped at a limit, or one that ended without a result, leaves its card there,
/// assigned to its agent: in an Auto column the queue would start the card again on its own as the run ends, and these
/// tests Continue it by hand.
fn in_progress_manual(st: &gizai_lib::AppState) {
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    let state = gizai_core::team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == "in_progress").unwrap().id;
    gizai_core::columns::set_column(&st.db, &st.you_id, &state, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
}

fn describe(st: &gizai_lib::AppState, task: &str, text: &str) {
    gizai_core::tasks::update(&st.db, &st.you_id, task, TaskPatch { description_md: Some(text.into()), ..Default::default() }).unwrap();
}

fn stderr_of(run: &gizai_core::model::Run) -> String {
    std::fs::read_to_string(std::path::Path::new(&run.log_path).with_extension("stderr.log")).unwrap()
}

/// HT-108: a card's run on Codex goes through Codex's app server: `codex app-server` without one `-c`, the prompt through the wire,
/// what its sandbox doesn't allow asks in the chat (`approvalPolicy: "on-request"`), the `workspace-write` sandbox with the run's
/// writable roots and the network, and the push's git settings in Codex's shell environment.
#[tokio::test]
async fn a_codex_agent_runs_on_codexs_app_server_and_moves_the_card() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let fake = fake_codex::folder(tmp.path());
    let codex = add_cli(&st, "Codex (2nd account)", "codex", FAKE_CODEX, &[&fake_codex::dir_line(&fake), "FAKE_ACCOUNT=~/.codex-2", "FAKE_TOOLS=2"], "");
    put_agent_on(&st, &codex, AgentInput { model: Some("gpt-5-codex".into()), effort: Some("high".into()), ..Default::default() });

    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref(), s.error.as_deref()), ("succeeded", Some("ready_for_testing"), None));
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(codex.as_str()), "the run records its CLI");
    let call = fake_codex::last(&fake);
    let thread = call["thread"].as_str().expect("the fake's thread").to_string();
    assert_eq!(run.session_id.as_deref(), Some(thread.as_str()), "Codex's thread id is the session Continue resumes");
    assert_eq!((run.cost_usd_micros, run.input_tokens, run.output_tokens), (0, 1000, 100), "Codex reports tokens, not cost");

    let err = stderr_of(&run);
    assert!(err.contains("argv: app-server\n"), "Codex's app server, and not one -c: {err}");
    let start = fake_codex::request(&call, "thread/start");
    assert_eq!(start["approvalPolicy"], "on-request", "what the sandbox doesn't allow asks in the chat: {start}");
    assert_eq!(start["sandbox"], "workspace-write", "{start}");
    assert_eq!(start["model"], "gpt-5-codex", "{start}");
    assert_eq!(start["config"]["web_search"], "disabled", "{start}");
    // its commits make no rr-cache in the git folder
    assert_eq!((start["config"]["shell_environment_policy.set.GIT_CONFIG_KEY_0"].as_str(), start["config"]["shell_environment_policy.set.GIT_CONFIG_VALUE_0"].as_str()),
               (Some("rerere.enabled"), Some("false")), "{start}");
    let turn = fake_codex::request(&call, "turn/start");
    assert_eq!(turn["effort"], "high", "{turn}");
    assert_eq!((turn["sandboxPolicy"]["type"].as_str(), turn["sandboxPolicy"]["networkAccess"].as_bool()), (Some("workspaceWrite"), Some(true)), "{turn}");
    let common = std::fs::canonicalize(repo.join(".git")).unwrap();
    let wt = std::path::Path::new(run.worktree_path.as_deref().unwrap());
    // GA-210: and the run's temp folder, outside the worktree
    let temp = gizai_agents::worktree::run_temp_in(&st.temp_base, wt);
    // GA-263: of the git folder only what a commit writes, never the folder itself (its config, its hooks)
    let own = common.join("worktrees").join(wt.file_name().unwrap());
    let want: Vec<String> = [common.join("objects"), common.join("refs"), common.join("logs"), own, temp]
        .iter().map(|p| p.display().to_string()).collect();
    let roots = fake_codex::roots(&call);
    assert_eq!(roots, want);
    assert!(!roots.contains(&common.display().to_string()), "the git folder itself isn't writable: {roots:?}");
    let home = std::env::var("HOME").unwrap();
    assert!(err.contains(&format!("account: {home}/.codex-2")), "the CLI's environment, ~ expanded: {err}");
    assert!(fake_codex::prompt(&call).contains("HERSIR_RESULT"), "the card's prompt went in through the wire: {call}");

    // the log says which CLI wrote it, so the Run panel reads it back the same way
    let log = std::fs::read_to_string(&run.log_path).unwrap();
    assert!(log.lines().next().unwrap().contains("\"gizai_cli\""), "{log}");
    let evs: Vec<_> = gizai_lib::runs::events_for(&st, &run.id).into_iter().map(|e| e.event).collect();
    use gizai_agents::stream::RunEvent;
    assert!(evs.contains(&RunEvent::Init { session_id: thread.clone(), model: "gpt-5-codex".into() }), "{evs:?}");
    assert_eq!(evs.iter().filter(|e| matches!(e, RunEvent::ToolUse { .. })).count(), 2, "{evs:?}");
    assert!(matches!(evs.iter().rev().find(|e| matches!(e, RunEvent::Result { .. })), Some(RunEvent::Result { is_error: false, .. })), "{evs:?}");
}

/// HT-108: a run stopped at its tool cap continues its own thread (`thread/resume`) on Codex's app server.
#[tokio::test]
async fn continue_resumes_codexs_thread() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let fake = fake_codex::folder(tmp.path());
    let codex = add_cli(&st, "Codex", "codex", FAKE_CODEX, &[&fake_codex::dir_line(&fake), "FAKE_TOOLS=2"], "");
    put_agent_on(&st, &codex, AgentInput::default());
    in_progress_manual(&st);
    gizai_core::settings::set(&st.db, "max_run_tool_calls", &1u32).unwrap();
    gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    let first = gizai_core::runs::list_for_task(&st.db, &task).unwrap().remove(0);
    assert_eq!(first.status, "timed_out", "{:?}", first.error);
    let thread = first.session_id.clone().filter(|t| t.starts_with("fake-codex-")).unwrap_or_else(|| panic!("the fake's thread: {first:?}"));
    gizai_core::settings::set(&st.db, "max_run_tool_calls", &200u32).unwrap();

    let (id, done) = gizai_lib::runs::continue_run(&st, &first.id, None).await.unwrap();
    done.await.unwrap();
    let next = gizai_core::runs::get(&st.db, &id).unwrap();
    assert_eq!((next.trigger.as_str(), next.status.as_str()), ("nudge", "succeeded"), "{:?}", next.error);
    assert_eq!(next.worktree_path, first.worktree_path);
    let err = stderr_of(&next);
    assert!(err.contains("argv: app-server\n"), "{err}");
    let call = fake_codex::last(&fake);
    assert_eq!(fake_codex::request(&call, "thread/resume")["threadId"], thread.as_str(), "{call}");
    assert!(!fake_codex::asked(&call, "thread/start"), "no new thread: {call}");
    assert_eq!(fake_codex::request(&call, "turn/start")["sandboxPolicy"]["type"], "workspaceWrite", "a continued run keeps its sandbox");
    assert_eq!(next.session_id.as_deref(), Some(thread.as_str()));
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
}

#[tokio::test]
async fn continue_after_moving_the_agent_to_another_cli_does_not_resume_on_the_wrong_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    // a long card, so a prompt that holds it is told apart from the short 'continue' prompt
    describe(&st, &task, &"card text ".repeat(600));
    let fake = fake_codex::folder(tmp.path());
    let codex = add_cli(&st, "Codex", "codex", FAKE_CODEX, &[&fake_codex::dir_line(&fake), "FAKE_TOOLS=2"], "");
    let other = add_cli(&st, "Plain", "other", FAKE_CLI, &["FAKE_KIND=other"], "");
    put_agent_on(&st, &codex, AgentInput::default());
    in_progress_manual(&st);
    gizai_core::settings::set(&st.db, "max_run_tool_calls", &1u32).unwrap();
    gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    let first = gizai_core::runs::list_for_task(&st.db, &task).unwrap().remove(0);
    assert_eq!(first.status, "timed_out");
    gizai_core::settings::set(&st.db, "max_run_tool_calls", &200u32).unwrap();
    // a person put the card on hold meanwhile, and the agent now runs on a CLI without sessions
    gizai_core::tasks::update(&st.db, &st.you_id, &task, TaskPatch { hold: Some("stalled".into()), ..Default::default() }).unwrap();
    put_agent_on(&st, &other, AgentInput::default());
    let state = gizai_core::tasks::get(&st.db, &task).unwrap().state_name;

    // the stopped run's session is Codex's: Continue refuses, and writes nothing
    let e = gizai_lib::runs::continue_run(&st, &first.id, None).await.map(|_| ()).unwrap_err();
    assert!(e.contains("now runs on Plain, and this run was on Codex") && e.contains("Run starts the card fresh on Plain"), "{e}");
    let runs = gizai_core::runs::list_for_task(&st.db, &task).unwrap();
    assert_eq!(runs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [first.id.as_str()], "no new run");
    let t = gizai_core::tasks::get(&st.db, &task).unwrap();
    assert_eq!((t.hold.as_deref(), t.state_name), (Some("stalled"), state), "the hold stays, the card doesn't move");

    // Run starts the card fresh on Plain, with the card in its prompt
    gizai_core::tasks::update(&st.db, &st.you_id, &task, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    let fresh = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!((fresh.adapter.as_deref(), fresh.trigger.as_str()), (Some(other.as_str()), "manual"));
    let chars: usize = stderr_of(&fresh).lines().find_map(|l| l.strip_prefix("prompt chars: ")).unwrap().parse().unwrap();
    assert!(chars > 6000, "the whole card went in, not the 'continue' prompt: {chars} chars");
}

#[tokio::test]
async fn continue_stays_on_the_account_that_ran_the_session() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_CLAUDE.to_string()).unwrap();
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let claude2 = add_cli(&st, "Claude Code (2nd account)", "claude_code", FAKE_CLAUDE, &["CLAUDE_CONFIG_DIR=~/.claude-2"], "");
    in_progress_manual(&st);
    gizai_core::settings::set(&st.db, "max_run_tool_calls", &1u32).unwrap();
    gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    let first = gizai_core::runs::list_for_task(&st.db, &task).unwrap().remove(0);
    assert_eq!((first.status.as_str(), first.adapter.as_deref()), ("timed_out", Some("claude_code")), "{:?}", first.error);
    gizai_core::settings::set(&st.db, "max_run_tool_calls", &200u32).unwrap();

    // the same kind on another account: its session is in the first account's config folder
    put_agent_on(&st, &claude2, AgentInput::default());
    let e = gizai_lib::runs::continue_run(&st, &first.id, None).await.map(|_| ()).unwrap_err();
    assert!(e.contains("now runs on Claude Code (2nd account), and this run was on Claude Code:"), "{e}");
    assert_eq!(gizai_core::runs::list_for_task(&st.db, &task).unwrap().len(), 1, "no new run");

    // back on the first account, Continue resumes that session
    put_agent_on(&st, "claude_code", AgentInput::default());
    let (id, done) = gizai_lib::runs::continue_run(&st, &first.id, None).await.unwrap();
    done.await.unwrap();
    let next = gizai_core::runs::get(&st.db, &id).unwrap();
    assert_eq!((next.trigger.as_str(), next.status.as_str(), next.adapter.as_deref()), ("nudge", "succeeded", Some("claude_code")), "{:?}", next.error);
    assert_eq!(next.worktree_path, first.worktree_path);
    assert!(stderr_of(&next).contains(&format!("--resume {}", first.session_id.clone().unwrap())), "{}", stderr_of(&next));
}

#[tokio::test]
async fn a_codex_agent_saved_with_another_sandbox_before_ht21_runs_in_workspace_write() {
    // HT-21: Codex always runs workspace-write; read-only or danger-full-access saved before is unread. HT-108: on its app
    // server, where what the sandbox doesn't allow asks in the chat
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let fake = fake_codex::folder(tmp.path());
    let codex = add_cli(&st, "Codex", "codex", FAKE_CODEX, &[&fake_codex::dir_line(&fake)], "");
    let first = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let agent = put_agent_on(&st, &codex, AgentInput::default());
    // HT-94: only the runs this test starts run. The queue that a run's end starts (`pull`) took the second card at times,
    // so the test's own start of it was refused ("This card's run is already starting").
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    for mode in ["danger-full-access", "read-only"] {
        // the second card is made once the first run has ended
        let task = if mode == "danger-full-access" { first.clone() } else { gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend") };
        saved_before_ht21(&st, &agent, mode, "[\"Bash(make:*)\"]");
        let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
        assert_eq!(s.status, "succeeded", "{mode}: {:?}", s.error);
        let err = stderr_of(&gizai_core::runs::get(&st.db, &s.run_id).unwrap());
        assert!(err.contains("argv: app-server\n"), "{mode}: {err}");
        let call = fake_codex::last(&fake);
        let start = fake_codex::request(&call, "thread/start");
        assert_eq!((start["approvalPolicy"].as_str(), start["sandbox"].as_str()), (Some("on-request"), Some("workspace-write")), "{mode}: {start}");
        let policy = &fake_codex::request(&call, "turn/start")["sandboxPolicy"];
        assert_eq!((policy["type"].as_str(), policy["networkAccess"].as_bool()), (Some("workspaceWrite"), Some(true)), "{mode}: {policy}");
        let all = call["requests"].to_string();
        for not in ["danger-full-access", "read-only", "dangerously", "make:*"] {
            assert!(!all.contains(not), "{mode}: {not} in {all}");
        }
    }
}

#[tokio::test]
async fn another_cli_gets_its_arguments_and_its_plain_text_end_moves_the_card() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let other = add_cli(&st, "OpenCode", "other", FAKE_CLI, &["FAKE_KIND=other"], "run -m {model} {prompt}");
    let agent = put_agent_on(&st, &other, AgentInput::default());
    saved_before_ht21(&st, &agent, "acceptEdits", "[\"Bash(ls:*)\"]");
    in_progress_manual(&st);

    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    let err = stderr_of(&run);
    assert!(err.contains("argv: run ") && !err.contains("-m ") && err.contains("prompt chars: 0"),
            "no model: -m {{model}} is left out, and the prompt is an argument, not stdin: {err}");
    let evs: Vec<_> = gizai_lib::runs::events_for(&st, &run.id).into_iter().map(|e| e.event).collect();
    assert!(evs.contains(&gizai_agents::stream::RunEvent::Text { text: "Working on it".into() }), "colours are removed: {evs:?}");

    // without the result line the run has no result, and an Other CLI can't continue
    let task2 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    describe(&st, &task2, "FAKE_NO_RESULT");
    let s = gizai_lib::runs::run_once(&st, &task2, None, None).await.unwrap();
    assert_eq!(gizai_core::runs::get(&st.db, &s.run_id).unwrap().outcome.as_deref(), Some("no_result"), "{s:?}");
    let e = gizai_lib::runs::continue_run(&st, &s.run_id, None).await.map(|_| ()).unwrap_err();
    assert!(e.contains("OpenCode can't continue a run"), "{e}");
}

#[tokio::test]
async fn a_failing_or_missing_cli_is_named_in_the_error() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let fake = fake_codex::folder(tmp.path());
    let codex = add_cli(&st, "Codex", "codex", FAKE_CODEX, &[&fake_codex::dir_line(&fake)], "");
    put_agent_on(&st, &codex, AgentInput::default());
    describe(&st, &task, "FAKE_NOT_LOGGED_IN");
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!(s.status, "failed");
    // HT-108: the sign-in line of Codex's app server
    assert_eq!(s.error, Some(format!("Codex: {}", gizai_agents::wires::codex::sign_in_line())));

    let gone = add_cli(&st, "Gone", "other", "/nonexistent/opencode", &[], "");
    put_agent_on(&st, &gone, AgentInput::default());
    let task2 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let e = gizai_lib::runs::run_once(&st, &task2, None, None).await.unwrap_err();
    assert!(e.contains("Gone not found (/nonexistent/opencode)") && e.contains("Settings → Coding CLIs"), "{e}");
    assert!(gizai_core::runs::list_for_task(&st.db, &task2).unwrap().is_empty(), "no run row");
}

#[tokio::test]
async fn a_second_claude_code_account_runs_claude_code_with_its_own_config_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let claude2 = add_cli(&st, "Claude Code (2nd account)", "claude_code", FAKE_CLAUDE, &["CLAUDE_CONFIG_DIR=~/.claude-2"], "");
    put_agent_on(&st, &claude2, AgentInput { effort: Some("max".into()), ..Default::default() });
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")));
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(claude2.as_str()));
    assert_eq!(run.cost_usd_micros, 420_000, "Claude Code still reports cost");
    let log = std::fs::read_to_string(&run.log_path).unwrap();
    assert!(!log.contains("gizai_cli"), "Claude Code logs stay as they were");
    assert!(stderr_of(&run).contains("--effort max"));
    // its model list is asked from that account
    let models = gizai_lib::runs::models_for(&st, Some(&claude2), false).await.unwrap();
    assert_eq!(models.len(), 5);
    // HT-102: Codex's are asked from its app server; one whose program isn't there fails as a missing Claude Code account
    // does (the screens take a failed ask as an empty list)
    let codex = add_cli(&st, "Codex", "codex", "/nonexistent/codex", &[], "");
    let e = gizai_lib::runs::models_for(&st, Some(&codex), false).await.unwrap_err();
    assert!(e.contains("not found"), "{e}");
}

#[test]
fn settings_list_each_cli_with_its_program_or_why_not() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_CLAUDE.to_string()).unwrap();
    add_cli(&st, "Fake", "other", FAKE_CLI, &[], "");
    add_cli(&st, "Gone", "codex", "/nonexistent/codex", &[], "");
    let list = gizai_lib::clis::list(&st).unwrap();
    assert_eq!(list.iter().map(|c| c.cli.name.as_str()).collect::<Vec<_>>(), ["Claude Code", "Fake", "Gone"]);
    // Settings shows a program in your home folder as ~/… (GA-149), and the checkout often is in it (CI's is)
    let shown = |p: &str| match std::path::Path::new(p).strip_prefix(gizai_core::clis::home()) {
        Ok(rest) if !gizai_core::clis::home().is_empty() => format!("~/{}", rest.display()),
        _ => p.to_string(),
    };
    assert_eq!(list[0].path.as_deref(), Some(shown(FAKE_CLAUDE).as_str()));
    assert_eq!((list[1].path.as_deref(), list[1].problem.as_deref()), (Some(shown(FAKE_CLI).as_str()), None));
    assert_eq!((list[2].path.as_deref(), list[2].problem.as_deref()), (None, Some("/nonexistent/codex not found")));
    // a program by name is looked up on the PATH
    let dir = std::path::Path::new(FAKE_CLI).parent().unwrap();
    let found = gizai_lib::clis::resolve_program("fake-cli.sh", dir.as_os_str()).unwrap();
    assert_eq!(found, dir.join("fake-cli.sh"));
    assert_eq!(gizai_lib::clis::resolve_program("fake-cli.sh", std::ffi::OsStr::new("/nonexistent")), None);
}
