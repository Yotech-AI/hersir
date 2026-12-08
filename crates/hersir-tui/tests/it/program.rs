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
        assert!(out.contains("Usage: hersir-tui [chief] [--demo] [--theme dark|light]"), "{out}");
        for option in ["chief", "Ctrl+]", "--demo", "--theme <theme>", "-h, --help", "-V, --version", "HERSIR_DATA_DIR", "NO_COLOR=1"] {
            assert!(out.contains(option), "{option} in {out}");
        }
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
    let cmd = format!("stty cols 100 rows 30; echo STTY1=$(stty -g); '{BIN}' {args}; echo EXIT=$?; echo STTY2=$(stty -g)");
    let mut child = Command::new(script)
        .args(["-qefc", &cmd, "/dev/null"])
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .env_remove("COLORTERM")
        .env_remove("HERSIR_TUI_TEST_PANIC")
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
    let mut wait = |what: &str, done: &dyn Fn() -> bool, stdin: &mut std::process::ChildStdin| {
        let start = Instant::now();
        loop {
            let asked = String::from_utf8_lossy(&out.lock().unwrap()).matches("\x1b[6n").count();
            while answered < asked {
                stdin.write_all(b"\x1b[1;1R").unwrap();
                stdin.flush().unwrap();
                answered += 1;
            }
            if done() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "waited 30 s for {what}: {:?}", String::from_utf8_lossy(&out.lock().unwrap()));
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    if !keys.is_empty() {
        // the board is drawn
        wait("the board", &|| has("Demo") && has("Backlog"), &mut stdin);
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
    for text in ["Chief · Claude Code", "Split GA-403's plan into cards", "hi pasted one", "nothing runs. > pasted two", "Demo data"] {
        assert!(plain.contains(text), "{text:?} in hersir-tui chief: {plain:?}");
    }
    assert!(!plain.contains("Backlog 3"), "only the Chief: {plain:?}");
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
