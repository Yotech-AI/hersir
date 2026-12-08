//! The terminal: hersir-tui draws on the alternate screen in raw mode with the mouse and bracketed paste on (a paste
//! comes as one, for the Chief's CLI), and gives the terminal back as it was (the screen and its output, the cursor, the colours) after q, Ctrl+C, an error or a panic. For `$EDITOR`, your
//! shell (`handoff`) or the Inbox's editor it gives the terminal to them (`suspend`: the key reader paused, so no key
//! goes astray) and takes it back after (`resume`: hersir-tui's screen drawn again whole). The same pause keeps the key
//! reader away while the terminal is asked whether it draws pictures.
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture};
use ratatui::crossterm::execute;
use ratatui::crossterm::style::{Attribute, ResetColor, SetAttribute};
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use std::io::{self, Stdout, stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, PoisonError};
use std::time::Duration;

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
    paste(true);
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
    paste(false);
    let _ = execute!(stdout(), DisableMouseCapture, SetAttribute(Attribute::Reset), ResetColor, LeaveAlternateScreen, Show);
    let _ = disable_raw_mode();
}

/// Gives the terminal to another program (`$EDITOR`, your shell): the key reader stops reading first, then the mouse,
/// the alternate screen and raw mode go, and the cursor shows.
pub fn suspend(reader: &Pause) -> io::Result<()> {
    reader.pause();
    paste(false);
    execute!(stdout(), DisableMouseCapture, SetAttribute(Attribute::Reset), ResetColor, LeaveAlternateScreen, Show)?;
    disable_raw_mode()
}

/// Takes the terminal back after `suspend`: raw mode, the alternate screen and the mouse again, the key reader reading
/// again, and the next draw paints the whole screen (`Terminal::clear`), as it was.
pub fn resume(terminal: &mut Terminal<CrosstermBackend<Stdout>>, reader: &Pause) -> io::Result<()> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture)?;
    paste(true);
    terminal.hide_cursor()?;
    terminal.clear()?;
    reader.resume();
    Ok(())
}

/// Bracketed paste on or off. Not every console has it (Windows' old one doesn't): there a paste comes as keys.
fn paste(on: bool) {
    let _ = if on { execute!(stdout(), EnableBracketedPaste) } else { execute!(stdout(), DisableBracketedPaste) };
}

/// The key reader's pause (`suspend`): while paused it doesn't read the terminal, so the editor gets every key.
#[derive(Clone, Default)]
pub struct Pause(Arc<(Mutex<Paused>, Condvar)>);

#[derive(Default)]
struct Paused {
    /// Asked to stop reading.
    asked: bool,
    /// The reader stopped: it reads nothing until `resume`.
    parked: bool,
}

/// How long the reader waits for a key before it looks whether it should pause: the longest `pause` waits.
pub const READ_EVERY: Duration = Duration::from_millis(50);

impl Pause {
    /// The reader's side: waits here while paused (saying it has stopped); returns when it may read.
    pub fn wait_while_paused(&self) {
        let (lock, cvar) = &*self.0;
        let mut p = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while p.asked {
            if !p.parked {
                p.parked = true;
                cvar.notify_all();
            }
            p = cvar.wait(p).unwrap_or_else(PoisonError::into_inner);
        }
        p.parked = false;
    }

    /// Asks the reader to stop, and waits until it has (at most a second: a reader that ended never parks).
    pub fn pause(&self) {
        let (lock, cvar) = &*self.0;
        let mut p = lock.lock().unwrap_or_else(PoisonError::into_inner);
        p.asked = true;
        let _ = cvar.wait_timeout_while(p, Duration::from_secs(1), |p| !p.parked);
    }

    /// Lets the reader read again.
    pub fn resume(&self) {
        let (lock, cvar) = &*self.0;
        let mut p = lock.lock().unwrap_or_else(PoisonError::into_inner);
        p.asked = false;
        cvar.notify_all();
    }
}
