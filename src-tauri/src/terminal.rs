//! Terminals (GA-133; contract CT with the terminal's screens, TF0 to TF2): your shell in one of the Editor's folders.
//! The sessions are `gizai_agents::terminal`'s, in memory in `AppState.terminals`: no table, no file, no log.
//! - A terminal starts only where the Editor may open a folder (`editor::find`, with its sentence when it may not), and
//!   not in a card's worktree an agent works on now. One opened before the agent started stays open.
//! - Your shell (`os::user_shell`) gets Gizai's environment with the PATH runs get (`runs::command_path`).
//! - Every change goes to the window as `terminals-changed`, with the whole list.
//! - Gizai quitting ends every terminal (`end_all`, from `quit`); closing the window keeps them running.
//! - These are the window's commands, and the terminal app's on this computer (`LOCAL`, contract C1); a Remote device gets
//!   `host_only`. No MCP tool and no agent or Chief tool reaches a terminal.
//! - GA-407: the Chief's CLI runs in one too, named "Chief" (`chief_terminal`, contract C2): not in an Editor folder but in
//!   the Chief's own (`<data>/lead`), and opened only by a caller on this computer (`chief_terminal_open`, on `LOCAL`).
//!   From then on it is a terminal like the others: listed, attached, typed into, resized, closed and ended at a quit.
//! - GA-423: a terminal shows in one place at a time, the place that attached last: the window (`terminal_attach`) or
//!   the terminal app (C1's `attach`, `client`). Each lists the place it shows in as `attachedTo` ("window",
//!   "hersir-tui" or null), and every change of that goes out as `terminals-changed`. The window learns from it that
//!   another place took a terminal; a client hears it as C1's `terminal-taken`.
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use gizai_agents::terminal::{self, Changed, Output, Place, Start, Taken, TerminalSession};

use crate::AppState;
pub use crate::commands::terminal::*;
use crate::runs::Note;

type R<T> = Result<T, String>;

/// Starts your shell in the Editor folder `folder` (an `EditorFolder::id`) at `cols` × `rows`. `name` None or empty:
/// the folder's name, numbered when another terminal has it.
pub fn open(st: &AppState, folder: &str, cols: u16, rows: u16, name: Option<&str>) -> R<TerminalSession> {
    open_with(st, folder, cols, rows, name, None)
}

/// `open` with the program to start and its arguments; None: your shell. Tests start /bin/sh or cmd.exe.
pub fn open_with(st: &AppState, folder: &str, cols: u16, rows: u16, name: Option<&str>, program: Option<(PathBuf, Vec<OsString>)>)
    -> R<TerminalSession> {
    let f = crate::editor::folder(st, folder)?;
    if f.read_only {
        let why = f.read_only_why.as_deref().unwrap_or("An agent is working on it");
        return Err(format!("{why}: a terminal can start there when the run ends"));
    }
    let path = crate::runs::command_path();
    let (program, args) = program.unwrap_or_else(|| gizai_agents::os::user_shell(&path));
    let env = terminal::environment(std::env::vars_os(), &path, env!("CARGO_PKG_VERSION"));
    let start = Start { folder: f.id, folder_path: f.path, folder_name: f.name, task_id: f.task_id, program, args, env, cols, rows,
                        name: name.map(str::to_string) };
    st.terminals.open(start, changed(st))
}

/// The window's attach: the terminal's output to `output`, what it kept first, then what comes. It takes the terminal
/// from the place that had it (`attachedTo` "window").
pub fn attach(st: &AppState, id: &str, output: Output) -> R<()> {
    st.terminals.attach(id, output)
}

/// GA-423: `place`'s attach (C1's: `Place::HersirTui`), as the window's. The place that had the terminal hears who took
/// it through its own `taken`, as this one will. Answers the attach's number, for `detach`.
pub fn attach_to(st: &AppState, id: &str, place: Place, output: Output, taken: Taken) -> R<u64> {
    st.terminals.attach_to(id, place, output, Some(taken))
}

/// GA-423: the place that attached with `attachment` lets the terminal go: freed at once (`attachedTo` null, told),
/// unless another place took it since.
pub fn detach(st: &AppState, id: &str, attachment: u64) {
    st.terminals.detach(id, attachment)
}

/// Gizai quits: every terminal ends (SIGHUP, the pseudo-terminal closed, SIGKILL after 3 s; on Windows the Job Object),
/// and with the Chief's its key for Hersir's tools (GA-407, `chief_terminal::ended`).
pub fn end_all(st: &AppState) {
    st.terminals.close_all();
    crate::chief_terminal::ended(st);
}

/// Tells the window the list, through `notify` as it is now.
fn changed(st: &AppState) -> Changed {
    let notify = st.notify.clone();
    Arc::new(move |list| notify(Note::TerminalsChanged(list)))
}
