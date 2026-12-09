//! The keys: the ones every view has (`GLOBAL`), and how a view reads a key. Each view lists its own keys in its `INFO`;
//! `?` shows `GLOBAL` and the focused view's, then the commands (`>`), and `design/terminal.md` has the same tables. Only plain keys and Ctrl+C:
//! no Ctrl or Alt chord, so tmux's prefix (Ctrl+B), Zellij's modes (Ctrl+G, P, T, N, H, S, O, Q, Alt+…) and Herdr's
//! keys reach the multiplexer, never hersir-tui. The exceptions: Ctrl+] leaves the Chief's pane (`is_leave`), where every
//! other key is the CLI's; neither Claude Code, Codex nor those multiplexers use it. And the keys of the Chief's tabs
//! (GA-432: Alt+1 to Alt+9, Ctrl+PgDn and Ctrl+PgUp, `Bindings::tab`), which work anywhere and never reach the CLI.
//! `[keys]` in config.toml moves any of these keys to another (`bindings`).
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A line of the key table: the keys, and what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyHelp {
    pub keys: &'static str,
    pub what: &'static str,
}

pub const fn help(keys: &'static str, what: &'static str) -> KeyHelp {
    KeyHelp { keys, what }
}

/// The keys of every view.
pub const GLOBAL: &[KeyHelp] = &[
    help("↑ ↓ ← →  h j k l", "Move"),
    help("Enter", "Open"),
    help("Esc", "Back"),
    help("Tab  Shift+Tab", "Next pane, previous pane"),
    help(">", "Commands: type to narrow them, Enter runs one (? lists them)"),
    help("/", "Search the cards, projects and clients (in a card: find in it)"),
    help("w", "At work: the runs that work now"),
    help("z", "The Chief's pane full screen (Ctrl+] or >board show: the board again)"),
    help("y", "The calls in the Chief's session that wait for your OK"),
    help("Alt+1…9", "The Chief's session with that number, in its pane, with the focus"),
    help("Ctrl+PgDn Ctrl+PgUp", "The Chief's next session, the previous one (around at the ends)"),
    help("?", "These keys"),
    help("i", "The Inbox: what needs you"),
    help("q  Ctrl+C", "Close hersir-tui (Hersir keeps running)"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// The arrows and h j k l; Page Up and Page Down; Home and g, End and G.
pub fn movement(k: &KeyEvent) -> Option<Move> {
    if k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
        return None;
    }
    Some(match k.code {
        KeyCode::Up | KeyCode::Char('k') => Move::Up,
        KeyCode::Down | KeyCode::Char('j') => Move::Down,
        KeyCode::Left | KeyCode::Char('h') => Move::Left,
        KeyCode::Right | KeyCode::Char('l') => Move::Right,
        KeyCode::PageUp => Move::PageUp,
        KeyCode::PageDown => Move::PageDown,
        KeyCode::Home | KeyCode::Char('g') => Move::Top,
        KeyCode::End | KeyCode::Char('G') => Move::Bottom,
        _ => return None,
    })
}

/// The character `c` typed on its own (Shift allowed, for capitals and `?`).
pub fn is(k: &KeyEvent, c: char) -> bool {
    k.code == KeyCode::Char(c) && !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

/// The key that leaves the Chief's pane (in `hersir-tui chief`: detaches and exits): Ctrl+], which neither Claude Code
/// nor Codex uses. A terminal sends it as byte 0x1d, which crossterm reads as Ctrl+5 on Linux and macOS (as xterm's
/// Ctrl+5 sends it) and as Ctrl+] on Windows; never with Alt, which on Windows is AltGr typing `]` on some layouts.
pub fn is_leave(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL)
        && !k.modifiers.contains(KeyModifiers::ALT)
        && matches!(k.code, KeyCode::Char(']' | '5' | '\x1d'))
}

pub fn is_ctrl_c(k: &KeyEvent) -> bool {
    k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL)
}

/// Shift+Tab: BackTab, or Tab with Shift on terminals that send it so.
pub fn is_back_tab(k: &KeyEvent) -> bool {
    k.code == KeyCode::BackTab || (k.code == KeyCode::Tab && k.modifiers.contains(KeyModifiers::SHIFT))
}

pub fn is_tab(k: &KeyEvent) -> bool {
    k.code == KeyCode::Tab && !k.modifiers.contains(KeyModifiers::SHIFT)
}

/// What a key does to a line of text being typed (a search).
pub enum Typed {
    Changed,
    Done,
    Cancel,
    Ignored,
}

/// Typing into `text`: characters and Backspace change it, Enter is Done, Esc is Cancel.
pub fn type_into(text: &mut String, k: &KeyEvent) -> Typed {
    match k.code {
        KeyCode::Enter => Typed::Done,
        KeyCode::Esc => Typed::Cancel,
        KeyCode::Backspace => {
            text.pop();
            Typed::Changed
        }
        KeyCode::Char(c) if !k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
            text.push(c);
            Typed::Changed
        }
        _ => Typed::Ignored,
    }
}
