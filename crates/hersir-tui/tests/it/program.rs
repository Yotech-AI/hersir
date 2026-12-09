//! The program `hersir-tui`: its arguments, and in a real terminal (a pseudo-terminal from util-linux's `script`, on
//! Linux) `--demo` opening the board with no Hersir, and the terminal as it was after q, Ctrl+C or a panic: raw mode
//! off, the alternate screen left, the mouse off, the cursor shown, the colours reset, nothing left on the screen.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_hersir-tui");

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN)
        .args(args)
        .env_remove("HERSIR_TUI_TEST_PANIC")
        .env_remove("HERSIR_DATA_DIR")
        .env_remove("GIZAI_DATA_DIR")
        .output()
        .unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn its_arguments() {
    for help in ["--help", "-h"] {
        let (code, out, _) = run(&[help]);
        assert_eq!(code, 0);
        // GA-432: `chief [<name>]`, the two lines word for word
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines.contains(&"Usage: hersir-tui [chief [<name>]] [--demo] [--theme dark|light] [--config <path>] [--print-config]"), "{out}");
        assert!(
            lines.contains(&"  chief [<name>]    Only the Chief's sessions, full screen, on <name> (like DSO) or the default; Ctrl+] closes hersir-tui and the sessions keep running"),
            "{out}"
        );
        for option in ["chief", "Ctrl+]", "--demo", "--theme <theme>", "-h, --help", "-V, --version", "HERSIR_DATA_DIR", "NO_COLOR=1"] {
            assert!(out.contains(option), "{option} in {out}");
        }
        // GA-429: > in the Chief's pane works at any time, and the help ends with it, word for word
        let last = out.trim_end().lines().last().unwrap_or_default();
        assert_eq!(last, "Chief's CLI: Ctrl+] leaves it, and > opens Hersir's commands (>> types a >).", "{out}");
        assert!(!out.contains("start of a message") && !out.contains("message's start"), "{out}");
    }
    for version in ["--version", "-V"] {
        let (code, out, _) = run(&[version]);
        assert_eq!(code, 0);
        assert_eq!(out, format!("hersir-tui {}\n", env!("CARGO_PKG_VERSION")));
    }
    // a debug build without a test Hersir's data folder named never reaches yours, and says so without touching the
    // terminal (GA-406: a release build connects to the Hersir on this computer)
    let (code, out, err) = run(&[]);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    assert!(err.contains("HERSIR_DATA_DIR") && err.contains("hersir-tui --demo"), "{err}");
    let (code, _, err) = run(&["--demo", "--bogus"]);
    assert_eq!(code, 2);
    assert!(err.contains("--bogus"), "{err}");
    let (code, _, err) = run(&["--demo", "--theme", "purple"]);
    assert_eq!(code, 2);
    assert!(err.contains("dark or light"), "{err}");
    let (code, _, _) = run(&["--demo", "--theme"]);
    assert_eq!(code, 2);
    // GA-432: `chief` takes one name at most; a second is refused, before anything is drawn or started
    for args in [&["chief", "DSO", "YO"][..], &["chief", "DSO", "YO", "--demo"], &["--demo", "chief", "DSO", "YO"]] {
        let (code, out, err) = run(args);
        assert_eq!(code, 2, "{args:?}");
        assert!(out.is_empty(), "{args:?}: {out}");
        assert!(err.starts_with("hersir-tui doesn't know YO.\n"), "{args:?}: {err}");
    }
    // a name without `chief` isn't one
    let (code, _, err) = run(&["--demo", "DSO"]);
    assert_eq!(code, 2);
    assert!(err.starts_with("hersir-tui doesn't know DSO.\n"), "{err}");
}

/// `--print-config` prints every setting with its default and a comment (config.rs's text), and touches nothing else;
/// `--help` names it and `--config`; `--config` without a path says it takes one.
#[test]
fn print_config_and_config_as_arguments() {
    let (code, out, err) = run(&["--print-config"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, hersir_tui::config::print());
    assert!(out.contains("theme = \"auto\"") && out.contains("[layout]") && out.contains("runs_on = \"\""), "{out}");
    let (code, out, _) = run(&["--demo", "--print-config"]);
    assert_eq!((code, out), (0, hersir_tui::config::print()), "with --demo too, without a terminal");
    let (_, help, _) = run(&["--help"]);
    for option in ["--config <path>", "--print-config", "[--config <path>] [--print-config]"] {
        assert!(help.contains(option), "{option} in {help}");
    }
    let (code, out, err) = run(&["--demo", "--config"]);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    assert!(err.contains("--config takes the path of a settings file"), "{err}");
}

/// The part of a pseudo-terminal run between its start and its exit.
fn ran(p: &Pty) -> &str {
    &p.out[p.out.find("STTY1=").unwrap()..p.out.find("EXIT=").unwrap()]
}

/// A folder of the test's own, with `config/hersir/config.toml` holding `config` (None: no file) and an empty `state`.
fn folders(name: &str, config: Option<&str>) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ga416-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("config").join("hersir")).unwrap();
    std::fs::create_dir_all(dir.join("state")).unwrap();
    if let Some(text) = config {
        std::fs::write(dir.join("config").join("hersir").join("config.toml"), text).unwrap();
    }
    dir
}

/// Runs `--demo` with the settings and state folders under `dir`, `cols` wide.
fn in_folders(script: &str, dir: &std::path::Path, args: &str, cols: u16, env: &[(&str, &str)], keys: &[&[u8]]) -> Pty {
    let config = dir.join("config").display().to_string();
    let state = dir.join("state").display().to_string();
    let mut all: Vec<(&str, &str)> = vec![("XDG_CONFIG_HOME", &config), ("XDG_STATE_HOME", &state)];
    all.extend_from_slice(env);
    in_pty_at(script, args, cols, &all, keys)
}

/// GA-416, by default: the terminal's title pushed, then "Hersir · N need you" (as the status bar counts), and the status
/// as OSC 7501 (needs you); at the exit, before the alternate screen is left, the status cleared and the terminal's own
/// title back. No focus events and no bell by default. The terminal is given back as before.
#[test]
fn the_title_and_the_status_are_told_and_undone_at_the_exit() {
    let Some(script) = script() else { return };
    let p = in_pty(script, &[], &[b"q"]);
    assert_restored(&p, "0");
    let run = ran(&p);
    let plain = strip(run);
    // the status bar's count: the number before "need you"
    let before = &plain[..plain.find(" need you").expect("◆ N need you on the screen")];
    let n: usize = before.rsplit(' ').next().and_then(|n| n.parse().ok()).expect("a number before need you");
    assert!(plain.contains(&format!("◆ {n} need you")), "{plain}");
    assert!(n > 1);
    let push = run.find("\x1b[22;0t").expect("the terminal's title pushed");
    let title = run.find(&format!("\x1b]2;Hersir · {n} need you\x07")).unwrap_or_else(|| panic!("the title in {run:?}"));
    assert!(push < title, "pushed before it is set");
    let msg = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, format!("{n} need you"));
    let status = run.find(&format!("\x1b]7501;state=blocked:kind=question:app=hersir:msg={msg}\x1b\\")).unwrap_or_else(|| panic!("the status in {run:?}"));
    let leave = run.rfind("\x1b[?1049l").unwrap();
    let clear = run.rfind("\x1b]7501;state=clear\x1b\\").expect("the status cleared at the exit");
    let back = run.rfind("\x1b]2;\x07\x1b[23;0t").expect("an empty title, then the terminal's own popped");
    assert!(status < clear && title < back, "undone after it was told");
    assert!(clear < leave && back < leave, "undone before the alternate screen is left");
    assert_eq!(run.matches("\x1b[22;0t").count(), 1, "pushed once");
    assert_eq!(run.matches("\x1b[23;0t").count(), 1, "popped once");
    assert!(!run.contains("\x1b[?1004h"), "no focus events without bell = true");
    assert_eq!(run.matches('\x07').count(), run.matches("\x1b]2;").count(), "no BEL but each title's end");
    // the theme is asked of the terminal (OSC 11, then DA1), which here answers nothing: dark
    assert!(run.contains("\x1b]11;?\x1b\\\x1b[c"), "the background asked");
}

/// GA-416: Ctrl+C and a panic undo the title and the status too.
#[test]
fn ctrl_c_and_a_panic_undo_the_title_and_the_status() {
    let Some(script) = script() else { return };
    for (env, keys, exit) in [(vec![], vec![&b"\x03"[..]], "0"), (vec![("HERSIR_TUI_TEST_PANIC", "1")], vec![], "101")] {
        let p = in_pty(script, &env, &keys);
        assert_restored(&p, exit);
        let run = ran(&p);
        let leave = run.rfind("\x1b[?1049l").unwrap();
        assert!(run.rfind("\x1b]7501;state=clear\x1b\\").is_some_and(|c| c < leave), "cleared: {env:?} {run:?}");
        assert!(run.rfind("\x1b]2;\x07\x1b[23;0t").is_some_and(|c| c < leave), "the title back: {env:?}");
    }
}

/// GA-416: `mouse = false` doesn't take the mouse; `bell = true` asks for focus events and stops them at the exit;
/// `title = false` and `status = false` write neither; `layout.chief = "off"` hides the Chief's pane; NO_COLOR still wins
/// over `color = "truecolor"`; and config.toml is the same file after.
#[test]
fn the_settings_in_a_terminal() {
    let Some(script) = script() else { return };
    let config = "# mine\nmouse = false\nbell = true\ntitle = false\nstatus = false\ncolor = \"truecolor\"\n[layout]\nchief = \"off\"\n";
    let dir = folders("settings", Some(config));
    let file = dir.join("config").join("hersir").join("config.toml");
    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
    let p = in_folders(script, &dir, "--demo", 160, &[("NO_COLOR", "1")], &[b"j", b"q"]);
    assert_eq!(p.line("EXIT="), "0", "{:?}", p.out);
    assert_eq!(p.line("STTY1="), p.line("STTY2="));
    let run = ran(&p);
    assert!(!run.contains("\x1b[?1000h") && !run.contains("\x1b[?1006h"), "the mouse isn't taken: {run:?}");
    let leave = run.rfind("\x1b[?1049l").unwrap();
    let on = run.find("\x1b[?1004h").expect("focus events asked for with bell = true");
    let off = run.rfind("\x1b[?1004l").expect("and stopped at the exit");
    assert!(on < off && off < leave);
    assert!(!run.contains("\x1b]2;"), "no title");
    assert!(!run.contains("7501;state"), "no status");
    assert!(!run.contains("\x1b[38;2;") && !run.contains("\x1b[38;5;"), "NO_COLOR wins over color");
    let plain = strip(run);
    assert!(!plain.contains("Chief ·"), "the Chief's pane is off: {plain}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), config, "config.toml as it was");
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), modified, "and never written");
    // color = "256" with COLORTERM=truecolor: 256 colours; theme = "light" is light
    let dir = folders("color", Some("color = 256\ntheme = \"light\"\n"));
    let p = in_folders(script, &dir, "--demo", 100, &[("COLORTERM", "truecolor")], &[b"q"]);
    let run = ran(&p);
    assert!(run.contains("\x1b[38;5;") && !run.contains("\x1b[38;2;"), "256 colours as set");
    assert!(!run.contains("\x1b]11;?"), "a fixed theme asks nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// GA-416: inside tmux (`TMUX` set) the status goes through tmux's passthrough, each ESC doubled; the title doesn't.
#[test]
fn inside_tmux_the_status_goes_through_its_passthrough() {
    let Some(script) = script() else { return };
    let p = in_pty(script, &[("TMUX", "/tmp/tmux-1000/default,4242,0"), ("TERM", "tmux-256color"), ("COLORTERM", "truecolor")], &[b"q"]);
    assert_restored(&p, "0");
    let run = ran(&p);
    assert!(run.contains("\x1bPtmux;\x1b\x1b]7501;state=blocked:kind=question:app=hersir:msg="), "{run:?}");
    assert!(run.contains("\x1bPtmux;\x1b\x1b]7501;state=clear\x1b\x1b\\\x1b\\"), "cleared through it too");
    assert_eq!(run.matches("\x1b]7501;").count(), run.matches("\x1b\x1b]7501;").count(), "never bare");
    assert!(run.contains("\x1b]2;Hersir · "), "the title as it is");
    assert!(run.contains("\x1b[38;2;"), "24-bit colour from COLORTERM inside tmux");
}

/// GA-416: what is wrong in the settings shows in the status bar, and the defaults are used: a wrong value, a key clash,
/// a file that isn't TOML, a `--config` file that isn't there. `--config` reads another file than config.toml.
#[test]
fn whats_wrong_in_the_settings_shows_in_the_status_bar() {
    let Some(script) = script() else { return };
    let dir = folders("wrong", Some("theme = \"blue\"\n[keys]\n\"q\" = \"j\"\n"));
    let p = in_folders(script, &dir, "--demo", 200, &[], &[b"q"]);
    assert_restored(&p, "0");
    let plain = strip(ran(&p));
    // each line, joined with ·, in the file's order of settings (as TOML reads them)
    assert!(
        plain.contains("config.toml: [keys] j for q is taken: j already does something else; q stays · config.toml: theme is auto, dark or light, not \"blue\"; auto is used"),
        "{plain}"
    );
    // not TOML
    let dir = folders("nottoml", Some("theme = \"dark\"\nbell = \n"));
    let p = in_folders(script, &dir, "--demo", 200, &[], &[b"q"]);
    assert_restored(&p, "0");
    let plain = strip(ran(&p));
    assert!(plain.contains("config.toml isn't valid TOML on line 2 ("), "{plain}");
    assert!(plain.contains("every setting is its default"), "{plain}");
    // --config: another file, read instead of config.toml (which would hide the Chief's pane)
    let dir = folders("other", Some("[layout]\nchief = \"off\"\n"));
    let other = dir.join("other.toml");
    std::fs::write(&other, "[layout]\nchief = \"right\"\nchief_width = 50\n").unwrap();
    let p = in_folders(script, &dir, &format!("--demo --config '{}'", other.display()), 160, &[], &[b"q"]);
    assert_restored(&p, "0");
    let plain = strip(ran(&p));
    assert!(plain.contains("1 Chief 2 DSO + Claude Code"), "the Chief's pane shows, as other.toml says: {plain}");
    assert!(!plain.contains("isn't there"), "{plain}");
    // --config=path, missing
    let missing = dir.join("missing.toml");
    let p = in_folders(script, &dir, &format!("--demo --config='{}'", missing.display()), 200, &[], &[b"q"]);
    assert_restored(&p, "0");
    let plain = strip(ran(&p));
    assert!(plain.contains("missing.toml isn't there; every setting is its default"), "{plain}");
    assert!(plain.contains("1 Chief 2 DSO + Claude Code"), "the defaults, not config.toml's: {plain}");
    for name in ["wrong", "nottoml", "other"] {
        let _ = std::fs::remove_dir_all(dir.parent().unwrap().join(format!("ga416-{name}-{}", std::process::id())));
    }
}

/// GA-416: closed with the sidebar shown, hersir-tui starts with it shown; closed with it hidden, hidden; a broken
/// state.toml: hidden. state.toml is in `$XDG_STATE_HOME/hersir/`; config.toml is never written.
#[test]
fn the_sidebar_is_kept_between_runs() {
    let Some(script) = script() else { return };
    let config = "# my settings, my comments\ntheme = \"dark\"\n";
    let dir = folders("kept", Some(config));
    let file = dir.join("config").join("hersir").join("config.toml");
    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
    let state = dir.join("state").join("hersir").join("state.toml");
    let sidebar_shows = |p: &Pty| {
        let plain = strip(ran(p));
        plain.contains("Memory") && plain.contains("Usage") && plain.contains("Settings")
    };
    // the first run: hidden; >sidebar shows it, and q
    let p = in_folders(script, &dir, "--demo", 160, &[], &[b"q"]);
    assert!(!sidebar_shows(&p), "hidden the first time");
    assert!(!state.exists(), "nothing written while it didn't change");
    let p = in_folders(script, &dir, "--demo", 160, &[], &[b">sidebar", b"\r", b"q"]);
    assert_restored(&p, "0");
    assert!(std::fs::read_to_string(&state).unwrap().contains("sidebar = true"));
    // the next run: shown from the start
    let p = in_folders(script, &dir, "--demo", 160, &[], &[b"q"]);
    assert!(sidebar_shows(&p), "shown, as at the last close: {}", strip(ran(&p)));
    // hidden, then q: hidden at the next
    let p = in_folders(script, &dir, "--demo", 160, &[], &[b">sidebar", b"\r", b"q"]);
    assert_restored(&p, "0");
    assert!(std::fs::read_to_string(&state).unwrap().contains("sidebar = false"));
    let p = in_folders(script, &dir, "--demo", 160, &[], &[b"q"]);
    assert!(!sidebar_shows(&p));
    // broken: hidden, without a word, and no crash
    std::fs::write(&state, "sidebar = tr").unwrap();
    let p = in_folders(script, &dir, "--demo", 160, &[], &[b"q"]);
    assert_restored(&p, "0");
    assert!(!sidebar_shows(&p));
    assert!(!strip(ran(&p)).contains("state.toml"), "without a word");
    // hersir-tui chief starts without it
    hersir_tui::config::State { sidebar: true }.write(&state).unwrap();
    let p = in_folders(script, &dir, "chief --demo", 160, &[], &[b"\x1d"]);
    assert_restored(&p, "0");
    assert!(!sidebar_shows(&p));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), config, "config.toml as it was");
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), modified, "and never written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// util-linux's `script`, which runs a command in a pseudo-terminal; None where there is none (macOS, Windows).
fn script() -> Option<&'static str> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let out = Command::new("script").arg("--version").output().ok()?;
    String::from_utf8_lossy(&out.stdout).contains("util-linux").then_some("script")
}

/// What a run in a pseudo-terminal printed, and how it ended.
struct Pty {
    out: String,
}

impl Pty {
    fn after(&self, marker: &str) -> &str {
        let i = self.out.find(marker).unwrap_or_else(|| panic!("no {marker:?} in {:?}", self.out));
        &self.out[i + marker.len()..]
    }

    fn line(&self, marker: &str) -> String {
        self.after(marker).lines().next().unwrap_or("").trim().to_string()
    }
}

/// Runs `hersir-tui --demo` in a 100×30 pseudo-terminal, waits for the board, then types `keys` (each a moment after
/// the one before, so a lone Esc isn't read as Alt with the next key); the shell prints the terminal's settings (stty
/// -g) before and after, and the exit code.
fn in_pty(script: &str, env: &[(&str, &str)], keys: &[&[u8]]) -> Pty {
    in_pty_with(script, "--demo", env, keys)
}

/// `in_pty` with other arguments (`chief --demo`).
fn in_pty_with(script: &str, args: &str, env: &[(&str, &str)], keys: &[&[u8]]) -> Pty {
    in_pty_at(script, args, 100, env, keys)
}

/// A settings folder and a state folder of the tests' own, empty (GA-416): a run never reads your `config.toml` or
/// writes your `state.toml`. A test that sets `XDG_CONFIG_HOME` or `XDG_STATE_HOME` itself uses its own.
fn own_folders() -> (String, String) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ga416-pty-{}", std::process::id()));
    let (config, state) = (dir.join("config"), dir.join("state"));
    std::fs::create_dir_all(&config).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    (config.display().to_string(), state.display().to_string())
}

/// `in_pty_with` in a pseudo-terminal `cols` wide.
fn in_pty_at(script: &str, args: &str, cols: u16, env: &[(&str, &str)], keys: &[&[u8]]) -> Pty {
    in_pty_answering(script, args, cols, env, keys, None)
}

/// `in_pty_at` in a terminal that answers OSC 11 (its background) with `background` (`rgb:rrrr/gggg/bbbb`), then DA1,
/// as a terminal does when it's asked (GA-430); None: it answers neither, as before.
fn in_pty_answering(script: &str, args: &str, cols: u16, env: &[(&str, &str)], keys: &[&[u8]], background: Option<&str>) -> Pty {
    let cmd = format!("stty cols {cols} rows 30; echo STTY1=$(stty -g); '{BIN}' {args}; echo EXIT=$?; echo STTY2=$(stty -g)");
    let (config, state) = own_folders();
    let mut child = Command::new(script)
        .args(["-qefc", &cmd, "/dev/null"])
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .env_remove("COLORTERM")
        .env_remove("HERSIR_TUI_TEST_PANIC")
        .env_remove("TMUX")
        .env_remove("COLORFGBG")
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", &state)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let mut stdout = child.stdout.take().unwrap();
    let reader = {
        let out = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 {
                    break;
                }
                out.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        })
    };
    let has = |s: &str| String::from_utf8_lossy(&out.lock().unwrap()).contains(s);
    let mut stdin = child.stdin.take().unwrap();
    // a terminal answers where its cursor is (ESC [ 6 n, which ratatui asks when it clears the screen): so does this one
    let mut answered = 0;
    let mut told_background = false;
    let mut wait = |what: &str, done: &dyn Fn() -> bool, stdin: &mut std::process::ChildStdin| {
        let start = Instant::now();
        loop {
            let asked = String::from_utf8_lossy(&out.lock().unwrap()).matches("\x1b[6n").count();
            while answered < asked {
                stdin.write_all(b"\x1b[1;1R").unwrap();
                stdin.flush().unwrap();
                answered += 1;
            }
            if let Some(rgb) = background.filter(|_| !told_background && has("\x1b]11;?")) {
                stdin.write_all(format!("\x1b]11;{rgb}\x1b\\\x1b[?62;22c").as_bytes()).unwrap();
                stdin.flush().unwrap();
                told_background = true;
            }
            if done() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "waited 30 s for {what}: {:?}", String::from_utf8_lossy(&out.lock().unwrap()));
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    if !keys.is_empty() {
        // the board is drawn ("Demo data" in the status bar); `hersir-tui chief` has none (GA-432): the Chief's tabs
        wait("the board", &|| (has("Demo") || has("1 Chief")) && has("Backlog"), &mut stdin);
        for k in keys {
            std::thread::sleep(Duration::from_millis(200));
            stdin.write_all(k).unwrap();
            stdin.flush().unwrap();
        }
    }
    wait("the exit", &|| has("STTY2="), &mut stdin);
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(30), "script didn't end");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(stdin);
    reader.join().unwrap();
    let out = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
    Pty { out }
}

/// Checks that the terminal is as it was: raw mode off (the same stty settings), every mode hersir-tui set undone after
/// its last frame, and nothing printed after it left the alternate screen but `rest`.
fn assert_restored(p: &Pty, exit: &str) {
    assert_eq!(p.line("EXIT="), exit, "{:?}", p.out);
    assert_eq!(p.line("STTY1="), p.line("STTY2="), "raw mode is off again (stty -g before and after)");
    let run = &p.out[p.out.find("STTY1=").unwrap()..p.out.find("EXIT=").unwrap()];
    assert_eq!(run.matches("\x1b[?1049h").count(), 1, "the alternate screen once");
    assert_eq!(run.matches("\x1b[?1049l").count(), 1, "and left once");
    let leave = run.rfind("\x1b[?1049l").unwrap();
    let before = &run[..leave];
    let after = &run[leave..];
    assert!(before.contains("\x1b[?1000h") && before.contains("\x1b[?1000l"), "the mouse on, then off");
    assert!(before.rfind("\x1b[?1000l") > before.rfind("\x1b[?1000h"), "the mouse off after it was on");
    assert!(before.rfind("\x1b[0m") > before.rfind("\x1b[?1000l"), "the colours reset after the mouse is off");
    assert!(after.contains("\x1b[?25h"), "the cursor shown after leaving the alternate screen: {after:?}");
    // after the alternate screen: only escape sequences, line ends and the panic's message
    let mut rest = String::new();
    let mut chars = after.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            continue;
        }
        if !c.is_whitespace() {
            rest.push(c);
        }
    }
    let rest = rest.split("thread'main'").next().unwrap().to_string();
    assert!(rest.is_empty(), "nothing left on the screen after hersir-tui, found {rest:?}");
}

#[test]
fn demo_opens_the_board_in_a_terminal_and_q_gives_it_back() {
    let Some(script) = script() else {
        eprintln!("no util-linux script here: the terminal test is skipped");
        return;
    };
    let p = in_pty(script, &[("COLORTERM", "truecolor")], &[b"q"]);
    for word in ["Chief", "Board", "My", "team", "Backlog", "Demo", "need", "you"] {
        assert!(p.out.contains(word), "{word:?} on the screen: {:?}", p.out);
    }
    assert!(p.out.contains("\x1b[38;2;"), "truecolor with COLORTERM=truecolor");
    assert_restored(&p, "0");
}

#[test]
fn ctrl_c_gives_the_terminal_back() {
    let Some(script) = script() else { return };
    let p = in_pty(script, &[], &[b"\x03"]);
    assert!(p.out.contains("\x1b[38;5;"), "256 colours without COLORTERM");
    assert_restored(&p, "0");
}

#[test]
fn keys_then_q_give_the_terminal_back() {
    let Some(script) = script() else { return };
    // the keys, a search, a card and back, the Chief's pane (Tab; q there is its CLI's, GA-413) and out of it (Ctrl+],
    // byte 0x1d), then q
    let p = in_pty(script, &[], &[b"?", b"\x1b", b"l", b"j", b"\r", b"j", b"\x1b", b"/mollie", b"\x1b", b"\t", b"q", b"\x1d", b"q"]);
    assert_restored(&p, "0");
}

/// `hersir-tui chief` (GA-413): only the Chief's session, full screen; what you type and paste reaches its CLI (the
/// demo's echoes it); Ctrl+] (byte 0x1d) closes hersir-tui and gives the terminal back, bracketed paste off again.
#[test]
fn hersir_tui_chief_in_a_terminal_and_ctrl_bracket_gives_it_back() {
    let Some(script) = script() else { return };
    let p = in_pty_with(script, "chief --demo", &[], &[b"hi", b"\x1b[200~pasted one\npasted two\x1b[201~", b"\x1d"]);
    assert_restored(&p, "0");
    let run = &p.out[p.out.find("STTY1=").unwrap()..p.out.find("EXIT=").unwrap()];
    let plain = strip(run);
    // the demo's CLI never asked for bracketed paste: the paste's line break reaches it as Enter
    // GA-432: the header starts with what needs you and the agents at work, then the tabs (`--demo` runs DSO too); no
    // status bar, and the connection only while it has a problem
    for text in ["◆ 8 need you ● 3 at work 1 Chief 2 DSO + Claude Code", "Split GA-403's plan into cards", "hi pasted one", "nothing runs. > pasted two"] {
        assert!(plain.contains(text), "{text:?} in hersir-tui chief: {plain:?}");
    }
    assert!(!plain.contains("Backlog 3"), "only the Chief: {plain:?}");
    assert!(!plain.contains("Demo data") && !plain.contains("? keys"), "no status bar: {plain:?}");
    assert!(run.contains("\x1b[?2004h"), "bracketed paste on");
    let leave = run.rfind("\x1b[?1049l").unwrap();
    assert!(run[..leave].rfind("\x1b[?2004l") > run.rfind("\x1b[?2004h"), "bracketed paste off before leaving");
}

#[test]
fn a_panic_gives_the_terminal_back_before_its_message() {
    let Some(script) = script() else { return };
    let p = in_pty(script, &[("HERSIR_TUI_TEST_PANIC", "1")], &[]);
    assert_restored(&p, "101");
    let leave = p.out.rfind("\x1b[?1049l").unwrap();
    let message = p.out.find("HERSIR_TUI_TEST_PANIC is set").expect("the panic's message");
    assert!(message > leave, "the panic's message shows on the normal screen, after the alternate one is left");
}

#[test]
fn no_color_sends_no_colour() {
    let Some(script) = script() else { return };
    let p = in_pty(script, &[("NO_COLOR", "1"), ("COLORTERM", "truecolor")], &[b"l", b"j", b"\r", b"q"]);
    let run = &p.out[p.out.find("STTY1=").unwrap()..p.out.find("EXIT=").unwrap()];
    // every SGR sequence (ESC [ … m): no colour in it (30–38, 40–48, 90–97, 100–107; 39 and 49 are the default colours)
    for (i, _) in run.match_indices("\x1b[") {
        let params: String = run[i + 2..].chars().take_while(|c| c.is_ascii_digit() || *c == ';').collect();
        if run[i + 2 + params.len()..].starts_with('m') {
            for p in params.split(';').filter_map(|p| p.parse::<u32>().ok()) {
                assert!(!matches!(p, 30..=38 | 40..=48 | 90..=97 | 100..=107), "a colour with NO_COLOR: ESC[{params}m");
            }
        }
    }
    assert_restored(&p, "0");
}

/// GA-430, the program in a real terminal (truecolor, 120 columns): on the theme auto with the terminal's background known
/// (it answers OSC 11, or only COLORFGBG says it) the board paints no `island`; a fixed theme (`--theme`, config.toml's
/// `theme`) and a terminal that says nothing paint it as before. The selected card keeps its fill throughout.
#[test]
fn the_terminals_own_background_on_auto_and_island_when_fixed_or_unknown() {
    let Some(script) = script() else { return };
    const DARK_ISLAND: &str = "48;2;24;26;28m";
    const LIGHT_ISLAND: &str = "48;2;255;255;255m";
    const DARK_SELECTED: &str = "48;2;46;49;56m";
    const LIGHT_SELECTED: &str = "48;2;230;233;240m";
    let truecolor = ("COLORTERM", "truecolor");
    let colorfgbg = ("COLORFGBG", "15;0");
    let check = |what: &str, p: &Pty, paints: Option<&str>, not: &str, selected: &str, asked: bool| {
        assert_eq!(p.line("EXIT="), "0", "{what}: {:?}", p.out);
        let run = ran(p);
        assert!(run.contains(selected), "{what}: the selected card keeps its fill: {run:?}");
        assert!(!run.contains(not), "{what}: no {not:?} in {run:?}");
        if let Some(island) = paints {
            assert!(run.contains(island), "{what}: island {island:?} painted: {run:?}");
        }
        assert_eq!(run.contains("\x1b]11;?"), asked, "{what}: the terminal asked its background");
    };
    // auto, the terminal answers OSC 11 dark (#1a1b26) or light (#fdf6e3): drawn on it
    let p = in_pty_answering(script, "--demo", 120, &[truecolor], &[b"q"], Some("rgb:1a1a/1b1b/2626"));
    check("OSC 11 dark", &p, None, DARK_ISLAND, DARK_SELECTED, true);
    let p = in_pty_answering(script, "--demo", 120, &[truecolor], &[b"q"], Some("rgb:fdfd/f6f6/e3e3"));
    check("OSC 11 light", &p, None, LIGHT_ISLAND, LIGHT_SELECTED, true);
    // auto, no answer but COLORFGBG: drawn on the terminal's own
    let p = in_pty_answering(script, "--demo", 120, &[truecolor, colorfgbg], &[b"q"], None);
    check("only COLORFGBG", &p, None, DARK_ISLAND, DARK_SELECTED, true);
    // auto, nothing said: island (dark), as before
    let p = in_pty_answering(script, "--demo", 120, &[truecolor], &[b"q"], None);
    check("nothing said", &p, Some(DARK_ISLAND), LIGHT_ISLAND, DARK_SELECTED, true);
    // --theme: island, the terminal not asked, whatever it would say
    let p = in_pty_answering(script, "--demo --theme dark", 120, &[truecolor, colorfgbg], &[b"q"], Some("rgb:1a1a/1b1b/2626"));
    check("--theme dark", &p, Some(DARK_ISLAND), LIGHT_ISLAND, DARK_SELECTED, false);
    let p = in_pty_answering(script, "--demo --theme light", 120, &[truecolor, colorfgbg], &[b"q"], Some("rgb:1a1a/1b1b/2626"));
    check("--theme light", &p, Some(LIGHT_ISLAND), DARK_ISLAND, LIGHT_SELECTED, false);
    // config.toml's theme: island too
    for (theme, island, not, selected) in [("dark", DARK_ISLAND, LIGHT_ISLAND, DARK_SELECTED), ("light", LIGHT_ISLAND, DARK_ISLAND, LIGHT_SELECTED)] {
        let dir = folders(&format!("ga430-{theme}"), Some(&format!("theme = \"{theme}\"\n")));
        let p = in_folders(script, &dir, "--demo", 120, &[truecolor, colorfgbg], &[b"q"]);
        check(&format!("theme = {theme:?}"), &p, Some(island), not, selected, false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// `e` in a chat's answer view (GA-410): the editor ($VISUAL before $EDITOR) gets the terminal as it was before
/// hersir-tui (raw mode off, the normal screen, the mouse off) and a file that starts with the box's text; what it saves
/// is sent; then hersir-tui's screen is back as it was (the alternate screen, raw mode and the mouse again, every row drawn
/// again), and q still gives the terminal back. The file is removed after.
#[test]
fn the_editor_gets_the_terminal_and_hersir_tuis_screen_is_back_after() {
    let Some(script) = script() else { return };
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ga410-editor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.display();
    // the "editor": what the terminal is like for it, its file and what the file started with, then the answer saved
    let visual = format!(
        "sh -c 'stty -g > \"{d}/stty\"; echo \"$0\" > \"{d}/file\"; cat \"$0\" > \"{d}/start\"; printf \"From the editor, a longer answer.\" > \"$0\"'"
    );
    // the Inbox, the Chief's question (the 4th item), its box: Start, Esc, e; back to the Inbox, q
    let p = in_pty(script, &[("VISUAL", visual.as_str()), ("EDITOR", "false")], &[b"i", b"j", b"j", b"j", b"\r", b"Start", b"\x1b", b"e", b"\x1b", b"q"]);
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("the editor's {name}: {e}\n{:?}", p.out));
    // the editor ran with the terminal as it was before hersir-tui (raw mode off), on a file with the box's text
    assert_eq!(read("stty").trim(), p.line("STTY1="), "the editor gets the terminal out of raw mode");
    assert_eq!(read("start"), "Start");
    let file = read("file");
    assert!(file.trim().ends_with(".md"), "{file}");
    assert!(!std::path::Path::new(file.trim()).exists(), "the answer's file is removed after");
    // hersir-tui left its screen for the editor and came back to it: twice in, twice out (the editor, then q)
    assert_eq!(p.line("EXIT="), "0", "{:?}", p.out);
    assert_eq!(p.line("STTY1="), p.line("STTY2="), "raw mode is off again at the end");
    let run = &p.out[p.out.find("STTY1=").unwrap()..p.out.find("EXIT=").unwrap()];
    assert_eq!(run.matches("\x1b[?1049h").count(), 2, "the alternate screen, again after the editor");
    assert_eq!(run.matches("\x1b[?1049l").count(), 2);
    let back = run.rfind("\x1b[?1049h").unwrap();
    let away = run.find("\x1b[?1049l").unwrap();
    assert!(away < back, "left for the editor, then back");
    assert!(run[..away].contains("\x1b[?1000l"), "the mouse off for the editor");
    assert!(run[back..].contains("\x1b[?1000h"), "and on again after");
    // the whole screen again: cleared, the chat's header, what was sent, the status bar
    let after = &run[back..];
    assert!(after.contains("\x1b[2J"), "the screen cleared and drawn again whole");
    let plain: String = strip(after);
    for text in ["GFW-5: a wishlist in the browser", "From the editor, a longer answer.", "Sent.", "◆ 7 need you", "Demo data"] {
        assert!(plain.contains(text), "{text:?} after the editor: {plain:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text of a terminal's output without its escape sequences (and with spaces collapsed).
fn strip(out: &str) -> String {
    let mut text = String::new();
    let mut chars = out.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            // a cursor move stands between words
            text.push(' ');
            continue;
        }
        text.push(c);
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
