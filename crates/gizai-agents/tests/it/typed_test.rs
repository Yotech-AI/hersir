// HT-15: an account that is the command you type (`claude2`: an alias, a function or a script), started through your
// own shell (`gizai_agents::typed`). Fake CLIs only, and a home folder of each test's own (HOME on the command's
// environment), so your own startup files are never read. bash runs the line, as `typed::shell_for` gives it for bash,
// with `-l` on macOS as there. Linux and macOS only: Windows' PowerShell takes its profile from your Documents folder,
// which a test can't move.
#![cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gizai_agents::claude::ClaudeArgs;
use gizai_agents::cli::Kind;
use gizai_agents::process::{spawn, Caps, AFTER_RESULT};
use gizai_agents::stream::RunEvent;
use gizai_agents::typed::{posix_shell, Typed};

const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-claude.sh");

fn bash() -> PathBuf {
    gizai_agents::os::find_in("bash", &std::env::var_os("PATH").unwrap_or_default()).expect("bash on the PATH")
}

/// `command` run by bash as an account's command is, on macOS as a login shell.
fn typed(command: &str) -> Typed {
    Typed { shell: bash(), shell_args: if cfg!(target_os = "macos") { vec!["-l".into()] } else { vec![] }, command: command.into() }
}

/// A home folder whose startup files (bash's and zsh's, login or not, and sh's) all hold `rc`.
fn home(rc: &str) -> tempfile::TempDir {
    let h = tempfile::tempdir().unwrap();
    for f in [".bashrc", ".bash_profile", ".zshrc", ".profile"] {
        std::fs::write(h.path().join(f), rc).unwrap();
    }
    h
}

fn env_of(home: &Path) -> Vec<(String, String)> {
    vec![("HOME".into(), home.display().to_string())]
}

/// A fake CLI in `dir`, started as `sh <file>` (an alias to it), so it needs no execute bit.
fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn caps() -> Caps {
    Caps { max_time: Duration::from_secs(60), max_tool_calls: 80, after_result: AFTER_RESULT }
}

fn run_args(command: &str, home: &Path, prompt: &str) -> ClaudeArgs {
    // `bin` is left unused for an account that is the command you type
    ClaudeArgs { bin: "/nonexistent/claude".into(), typed: Some(typed(command)), env: env_of(home), prompt: prompt.into(),
                 session_id: "S".into(), permission_mode: "acceptEdits".into(), ..Default::default() }
}

async fn drain(h: &mut gizai_agents::process::RunHandle) -> Vec<RunEvent> {
    let mut evs = vec![];
    while let Some(e) = h.events.recv().await { evs.push(e); }
    evs
}

#[tokio::test]
async fn an_alias_or_a_function_in_the_shells_startup_file_starts_the_cli_for_a_run() {
    for (rc, command) in [
        (format!("alias claude2='{FAKE_CLAUDE}'\necho 'welcome from the startup file'\n"), "claude2"),
        (format!("claude_work() {{ '{FAKE_CLAUDE}' \"$@\"; }}\necho 'welcome from the startup file'\n"), "claude_work"),
    ] {
        let home = home(&rc);
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("r.jsonl");
        let mut h = spawn(&run_args(command, home.path(), "p"), tmp.path(), &log, caps()).unwrap();
        let evs = drain(&mut h).await;
        assert!(evs.iter().any(|e| matches!(e, RunEvent::Result { .. })), "{command}: {evs:?}");
        assert!(matches!(evs.last(), Some(RunEvent::Other { raw_type }) if raw_type == "exit:0"), "{command}: {evs:?}");
        // what the startup file printed stays out of the CLI's stream: the log has the fake's six lines, as without a shell
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 6, "{command}: {text}");
        assert!(!text.contains("welcome"), "{command}: {text}");
        assert!(std::fs::read_to_string(tmp.path().join("r.stderr.log")).unwrap().contains("fake claude done"), "{command}");
    }
}

#[tokio::test]
async fn stop_ends_a_run_started_through_the_shell_with_its_shell() {
    let home = home(&format!("alias claude2='{FAKE_CLAUDE}'\n"));
    let tmp = tempfile::tempdir().unwrap();
    let mut h = spawn(&run_args("claude2", home.path(), "hang"), tmp.path(), &tmp.path().join("r.jsonl"), caps()).unwrap();
    let _init = h.events.recv().await;
    let t0 = Instant::now();
    h.stop.stop();
    let evs = drain(&mut h).await;
    assert!(matches!(evs.last(), Some(RunEvent::Other { raw_type }) if raw_type == "exit:130"), "{evs:?}");
    assert!(t0.elapsed() < Duration::from_secs(2), "SIGINT ends the CLI and its shell at once; took {:?}", t0.elapsed());
    // SAFETY: signal 0 only checks that the group exists; nothing is sent.
    let gone = || unsafe { libc::kill(-(h.pid as i32), 0) } != 0;
    let t1 = Instant::now();
    while !gone() && t1.elapsed() < Duration::from_secs(1) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(gone(), "the shell and the CLI are gone");
}

#[test]
fn the_prompt_and_the_arguments_reach_the_cli_as_they_are_in_the_runs_folder_whatever_the_startup_file_does() {
    let tmp = tempfile::tempdir().unwrap();
    let show = fake(tmp.path(), "show.sh", "printf '%s\\n' \"$PWD\" \"${HERSIR_TYPED_DIR-unset}\"\nfor a in \"$@\"; do printf '[%s]\\n' \"$a\"; done\ncat\n");
    // the startup file reads its input, prints, writes to the error output and goes elsewhere
    let home = home(&format!("alias show='sh {}'\nread -r stolen\necho noise\necho 'noise too' >&2\ncd /\n", show.display()));
    let run_dir = tempfile::tempdir().unwrap();
    let args: Vec<String> = ["a b", "it's \"quoted\"", "$HOME", "", "--x=*", "`id`"].map(String::from).into();
    let (bin, argv, more) = typed("show").argv(&args, None);
    let mut child = std::process::Command::new(bin).args(&argv).envs(more).env("HOME", home.path()).current_dir(run_dir.path())
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"the prompt\nits second line\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let dir = run_dir.path().canonicalize().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout),
               format!("{}\nunset\n[a b]\n[it's \"quoted\"]\n[$HOME]\n[]\n[--x=*]\n[`id`]\nthe prompt\nits second line\n", dir.display()));
}

#[test]
fn trying_it_gives_the_first_line_it_printed_whatever_the_startup_file_prints() {
    let tmp = tempfile::tempdir().unwrap();
    let version = fake(tmp.path(), "version.sh", "[ \"$1\" = --version ] || exit 9\necho '2.1.341 (Claude Code)'\necho 'a second line'\n");
    let home = home(&format!("echo 'startup says hi'\necho 'startup err' >&2\nalias claude2='sh {}'\n", version.display()));
    let got = typed("claude2").try_once(&env_of(home.path()), Some(Kind::ClaudeCode), tmp.path());
    assert_eq!(got, Ok("2.1.341 (Claude Code)".to_string()));
    // a script on the PATH, by its path, works the same
    let got = typed(&format!("sh {}", version.display())).try_once(&env_of(home.path()), Some(Kind::ClaudeCode), tmp.path());
    assert_eq!(got, Ok("2.1.341 (Claude Code)".to_string()));
}

#[test]
fn a_command_that_doesnt_start_is_refused_with_what_the_shell_said() {
    let tmp = tempfile::tempdir().unwrap();
    let home = home("echo 'startup err' >&2\n");
    let e = typed("hersir-no-such-claude").try_once(&env_of(home.path()), Some(Kind::ClaudeCode), tmp.path()).unwrap_err();
    assert!(e.contains("hersir-no-such-claude") && e.contains("not found"), "{e}");
    assert!(!e.contains("startup err"), "only what came after the startup file: {e}");
}

#[test]
fn a_cli_that_fails_its_try_is_refused_with_its_own_words() {
    let tmp = tempfile::tempdir().unwrap();
    let broken = fake(tmp.path(), "broken.sh", "echo 'Error: this account is not logged in' >&2\nexit 1\n");
    let home = home(&format!("alias claude2='sh {}'\n", broken.display()));
    let e = typed("claude2").try_once(&env_of(home.path()), Some(Kind::ClaudeCode), tmp.path()).unwrap_err();
    assert!(e.contains("Error: this account is not logged in"), "{e}");
    // one that fails and says nothing
    let quiet = fake(tmp.path(), "quiet.sh", "exit 4\n");
    let e = typed(&format!("sh {}", quiet.display())).try_once(&env_of(home.path()), Some(Kind::ClaudeCode), tmp.path()).unwrap_err();
    assert!(e.contains("--version` ended with") && e.contains("said nothing"), "{e}");
}

#[test]
fn a_startup_file_that_exits_never_gets_to_the_command_and_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let home = home("echo 'goodbye from the startup file' >&2\nexit 3\n");
    let e = typed("claude2").try_once(&env_of(home.path()), Some(Kind::ClaudeCode), tmp.path()).unwrap_err();
    assert!(e.starts_with("the shell ended before it got to `claude2`"), "{e}");
    assert!(e.contains("goodbye from the startup file"), "{e}");
}

#[test]
fn shells_that_cant_take_the_line_are_not_posix_shells() {
    for sh in ["/bin/sh", "/bin/bash", "/usr/bin/zsh", "/bin/dash", "/bin/ksh", "/usr/local/bin/bash"] {
        assert!(posix_shell(Path::new(sh)), "{sh}");
    }
    for sh in ["/usr/bin/fish", "/usr/bin/nu", "/usr/bin/xonsh", "/usr/bin/elvish", "/usr/bin/tcsh", "/bin/csh"] {
        assert!(!posix_shell(Path::new(sh)), "{sh}");
    }
}
