//! GA-417: `hersir` in a terminal is the terminal app (Jefsev, 7 Dec 2026; docs/features/terminal-app.md).
//!
//! - **Linux and macOS:** `hersir` with its stdin and stdout both a terminal runs `hersir-tui` from its own folder (on
//!   macOS `Hersir.app/Contents/MacOS/`, where `hersir-launch` starts it from) in its own place (exec), so the terminal
//!   belongs to hersir-tui and is given back as it was when hersir-tui exits. `hersir chief` is `hersir-tui chief`;
//!   hersir-tui's own options pass on to it as they are (`terminal_args`).
//! - **hersir's own options** (`OWN`: `--version`, `--help`, `--backup`, `--background`, `--window`) work as before, in a
//!   terminal too. `hersir --window` opens the window: it starts Hersir, or shows the window of the Hersir that runs
//!   (the single-instance callback, `show_main`).
//! - **Without a terminal** (the app menu, the Dock, the desktop entry, an autostart) `hersir` opens the window as
//!   before, and so it does in a terminal when hersir-tui isn't in its folder (`beside`), saying so.
//! - **Windows:** `hersir.exe` is a window program without a console, so `hersir` opens the window there as before, and
//!   the terminal's command is `hersir-tui` (on PATH after install.ps1 and Scoop).
//! - **A debug build** (`cargo run`, `npm run tauri dev`) opens the terminal app only on a test Hersir's data
//!   (`debug_allows`).
use std::path::{Path, PathBuf};

/// `hersir --window`: the window, from a terminal too.
pub const WINDOW: &str = "--window";

/// The terminal app's program, in hersir's own folder.
pub const TUI: &str = if cfg!(windows) { "hersir-tui.exe" } else { "hersir-tui" };

/// hersir's own options: with any of them hersir does what it says, in a terminal too, and hersir-tui doesn't start.
pub const OWN: &[&str] = &["--version", "-V", "--help", "-h", "--backup", crate::BACKGROUND, WINDOW];

/// What `hersir`, started with `args`, hands to hersir-tui when it opens the terminal app: on Linux and macOS, with its
/// stdin and stdout both a terminal (`in_terminal`), and none of hersir's own options (`OWN`). The arguments go on as
/// they are (`chief`, hersir-tui's own options such as `--theme light`), so hersir-tui says what it doesn't know. None:
/// hersir does what it did before this card (an option, or the window).
pub fn terminal_args(args: &[String], in_terminal: bool) -> Option<Vec<String>> {
    let own = args.iter().any(|a| OWN.contains(&a.as_str()));
    (cfg!(unix) && in_terminal && !own).then(|| args.to_vec())
}

/// Whether `hersir` was asked for both `--window` and `--background`, which don't go together: it says so and stops.
pub fn window_and_background<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == WINDOW) && crate::background_start(args)
}

/// The hersir-tui in the folder of hersir's program `exe`: first in the folder of the program it is (its links
/// resolved: install.sh's `lib/hersir/hersir` on macOS leads into Hersir.app), else beside `exe` as it was started.
/// None when there is no hersir-tui program in either.
pub fn beside(exe: &Path) -> Option<PathBuf> {
    let resolved = exe.canonicalize().ok();
    [resolved.as_deref(), Some(exe)].into_iter().flatten().filter_map(Path::parent).map(|dir| dir.join(TUI)).find(|p| is_program(p))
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

/// Whether this build may open the terminal app. A release build may. A debug build (`cargo run`, `npm run tauri dev`,
/// scripts/try-setup.sh) only on a test Hersir's data, named by HERSIR_DATA_DIR or GIZAI_DATA_DIR: the hersir-tui beside
/// it, a debug build too, refuses any other (`hersir_tui::hersir::debug_guard`), so without one the window opens, as
/// before.
pub fn debug_allows() -> bool {
    !cfg!(debug_assertions) || ["HERSIR_DATA_DIR", "GIZAI_DATA_DIR"].iter().any(|v| std::env::var_os(v).is_some_and(|d| !d.is_empty()))
}

/// Linux and macOS: opens the terminal app in this process's place when `hersir` with `args` is to (`terminal_args`,
/// `debug_allows`). It returns when it isn't to, and when it can't: no hersir-tui beside hersir, or one that doesn't
/// start. Then it says so on stderr, and the window opens. `main` calls it first, before any thread starts.
#[cfg(unix)]
pub fn open(args: &[String]) {
    use std::io::IsTerminal;
    use std::os::unix::process::CommandExt;
    let in_terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let Some(tui_args) = terminal_args(args, in_terminal).filter(|_| debug_allows()) else { return };
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(tui) = beside(&exe) else {
        let folder = exe.canonicalize().unwrap_or_else(|_| exe.clone());
        let folder = folder.parent().unwrap_or(Path::new("."));
        eprintln!("hersir: there is no {TUI} in {}, so the window opens (hersir-tui comes with Hersir: install Hersir again to get it).", folder.display());
        return;
    };
    // only returns when it didn't start
    let e = std::process::Command::new(&tui).args(tui_args).exec();
    eprintln!("hersir: {} doesn't start ({e}), so the window opens.", tui.display());
}
