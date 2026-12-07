//! The terminal: hersir-tui draws on the alternate screen in raw mode with the mouse on, and gives the terminal back as it
//! was (the screen and its output, the cursor, the colours) after q, Ctrl+C, an error or a panic. While your editor or
//! shell runs (`handoff`), it gives the terminal back as it was (`suspend`) and takes it again after (`resume`).
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;
use ratatui::crossterm::style::{Attribute, ResetColor, SetAttribute};
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use std::io::{self, Stdout, stdout};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

/// The terminal is ours: `restore` has something to undo.
static TAKEN: AtomicBool = AtomicBool::new(false);
static HOOK: Once = Once::new();

/// Takes the terminal: raw mode, the alternate screen, the mouse. A panic gives it back before its message prints.
pub fn enter() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
    });
    enable_raw_mode()?;
    TAKEN.store(true, Ordering::SeqCst);
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    terminal.hide_cursor()?;
    terminal.clear()?;
    Ok(terminal)
}

/// Gives the terminal back as it was. Only once: a second call does nothing, so the panic hook and the normal way out
/// don't undo twice.
pub fn restore() {
    if !TAKEN.swap(false, Ordering::SeqCst) {
        return;
    }
    let _ = execute!(stdout(), DisableMouseCapture, SetAttribute(Attribute::Reset), ResetColor, LeaveAlternateScreen, Show);
    let _ = disable_raw_mode();
}

/// Gives the terminal back for a while (your editor or shell runs in it): the main screen, the cursor, no raw mode, no
/// mouse. `resume` takes it again.
pub fn suspend() -> io::Result<()> {
    execute!(stdout(), DisableMouseCapture, SetAttribute(Attribute::Reset), ResetColor, LeaveAlternateScreen, Show)?;
    disable_raw_mode()
}

/// Takes the terminal again after `suspend`; the caller clears the screen and draws everything anew.
pub fn resume() -> io::Result<()> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture, Hide)
}
