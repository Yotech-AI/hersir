//! Your own keys: `[keys]` in `config.toml` binds a key of `design/terminal.md` to another (`">" = "\\"`). A binding
//! moves the key: the new key does what the old one did, in every view, and the old one does nothing (in the Chief's
//! pane it goes to the CLI). Only where hersir-tui reads keys as keys: while something takes text (the command line, a
//! find, the questions, the Chief's CLI) every key is the text it types. Some keys are hersir-tui's own in the Chief's
//! pane too: the command key (`>` at any time, `is_command`), Ctrl+] (`is_leave`) and the keys of the Chief's tabs
//! (GA-432: Alt+1 to Alt+9, Ctrl+PgDn and Ctrl+PgUp, `tab`), so their bindings count there as well.
//!
//! A binding is refused, with a line that says why, when its key isn't one of hersir-tui's, when the new key already does
//! something else (and isn't moved itself), when two bindings take the same new key, or for Ctrl+C, which always closes.
use crate::keys::{GLOBAL, KeyHelp};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// A key as `config.toml` and the key tables write it: `q`, `>`, `Enter`, `Shift+Tab`, `Ctrl+]`, `F5`, `↑`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub code: KeyCode,
    /// Ctrl and Alt (Shift is in the character: `G`, `?`; Shift+Tab is BackTab).
    pub mods: KeyModifiers,
}

impl Chord {
    pub const fn plain(c: char) -> Chord {
        Chord { code: KeyCode::Char(c), mods: KeyModifiers::NONE }
    }

    /// Reads a key: a character on its own, or a name (Enter, Esc, Tab, Space, Backspace, Delete, Insert, Up, Down, Left,
    /// Right, PgUp, PgDn, Home, End, F1 to F12, the arrows ↑ ↓ ← →), after `Ctrl+`, `Alt+` or `Shift+` (Shift only with a
    /// name: a capital or `?` says it). Names in any case. None: not a key.
    pub fn parse(text: &str) -> Option<Chord> {
        let mut mods = KeyModifiers::NONE;
        let mut rest = text.trim();
        let mut shift = false;
        loop {
            let lower = rest.to_ascii_lowercase();
            let cut = ["ctrl+", "alt+", "shift+"].iter().find(|p| lower.starts_with(*p) && rest.len() > p.len());
            match cut {
                Some(&"ctrl+") => mods |= KeyModifiers::CONTROL,
                Some(&"alt+") => mods |= KeyModifiers::ALT,
                Some(_) => shift = true,
                None => break,
            }
            rest = &rest[cut.map_or(0, |p| p.len())..];
        }
        let mut chars = rest.chars();
        let code = match (chars.next(), chars.next()) {
            (Some(c), None) => match c {
                '↑' => KeyCode::Up,
                '↓' => KeyCode::Down,
                '←' => KeyCode::Left,
                '→' => KeyCode::Right,
                c if c.is_control() => return None,
                // Shift+g is G; Shift with any other character is written as the character itself (`?`)
                c if shift && c.is_ascii_alphabetic() && mods.is_empty() => {
                    shift = false;
                    KeyCode::Char(c.to_ascii_uppercase())
                }
                _ if shift => return None,
                c if mods.contains(KeyModifiers::CONTROL) => KeyCode::Char(c.to_ascii_lowercase()),
                c => KeyCode::Char(c),
            },
            _ => match rest.to_ascii_lowercase().as_str() {
                "enter" | "return" => KeyCode::Enter,
                "esc" | "escape" => KeyCode::Esc,
                "tab" if shift => {
                    shift = false;
                    KeyCode::BackTab
                }
                "tab" => KeyCode::Tab,
                "backtab" => KeyCode::BackTab,
                "space" => KeyCode::Char(' '),
                "backspace" => KeyCode::Backspace,
                "delete" | "del" => KeyCode::Delete,
                "insert" | "ins" => KeyCode::Insert,
                "up" => KeyCode::Up,
                "down" => KeyCode::Down,
                "left" => KeyCode::Left,
                "right" => KeyCode::Right,
                "pgup" | "pageup" => KeyCode::PageUp,
                "pgdn" | "pagedown" => KeyCode::PageDown,
                "home" => KeyCode::Home,
                "end" => KeyCode::End,
                f if f.starts_with('f') => match f[1..].parse::<u8>() {
                    Ok(n @ 1..=12) => KeyCode::F(n),
                    _ => return None,
                },
                _ => return None,
            },
        };
        if shift {
            mods |= KeyModifiers::SHIFT;
        }
        Some(Chord { code, mods })
    }

    /// The key pressed is this one. A character ignores Shift (terminals differ in sending it with `?` or `G`); Ctrl with
    /// `\ ] ^ _` also matches the Ctrl+4 to Ctrl+7 crossterm reads their bytes as (`keys::is_leave` says why).
    pub fn matches(&self, k: &KeyEvent) -> bool {
        let want = self.mods & (KeyModifiers::CONTROL | KeyModifiers::ALT);
        let got = k.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT);
        match (self.code, k.code) {
            (KeyCode::Char(a), KeyCode::Char(b)) => {
                if want != got {
                    return false;
                }
                if want.contains(KeyModifiers::CONTROL) {
                    a.eq_ignore_ascii_case(&b) || ctrl_alias(a) == Some(b) || ctrl_alias(b) == Some(a)
                } else {
                    a == b
                }
            }
            (KeyCode::BackTab, KeyCode::Tab) => k.modifiers.contains(KeyModifiers::SHIFT) && want == got,
            (KeyCode::Tab, KeyCode::Tab) => !k.modifiers.contains(KeyModifiers::SHIFT) && want == got,
            (a, b) => a == b && want == got && (self.mods.contains(KeyModifiers::SHIFT) == k.modifiers.contains(KeyModifiers::SHIFT)),
        }
    }

    /// The key event it stands for, as the views read it.
    pub fn event(&self) -> KeyEvent {
        KeyEvent::new(self.code, self.mods)
    }

    /// As the key tables write it: `q`, `Enter`, `Shift+Tab`, `Ctrl+]`.
    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.mods.contains(KeyModifiers::CONTROL) {
            s.push_str("Ctrl+");
        }
        if self.mods.contains(KeyModifiers::ALT) {
            s.push_str("Alt+");
        }
        if self.mods.contains(KeyModifiers::SHIFT) && self.code != KeyCode::BackTab {
            s.push_str("Shift+");
        }
        match self.code {
            KeyCode::Char(' ') => s.push_str("Space"),
            KeyCode::Char(c) => s.push(c),
            KeyCode::BackTab => s.push_str("Shift+Tab"),
            KeyCode::PageUp => s.push_str("PgUp"),
            KeyCode::PageDown => s.push_str("PgDn"),
            KeyCode::Up => s.push('↑'),
            KeyCode::Down => s.push('↓'),
            KeyCode::Left => s.push('←'),
            KeyCode::Right => s.push('→'),
            KeyCode::F(n) => s.push_str(&format!("F{n}")),
            other => s.push_str(&format!("{other:?}")),
        }
        s
    }
}

/// Ctrl with `\ ] ^ _` is byte 0x1c to 0x1f, which crossterm reads as Ctrl+4 to Ctrl+7 on Linux and macOS.
fn ctrl_alias(c: char) -> Option<char> {
    Some(match c {
        '\\' => '4',
        ']' => '5',
        '^' => '6',
        '_' => '7',
        '4' => '\\',
        '5' => ']',
        '6' => '^',
        '7' => '_',
        _ => return None,
    })
}

/// The command key, by default: `>`.
pub const COMMAND: Chord = Chord::plain('>');
/// The key that leaves the Chief's pane, by default: Ctrl+].
pub const LEAVE: Chord = Chord { code: KeyCode::Char(']'), mods: KeyModifiers::CONTROL };

/// GA-432: the keys of the Chief's sessions' tabs, by default: Alt+1 to Alt+9 for the tab with that number.
pub const TABS: [Chord; 9] = {
    let mut keys = [Chord { code: KeyCode::Char('1'), mods: KeyModifiers::ALT }; 9];
    let mut i = 0;
    while i < 9 {
        keys[i].code = KeyCode::Char((b'1' + i as u8) as char);
        i += 1;
    }
    keys
};
/// The next tab (wrapping around), by default Ctrl+PgDn; the previous one, Ctrl+PgUp.
pub const NEXT_TAB: Chord = Chord { code: KeyCode::PageDown, mods: KeyModifiers::CONTROL };
pub const PREV_TAB: Chord = Chord { code: KeyCode::PageUp, mods: KeyModifiers::CONTROL };
/// How the key tables write the nine tab keys, as one: `?` writes each that `[keys]` moved.
pub const TABS_LABEL: &str = "Alt+1…9";

/// GA-432: which of the Chief's tabs a tab key shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKey {
    /// The tab with this number, from 1.
    Number(usize),
    Next,
    Previous,
}

impl TabKey {
    /// As the Chief's pane's `tab` command takes it: `2`, `next`, `previous`.
    pub fn arg(self) -> String {
        match self {
            TabKey::Number(n) => n.to_string(),
            TabKey::Next => "next".into(),
            TabKey::Previous => "previous".into(),
        }
    }
}

/// The keys `[keys]` moved: each old key and its new one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    moved: Vec<(Chord, Chord)>,
}

impl Bindings {
    /// The bindings from `[keys]`'s pairs (old key, new key), in order; with a line for each refused one, which leaves that
    /// key where it was.
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> (Bindings, Vec<String>) {
        let used = used_keys();
        let pairs: Vec<(&str, &str)> = pairs.into_iter().collect();
        let mut problems = Vec::new();
        let mut parsed: Vec<(&str, &str, Chord, Chord)> = Vec::new();
        for (from, to) in &pairs {
            let Some(old) = Chord::parse(from) else {
                problems.push(format!("[keys] \"{from}\" isn't a key; it stays as it was"));
                continue;
            };
            let Some(new) = Chord::parse(to) else {
                problems.push(format!("[keys] \"{to}\" for {from} isn't a key; {from} stays"));
                continue;
            };
            if !used.iter().any(|u| u.same(&old)) {
                problems.push(format!("[keys] {from} isn't one of hersir-tui's keys (? lists them)"));
                continue;
            }
            if old.same(&CTRL_C) || new.same(&CTRL_C) {
                problems.push(format!("[keys] Ctrl+C always closes and can't be moved; {from} stays"));
                continue;
            }
            parsed.push((from, to, old, new));
        }
        let mut moved = Vec::new();
        for (i, (from, to, old, new)) in parsed.iter().enumerate() {
            if old.same(new) {
                continue;
            }
            // another binding takes the same new key
            if let Some((other, ..)) = parsed.iter().enumerate().find(|(j, p)| *j != i && p.3.same(new)).map(|(_, p)| p) {
                problems.push(format!("[keys] {from} and {other} both want {to}; both stay"));
                continue;
            }
            // the new key does something already, and isn't moved away itself
            let moved_away = parsed.iter().any(|p| p.2.same(new) && !p.3.same(new));
            if used.iter().any(|u| u.same(new)) && !moved_away {
                problems.push(format!("[keys] {to} for {from} is taken: {to} already does something else; {from} stays"));
                continue;
            }
            moved.push((*old, *new));
        }
        (Bindings { moved }, problems)
    }

    pub fn is_empty(&self) -> bool {
        self.moved.is_empty()
    }

    /// The key as hersir-tui's own keys read it: a new key is its old one; an old key that moved does nothing
    /// (`KeyCode::Null`); any other is itself.
    pub fn read(&self, k: KeyEvent) -> KeyEvent {
        if let Some((old, _)) = self.moved.iter().find(|(_, new)| new.matches(&k)) {
            let mut e = old.event();
            e.kind = KeyEventKind::Press;
            return e;
        }
        if self.moved.iter().any(|(old, _)| old.matches(&k)) {
            return KeyEvent::new(KeyCode::Null, KeyModifiers::NONE);
        }
        k
    }

    /// Where `key` is now: its new key, or itself.
    pub fn now(&self, key: Chord) -> Chord {
        self.moved.iter().find(|(old, _)| old.same(&key)).map_or(key, |(_, new)| *new)
    }

    /// The command key (`>`, or where `[keys]` moved it): in the Chief's pane too, at any time.
    pub fn is_command(&self, k: &KeyEvent) -> bool {
        self.now(COMMAND).matches(k)
    }

    /// The key that leaves the Chief's pane (Ctrl+], or where `[keys]` moved it).
    pub fn is_leave(&self, k: &KeyEvent) -> bool {
        let now = self.now(LEAVE);
        if now == LEAVE { crate::keys::is_leave(k) } else { now.matches(k) }
    }

    /// GA-432: a key of the Chief's tabs (Alt+1 to Alt+9, Ctrl+PgDn, Ctrl+PgUp, or where `[keys]` moved them): which tab it
    /// shows. They work anywhere, the Chief's pane too, and never reach its CLI.
    pub fn tab(&self, k: &KeyEvent) -> Option<TabKey> {
        if let Some(i) = TABS.iter().position(|t| self.now(*t).matches(k)) {
            return Some(TabKey::Number(i + 1));
        }
        if self.now(NEXT_TAB).matches(k) {
            return Some(TabKey::Next);
        }
        self.now(PREV_TAB).matches(k).then_some(TabKey::Previous)
    }

    /// A line of the key tables (`q  Ctrl+C`) with each moved key written as its new one.
    pub fn shown(&self, keys: &str) -> String {
        if self.moved.is_empty() {
            return keys.to_string();
        }
        // the nine tab keys are written as one (`Alt+1…9`): once one moved, each as it is now
        if keys.split_whitespace().any(|w| w == TABS_LABEL) && TABS.iter().any(|t| self.now(*t) != *t) {
            let now = TABS.iter().map(|t| self.now(*t).label()).collect::<Vec<_>>().join(" ");
            return self.shown(&keys.replace(TABS_LABEL, "\u{1}")).replace('\u{1}', &now);
        }
        let mut out = String::new();
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            if !word.is_empty() {
                match Chord::parse(word) {
                    Some(c) if self.moved.iter().any(|(old, _)| old.same(&c)) => out.push_str(&self.now(c).label()),
                    _ => out.push_str(word),
                }
                word.clear();
            }
        };
        for ch in keys.chars() {
            if ch == ' ' {
                flush(&mut word, &mut out);
                out.push(' ');
            } else {
                word.push(ch);
            }
        }
        flush(&mut word, &mut out);
        out
    }

    /// The moved keys, as `config.toml` writes them.
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.moved.iter().map(|(old, new)| (old.label(), new.label())).collect()
    }
}

const CTRL_C: Chord = Chord { code: KeyCode::Char('c'), mods: KeyModifiers::CONTROL };

impl Chord {
    /// The same key, as written in two places (a character ignores Shift; Ctrl's aliases count).
    pub fn same(&self, other: &Chord) -> bool {
        other.matches(&self.event()) || self.matches(&other.event())
    }
}

/// Every key hersir-tui's views use, from the key tables (`keys::GLOBAL` and each view's `INFO.keys`): each word of a
/// line that reads as a key; and the Chief's tabs' keys (GA-432), which the tables write as one (`Alt+1…9`).
pub fn used_keys() -> Vec<Chord> {
    let tables: Vec<&[KeyHelp]> = std::iter::once(GLOBAL).chain(crate::views::VIEWS.iter().map(|v| v.keys)).collect();
    let mut out: Vec<Chord> = vec![LEAVE, COMMAND, NEXT_TAB, PREV_TAB];
    out.extend(TABS);
    for line in tables.iter().flat_map(|t| t.iter()) {
        for word in line.keys.split_whitespace() {
            if let Some(c) = Chord::parse(word)
                && !out.iter().any(|o| o.same(&c))
            {
                out.push(c);
            }
        }
    }
    out
}
