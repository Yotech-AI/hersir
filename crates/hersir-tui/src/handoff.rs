//! Handing off to another program: your editor or your shell in a card's worktree, a project's file in your editor
//! (`>edit`), a file Hersir keeps read in your editor or opened in its app, a screenshot in the system viewer, a pull
//! request in the browser.
//!
//! A view asks for one with `Reply::Hand`; the program (`main.rs`) does it, so a test never starts anything. The editor
//! and the shell take the terminal: hersir-tui gives it back (`term::suspend`), stops reading keys, waits for them to
//! exit, then takes it again and draws everything anew. The system app and the browser start beside it, in a session of
//! their own, and hersir-tui goes on.
//!
//! Hersir's own files are never changed: a file to open is a copy under its own name (`copy_of`), read only, in
//! `hersir-tui` in the temporary folder.
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What to hand off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handoff {
    /// `$VISUAL` or `$EDITOR` (else nano; notepad on Windows) in this folder: a card's worktree.
    Editor { dir: PathBuf },
    /// The editor on a file in a folder (`>edit`): started in `dir`, with `file` (relative to it).
    Edit { dir: PathBuf, file: String },
    /// Your shell in this folder.
    Shell { dir: PathBuf },
    /// A text file Hersir keeps (`path`), read in the editor: a read-only copy named `name`.
    Read { path: PathBuf, name: String },
    /// A file Hersir keeps, in the app the system opens it with (a screenshot: the system viewer): a copy named `name`.
    Open { path: PathBuf, name: String },
    /// An address in the browser.
    Browser { url: String },
}

impl Handoff {
    /// It takes the terminal: hersir-tui steps aside until it exits.
    pub fn takes_terminal(&self) -> bool {
        matches!(self, Handoff::Editor { .. } | Handoff::Edit { .. } | Handoff::Shell { .. } | Handoff::Read { .. })
    }

    /// Does it. One that takes the terminal runs until it exits (the caller has given the terminal back first); the
    /// others start and are left running. Why it couldn't, as a sentence.
    pub fn run(&self) -> Result<(), String> {
        let env = |k: &str| std::env::var(k).ok();
        match self {
            Handoff::Editor { dir } => {
                let mut words = editor(env);
                if opens_folders(&words[0]) {
                    words.push(".".into());
                }
                wait_for(&words, Some(dir), "your editor")
            }
            Handoff::Edit { dir, file } => {
                let mut words = editor(env);
                words.push(file.clone());
                wait_for(&words, Some(dir), "your editor")
            }
            Handoff::Shell { dir } => wait_for(&shell(env), Some(dir), "your shell"),
            Handoff::Read { path, name } => {
                let copy = copy_of(path, name).map_err(|e| format!("hersir-tui couldn't make a copy of {name} to read: {e}"))?;
                let mut words = editor(env);
                words.push(copy.to_string_lossy().into_owned());
                wait_for(&words, copy.parent(), "your editor")
            }
            Handoff::Open { path, name } => {
                let copy = copy_of(path, name).map_err(|e| format!("hersir-tui couldn't make a copy of {name} to open: {e}"))?;
                start_beside(&opener(&copy.to_string_lossy(), false))
            }
            Handoff::Browser { url } => start_beside(&opener(url, true)),
        }
    }
}

/// The editor's words, the same as the Inbox's answer box starts (`editor::command`): `$VISUAL`, else `$EDITOR`, split
/// as a shell splits it (`code --wait`); else nano, notepad on Windows.
pub fn editor(env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    crate::editor::command(env)
}

/// Your shell: `$SHELL`, else /bin/sh; on Windows `%COMSPEC%`, else cmd.exe.
pub fn shell(env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let (var, fallback) = if cfg!(windows) { ("COMSPEC", "cmd.exe") } else { ("SHELL", "/bin/sh") };
    let program = env(var).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| fallback.into());
    vec![program]
}

/// Whether the editor opens a folder named as `.` (Vim, Neovim, Helix, Emacs, VS Code and most others); nano, micro and
/// the like only take files, so they start in the folder without one.
pub fn opens_folders(program: &str) -> bool {
    let name = Path::new(program).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    !matches!(name.as_str(), "nano" | "pico" | "micro" | "kak" | "ne" | "joe" | "jed" | "mcedit" | "notepad" | "notepad++" | "edit")
}

/// How the system opens a file or an address: xdg-open on Linux and the BSDs, open on macOS, start on Windows (an
/// address through url.dll, which takes `&` in it as it is).
pub fn opener(what: &str, address: bool) -> Vec<String> {
    let words: &[&str] = if cfg!(target_os = "macos") {
        &["open"]
    } else if cfg!(windows) {
        if address { &["rundll32", "url.dll,FileProtocolHandler"] } else { &["cmd", "/C", "start", ""] }
    } else {
        &["xdg-open"]
    };
    words.iter().map(|w| w.to_string()).chain([what.to_string()]).collect()
}

/// Runs a program in the terminal, in `dir`, and waits for it to exit. Ctrl+C there is the program's: hersir-tui ignores
/// it meanwhile (Linux and macOS), the program gets it as usual.
fn wait_for(words: &[String], dir: Option<&Path>, what: &str) -> Result<(), String> {
    let mut cmd = Command::new(&words[0]);
    cmd.args(&words[1..]).stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let _quiet = ignore_interrupts(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| could_not_start(&words[0], what, &e))?;
    child.wait().map(|_| ()).map_err(|e| format!("hersir-tui lost {what} ({}): {e}", words[0]))
}

fn could_not_start(program: &str, what: &str, e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::NotFound {
        let fix = if what == "your editor" { " Set $EDITOR to the editor you use." } else { "" };
        format!("hersir-tui couldn't find {what}, {program}.{fix}")
    } else {
        format!("hersir-tui couldn't start {what} ({program}): {e}")
    }
}

/// Starts a program beside hersir-tui, in a session of its own (it stays open when the terminal closes), without the
/// terminal for its output; its exit is collected whenever it comes.
fn start_beside(words: &[String]) -> Result<(), String> {
    let mut cmd = Command::new(&words[0]);
    cmd.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    detach(&mut cmd);
    match cmd.spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().name("handed-off".into()).spawn(move || child.wait());
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(format!("hersir-tui couldn't open it: {} isn't on this computer.", words[0])),
        Err(e) => Err(format!("hersir-tui couldn't open it ({}): {e}", words[0])),
    }
}

#[cfg(unix)]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: setsid is async-signal-safe, and nothing else runs between fork and exec.
    unsafe {
        cmd.pre_exec(|| if libc::setsid() == -1 { Err(io::Error::last_os_error()) } else { Ok(()) });
    }
}

#[cfg(windows)]
fn detach(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(any(unix, windows)))]
fn detach(_cmd: &mut Command) {}

/// While a program runs in the terminal, Ctrl+C and Ctrl+\ (which the terminal sends to every program in it) leave
/// hersir-tui alone; the program itself gets them as usual. Undone when dropped.
#[cfg(unix)]
fn ignore_interrupts(cmd: &mut Command) -> impl Drop + use<> {
    use std::os::unix::process::CommandExt;
    // SAFETY: signal is async-signal-safe; the child takes the default handling back before exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::signal(libc::SIGINT, libc::SIG_DFL);
            libc::signal(libc::SIGQUIT, libc::SIG_DFL);
            Ok(())
        });
    }
    struct Restore(libc::sighandler_t, libc::sighandler_t);
    impl Drop for Restore {
        fn drop(&mut self) {
            // SAFETY: puts back the handling there was.
            unsafe {
                libc::signal(libc::SIGINT, self.0);
                libc::signal(libc::SIGQUIT, self.1);
            }
        }
    }
    // SAFETY: ignoring a signal for this process; undone by Restore.
    unsafe { Restore(libc::signal(libc::SIGINT, libc::SIG_IGN), libc::signal(libc::SIGQUIT, libc::SIG_IGN)) }
}

#[cfg(not(unix))]
fn ignore_interrupts(_cmd: &mut Command) -> impl Drop + use<> {
    struct Nothing;
    impl Drop for Nothing {
        fn drop(&mut self) {}
    }
    Nothing
}

/// A read-only copy of a file Hersir keeps, under its own name (so its app knows it), in `hersir-tui/<the stored
/// file's name>/` in the temporary folder: Hersir's file stays as it is, whatever the app does. A copy there already
/// (of the same size) is used again.
pub fn copy_of(path: &Path, name: &str) -> io::Result<PathBuf> {
    let stored = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let dir = std::env::temp_dir().join("hersir-tui").join(stored);
    std::fs::create_dir_all(&dir)?;
    let name = Path::new(name).file_name().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "file".into());
    let to = dir.join(name);
    let size = std::fs::metadata(path)?.len();
    if let Ok(there) = std::fs::metadata(&to) {
        if there.len() == size {
            return Ok(to);
        }
        let mut perms = there.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = std::fs::set_permissions(&to, perms);
        std::fs::remove_file(&to)?;
    }
    std::fs::copy(path, &to)?;
    let mut perms = std::fs::metadata(&to)?.permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&to, perms)?;
    Ok(to)
}

/// Whether a file reads as text: its type says so, else its first 8 KB hold no NUL and are UTF-8 (a character cut at
/// the end allowed).
pub fn is_text(path: &Path, mime: Option<&str>) -> bool {
    if let Some(m) = mime.map(str::to_ascii_lowercase) {
        if m.starts_with("text/")
            || ["json", "xml", "yaml", "toml", "javascript", "typescript", "x-sh", "sql", "csv", "markdown"].iter().any(|t| m.contains(t))
        {
            return true;
        }
        if m.starts_with("image/") || m.starts_with("audio/") || m.starts_with("video/") || m == "application/pdf" || m.contains("zip") {
            return false;
        }
    }
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut head = vec![0u8; 8192];
    let n = match io::Read::read(&mut file, &mut head) {
        Ok(n) => n,
        Err(_) => return false,
    };
    let head = &head[..n];
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // only a character cut at the end of the 8 KB
        Err(e) => e.error_len().is_none(),
    }
}
