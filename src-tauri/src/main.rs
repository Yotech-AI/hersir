// Prevents an extra console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// The help: what `hersir` does on this system (in a terminal on Linux and macOS, the terminal app; on Windows the
/// window, and `hersir-tui` in a terminal), and where your data lives on it: Hersir's folder, and the one of an install
/// from before 0.17.0.
macro_rules! help {
    ($usage:literal, $start:literal, $data:literal, $old:literal) => {
        concat!("Hersir: clients, projects and tasks, worked on by local AI agents.

Usage: ", $usage, "

", $start, "
--window  opens the window: it starts Hersir, or shows the window of the Hersir that runs (one at a time: starting it again brings the open window forward).
--background  starts Hersir without showing its window, as after closing it: agents, board checks, chat, Remote and the tray run, and opening Hersir later shows its window. When Hersir runs already, it changes nothing.
--backup  saves a snapshot of your data in <data folder>/backups (hersir-<name>-<time>.db, name \"manual\" by default) and prints where. Your data lives in ", $data, ", or in ", $old, " for an install from before 0.17.0 that keeps it there (HERSIR_DATA_DIR or GIZAI_DATA_DIR overrides it).")
    };
}

/// Linux and macOS: `hersir` in a terminal is the terminal app (GA-417).
macro_rules! unix_help {
    ($data:literal, $old:literal) => {
        help!("hersir [chief] | hersir [--window | --background | --backup [name] | --version | --help]",
"In a terminal, hersir opens Hersir right there (hersir-tui, which comes with it): the board, cards, runs and the Inbox, with the Chief beside them. It is a client of the Hersir running on this computer: one database, live, and the window and the terminal can be open at once. When Hersir doesn't run, it starts in the background (no window), and opening the app later shows the window of that same Hersir. q closes hersir-tui; Hersir keeps running. hersir-tui's own options pass on to it (hersir-tui --help lists them).
Without a terminal (the app menu, the Dock, the desktop entry), or without hersir-tui beside it, hersir opens the window.
chief  opens only the Chief's session, full screen in the terminal (hersir-tui chief); Ctrl+] closes it and the session keeps running.",
            $data, $old)
    };
}

#[cfg(not(any(target_os = "macos", windows)))]
const HELP: &str = unix_help!("~/.local/share/hersir", "~/.local/share/gizai");
#[cfg(target_os = "macos")]
const HELP: &str = unix_help!("~/Library/Application Support/Hersir", "~/Library/Application Support/Gizai");
#[cfg(windows)]
const HELP: &str = help!("hersir [--window | --background | --backup [name] | --version | --help]",
"Without options it opens the window. In a terminal, type hersir-tui for Hersir right there: the board, cards, runs and the Inbox, with the Chief beside them (hersir-tui chief: only the Chief's session, full screen). hersir-tui is a client of the Hersir running on this computer: one database, live, and the window and the terminal can be open at once. When Hersir doesn't run, hersir-tui starts it in the background (no window).",
    r"%APPDATA%\Hersir", r"%APPDATA%\Gizai");

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // GA-417: in a terminal, `hersir` is the terminal app: hersir-tui takes this process's place. First of all: a terminal
    // has your PATH already, so the login shell isn't asked for it, and nothing has started yet.
    #[cfg(unix)]
    gizai_lib::terminal_app::open(&args);
    let both = gizai_lib::terminal_app::window_and_background(&args);
    // Windows: a console for what these options print (Scoop's hersir.ps1 waits for exactly these), and for why --window
    // and --background together stop.
    #[cfg(windows)]
    if args.iter().any(|a| ["--version", "-V", "--help", "-h", "--backup"].contains(&a.as_str())) || both {
        attach_console();
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        // "hersir X.Y.Z": an update reads the version as the second word (0.16.0's own update too, GA-248)
        println!("hersir {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--backup") {
        let label = args.get(i + 1).map(String::as_str).unwrap_or("manual");
        match gizai_lib::backup_data_dir(&gizai_lib::data_dir(), label) {
            Ok(p) => println!("{}", p.display()),
            Err(e) => { eprintln!("hersir: {e}"); std::process::exit(1); }
        }
        return;
    }
    if both {
        eprintln!("hersir: --window and --background don't go together: --window opens the window, --background starts Hersir without it.");
        std::process::exit(2);
    }
    // macOS: the CLIs your shell finds, also when Hersir starts from the Dock. Before `run` starts any thread, and only
    // after --version, --help, --backup and --window --background (GA-427): they answer at once and need no PATH, while
    // the login shell can take up to 5 seconds, and ending it can add a line on stderr.
    gizai_lib::shell_path::adopt_login_path();
    // `--window`, or no option without a terminal: the window, as `run` shows it (a Hersir that runs already shows its
    // window: the single-instance callback). `--background`: without it.
    gizai_lib::run(gizai_lib::background_start(&args))
}

/// Windows: an installed Gizai is a window app with no console, so what it prints for an option would go nowhere in the
/// terminal it was started from: it prints into that terminal's console instead. Output that goes to a pipe already (an
/// update reading `--version`, install.ps1) stays there. Nothing happens without a console to join.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
    // SAFETY: plain calls without pointers; a failed attach changes nothing.
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || out == INVALID_HANDLE_VALUE {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
