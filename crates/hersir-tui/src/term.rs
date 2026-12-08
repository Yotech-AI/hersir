//! The terminal: hersir-tui draws on the alternate screen in raw mode with the mouse (unless `mouse = false`) and
//! bracketed paste on (a paste comes as one, for the Chief's CLI), and focus events while `bell = true` (the bell rings
//! only while the terminal isn't focused). It gives the terminal back as it was (the screen and its output, the cursor, the colours, the
//! title and the status it told the terminal around it: `on_exit`) after q, Ctrl+C, an error or a panic. For `$EDITOR`, your
//! shell (`handoff`) or the Inbox's editor it gives the terminal to them (`suspend`: the key reader paused, so no key
//! goes astray) and takes it back after (`resume`: hersir-tui's screen drawn again whole). The same pause keeps the key
//! reader away while the terminal is asked whether it draws pictures. Before all that, `background` asks the terminal's
//! background colour for `theme = "auto"`.
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture, Event, KeyCode,
    KeyEventKind, KeyModifiers,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::style::{Attribute, ResetColor, SetAttribute};
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use std::io::{self, Stdout, Write, stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, PoisonError};
use std::time::Duration;

/// The terminal is ours: `restore` has something to undo.
static TAKEN: AtomicBool = AtomicBool::new(false);
static HOOK: Once = Once::new();
/// `mouse` in config.toml: the mouse is hersir-tui's (on by default).
static MOUSE: AtomicBool = AtomicBool::new(true);
/// The terminal says when it gains and loses the focus (`bell = true`).
static FOCUS: AtomicBool = AtomicBool::new(false);
/// What undoes what hersir-tui told the terminal around it (the status cleared, the title back): written at the exit,
/// before the alternate screen is left (`on_exit`).
static EXIT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Whether hersir-tui takes the mouse, and asks for focus events: before `enter`.
pub fn configure(mouse: bool, focus: bool) {
    MOUSE.store(mouse, Ordering::SeqCst);
    FOCUS.store(focus, Ordering::SeqCst);
}

/// What to write at the exit (a panic's too) to undo what was told the terminal: replaces what was set before.
pub fn on_exit(bytes: Vec<u8>) {
    *EXIT.lock().unwrap_or_else(PoisonError::into_inner) = bytes;
}

/// Writes bytes to the terminal as they are (the status, the title, the bell), at once.
pub fn write(bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    let mut out = stdout();
    out.write_all(bytes)?;
    out.flush()
}

/// The mouse and focus events on (`true`) or off, as configured.
fn modes(on: bool) {
    let mut out = stdout();
    let _ = match (on, MOUSE.load(Ordering::SeqCst)) {
        (true, true) => execute!(out, EnableMouseCapture),
        (true, false) => Ok(()),
        // off always, even when never on: harmless, and nothing is left on
        (false, _) => execute!(out, DisableMouseCapture),
    };
    if FOCUS.load(Ordering::SeqCst) {
        let _ = if on { execute!(out, EnableFocusChange) } else { execute!(out, DisableFocusChange) };
    }
}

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
    execute!(stdout(), EnterAlternateScreen)?;
    modes(true);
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
    let exit = std::mem::take(&mut *EXIT.lock().unwrap_or_else(PoisonError::into_inner));
    let _ = write(&exit);
    paste(false);
    modes(false);
    let _ = execute!(stdout(), SetAttribute(Attribute::Reset), ResetColor, LeaveAlternateScreen, Show);
    let _ = disable_raw_mode();
}

/// Gives the terminal to another program (`$EDITOR`, your shell): the key reader stops reading first, then the mouse,
/// the alternate screen and raw mode go, and the cursor shows.
pub fn suspend(reader: &Pause) -> io::Result<()> {
    reader.pause();
    paste(false);
    modes(false);
    execute!(stdout(), SetAttribute(Attribute::Reset), ResetColor, LeaveAlternateScreen, Show)?;
    disable_raw_mode()
}

/// Takes the terminal back after `suspend`: raw mode, the alternate screen and the mouse again, the key reader reading
/// again, and the next draw paints the whole screen (`Terminal::clear`), as it was.
pub fn resume(terminal: &mut Terminal<CrosstermBackend<Stdout>>, reader: &Pause) -> io::Result<()> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen)?;
    modes(true);
    paste(true);
    terminal.hide_cursor()?;
    terminal.clear()?;
    reader.resume();
    Ok(())
}

/// The terminal's background colour, for `theme = "auto"`: asks it (OSC 11) and waits for its answer at most `wait`,
/// before hersir-tui reads keys. The question is followed by DA1 (`ESC [ c`), which every terminal answers, so its
/// answer coming first means the terminal doesn't say its background, and nothing more is waited for. tmux (3.3 and
/// later) and Zellij answer for the terminal they run in. None: not a terminal, no answer, or Windows (whose console
/// gives answers as keys).
#[cfg(unix)]
pub fn background(wait: Duration) -> Option<(u8, u8, u8)> {
    use std::io::IsTerminal;
    use std::time::Instant;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return None;
    }
    enable_raw_mode().ok()?;
    let mut got = Vec::new();
    if write(b"\x1b]11;?\x1b\\\x1b[c").is_ok() {
        let until = Instant::now() + wait;
        let mut buf = [0u8; 256];
        while !answered_da1(&got) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let mut fd = libc::pollfd { fd: libc::STDIN_FILENO, events: libc::POLLIN, revents: 0 };
            // SAFETY: one pollfd that lives through the call
            let ready = unsafe { libc::poll(&mut fd, 1, left.as_millis().clamp(1, i32::MAX as u128) as i32) };
            if ready <= 0 {
                break;
            }
            // read straight from the descriptor: std's stdin would keep what follows in its own buffer
            // SAFETY: reads at most buf.len() bytes into buf
            let n = unsafe { libc::read(libc::STDIN_FILENO, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            got.extend_from_slice(&buf[..n as usize]);
        }
    }
    let _ = disable_raw_mode();
    crate::theme::parse_background(&got)
}

#[cfg(not(unix))]
pub fn background(_wait: Duration) -> Option<(u8, u8, u8)> {
    None
}

/// DA1's answer (`ESC [ ? … c`) is in `bytes`.
#[cfg(unix)]
fn answered_da1(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    text.match_indices("\x1b[?").any(|(i, _)| {
        let rest = &text[i + 3..];
        let params = rest.chars().take_while(|c| c.is_ascii_digit() || *c == ';').count();
        rest[params..].starts_with('c')
    })
}

/// Bracketed paste on or off. Not every console has it (Windows' doesn't): there a paste comes as keys, and `gather` makes
/// them one paste again.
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

/// How long a paste that came as keys may pause between its parts (a long one reaches the console in parts) and still
/// be one paste.
pub const PASTE_GAP: Duration = Duration::from_millis(10);

/// A paste where the terminal can't say one: Windows' console gives no bracketed paste, so a paste comes as keys, its
/// line breaks as Enter (crossterm reports `Event::Paste` only on Linux and macOS). The keys are read on a thread of
/// their own as they come, so keys that are already waiting together never come from typing: a paste (or the
/// characters a keyboard's input method writes at once). `gather` takes `first`, then the keys `next` has already
/// (`next(Duration::ZERO)`); when two or more of them type text (characters, Enter, Tab) they are one `Event::Paste`,
/// with the keys that follow within `PASTE_GAP`. Key releases among them count for nothing. It returns the events to
/// hand on in their order: `first` alone when it isn't text or nothing waited with it, and the event that ended the
/// gathering after the paste. `next(wait)`: the next event within `wait`, None when none came.
pub fn gather(first: Event, mut next: impl FnMut(Duration) -> Option<Event>) -> Vec<Event> {
    let Some(c) = typed(&first) else { return vec![first] };
    let mut keys = vec![first];
    let mut text = String::from(c);
    let mut after = None;
    let mut wait = Duration::ZERO;
    while let Some(e) = next(wait) {
        match (typed(&e), released(&e)) {
            (Some(c), _) => {
                text.push(c);
                keys.push(e);
            }
            (None, true) => keys.push(e),
            (None, false) => {
                after = Some(e);
                break;
            }
        }
        // a paste: what follows within a moment is its next part
        if text.chars().nth(1).is_some() {
            wait = PASTE_GAP;
        }
    }
    let mut events = if text.chars().nth(1).is_some() { vec![Event::Paste(text)] } else { keys };
    events.extend(after);
    events
}

/// The character a key event types into a paste: a character (with Shift, or AltGr: Ctrl+Alt), Enter as a line break,
/// Tab. None for any other event, and for a key's release.
fn typed(e: &Event) -> Option<char> {
    let Event::Key(k) = e else { return None };
    if k.kind == KeyEventKind::Release {
        return None;
    }
    let plain = (k.modifiers - KeyModifiers::SHIFT).is_empty();
    let alt_gr = k.modifiers.contains(KeyModifiers::CONTROL | KeyModifiers::ALT);
    match k.code {
        KeyCode::Char(c) if (plain || alt_gr) && !c.is_control() => Some(c),
        KeyCode::Enter if plain => Some('\n'),
        KeyCode::Tab if k.modifiers.is_empty() => Some('\t'),
        _ => None,
    }
}

/// A key's release (Windows reports them; hersir-tui acts on presses only).
fn released(e: &Event) -> bool {
    matches!(e, Event::Key(k) if k.kind == KeyEventKind::Release)
}
