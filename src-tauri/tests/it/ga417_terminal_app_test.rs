//! GA-417 QA: `hersir` in a terminal is the terminal app (gizai_lib::terminal_app, src-tauri/src/main.rs).
//!
//! - Which starts hand over to hersir-tui (`terminal_args`): on Linux and macOS, in a terminal, without one of hersir's own
//!   options; the arguments go on as they are (`chief`, hersir-tui's own options). Never on Windows, never without a terminal.
//! - `--window` with `--background` is refused (`window_and_background`), and the binary exits 2 with one line.
//! - Where hersir-tui is looked for (`beside`): the folder of the resolved program first (install.sh's lib/hersir/hersir on
//!   macOS links into Hersir.app/Contents/MacOS), then the folder of the link; only an executable file counts.
//! - `--help` names `hersir` in a terminal, `hersir chief`, `--window` and `--background` (Windows: `hersir-tui`).
//! - End to end on Linux and macOS: the real `hersir` binary in a pseudo-terminal (a Python pty), with a fake hersir-tui
//!   beside it, runs it in its own place (exec: the same process id), with the terminal as its stdin and stdout, the
//!   arguments as given, and hersir-tui's exit code as its own; `--version`, `--help`, `--backup` and `--window
//!   --background` in a terminal don't start it.
//!
//! The child gets a scratch HOME, data folder and Claude folder, and no DISPLAY, WAYLAND_DISPLAY or D-Bus: none of these
//! starts the window, and nothing here can reach the Hersir you use or your screen.
//!
//! Not covered here: the window itself (`hersir --window`, `hersir` without a terminal, and `hersir` in a terminal without
//! hersir-tui beside it all open it, which a test doesn't do outside cage), and a debug build without HERSIR_DATA_DIR,
//! which opens the window too.
use std::path::Path;

use gizai_lib::terminal_app::{self, OWN, TUI, WINDOW};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| a.to_string()).collect()
}

#[test]
fn the_terminal_app_starts_only_in_a_terminal_without_hersirs_own_options() {
    let ta = terminal_app::terminal_args;
    if cfg!(unix) {
        assert_eq!(ta(&[], true), Some(vec![]), "hersir alone");
        assert_eq!(ta(&s(&["chief"]), true), Some(s(&["chief"])), "hersir chief is hersir-tui chief");
        assert_eq!(ta(&s(&["chief", "--theme", "dark"]), true), Some(s(&["chief", "--theme", "dark"])));
        assert_eq!(ta(&s(&["--theme", "light"]), true), Some(s(&["--theme", "light"])), "hersir-tui's own options pass on");
        assert_eq!(ta(&s(&["--config", "/x/config.toml"]), true), Some(s(&["--config", "/x/config.toml"])));
        assert_eq!(ta(&s(&["--demo"]), true), Some(s(&["--demo"])));
    }
    // hersir's own options keep hersir, in a terminal too, also after chief or another argument
    for own in ["--version", "-V", "--help", "-h", "--backup", "--background", "--window"] {
        assert_eq!(ta(&s(&[own]), true), None, "{own}");
        assert_eq!(ta(&s(&["chief", own]), true), None, "chief {own}");
        assert_eq!(ta(&s(&[own, "chief"]), true), None, "{own} chief");
    }
    assert_eq!(ta(&s(&["--backup", "before-update"]), true), None);
    // without a terminal (the app menu, the Dock, the desktop entry, autostart): never
    for args in [s(&[]), s(&["chief"]), s(&["--theme", "light"])] {
        assert_eq!(ta(&args, false), None, "{args:?} without a terminal");
    }
    // Windows: hersir.exe is a window program; the terminal's command is hersir-tui itself
    if cfg!(windows) {
        assert_eq!(ta(&[], true), None);
        assert_eq!(ta(&s(&["chief"]), true), None);
    }
}

#[test]
fn hersirs_own_options_are_the_ones_main_knows() {
    let mut own: Vec<&str> = OWN.to_vec();
    own.sort();
    assert_eq!(own, ["--background", "--backup", "--help", "--version", "--window", "-V", "-h"]);
    assert_eq!(WINDOW, "--window");
    assert_eq!(TUI, if cfg!(windows) { "hersir-tui.exe" } else { "hersir-tui" });
    // main.rs treats each of them before it would open the window (and Windows attaches a console for the ones that print)
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    for o in ["\"--version\"", "\"-V\"", "\"--help\"", "\"-h\"", "\"--backup\""] {
        assert!(main.contains(o), "main.rs handles {o}");
    }
}

/// GA-427: main.rs answers --version, --help, --backup and --window --background before it reads the login shell's PATH
/// (`adopt_login_path`, up to 5 seconds on macOS, and ending the shell can add a line on stderr), and it still reads it
/// once, after `terminal_app::open` and before `gizai_lib::run`, with nothing before it that starts a thread.
#[test]
fn main_answers_its_own_options_before_it_reads_the_login_shell_and_reads_it_before_run() {
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    let body = &main[main.find("fn main() {").expect("fn main")..];
    let at = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle} not in main"));
    let adopt = at("gizai_lib::shell_path::adopt_login_path();");
    assert_eq!(body.matches("adopt_login_path()").count(), 1, "adopt_login_path once");
    assert!(at("gizai_lib::terminal_app::open(&args);") < adopt, "terminal_app::open first");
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
    let wb = terminal_app::window_and_background::<&str>;
    assert!(wb(&["--window", "--background"]));
    assert!(wb(&["--background", "--window"]));
    assert!(wb(&["chief", "--window", "--background"]));
    assert!(!wb(&["--window"]));
    assert!(!wb(&["--background"]));
    assert!(!wb(&[]));
    assert!(!wb(&["--windows", "--background"]), "only --window itself");
}

#[cfg(unix)]
fn executable(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn hersir_tui_is_found_beside_the_resolved_program_then_beside_the_link() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    // resolved: macOS's temporary folder is under /var, a link to /private/var, and beside() tries the resolved folder first
    let base = tmp.path().canonicalize().unwrap();
    let beside = terminal_app::beside;

    // a plain folder: hersir and an executable hersir-tui
    let plain = base.join("plain");
    std::fs::create_dir(&plain).unwrap();
    executable(&plain.join("hersir"), "#!/bin/sh\n");
    assert_eq!(beside(&plain.join("hersir")), None, "no hersir-tui yet");
    executable(&plain.join("hersir-tui"), "#!/bin/sh\n");
    assert_eq!(beside(&plain.join("hersir")), Some(plain.join("hersir-tui")));
    // a hersir-tui that isn't executable, or is a folder, isn't a program
    std::fs::set_permissions(plain.join("hersir-tui"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(beside(&plain.join("hersir")), None, "not executable");
    std::fs::remove_file(plain.join("hersir-tui")).unwrap();
    std::fs::create_dir(plain.join("hersir-tui")).unwrap();
    assert_eq!(beside(&plain.join("hersir")), None, "a folder");

    // install.sh on macOS: lib/hersir/hersir links to Hersir.app/Contents/MacOS/hersir, where hersir-tui is
    let macos = base.join("lib/hersir/Hersir.app/Contents/MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    executable(&macos.join("hersir"), "#!/bin/sh\n");
    executable(&macos.join("hersir-tui"), "#!/bin/sh\n");
    let lib = base.join("lib/hersir");
    std::os::unix::fs::symlink(macos.join("hersir"), lib.join("hersir")).unwrap();
    let found = beside(&lib.join("hersir")).unwrap();
    assert_eq!(found.canonicalize().unwrap(), macos.join("hersir-tui").canonicalize().unwrap(), "inside Hersir.app");
    // with one beside the link as well, the resolved program's folder wins
    executable(&lib.join("hersir-tui"), "#!/bin/sh\n");
    assert_eq!(beside(&lib.join("hersir")).unwrap().canonicalize().unwrap(), macos.join("hersir-tui").canonicalize().unwrap());
    // and without one in Hersir.app, the one beside the link is used
    std::fs::remove_file(macos.join("hersir-tui")).unwrap();
    assert_eq!(beside(&lib.join("hersir")), Some(lib.join("hersir-tui")));
}

#[test]
fn help_names_hersir_in_a_terminal_chief_window_and_background() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_hersir")).arg("--help").output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    for option in ["--window", "--background", "--backup"] {
        assert!(help.lines().any(|l| l.starts_with(option)), "a line for {option}: {help}");
    }
    assert!(help.lines().any(|l| l.starts_with("--window") && l.contains("opens the window")
        && l.contains("shows the window of the Hersir that runs")), "{help}");
    if cfg!(windows) {
        assert!(help.contains("Usage: hersir [--window | --background | --backup [name] | --version | --help]"), "{help}");
        assert!(help.contains("Without options it opens the window. In a terminal, type hersir-tui"), "{help}");
        assert!(help.contains("hersir-tui chief"), "{help}");
    } else {
        assert!(help.contains("Usage: hersir [chief] | hersir [--window | --background | --backup [name] | --version | --help]"), "{help}");
        assert!(help.contains("In a terminal, hersir opens Hersir right there (hersir-tui"), "{help}");
        assert!(help.contains("Without a terminal (the app menu, the Dock, the desktop entry), or without hersir-tui beside it, hersir opens the window."), "{help}");
        assert!(help.lines().any(|l| l.starts_with("chief") && l.contains("hersir-tui chief")), "{help}");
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

/// End to end: the real hersir binary in a pseudo-terminal, with a fake hersir-tui beside it.
#[cfg(unix)]
mod in_a_terminal {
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

    /// Stands in for hersir-tui: writes its process id, whether stdin and stdout are a terminal, and its arguments to
    /// FAKE_TUI_OUT, says so on the terminal, and exits with FAKE_TUI_EXIT.
    const FAKE_TUI: &str = r#"#!/bin/sh
if [ -t 0 ]; then tin=tty; else tin=no; fi
if [ -t 1 ]; then tout=tty; else tout=no; fi
{
  echo "pid=$$"
  echo "stdin=$tin"
  echo "stdout=$tout"
  echo "argc=$#"
  for a in "$@"; do echo "arg=$a"; done
} > "$FAKE_TUI_OUT"
echo "fake hersir-tui ran"
exit "${FAKE_TUI_EXIT:-0}"
"#;

    struct Install {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
        hersir: PathBuf,
        record: PathBuf,
    }

    /// A folder with this build's hersir (a hard link, else a copy) and the fake hersir-tui beside it, under the target
    /// folder (the same file system as the build, for the hard link).
    fn install() -> Install {
        let tmp = tempfile::Builder::new().prefix("ga417-").tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        // resolved, as beside() tries the resolved folder first
        let dir = tmp.path().canonicalize().unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let hersir = bin.join("hersir");
        if std::fs::hard_link(env!("CARGO_BIN_EXE_hersir"), &hersir).is_err() {
            std::fs::copy(env!("CARGO_BIN_EXE_hersir"), &hersir).unwrap();
        }
        super::executable(&bin.join("hersir-tui"), FAKE_TUI);
        for d in ["home", "data", "claude", "xdg/data", "xdg/config", "xdg/cache"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        // the test only runs hersir where it can't open the window: it finds the fake
        assert_eq!(gizai_lib::terminal_app::beside(&hersir), Some(bin.join("hersir-tui")));
        let record = dir.join("tui-record.txt");
        Install { _tmp: tmp, dir, hersir, record }
    }

    /// hersir with `args` in a pseudo-terminal, with a scratch HOME, data and Claude folder, no display and no D-Bus;
    /// its (pid, exit code, terminal output).
    fn run(i: &Install, args: &[&str], tui_exit: u8) -> (i64, i64, String) {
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
            .env("FAKE_TUI_EXIT", tui_exit.to_string())
            .arg("-c")
            .arg(PTY)
            .arg(&result)
            .arg(&i.hersir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "the pty runner");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&result).unwrap()).unwrap();
        (v["pid"].as_i64().unwrap(), v["code"].as_i64().unwrap(), v["out"].as_str().unwrap().to_string())
    }

    /// What the fake hersir-tui wrote, when it ran.
    fn record(i: &Install) -> Option<Vec<String>> {
        std::fs::read_to_string(&i.record).ok().map(|t| t.lines().map(String::from).collect())
    }

    fn fresh(i: &Install) {
        let _ = std::fs::remove_file(&i.record);
    }

    #[test]
    fn hersir_in_a_terminal_runs_hersir_tui_in_its_own_place() {
        let i = install();
        let (pid, code, out) = run(&i, &[], 0);
        let rec = record(&i).unwrap_or_else(|| panic!("hersir-tui didn't run; the terminal showed: {out}"));
        assert_eq!(rec, [format!("pid={pid}"), "stdin=tty".into(), "stdout=tty".into(), "argc=0".into()],
            "exec: the same process, the terminal as its stdin and stdout, no arguments");
        assert_eq!(code, 0);
        assert!(out.contains("fake hersir-tui ran"), "{out}");
        assert!(!out.contains("so the window opens"), "{out}");
    }

    #[test]
    fn hersir_chief_runs_hersir_tui_chief_and_options_pass_on() {
        let i = install();
        let (pid, _, out) = run(&i, &["chief"], 0);
        assert_eq!(record(&i).unwrap_or_else(|| panic!("{out}")),
            [format!("pid={pid}"), "stdin=tty".into(), "stdout=tty".into(), "argc=1".into(), "arg=chief".into()]);
        fresh(&i);
        let (_, _, out) = run(&i, &["chief", "--theme", "light"], 0);
        let rec = record(&i).unwrap_or_else(|| panic!("{out}"));
        assert_eq!(rec[3..], ["argc=3", "arg=chief", "arg=--theme", "arg=light"]);
        fresh(&i);
        let (_, _, out) = run(&i, &["--config", "/nowhere/config.toml"], 0);
        let rec = record(&i).unwrap_or_else(|| panic!("{out}"));
        assert_eq!(rec[3..], ["argc=2", "arg=--config", "arg=/nowhere/config.toml"]);
    }

    /// With no hersir-tui in its folder, or one that doesn't start, hersir in a terminal says so in one line and goes on
    /// to the window, as before this card. Here there is no display, so the window can't open: what counts is that
    /// hersir-tui didn't run and the line says why (QA round 2).
    #[test]
    fn without_hersir_tui_in_its_folder_hersir_says_so_and_opens_the_window() {
        let i = install();
        let bin = i.hersir.parent().unwrap().to_path_buf();
        std::fs::remove_file(bin.join("hersir-tui")).unwrap();
        assert_eq!(gizai_lib::terminal_app::beside(&i.hersir), None);
        let (_, _, out) = run(&i, &[], 0);
        assert_eq!(record(&i), None, "{out}");
        assert!(out.contains(&format!("hersir: there is no hersir-tui in {}, so the window opens (hersir-tui comes with Hersir: install Hersir again to get it).",
            bin.display())), "{out}");
        assert!(!out.contains("fake hersir-tui ran"), "{out}");

        // one that isn't a program: not executable, so it isn't the terminal app either
        std::fs::write(bin.join("hersir-tui"), "#!/bin/sh\necho 'fake hersir-tui ran'\n").unwrap();
        assert_eq!(gizai_lib::terminal_app::beside(&i.hersir), None);
        let (_, _, out) = run(&i, &[], 0);
        assert!(out.contains("hersir: there is no hersir-tui in"), "{out}");
        assert!(!out.contains("fake hersir-tui ran"), "{out}");

        // one that is executable but doesn't start (its interpreter isn't there; a file without #! glibc's execvp would
        // hand to /bin/sh): exec fails, and the window opens
        super::executable(&bin.join("hersir-tui"), "#!/nonexistent/ga417-interpreter\n");
        let (_, _, out) = run(&i, &[], 0);
        assert!(out.contains(&format!("hersir: {} doesn't start (", bin.join("hersir-tui").display())), "{out}");
        assert!(out.contains("), so the window opens."), "{out}");
    }

    #[test]
    fn hersir_tuis_exit_code_is_hersirs() {
        let i = install();
        let (_, code, _) = run(&i, &[], 7);
        assert_eq!(code, 7);
        assert!(record(&i).is_some());
    }

    #[test]
    fn hersirs_own_options_in_a_terminal_dont_start_hersir_tui() {
        let i = install();
        let (_, code, out) = run(&i, &["--version"], 0);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out.trim(), format!("hersir {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(record(&i), None, "--version");

        let (_, code, out) = run(&i, &["--help"], 0);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("Usage: hersir [chief]"), "{out}");
        assert_eq!(record(&i), None, "--help");

        let (_, code, out) = run(&i, &["--window", "--background"], 0);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("--window and --background don't go together"), "{out}");
        assert_eq!(record(&i), None, "--window --background");

        // --backup works on the data folder (here a scratch one): it prints where it saved, or why it couldn't
        let (_, code, out) = run(&i, &["--backup", "ga417"], 0);
        assert!(code == 0 || code == 1, "{code}: {out}");
        assert!(!out.contains("fake hersir-tui ran"), "{out}");
        assert_eq!(record(&i), None, "--backup");
        if code == 0 {
            let saved = PathBuf::from(out.trim());
            assert!(saved.starts_with(i.dir.join("data")), "{out}");
            assert!(Path::new(&saved).exists(), "{out}");
        }
    }
}
