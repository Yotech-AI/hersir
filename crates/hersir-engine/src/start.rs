//! How Hersir starts.

/// GA-404: `hersir --background` starts Hersir with its window hidden, as after closing it: its agents, board checks, chat,
/// Remote, the tray and the socket run, and opening Hersir later shows its window. When Hersir runs already it changes
/// nothing (`started_again`). The terminal app starts Hersir so when it isn't running.
pub const BACKGROUND: &str = "--background";

/// Whether a start's arguments ask for `--background`.
pub fn background_start<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == BACKGROUND)
}
