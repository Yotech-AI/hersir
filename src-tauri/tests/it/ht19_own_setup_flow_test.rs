//! HT-19 QA: an agent's run on Claude Code goes on your CLI's own setup, as a whole run with the fake Claude Code
//! (fake-claude.sh; a "FAKE_ASK <tool>" line in the card makes it ask, fake-claude-ask.cjs), never the real one.
//! - A question waits under Waiting for you in the chat with the agent and the card (and as a notification); Allow lets
//!   the run go on, and its HERSIR_RESULT line is read as before. Deny makes the agent go on without it.
//! - The one nudge still works for a run that asked and ended without its result line.
//! - No answer by the run's time limit: needs_decision with the question in its summary, and the card on hold.
//! - The run's command line: `--setting-sources user,project,local` and the permission mode you set for the project (a
//!   folder above the linked folder, the linked folder's own `.claude/settings.local.json` first), else acceptEdits.
//! - A new card's worktree gets the linked folder's `.claude/settings.local.json`, and no commit takes it.
//!
//! Home, your user settings folder (the CLI's CLAUDE_CONFIG_DIR line) and the linked folder are scratch folders of the
//! test's own: nothing reads or writes your real `~/.claude*`.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::clis::Cli;
use gizai_core::model::{AgentInput, Run, TaskPatch};

const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A repository with one commit at `dir`.
fn git_repo(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"]);
    dir.to_path_buf()
}

/// Adds the fake Claude Code in Settings → Coding CLIs, with a user settings folder of the test's own (its
/// CLAUDE_CONFIG_DIR line, as a second account has), and puts the backend agent on it. Returns the agent's name.
fn on_fake_claude(st: &gizai_lib::AppState, user_dir: &Path) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: "Claude Code (fake)".into(), kind: "claude_code".into(), command: FAKE_CLAUDE.into(),
                    env: vec![format!("CLAUDE_CONFIG_DIR={}", user_dir.display())], ..Default::default() });
    let cli = gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == "Claude Code (fake)").unwrap().cli.id;
    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: cli, ..AgentInput::default() }).unwrap();
    agent.name
}

/// A card for the backend agent on the linked folder `repo`, with `text` as its description.
fn card(st: &gizai_lib::AppState, repo: &Path, text: &str) -> String {
    let task = gizai_lib::test_task(st, repo.to_str().unwrap(), "backend");
    gizai_core::tasks::update(&st.db, &st.you_id, &task, TaskPatch { description_md: Some(text.into()), ..Default::default() }).unwrap();
    task
}

/// Makes In progress Manual, so the queue starts nothing of its own beside the run a test starts.
fn in_progress_manual(st: &gizai_lib::AppState) {
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    let state = gizai_core::team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == "in_progress").unwrap().id;
    gizai_core::columns::set_column(&st.db, &st.you_id, &state, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
}

fn stderr_of(run: &Run) -> String {
    std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap_or_default()
}

/// The fake's arguments, as it wrote them to stderr ("argv: …").
fn argv_of(run: &Run) -> String {
    let err = stderr_of(run);
    err.lines().find_map(|l| l.strip_prefix("argv: ")).unwrap_or_else(|| panic!("no argv in {err}")).to_string()
}

fn runs_of(st: &gizai_lib::AppState, task: &str) -> Vec<Run> {
    let mut runs = gizai_core::runs::list_for_task(&st.db, task).unwrap();
    runs.sort_by_key(|r| r.created_at);
    runs
}

/// Waits until the card has `n` runs and none of them is live.
async fn wait_for_runs(st: &gizai_lib::AppState, task: &str, n: usize) -> Vec<Run> {
    let t0 = Instant::now();
    loop {
        let runs = runs_of(st, task);
        if runs.len() >= n && gizai_lib::runs::live(st).iter().all(|l| l.task_id != task)
            && runs.iter().all(|r| !matches!(r.status.as_str(), "queued" | "running" | "waiting_approval")) {
            return runs;
        }
        assert!(t0.elapsed() < Duration::from_secs(30), "{n} runs expected: {:?}", runs.iter().map(|r| (&r.trigger, &r.status)).collect::<Vec<_>>());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Waits until the live runs have `n` questions that wait for your answer.
async fn asks(st: &gizai_lib::AppState, n: usize) -> Vec<gizai_lib::runs::OpenAsk> {
    let t0 = Instant::now();
    loop {
        let open = gizai_lib::runs::open_asks(st);
        if open.len() >= n {
            return open;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "{n} questions expected, {} came", open.len());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

struct Scratch {
    tmp: tempfile::TempDir,
    st: gizai_lib::AppState,
    user: PathBuf,
}

/// A test's own data, and an empty user settings folder.
fn scratch() -> Scratch {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let user = tmp.path().join("claude-user");
    std::fs::create_dir_all(&user).unwrap();
    Scratch { tmp, st, user }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[tokio::test]
async fn a_runs_question_waits_in_the_chat_with_agent_and_card_and_allow_lets_it_go_on_to_its_result() {
    let Scratch { tmp, st, user } = scratch();
    let repo = git_repo(&tmp.path().join("site"));
    let task = card(&st, &repo, "Run the tests.\nFAKE_ASK Bash\nFAKE_ASK_DONE");
    let agent = on_fake_claude(&st, &user);
    let t = gizai_core::tasks::get(&st.db, &task).unwrap();

    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, None, "manual").await.unwrap();
    let open = asks(&st, 1).await;
    assert_eq!(open.len(), 1);
    let a = &open[0];
    assert_eq!((a.run_id.as_str(), a.task_id.as_str(), a.agent_name.as_str(), a.ask.request_id.as_str(), a.ask.tool.as_str()),
               (run_id.as_str(), task.as_str(), agent.as_str(), "fake-ask-1", "Bash"));
    assert_eq!(a.ask.command().as_deref(), Some("npm test"));

    // under Waiting for you: a permission entry naming the agent and the card, with the command
    let entries = gizai_lib::waiting::entries(&st, true).unwrap();
    let w = entries.iter().find(|w| w.kind == "permission").unwrap_or_else(|| panic!("no permission entry in {entries:?}"));
    assert_eq!(w.id, format!("permission:{run_id}:fake-ask-1"));
    assert_eq!(w.title, format!("{agent} asks to run a command"));
    assert_eq!(w.commands.as_deref(), Some(&["npm test".to_string()][..]));
    assert_eq!(w.text, None);
    let c = w.card.as_ref().unwrap();
    assert_eq!((c.id.as_str(), c.title.as_str()), (t.identifier.as_str(), t.title.as_str()));
    assert_eq!(w.project.as_ref().map(|p| p.name.as_str()), Some("Kade"));
    // and a desktop notification under the switch for cards on hold, that opens the chat at its block (HT-62: also when it
    // was hidden for later, #/chat?item=<its id> shows it again)
    let items = gizai_lib::notifications::run_asks(&st);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].key, w.id);
    assert_eq!(items[0].notice.title, format!("{}: {agent} asks to run a command", t.identifier));
    assert_eq!((items[0].notice.body.as_str(), items[0].notice.route.clone()), ("npm test", format!("#/chat?item={}", w.id)));

    // a wrong answer or another run's question changes nothing
    assert!(gizai_lib::runs::answer(&st, &run_id, "fake-ask-1", "maybe").unwrap_err().contains("isn't an answer"));
    assert!(gizai_lib::runs::answer(&st, &run_id, "fake-ask-9", "allow").unwrap_err().contains("answered already"));
    assert!(gizai_lib::runs::answer(&st, "no-such-run", "fake-ask-1", "allow").unwrap_err().contains("has ended"));
    assert_eq!(gizai_lib::runs::open_asks(&st).len(), 1);

    // Allow, as the chat's button sends it (`answer_permission`, which HT-17 shares: a run's question isn't one of the
    // Chief's, so it goes to the run): the question leaves the list and the run goes on
    assert!(!gizai_lib::asks::has(&st, &run_id), "not an answer of the Chief's or a Coordinator's");
    assert!(gizai_lib::waiting::answer_permission(&st, &run_id, "fake-ask-1", "maybe").unwrap_err().contains("isn't an answer"));
    gizai_lib::waiting::answer_permission(&st, &run_id, "fake-ask-1", "allow").unwrap();
    // the Run panel notes the answer where it came
    let notes: Vec<String> = gizai_lib::runs::events_for(&st, &run_id).into_iter().filter_map(|e| match e.event {
        gizai_agents::stream::RunEvent::Note { text } => Some(text), _ => None }).collect();
    assert!(notes.iter().any(|n| n == "You allowed: npm test"), "{notes:?}");
    assert!(gizai_lib::runs::open_asks(&st).is_empty());
    assert!(!gizai_lib::waiting::entries(&st, true).unwrap().iter().any(|w| w.kind == "permission"));
    let s = done.await.unwrap();
    let run = gizai_core::runs::get(&st.db, &run_id).unwrap();
    // its HERSIR_RESULT line is read as before: the card moves on to Testing
    assert_eq!((s.status.as_str(), run.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?} {}", run.error, stderr_of(&run));
    assert_eq!(run.summary_md.as_deref(), Some("Bash: allowed"));
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    assert!(stderr_of(&run).contains(r#""behavior":"allow""#), "{}", stderr_of(&run));
    // once the run has ended its question can't be answered any more
    assert!(gizai_lib::runs::answer(&st, &run_id, "fake-ask-1", "allow").is_err());
}

#[tokio::test]
async fn deny_makes_the_agent_go_on_without_it_and_always_allow_gives_claude_codes_own_suggestions() {
    let Scratch { tmp, st, user } = scratch();
    let repo = git_repo(&tmp.path().join("site"));
    let task = card(&st, &repo, "Two things.\nFAKE_ASK Bash\nFAKE_ASK Write\nFAKE_ASK_DONE");
    on_fake_claude(&st, &user);
    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, None, "manual").await.unwrap();
    let first = asks(&st, 1).await.remove(0);
    gizai_lib::runs::answer(&st, &run_id, &first.ask.request_id, "deny").unwrap();
    let second = asks(&st, 1).await.remove(0);
    assert_eq!((second.ask.request_id.as_str(), second.ask.tool.as_str()), ("fake-ask-2", "Write"));
    let entries = gizai_lib::waiting::entries(&st, true).unwrap();
    let w = entries.iter().find(|w| w.kind == "permission").unwrap();
    // a tool that isn't a command: the tool and what it is for
    assert!(w.title.ends_with(" asks to use Write"), "{}", w.title);
    assert!(w.text.as_deref().is_some_and(|t| t.starts_with("Write ") && t.ends_with("fake-ask.txt")), "{:?}", w.text);
    assert_eq!(w.commands, None);
    gizai_lib::runs::answer(&st, &run_id, "fake-ask-2", "always").unwrap();
    done.await.unwrap();
    let run = gizai_core::runs::get(&st.db, &run_id).unwrap();
    assert_eq!(run.outcome.as_deref(), Some("ready_for_testing"), "{:?} {}", run.error, stderr_of(&run));
    let summary = run.summary_md.unwrap_or_default();
    assert!(summary.contains(&format!("Bash: denied ({})", gizai_lib::runs::DENIED)), "{summary}");
    assert!(summary.contains("Write: allowed always"), "Always allow sends Claude Code's own suggestions back: {summary}");
    // Allowed always, the Write ran in the card's worktree
    assert!(Path::new(run.worktree_path.as_deref().unwrap()).join("fake-ask.txt").is_file());
}

#[tokio::test]
async fn a_run_that_asked_and_ended_without_its_result_gets_its_one_nudge() {
    let Scratch { tmp, st, user } = scratch();
    let repo = git_repo(&tmp.path().join("site"));
    // no FAKE_ASK_DONE: the agent's last text has no HERSIR_RESULT line; the nudge's prompt has no FAKE_ASK line, so it
    // ends like run-ok, with its result line
    let task = card(&st, &repo, "Run the tests.\nFAKE_ASK Bash");
    on_fake_claude(&st, &user);
    in_progress_manual(&st);
    let (run_id, _done) = gizai_lib::runs::start(&st, &task, None, None, "manual").await.unwrap();
    let a = asks(&st, 1).await.remove(0);
    gizai_lib::runs::answer(&st, &run_id, &a.ask.request_id, "allow").unwrap();
    let runs = wait_for_runs(&st, &task, 2).await;
    assert_eq!(runs.iter().map(|r| (r.trigger.as_str(), r.outcome.as_deref().unwrap_or(""), r.nudged)).collect::<Vec<_>>(),
               [("manual", "no_result", false), ("result_nudge", "ready_for_testing", true)], "{:?}", runs.iter().map(|r| &r.error).collect::<Vec<_>>());
    let session = runs[0].session_id.clone().unwrap();
    let nudge = argv_of(&runs[1]);
    assert!(nudge.contains(&format!("--resume {session}")) && nudge.contains("--setting-sources user,project,local"), "{nudge}");
    assert_eq!(gizai_core::tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    assert_eq!(runs_of(&st, &task).len(), 2, "one nudge only");
}

#[tokio::test]
async fn no_answer_by_the_time_limit_ends_the_run_with_needs_decision_and_the_question_and_the_card_on_hold() {
    let Scratch { tmp, st, user } = scratch();
    let repo = git_repo(&tmp.path().join("site"));
    let task = card(&st, &repo, "Run the tests.\nFAKE_ASK Bash\nFAKE_ASK_DONE");
    let agent = on_fake_claude(&st, &user);
    in_progress_manual(&st);
    // the shortest time limit: one minute (Settings takes 5 to 480; set here directly)
    gizai_core::settings::set(&st.db, "max_run_minutes", &1u64).unwrap();
    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, None, "manual").await.unwrap();
    asks(&st, 1).await;
    let s = tokio::time::timeout(Duration::from_secs(120), done).await.expect("the run ends at its time limit").unwrap();
    let run = gizai_core::runs::get(&st.db, &run_id).unwrap();
    assert_eq!((s.status.as_str(), run.outcome.as_deref()), ("timed_out", Some("needs_decision")), "{:?}", run.error);
    let summary = run.summary_md.unwrap_or_default();
    assert!(summary.starts_with(&format!("{agent} asked to run `npm test`, and nobody answered within the run's time limit of 1 minutes.")),
            "{summary}");
    assert!(gizai_lib::runs::open_asks(&st).is_empty(), "the question went with its run");
    let t = gizai_core::tasks::get(&st.db, &task).unwrap();
    assert!(t.hold.is_some(), "the card goes on hold with the question: {:?} in {}", t.hold, t.state_name);
    assert!(gizai_core::tasks::needs_you(&st.db, &st.you_id).unwrap().iter().any(|n| n.identifier == t.identifier), "it needs you");
}

#[tokio::test]
async fn the_mode_you_set_reaches_the_run_nearest_folder_first_else_accept_edits() {
    let Scratch { tmp, st, user } = scratch();
    // the linked folder is <tmp>/code/client/site; nothing set anywhere yet
    let client = tmp.path().join("code").join("client");
    let repo = git_repo(&client.join("site"));
    let first = card(&st, &repo, "Nothing set.");
    on_fake_claude(&st, &user);
    in_progress_manual(&st);
    let run = |st: &gizai_lib::AppState, task: &str| {
        let (st, task) = (st.clone(), task.to_string());
        async move {
            let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
            gizai_core::runs::get(&st.db, &s.run_id).unwrap()
        }
    };
    let none = run(&st, &first).await;
    let a = argv_of(&none);
    assert!(a.contains("--permission-mode acceptEdits") && a.contains("--setting-sources user,project,local"), "{a}");
    for gone in ["--strict-mcp-config", "--mcp-config", "--allowedTools", "disableAllHooks", "--disable-slash-commands"] {
        assert!(!a.contains(gone), "{gone} in {a}");
    }
    assert_eq!(none.outcome.as_deref(), Some("ready_for_testing"), "{:?}", none.error);

    // your user settings (the account's CLAUDE_CONFIG_DIR): plan
    write(&user.join("settings.json"), r#"{"permissions": {"defaultMode": "plan"}}"#);
    assert!(argv_of(&run(&st, &card(&st, &repo, "User.")).await).contains("--permission-mode plan"));
    // a parent folder of the linked folder: auto, over the user's
    write(&client.join(".claude/settings.json"), r#"{"permissions": {"defaultMode": "auto"}}"#);
    assert!(argv_of(&run(&st, &card(&st, &repo, "Parent.")).await).contains("--permission-mode auto"));
    // the linked folder's own settings.local.json wins over the parent's and the user's
    write(&repo.join(".claude/settings.local.json"), r#"{"permissions": {"defaultMode": "bypassPermissions"}}"#);
    assert!(argv_of(&run(&st, &card(&st, &repo, "Own.")).await).contains("--permission-mode bypassPermissions"));
}

#[tokio::test]
async fn a_new_cards_worktree_has_the_linked_folders_local_settings_and_no_commit_takes_them() {
    let Scratch { tmp, st, user } = scratch();
    let repo = git_repo(&tmp.path().join("site"));
    const LOCAL: &str = r#"{"permissions": {"allow": ["Bash(gh pr view:*)", "Bash(gh pr list:*)"]}}"#;
    write(&repo.join(".claude/settings.local.json"), LOCAL);
    // the agent commits twice in its worktree
    let task = card(&st, &repo, "FAKE_COMMIT_TWICE");
    on_fake_claude(&st, &user);
    in_progress_manual(&st);
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.status, "succeeded", "{:?}", run.error);
    let wt = PathBuf::from(run.worktree_path.clone().unwrap());
    assert_eq!(std::fs::read_to_string(wt.join(".claude/settings.local.json")).unwrap(), LOCAL);
    // git doesn't see it in the worktree, nor in the linked folder
    assert_eq!(git(&wt, &["status", "--porcelain", "--untracked-files=all"]), "");
    assert_eq!(git(&repo, &["status", "--porcelain", "--untracked-files=all"]), "");
    // an agent that adds everything and commits leaves it out too
    write(&wt.join("work.txt"), "work\n");
    git(&wt, &["add", "-A"]);
    git(&wt, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "Everything"]);
    let branch = run.branch.clone().unwrap();
    let files = git(&wt, &["log", "--format=", "--name-only", &format!("main..{branch}")]);
    assert_eq!(files, "work.txt", "the card's commits hold only its work: {files}");
    let subjects = git(&wt, &["log", "--format=%s", &format!("main..{branch}")]);
    assert_eq!(subjects.lines().collect::<Vec<_>>(), ["Everything", "Second change", "First change"]);
    // the linked folder's file is unchanged
    assert_eq!(std::fs::read_to_string(repo.join(".claude/settings.local.json")).unwrap(), LOCAL);
}

/// Fix round 2 (b0a99b0b): a Claude Code card run's log says it went on your own setup, once, after Hersir's notes and
/// before Claude Code's own first line, so the Run panel reads a finished run's MCP notes as the live run's. A Codex run's
/// log has no such line and still starts with its header.
#[tokio::test]
async fn a_claude_code_runs_log_has_the_own_setup_line_after_hersirs_notes_and_a_codex_runs_has_none() {
    let Scratch { tmp, st, user } = scratch();
    let repo = git_repo(&tmp.path().join("repo"));
    let first = card(&st, &repo, "Export the invoices.");
    let name = on_fake_claude(&st, &user);
    in_progress_manual(&st);
    let s = gizai_lib::runs::run_once(&st, &first, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let log = std::fs::read_to_string(gizai_core::runs::get(&st.db, &s.run_id).unwrap().log_path).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    let own = gizai_agents::cli::own_setup_line();
    assert_eq!(lines.iter().filter(|l| **l == own).count(), 1, "once: {log}");
    let at = lines.iter().position(|l| *l == own).unwrap();
    assert!(lines[..at].iter().all(|l| l.contains("\"gizai_note\"")), "only Hersir's notes before it: {:?}", &lines[..at]);
    let next: serde_json::Value = serde_json::from_str(lines[at + 1]).unwrap();
    assert_eq!((next["type"].as_str(), next["subtype"].as_str()), (Some("system"), Some("init")), "Claude Code's init line next: {log}");

    // the same agent on Codex: its header first, and no own_setup line
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    // HT-108: Codex's app server (its fake)
    list.push(Cli { name: "Codex (fake)".into(), kind: "codex".into(), command: crate::fake_codex::FAKE_CODEX.into(),
                    env: vec![crate::fake_codex::dir_line(&crate::fake_codex::folder(tmp.path()))], ..Default::default() });
    let codex = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.name == "Codex (fake)").unwrap().cli.id;
    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.name == name).unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name, role_key: "backend".into(), adapter: codex,
        ..AgentInput::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &card(&st, &repo, "Export the invoices."), None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let log = std::fs::read_to_string(gizai_core::runs::get(&st.db, &s.run_id).unwrap().log_path).unwrap();
    assert_eq!(log.lines().next(), Some(gizai_agents::cli::log_header(gizai_agents::cli::Kind::Codex).as_str()), "{log}");
    assert!(!log.contains("own_setup"), "{log}");
}
