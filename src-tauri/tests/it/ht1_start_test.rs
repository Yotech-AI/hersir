//! HT-1 QA: `hersir` in a terminal opens the window, as `hersir --window` does, and no longer the terminal app
//! (hersir-tui, GA-417 to HT-1; src-tauri/src/main.rs).
//!
//! - `--help` names the options and no terminal app; `--version` prints the version alone; `--window` with
//!   `--background` is refused (`window_and_background`), and the binary exits 2 with one line. `--background` starts
//!   Hersir with its window hidden, and changes nothing when Hersir runs already.
//! - main.rs answers those before it reads the login shell's PATH (GA-427).
//! - End to end on Linux and macOS: the real `hersir` binary in a pseudo-terminal (a Python pty), with a fake hersir-tui
//!   beside it, as an install of 0.24.0 had: no option starts it. On Linux also without an option, with `chief` and with
//!   hersir-tui's own options: `hersir` goes on to the window, which can't open here, as there is no display.
//!
//! The child gets a scratch HOME, data folder and Claude folder, and no DISPLAY, WAYLAND_DISPLAY or D-Bus: none of these
//! starts the window, and nothing here can reach the Hersir you use or your screen.
//!
//! Not covered here: the window itself, which a test doesn't open outside cage. On macOS a start without an option would
//! open it, so those starts run on Linux alone.
use std::path::Path;

use gizai_lib::{background_start, window_and_background, BACKGROUND, WINDOW};

#[test]
fn the_options_keep_their_names_and_main_knows_each() {
    assert_eq!((WINDOW, BACKGROUND), ("--window", "--background"));
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    for o in ["\"--version\"", "\"-V\"", "\"--help\"", "\"-h\"", "\"--backup\""] {
        assert!(main.contains(o), "main.rs handles {o}");
    }
    assert!(!main.contains("hersir-tui") && !main.contains("terminal_app"), "main.rs starts no terminal app");
}

/// GA-427: main.rs answers --version, --help, --backup and --window --background before it reads the login shell's PATH
/// (`adopt_login_path`, up to 5 seconds on macOS, and ending the shell can add a line on stderr), and it still reads it
/// once, before `gizai_lib::run`, with nothing before it that starts a thread.
#[test]
fn main_answers_its_own_options_before_it_reads_the_login_shell_and_reads_it_before_run() {
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    let body = &main[main.find("fn main() {").expect("fn main")..];
    let at = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle} not in main"));
    let adopt = at("gizai_lib::shell_path::adopt_login_path();");
    assert_eq!(body.matches("adopt_login_path()").count(), 1, "adopt_login_path once");
    for answer in [
        "println!(\"hersir {}\", env!(\"CARGO_PKG_VERSION\"));",
        "println!(\"{HELP}\");",
        "gizai_lib::backup_data_dir(",
        "std::process::exit(2);",
    ] {
        assert!(at(answer) < adopt, "{answer} comes before adopt_login_path");
    }
    assert!(adopt < at("gizai_lib::run("), "adopt_login_path before run");
    let code: String = body[..adopt].lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    for word in ["thread", "spawn", "tokio", "tauri::"] {
        assert!(!code.contains(word), "{word} before adopt_login_path");
    }
}

/// GA-427: `hersir --version` outside a terminal prints exactly `hersir <version>`, and nothing on stderr (on macOS no
/// line about ending the login shell: it isn't read for --version).
#[test]
fn version_prints_exactly_its_version_and_nothing_on_stderr() {
    for arg in ["--version", "-V"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_hersir")).arg(arg).output().unwrap();
        assert!(out.status.success(), "{arg}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("hersir {}\n", env!("CARGO_PKG_VERSION")), "{arg}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{arg}");
    }
}

#[test]
fn window_with_background_is_refused_and_either_alone_is_not() {
    let wb = window_and_background::<&str>;
    assert!(wb(&["--window", "--background"]));
    assert!(wb(&["--background", "--window"]));
    assert!(wb(&["x", "--window", "--background"]));
    assert!(!wb(&["--window"]));
    assert!(!wb(&["--background"]));
    assert!(!wb(&[]));
    assert!(!wb(&["--windows", "--background"]), "only --window itself");
}

#[test]
fn help_names_the_options_and_no_terminal_app() {
    for arg in ["--help", "-h"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_hersir")).arg(arg).output().unwrap();
        assert!(out.status.success(), "{arg}: {out:?}");
        let help = String::from_utf8_lossy(&out.stdout);
        // the same on each system
        assert!(help.contains("\nUsage: hersir [--window | --background | --backup [name] | --version | --help]\n"), "{help}");
        assert!(help.contains("\nWithout options it opens the window, as --window does.\n"), "{help}");
        for option in ["--window", "--background", "--backup"] {
            assert!(help.lines().any(|l| l.starts_with(option)), "a line for {option}: {help}");
        }
        assert!(help.lines().any(|l| l.starts_with("--window") && l.contains("opens the window")
            && l.contains("shows the window of the Hersir that runs")), "{help}");
        assert!(help.lines().any(|l| l.starts_with("--background") && l.contains("starts Hersir without showing its window")
            && l.contains("When Hersir runs already, it changes nothing.")), "{help}");
        let low = help.to_lowercase();
        for word in ["hersir-tui", "terminal", "chief"] {
            assert!(!low.contains(word), "{word} in {help}");
        }
    }
}

#[test]
fn window_with_background_exits_2_with_one_line() {
    for args in [["--window", "--background"], ["--background", "--window"]] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_hersir")).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err.trim(), "hersir: --window and --background don't go together: --window opens the window, --background starts Hersir without it.");
    }
}

// ---- hersir --background (GA-404's, from the client API's tests, which went with it: HT-3) ----

#[test]
fn hersir_background_is_a_start_option_and_help_lists_it() {
    assert_eq!(BACKGROUND, "--background");
    assert!(background_start(&["--background"]));
    assert!(background_start(&["hersir", "--background"]));
    assert!(!background_start::<&str>(&[]));
    assert!(!background_start(&["hersir"]));
    assert!(!background_start(&["--backgrounds", "background"]));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_hersir")).arg("--help").output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    // the usage line names --window too (help_names_the_options_and_no_terminal_app checks it all)
    assert!(help.contains("hersir [--window | --background | --backup [name] | --version | --help]"), "{help}");
    assert!(help.lines().any(|l| l.starts_with("--background") && l.contains("without showing its window")), "{help}");
}

#[test]
fn a_second_start_with_background_changes_nothing_and_a_normal_one_shows_the_window() {
    // the single-instance callbacks (Linux, and macOS and Windows) call started_again with the second start's arguments,
    // which shows the window unless they ask for --background; a --background start makes the main window hidden
    let lib = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    assert_eq!(lib.matches(".callback(|app, args, _cwd| started_again(app, &args))").count(), 2, "both single-instance callbacks");
    assert!(!lib.contains(".callback(|app, _args, _cwd| show_main(app))"));
    let again = &lib[lib.find("fn started_again(").unwrap()..];
    let again = &again[..again.find("\n}\n").unwrap()];
    assert!(again.contains("if !background_start(args) {") && again.contains("show_main(app);"), "{again}");
    let run = &lib[lib.find("pub fn run(background: bool)").unwrap()..];
    let hide = &run[..run.find(".build(context)").expect("the app is built with the context whose window is hidden")];
    assert!(hide.contains("if background {") && hide.contains("w.label == \"main\"") && hide.contains("w.visible = false;"), "{hide}");
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    assert!(main.contains("gizai_lib::run(gizai_lib::background_start(&args))"));
}

/// End to end: the real hersir binary in a pseudo-terminal, with a fake hersir-tui beside it.
#[cfg(unix)]
mod in_a_terminal {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use serde_json::Value;

    /// Runs argv[2:] in a new pseudo-terminal (its stdin, stdout and stderr), reads all it writes there, and writes its
    /// process id, exit code and output to argv[1] as JSON. Kills it after 60 seconds.
    const PTY: &str = r#"
import json, os, pty, signal, sys
out_path, argv = sys.argv[1], sys.argv[2:]
pid, fd = pty.fork()
if pid == 0:
    os.execv(argv[0], argv)
def late(*_):
    os.kill(pid, signal.SIGKILL)
signal.signal(signal.SIGALRM, late)
signal.alarm(60)
buf = b""
while True:
    try:
        d = os.read(fd, 65536)
    except OSError:
        break
    if not d:
        break
    buf += d
_, st = os.waitpid(pid, 0)
signal.alarm(0)
code = os.WEXITSTATUS(st) if os.WIFEXITED(st) else -1
with open(out_path, "w") as f:
    json.dump({"pid": pid, "code": code, "out": buf.decode("utf-8", "replace")}, f)
"#;

    /// Stands in for the hersir-tui of 0.24.0: writes its arguments to FAKE_TUI_OUT and says so on the terminal.
    const FAKE_TUI: &str = "#!/bin/sh\necho \"ran: $*\" > \"$FAKE_TUI_OUT\"\necho 'fake hersir-tui ran'\n";

    struct Install {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
        hersir: PathBuf,
        record: PathBuf,
    }

    /// A folder with this build's hersir (a hard link, else a copy) and the fake hersir-tui beside it, under the target
    /// folder (the same file system as the build, for the hard link).
    fn install() -> Install {
        let tmp = tempfile::Builder::new().prefix("ht1-").tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let hersir = bin.join("hersir");
        if std::fs::hard_link(env!("CARGO_BIN_EXE_hersir"), &hersir).is_err() {
            std::fs::copy(env!("CARGO_BIN_EXE_hersir"), &hersir).unwrap();
        }
        let tui = bin.join("hersir-tui");
        std::fs::write(&tui, FAKE_TUI).unwrap();
        std::fs::set_permissions(&tui, std::fs::Permissions::from_mode(0o755)).unwrap();
        for d in ["home", "data", "claude", "xdg/data", "xdg/config", "xdg/cache"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let record = dir.join("tui-record.txt");
        Install { _tmp: tmp, dir, hersir, record }
    }

    /// hersir with `args` in a pseudo-terminal, with a scratch HOME, data and Claude folder, no display and no D-Bus;
    /// its (exit code, terminal output). The fake hersir-tui must not have run.
    fn run(i: &Install, args: &[&str]) -> (i64, String) {
        let result = i.dir.join(format!("pty-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&result);
        let status = Command::new("python3")
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", i.dir.join("home"))
            .env("XDG_DATA_HOME", i.dir.join("xdg/data"))
            .env("XDG_CONFIG_HOME", i.dir.join("xdg/config"))
            .env("XDG_CACHE_HOME", i.dir.join("xdg/cache"))
            .env("HERSIR_DATA_DIR", i.dir.join("data"))
            .env("CLAUDE_CONFIG_DIR", i.dir.join("claude"))
            .env("GIZAI_SKIP_ONBOARDING", "1")
            .env("TERM", "xterm-256color")
            .env("LANG", "C.UTF-8")
            .env("FAKE_TUI_OUT", &i.record)
            .arg("-c")
            .arg(PTY)
            .arg(&result)
            .arg(&i.hersir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "the pty runner");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&result).unwrap()).unwrap();
        let out = v["out"].as_str().unwrap().to_string();
        assert!(!i.record.exists(), "{args:?} started hersir-tui: {out}");
        assert!(!out.contains("fake hersir-tui ran"), "{args:?}: {out}");
        (v["code"].as_i64().unwrap(), out)
    }

    /// The fake is one that would run, so a test that says it didn't means something.
    #[test]
    fn the_fake_hersir_tui_records_a_start() {
        let i = install();
        let status = Command::new(i.hersir.with_file_name("hersir-tui")).arg("chief").env("FAKE_TUI_OUT", &i.record).status().unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&i.record).unwrap(), "ran: chief\n");
    }

    /// No option, `chief` and hersir-tui's own options: hersir goes on to the window. Without a display GTK says it
    /// can't start, which shows that hersir went for the window, at once and without a word about hersir-tui.
    #[cfg(target_os = "linux")]
    #[test]
    fn hersir_in_a_terminal_goes_for_the_window_and_never_starts_hersir_tui() {
        let i = install();
        for args in [&[][..], &["chief"], &["--theme", "light"], &["--window"], &["--background"]] {
            let (code, out) = run(&i, args);
            assert!(out.contains("Failed to initialize GTK"), "{args:?} went for the window: {code}: {out}");
            assert!(!out.contains("there is no hersir-tui"), "{args:?}: {out}");
        }
    }

    #[test]
    fn hersirs_options_answer_in_a_terminal_as_before() {
        let i = install();
        let (code, out) = run(&i, &["--version"]);
        assert_eq!((code, out.trim()), (0, format!("hersir {}", env!("CARGO_PKG_VERSION")).as_str()));

        let (code, out) = run(&i, &["--help"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("Usage: hersir [--window | --background"), "{out}");

        let (code, out) = run(&i, &["--window", "--background"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("--window and --background don't go together"), "{out}");

        // --backup works on the data folder (here a scratch one): it prints where it saved, or why it couldn't
        let (code, out) = run(&i, &["--backup", "ht1"]);
        assert!(code == 0 || code == 1, "{code}: {out}");
        if code == 0 {
            let saved = PathBuf::from(out.trim());
            assert!(saved.starts_with(i.dir.join("data")), "{out}");
            assert!(Path::new(&saved).exists(), "{out}");
        }
    }
}
