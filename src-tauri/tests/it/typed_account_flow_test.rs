// Linux and macOS only: shell scripts as fake CLIs, and a POSIX shell's startup files.
#![cfg(unix)]
// HT-15: an account that is the command you type (`claude2`), end to end: Settings → Coding CLIs tries it before it
// saves it and refuses one that doesn't start with what the shell said; a card's run and the model list start it through
// your shell. The shell is the one Hersir picks for you ($SHELL, bash for fish and the like); a HOME line on the account
// gives it a home folder of the test's own, so your own startup files are never read. Fake CLIs only.
use gizai_core::clis::Cli;
use gizai_core::model::AgentInput;

const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git_repo(dir: &std::path::Path) -> std::path::PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// A home folder whose startup files (bash's and zsh's, login or not, and sh's) all hold `rc`.
fn home(rc: &str) -> tempfile::TempDir {
    let h = tempfile::tempdir().unwrap();
    for f in [".bashrc", ".bash_profile", ".zshrc", ".profile"] {
        std::fs::write(h.path().join(f), rc).unwrap();
    }
    h
}

/// A Claude Code account that is the command you type, with `home` as its shell's home folder.
fn account(name: &str, command: &str, home: &std::path::Path) -> Cli {
    Cli { name: name.into(), kind: "claude_code".into(), command: command.into(), env: vec![format!("HOME={}", home.display())],
          shell: true, ..Default::default() }
}

#[test]
fn settings_refuses_a_command_that_doesnt_start_with_what_the_shell_said_and_saves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let home = home("echo 'startup err' >&2\n");
    let mut list = gizai_core::clis::list(&st.db).unwrap();
    list.push(account("Claude 2", "hersir-no-such-claude", home.path()));
    let e = gizai_lib::clis::save(&st, list).unwrap_err();
    assert!(e.starts_with("Claude 2: `hersir-no-such-claude` didn't start, so it isn't saved. "), "{e}");
    assert!(e.contains("hersir-no-such-claude") && e.contains("not found"), "what the shell said: {e}");
    assert_eq!(gizai_core::clis::list(&st.db).unwrap().len(), 1, "nothing saved");
    // a startup file that exits never gets to the command: refused too, and says so
    let quits = self::home("exit 3\n");
    let mut list = gizai_core::clis::list(&st.db).unwrap();
    list.push(account("Claude 3", "claude3", quits.path()));
    let e = gizai_lib::clis::save(&st, list).unwrap_err();
    assert!(e.contains("Claude 3: `claude3` didn't start") && e.contains("the shell ended before it got to `claude3`"), "{e}");
    assert_eq!(gizai_core::clis::list(&st.db).unwrap().len(), 1, "nothing saved");
}

#[tokio::test]
async fn an_alias_in_the_shells_startup_file_is_tried_saved_and_runs_a_card_and_lists_its_models() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let home = home(&format!("alias claude2='{FAKE_CLAUDE}'\necho 'welcome from the startup file'\n"));
    let mut list = gizai_core::clis::list(&st.db).unwrap();
    list.push(account("Claude 2", "claude2", home.path()));
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let c2 = saved.iter().find(|c| c.cli.name == "Claude 2").unwrap().clone();
    assert!(c2.cli.shell && c2.problem.is_none() && c2.path.is_none(), "{c2:?}");
    assert!(c2.version.as_deref().is_some_and(|v| !v.is_empty()), "what it printed for --version: {c2:?}");
    assert!(c2.agents.is_empty() && !c2.chief, "nothing runs on it yet: {c2:?}");

    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: c2.cli.id.clone(), ..Default::default() }).unwrap();
    let listed = gizai_lib::clis::list(&st).unwrap();
    let shown = listed.iter().find(|c| c.cli.id == c2.cli.id).unwrap();
    assert_eq!(shown.agents, [agent.name.clone()], "what runs on it");
    assert!(!listed.iter().find(|c| c.cli.id == gizai_core::clis::CLAUDE_CODE).unwrap().agents.contains(&agent.name));

    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{s:?}");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(c2.cli.id.as_str()));
    assert_eq!(run.cost_usd_micros, 420_000, "the fake's own result line");
    let log = std::fs::read_to_string(&run.log_path).unwrap();
    assert!(!log.contains("welcome from the startup file"), "the startup file's output stays out of the CLI's stream");
    let stderr = std::fs::read_to_string(std::path::Path::new(&run.log_path).with_extension("stderr.log")).unwrap();
    assert!(stderr.contains("fake claude done"), "{stderr}");
    // the model list is asked through the shell too
    let models = gizai_lib::runs::models_for(&st, Some(&c2.cli.id), true).await.unwrap();
    assert_eq!(models.len(), 5);

    // saving the list again as it is doesn't try it again; changing its command does, and a broken one is refused
    let mut again: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    assert!(gizai_lib::clis::save(&st, again.clone()).is_ok());
    again.iter_mut().find(|c| c.id == c2.cli.id).unwrap().command = "claude2-gone".into();
    let e = gizai_lib::clis::save(&st, again).unwrap_err();
    assert!(e.starts_with("Claude 2: `claude2-gone` didn't start"), "{e}");
    assert_eq!(gizai_core::clis::get(&st.db, &c2.cli.id).unwrap().command, "claude2", "kept as it was");
}
