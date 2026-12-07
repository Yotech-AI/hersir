//! Starting Hersir when its socket doesn't answer: `hersir --background` (its window stays hidden; opening the app later
//! shows the window of that same Hersir), detached from the terminal, so that closing the terminal doesn't stop it: in a
//! session of its own on Linux and macOS, a detached process on Windows. Never a second Hersir: when the data folder's
//! lock is held (`lock_held`), Hersir runs, and hersir-tui only waits for its socket.
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The terminal's own variables, which Hersir started here shouldn't keep: its agents' and terminals' programs would
/// think they run inside this terminal's tmux, Zellij or screen.
const TERMINAL_VARS: &[&str] = &["TMUX", "TMUX_PANE", "ZELLIJ", "ZELLIJ_SESSION_NAME", "ZELLIJ_PANE_ID", "STY", "HERSIR_TUI_TEST_PANIC"];

/// Whether a Hersir holds the data folder's lock (`<data folder>/gizai.lock`, which Hersir holds while it runs). No lock
/// file: none. Asked with a shared lock, let go at once; the file is never made or written here.
pub fn lock_held(data_dir: &Path) -> bool {
    let Ok(file) = std::fs::File::open(data_dir.join("gizai.lock")) else { return false };
    match file.try_lock_shared() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}

/// The Hersir program to start: `hersir` in hersir-tui's own folder; on macOS `Hersir.app/Contents/MacOS/hersir` (beside
/// hersir-tui, in /Applications or in ~/Applications); else the `hersir` on PATH.
pub fn program() -> Option<PathBuf> {
    let name = if cfg!(windows) { "hersir.exe" } else { "hersir" };
    let mut tries = Vec::new();
    let exe = std::env::current_exe().ok().map(|e| e.canonicalize().unwrap_or(e));
    if let Some(dir) = exe.as_deref().and_then(Path::parent) {
        tries.push(dir.join(name));
        if cfg!(target_os = "macos") {
            tries.push(dir.join("Hersir.app/Contents/MacOS/hersir"));
        }
    }
    if cfg!(target_os = "macos") {
        tries.push(PathBuf::from("/Applications/Hersir.app/Contents/MacOS/hersir"));
        if let Some(home) = std::env::var_os("HOME") {
            tries.push(PathBuf::from(home).join("Applications/Hersir.app/Contents/MacOS/hersir"));
        }
    }
    tries.into_iter().find(|p| is_program(p)).or_else(|| on_path(name))
}

/// `name` in a folder of PATH.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| is_program(p))
}

#[cfg(unix)]
fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(p: &Path) -> bool {
    p.is_file()
}

/// Starts `program --background` on the data folder `data_dir` (absolute: as HERSIR_DATA_DIR, so it uses exactly the
/// folder hersir-tui waits for), detached from this terminal, in the home folder (not the terminal's), without this
/// terminal's own variables (`TERMINAL_VARS`). The rest of the environment stays.
pub fn start(program: &Path, data_dir: &Path) -> io::Result<Child> {
    let mut cmd = Command::new(program);
    cmd.arg("--background").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.env("HERSIR_DATA_DIR", data_dir);
    for var in TERMINAL_VARS {
        cmd.env_remove(var);
    }
    if let Some(home) = std::env::home_dir().filter(|h| h.is_dir()) {
        cmd.current_dir(home);
    }
    detach(&mut cmd)
}

/// Linux and macOS: a session of its own (setsid), so the terminal's hangup when it closes doesn't reach it.
#[cfg(unix)]
fn detach(cmd: &mut Command) -> io::Result<Child> {
    use std::os::unix::process::CommandExt;
    // SAFETY: setsid is async-signal-safe, and nothing else runs between fork and exec.
    unsafe {
        cmd.pre_exec(|| if libc::setsid() == -1 { Err(io::Error::last_os_error()) } else { Ok(()) });
    }
    cmd.spawn()
}

/// Windows: a detached process (no console) in a process group of its own, out of the terminal's job when the job lets
/// it go (a terminal that closes may end its job's processes).
#[cfg(windows)]
fn detach(cmd: &mut Command) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
    match cmd.spawn() {
        Ok(child) => Ok(child),
        // the job doesn't allow leaving it
        Err(_) => {
            cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
            cmd.spawn()
        }
    }
}

/// The version of the Hersir program: the second word of `hersir --version` ("hersir 0.22.2"; "gizai 0.16.0" before
/// 0.17.0). None when it doesn't say.
pub fn version_of(program: &Path) -> Option<String> {
    let out = Command::new(program).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut words = text.split_whitespace();
    let name = words.next()?;
    let version = words.next()?;
    (["hersir", "gizai"].contains(&name) && version.starts_with(|c: char| c.is_ascii_digit())).then(|| version.to_string())
}
