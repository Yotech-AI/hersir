//! What hersir-tui hands off (card 10, GA-411): which editor, shell and opener it picks, the read-only copy of a file
//! Hersir keeps (Hersir's own file never changes), what reads as text, whether a terminal inside tmux gets pictures;
//! and, in a real terminal (a pseudo-terminal from util-linux's `script`, on Linux) with the fake Hersir, your editor and
//! your shell in the card's worktree with hersir-tui suspended (the terminal given back as it was), Ctrl+C theirs
//! meanwhile, a text file read in the editor as a read-only copy, and hersir-tui back fully drawn after each.
use crate::fake::{self, FakeHersir, Folder, KEY};
use crate::support::demo_json;
use hersir_tui::handoff::{copy_of, editor, is_text, opener, opens_folders, shell};
use hersir_tui::images::{self, Images, in_tmux, passthrough_on};
use std::path::Path;

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
}

#[test]
fn the_editor_is_visual_else_editor_else_nano() {
    assert_eq!(editor(env(&[("VISUAL", "nvim"), ("EDITOR", "vim")])), ["nvim"]);
    assert_eq!(editor(env(&[("EDITOR", "code --wait")])), ["code", "--wait"], "its words split at spaces");
    assert_eq!(editor(env(&[("VISUAL", "  "), ("EDITOR", "hx")])), ["hx"], "an empty VISUAL doesn't count");
    let fallback = if cfg!(windows) { "notepad" } else { "nano" };
    assert_eq!(editor(env(&[])), [fallback]);
    assert_eq!(editor(env(&[("EDITOR", "")])), [fallback]);
}

/// One editor for every `e` (GA-411 with GA-410): the card's worktree and a file to read start the same editor as the
/// Inbox's answer box (`editor::command`), split as a shell splits it, so a path with spaces in quotes stays whole.
#[test]
fn the_card_its_files_and_the_inbox_start_the_same_editor() {
    let cases: [&'static [(&'static str, &'static str)]; 6] = [
        &[("VISUAL", "nvim"), ("EDITOR", "vim")],
        &[("EDITOR", "code --wait")],
        &[("EDITOR", "'/opt/My Editor/bin/edit' -w")],
        &[("VISUAL", "  "), ("EDITOR", "hx")],
        &[("EDITOR", "")],
        &[],
    ];
    for pairs in cases {
        assert_eq!(editor(env(pairs)), hersir_tui::editor::command(env(pairs)), "{pairs:?}");
    }
    assert_eq!(editor(env(&[("EDITOR", "'/opt/My Editor/bin/edit' -w")])), ["/opt/My Editor/bin/edit", "-w"]);
}

#[test]
fn the_shell_is_shell_else_bin_sh() {
    if cfg!(windows) {
        assert_eq!(shell(env(&[("COMSPEC", "C:\\Windows\\system32\\cmd.exe")])), ["C:\\Windows\\system32\\cmd.exe"]);
        assert_eq!(shell(env(&[])), ["cmd.exe"]);
    } else {
        assert_eq!(shell(env(&[("SHELL", "/usr/bin/fish")])), ["/usr/bin/fish"]);
        assert_eq!(shell(env(&[("SHELL", "")])), ["/bin/sh"]);
        assert_eq!(shell(env(&[])), ["/bin/sh"]);
    }
}

/// An editor that opens folders gets `.` (the worktree); nano and the like start in it without a file.
#[test]
fn editors_that_open_folders_get_the_folder() {
    for e in ["vim", "nvim", "hx", "emacs", "code", "/usr/bin/vim", "subl", "zed"] {
        assert!(opens_folders(e), "{e} opens a folder");
    }
    for e in ["nano", "/usr/bin/nano", "pico", "micro", "notepad", "Notepad.exe"] {
        assert!(!opens_folders(e), "{e} takes files only");
    }
    // a Windows path is one only on Windows
    if cfg!(windows) {
        assert!(!opens_folders("C:\\Windows\\notepad.exe"));
    }
}

#[test]
fn the_system_opens_files_and_addresses_with_its_own_opener() {
    let file = opener("/tmp/a b.png", false);
    let url = opener("https://github.com/o/r/pull/41?x=1&y=2", true);
    if cfg!(target_os = "macos") {
        assert_eq!(file, ["open", "/tmp/a b.png"]);
    } else if cfg!(windows) {
        assert_eq!(file, ["cmd", "/C", "start", "", "/tmp/a b.png"]);
        assert_eq!(url, ["rundll32", "url.dll,FileProtocolHandler", "https://github.com/o/r/pull/41?x=1&y=2"]);
        return;
    } else {
        assert_eq!(file, ["xdg-open", "/tmp/a b.png"], "the path as one word");
    }
    assert_eq!(url.last().unwrap(), "https://github.com/o/r/pull/41?x=1&y=2", "the address as one word, & and all");
}

/// A file Hersir keeps opens as a read-only copy under its own name: Hersir's file stays as it is and stays writable;
/// the same copy is used again; a name can't put the copy elsewhere.
#[test]
fn a_file_opens_as_a_read_only_copy_and_hersirs_file_never_changes() {
    let store = Folder::new("store");
    let stored = store.0.join(format!("stored-{}", std::process::id()));
    std::fs::write(&stored, "Green: #2f8f4e\n").unwrap();
    let copy = copy_of(&stored, "colours.txt").unwrap();
    assert_eq!(copy.file_name().unwrap(), "colours.txt", "the file's own name, so its app knows it");
    assert_ne!(copy, stored);
    assert!(copy.starts_with(std::env::temp_dir().join("hersir-tui")), "in hersir-tui in the temporary folder: {copy:?}");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "Green: #2f8f4e\n");
    assert!(std::fs::metadata(&copy).unwrap().permissions().readonly(), "the copy is read only");
    assert!(std::fs::write(&copy, "changed").is_err() || is_root(), "nothing writes to the copy");
    assert!(!std::fs::metadata(&stored).unwrap().permissions().readonly(), "Hersir's own file keeps its permissions");
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), "Green: #2f8f4e\n");
    // again: the same copy
    assert_eq!(copy_of(&stored, "colours.txt").unwrap(), copy);
    // a name with folders in it stays in the copy's folder
    let odd = copy_of(&stored, "../../etc/passwd").unwrap();
    assert_eq!(odd.parent(), copy.parent());
    assert_eq!(odd.file_name().unwrap(), "passwd");
    // Hersir's file changed size (another file under the same stored name): a new copy
    std::fs::write(&stored, "Green: #2f8f4e\nCream: #f6f1e7\n").unwrap();
    let again = copy_of(&stored, "colours.txt").unwrap();
    assert_eq!(std::fs::read_to_string(&again).unwrap(), "Green: #2f8f4e\nCream: #f6f1e7\n");
    assert!(std::fs::metadata(&again).unwrap().permissions().readonly());
    let _ = std::fs::remove_dir_all(copy.parent().unwrap());
}

#[cfg(unix)]
fn is_root() -> bool {
    // SAFETY: getuid has no preconditions.
    unsafe { libc::getuid() == 0 }
}

#[cfg(not(unix))]
fn is_root() -> bool {
    false
}

#[test]
fn what_reads_as_text() {
    let dir = Folder::new("text");
    let write = |name: &str, bytes: &[u8]| {
        let p = dir.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    let json = write("a", b"{\"id\": 1}");
    let png = write("b", include_bytes!("../../demo/shot.png"));
    let utf8 = write("c", "Crème brûlée €\n".as_bytes());
    let nul = write("d", b"abc\0def");
    assert!(is_text(&json, Some("application/json")));
    assert!(is_text(&json, Some("text/markdown")));
    assert!(!is_text(&png, Some("image/png")));
    assert!(!is_text(&json, Some("application/pdf")), "a PDF by its type, whatever its bytes");
    assert!(is_text(&utf8, None), "UTF-8 without a type");
    assert!(!is_text(&png, None), "a picture without a type");
    assert!(!is_text(&nul, None));
    assert!(!is_text(&dir.0.join("missing"), None));
}

/// Inside tmux pictures need its passthrough on (`on` or `all`); hersir-tui never turns it on, and off means the
/// system viewer without asking the terminal anything.
#[test]
fn inside_tmux_pictures_need_its_passthrough_on() {
    assert!(passthrough_on("on\n"));
    assert!(passthrough_on("all"));
    assert!(!passthrough_on("off\n"));
    assert!(!passthrough_on(""));
    assert!(in_tmux(&env(&[("TMUX", "/tmp/tmux-1000/default,123,0")])));
    assert!(in_tmux(&env(&[("TERM", "tmux-256color")])));
    assert!(in_tmux(&env(&[("TERM_PROGRAM", "tmux")])));
    assert!(!in_tmux(&env(&[("TERM", "xterm-kitty")])));
    assert!(!in_tmux(&env(&[("TMUX", "")])));
    // a pane tmux doesn't know (or no tmux here): no passthrough, so no pictures, and the terminal isn't asked
    let detected = images::detect(env(&[("TMUX", "/tmp/no-such-tmux,1,0"), ("TMUX_PANE", "%999999")]));
    assert!(matches!(detected, Images::No), "{detected:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// In a real terminal

#[cfg(target_os = "linux")]
fn script() -> Option<&'static str> {
    let out = std::process::Command::new("script").arg("--version").output().ok()?;
    String::from_utf8_lossy(&out.stdout).contains("util-linux").then_some("script")
}

/// hersir-tui on the fake Hersir in a 120×30 pseudo-terminal: a card whose latest run has its worktree here and no run
/// working; `e` runs your editor there, `!` your shell, and on the card's Files `e` reads a text file in the editor. The
/// editor and the shell (shell scripts) write where they ran, their arguments and the terminal's settings, then Ctrl+C
/// reaches hersir-tui as a terminal sends it; hersir-tui keeps running and draws everything again after each.
#[cfg(target_os = "linux")]
#[test]
fn the_editor_and_the_shell_run_in_the_worktree_with_hersir_tui_suspended_and_it_comes_back_drawn() {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    let Some(script) = script() else {
        eprintln!("no util-linux script here: the terminal test is skipped");
        return;
    };
    let work = Folder::new("handoff");
    let worktree = work.0.join("worktree GFW");
    std::fs::create_dir_all(&worktree).unwrap();
    let log = work.0.join("log");
    let stored = work.0.join("stored-file-1");
    std::fs::write(&stored, "Hersir's own file\n").unwrap();
    // the editor and the shell: what they got, then Ctrl+C as the terminal sends it to every program in it
    let report = format!(
        r#"n=$(cat "{log}.n" 2>/dev/null || echo 0); n=$((n+1)); echo $n > "{log}.n"
{{
  echo "pwd=$(pwd)"
  echo "args=$*"
  echo "stty=$(stty -g)"
  if [ -n "$1" ] && [ -f "$1" ]; then
    if [ -w "$1" ]; then echo "file=writable"; else echo "file=readonly"; fi
    echo "path=$1"
    echo "content=$(cat "$1")"
  fi
}} > "{log}.$n.tmp"
mv "{log}.$n.tmp" "{log}.$n"
kill -INT $PPID
sleep 0.3
echo "$0-RAN-$n"
"#,
        log = log.display()
    );
    let editor = work.0.join("editor.sh");
    std::fs::write(&editor, &report).unwrap();
    let shell = work.0.join("shell.sh");
    std::fs::write(&shell, format!("#!/bin/sh\n{report}")).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let fake = FakeHersir::start();
    let keychain = fake::keychain(&fake.dir, Some(KEY));
    let mut run = demo_json("list_runs")["$answers"]["01a1b19a-2bec-7456-b39c-26558476a7aa"][0].clone();
    run["worktreePath"] = serde_json::json!(worktree);
    fake.answer("list_runs", serde_json::json!([run]));
    fake.answer("live_runs", serde_json::json!([]));
    let mut file = demo_json("list_files")["$answers"]["01a1b19a-2beb-73fc-aa11-bdbd64248494"][0].clone();
    file["name"] = serde_json::json!("notes.md");
    file["mime"] = serde_json::json!("text/markdown");
    fake.answer("list_files", serde_json::json!([file]));
    fake.answer("open_file", serde_json::json!({ "path": stored, "mime": "text/markdown" }));

    let cmd = format!(
        "stty cols 120 rows 30; echo STTY1=$(stty -g); SHELL='{}' '{}'; echo EXIT=$?; echo STTY2=$(stty -g)",
        shell.display(),
        env!("CARGO_BIN_EXE_hersir-tui")
    );
    let mut child = Command::new(script)
        .args(["-qefc", &cmd, "/dev/null"])
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("HERSIR_DATA_DIR", &fake.dir)
        .env("HERSIR_FAKE_KEYCHAIN", &keychain)
        .env("EDITOR", format!("/bin/sh {}", editor.display()))
        .env_remove("VISUAL")
        .env_remove("HERSIR_TUI_TEST_PANIC")
        .env_remove("TMUX")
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
    let mut stdin = child.stdin.take().unwrap();
    let text = || String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
    // a terminal answers where its cursor is (ESC [ 6 n), as this one does
    let mut answered = 0;
    let mut wait = |what: &str, from: usize, done: &dyn Fn(&str) -> bool, stdin: &mut std::process::ChildStdin| -> usize {
        let start = Instant::now();
        loop {
            let all = text();
            let asked = all.matches("\x1b[6n").count();
            while answered < asked {
                stdin.write_all(b"\x1b[1;1R").unwrap();
                stdin.flush().unwrap();
                answered += 1;
            }
            if done(&all[from.min(all.len())..]) {
                return all.len();
            }
            assert!(start.elapsed() < Duration::from_secs(20), "waited 20 s for {what}: {all:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let press = |stdin: &mut std::process::ChildStdin, k: &[u8]| {
        std::thread::sleep(Duration::from_millis(250));
        stdin.write_all(k).unwrap();
        stdin.flush().unwrap();
    };
    let at = wait("the board", 0, &|s| s.contains("Backlog") && s.contains("fake-pc"), &mut stdin);
    // the selected card, then your editor in its worktree
    press(&mut stdin, b"\r");
    let at = wait("the card", at, &|s| s.contains("Column"), &mut stdin);
    press(&mut stdin, b"e");
    let editor_ran = wait("the editor", at, &|s| s.contains("editor.sh-RAN-1"), &mut stdin);
    let after_editor = wait("the card again", editor_ran, &|s| s.contains("Column"), &mut stdin);
    // your shell
    press(&mut stdin, b"!");
    let shell_ran = wait("the shell", after_editor, &|s| s.contains("shell.sh-RAN-2"), &mut stdin);
    let after_shell = wait("the card again", shell_ran, &|s| s.contains("Column"), &mut stdin);
    // the card's files: e reads the text file in the editor
    press(&mut stdin, b"f");
    let at = wait("the files", after_shell, &|s| s.contains("notes.md"), &mut stdin);
    press(&mut stdin, b"e");
    let read_ran = wait("the editor on the file", at, &|s| s.contains("editor.sh-RAN-3"), &mut stdin);
    wait("the files again", read_ran, &|s| s.contains("notes.md"), &mut stdin);
    press(&mut stdin, b"q");
    wait("the exit", 0, &|s| s.contains("STTY2="), &mut stdin);
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "script didn't end");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(stdin);
    reader.join().unwrap();
    let all = text();
    let line = |marker: &str| all[all.find(marker).unwrap() + marker.len()..].lines().next().unwrap_or_default().trim().to_string();
    assert_eq!(line("EXIT="), "0", "hersir-tui kept running through Ctrl+C and closed with q: {all:?}");
    let cooked = line("STTY1=");
    assert_eq!(cooked, line("STTY2="), "the terminal as it was after q");

    let report = |n: u32| -> std::collections::HashMap<String, String> {
        let text = std::fs::read_to_string(format!("{}.{n}", log.display())).unwrap_or_else(|e| panic!("run {n} wrote nothing ({e}): {all:?}"));
        text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
    };
    // the editor: in the worktree, given `.` (sh opens folders, as editors other than nano do), the terminal not raw
    let e = report(1);
    assert_eq!(Path::new(&e["pwd"]).canonicalize().unwrap(), worktree.canonicalize().unwrap(), "the editor in the card's worktree");
    assert_eq!(e["args"], ".");
    assert_eq!(e["stty"], cooked, "hersir-tui gave the terminal back as it was (no raw mode) while the editor ran");
    // the shell: in the worktree, no arguments, the terminal as it was
    let s = report(2);
    assert_eq!(Path::new(&s["pwd"]).canonicalize().unwrap(), worktree.canonicalize().unwrap(), "the shell in the card's worktree");
    assert_eq!(s["args"], "");
    assert_eq!(s["stty"], cooked);
    // the file: a read-only copy named as the file, Hersir's own untouched
    let r = report(3);
    assert_eq!(r["file"], "readonly", "the editor got a read-only copy");
    assert!(r["path"].ends_with("/notes.md"), "{}", r["path"]);
    assert_ne!(Path::new(&r["path"]), stored.as_path());
    assert_eq!(r["content"], "Hersir's own file");
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), "Hersir's own file\n");
    assert_eq!(Path::new(&r["pwd"]), Path::new(&r["path"]).parent().unwrap());

    // the screen: the alternate screen and the mouse left before each ran, taken again after, and everything drawn anew
    for (ran, from, back) in [("editor.sh-RAN-1", 0, after_editor), ("shell.sh-RAN-2", after_editor, after_shell)] {
        let i = all[from..].find(ran).unwrap() + from;
        let before = &all[from..i];
        let left = before.rfind("\x1b[?1049l").unwrap_or_else(|| panic!("the alternate screen left before {ran}"));
        assert!(before.rfind("\x1b[?1049h").is_none_or(|h| h < left), "not taken again before {ran} ends");
        assert!(before[..left].contains("\x1b[?1000l") || before[left..].contains("\x1b[?1000l"), "the mouse off before {ran}");
        assert!(before[left..].contains("\x1b[?25h"), "the cursor shown for {ran}");
        let after = &all[i..back];
        let entered = after.find("\x1b[?1049h").unwrap_or_else(|| panic!("the alternate screen taken again after {ran}"));
        assert!(after[entered..].contains("\x1b[?1000h"), "the mouse on again after {ran}");
        assert!(after[entered..].contains("\x1b[2J"), "the screen cleared after {ran}, so nothing of it stays");
        // drawn anew: the board pane and the card, not only what changed
        for word in ["Chief", "Column", "Assignee", "Priority"] {
            assert!(after[entered..].contains(word), "{word} drawn again after {ran}");
        }
    }
    assert!(hersir_tui::client::answers(&fake.socket()), "Hersir keeps running");
}
