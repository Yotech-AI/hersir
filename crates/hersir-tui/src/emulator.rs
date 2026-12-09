//! The terminal inside the Chief's pane: the `vt100` crate keeps the screen and its history from the CLI's output, and
//! this draws it into ratatui's buffer cell by cell (its colours, bold, italic, underline, inverse, wide characters such
//! as emoji and CJK, and the cursor), as the CLI looks on its own. It also turns crossterm's keys into the bytes a
//! terminal sends (`key_bytes`, as xterm), wraps a paste the way the CLI asked (`paste_bytes`), turns the wheel into
//! the CLI's own mouse reports when it asked for them (`wheel_bytes`), and answers what a program asks its terminal:
//! where the cursor is, what terminal it is, its size, its modes and its colours (`Answers`), as xterm.js does in the
//! window's Terminal page. Default colours are the screen's (`text` on `island`, or on the terminal's own background when
//! hersir-tui draws on it: `Theme::screen_color`), so the pane matches the rest.
use crate::outside::{self, Reported};
use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZeroU16;

/// The lines of history kept above the screen, for the wheel: about 9 MB at 120 columns at most (a cell takes some 36
/// bytes).
pub const HISTORY: usize = 2_000;

/// A terminal's screen and history.
pub struct Emulator {
    parser: vt100::Parser<Answers>,
}

/// What the program asked its terminal, answered: the bytes to type back into it, in order.
struct Answers {
    out: Vec<u8>,
    /// The default colours, for OSC 10 and 11.
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
    /// What the program reported about itself (OSC 7501), by record id (empty: the root).
    reports: BTreeMap<String, Reported>,
}

fn size(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap_or(NonZeroU16::MIN)
}

impl Emulator {
    /// An empty screen of `rows` × `cols` (at least 1 × 1); `theme` gives the colours a program asking for them gets.
    pub fn new(rows: u16, cols: u16, theme: &Theme) -> Emulator {
        let answers = Answers { out: Vec::new(), fg: theme.text_rgb(), bg: theme.screen_rgb(), reports: BTreeMap::new() };
        Emulator { parser: vt100::Parser::new_with_callbacks(size(rows), size(cols), HISTORY, answers) }
    }

    /// The program's output, as it came.
    pub fn process(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
    }

    /// What the program asked and is answered (the cursor's place, the terminal's kind and colours), to send to it.
    pub fn take_answers(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.parser.callbacks_mut().out)
    }

    /// (rows, cols).
    pub fn size(&self) -> (u16, u16) {
        let (rows, cols) = self.parser.screen().size();
        (rows.get(), cols.get())
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if self.size() != (rows.max(1), cols.max(1)) {
            self.parser.set_size(size(rows), size(cols));
        }
    }

    /// How many lines the view is scrolled back into the history (0: at the bottom, following).
    pub fn scrolled(&self) -> usize {
        self.parser.screen().scrollback()
    }

    /// Scrolls the view `lines` back into the history (negative: forward), within it.
    pub fn scroll(&mut self, lines: isize) {
        let now = self.scrolled() as isize;
        self.parser.screen_mut().set_scrollback((now + lines).max(0) as usize);
    }

    /// Back at the bottom: what the program shows now.
    pub fn bottom(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }

    /// What the program says about itself (its OSC 7501 reports together): blocked, working or idle; None when it said
    /// nothing (or cleared it).
    pub fn reported(&self) -> Option<Reported> {
        outside::together(self.parser.callbacks().reports.values())
    }

    /// The program asked for bracketed paste: a paste comes between `ESC [200~` and `ESC [201~`.
    pub fn bracketed_paste(&self) -> bool {
        self.parser.screen().bracketed_paste()
    }

    /// The arrows as `ESC O A` (application cursor keys) rather than `ESC [ A`.
    pub fn application_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }

    /// The text on screen, row by row (as shown: scrolled back too), without colours.
    pub fn text(&self) -> String {
        self.parser.screen().contents()
    }

    /// Draws the screen (scrolled back when it is) at the top left of `area`, as much as fits, the rest of `area` in
    /// the default colours. Where the cursor is when it shows (not hidden by the program, not scrolled back, in
    /// `area`).
    pub fn draw(&self, buf: &mut Buffer, area: Rect, t: &Theme) -> Option<(u16, u16)> {
        let screen = self.parser.screen();
        let (rows, cols) = self.size();
        let blank = Style::reset().fg(t.text_color()).bg(t.screen_color());
        for y in 0..area.height {
            for x in 0..area.width {
                let Some(out) = buf.cell_mut((area.x + x, area.y + y)) else { continue };
                out.reset();
                out.set_style(blank);
                if y >= rows || x >= cols {
                    continue;
                }
                let Some(cell) = screen.cell(y, x) else { continue };
                if cell.is_wide_continuation() {
                    // the second half of a wide character: blank, as ratatui leaves it (the first half covers it)
                    out.set_style(style(cell, t));
                    continue;
                }
                out.set_style(style(cell, t));
                if !cell.has_contents() {
                    continue;
                }
                // a wide character at the right edge would draw over what is beside the pane
                if cell.is_wide() && x + 1 >= area.width {
                    continue;
                }
                out.set_symbol(cell.contents());
            }
        }
        if screen.hide_cursor() || self.scrolled() > 0 {
            return None;
        }
        let (row, col) = screen.cursor_position();
        (row < area.height && col < area.width && row < rows).then_some((area.x + col, area.y + row))
    }
}

/// A cell's colours and attributes, with the default colours the screen's.
fn style(cell: &vt100::Cell, t: &Theme) -> Style {
    let mut m = Modifier::empty();
    if cell.bold() {
        m |= Modifier::BOLD;
    }
    if cell.dim() {
        m |= Modifier::DIM;
    }
    if cell.italic() {
        m |= Modifier::ITALIC;
    }
    if cell.underline() {
        m |= Modifier::UNDERLINED;
    }
    if cell.inverse() {
        m |= Modifier::REVERSED;
    }
    Style::reset().fg(color(cell.fgcolor(), t, true)).bg(color(cell.bgcolor(), t, false)).add_modifier(m)
}

fn color(c: vt100::Color, t: &Theme, fg: bool) -> Color {
    match c {
        vt100::Color::Default if fg => t.text_color(),
        vt100::Color::Default => t.screen_color(),
        // the first 16 are the terminal's own theme, as the CLI gets them on its own
        vt100::Color::Idx(i) if t.has_color() => Color::Indexed(i),
        vt100::Color::Idx(_) => Color::Reset,
        vt100::Color::Rgb(r, g, b) => t.rgb(r, g, b),
    }
}

impl vt100::Callbacks for Answers {
    fn unhandled_csi(&mut self, screen: &mut vt100::Screen, i1: Option<u8>, i2: Option<u8>, params: &[&[u16]], c: char) {
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        let out = &mut self.out;
        match (i1, i2, c, first) {
            // DSR: the terminal is fine; where the cursor is (CPR, 1-based)
            (None, None, 'n', 5) => out.extend_from_slice(b"\x1b[0n"),
            (None, None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                let _ = write_to(out, format_args!("\x1b[{};{}R", row + 1, col + 1));
            }
            (Some(b'?'), None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                let _ = write_to(out, format_args!("\x1b[?{};{}R", row + 1, col + 1));
            }
            // DA1 and DA2: a VT100 with advanced video, and xterm, as xterm.js answers
            (None, None, 'c', 0) => out.extend_from_slice(b"\x1b[?1;2c"),
            (Some(b'>'), None, 'c', 0) => out.extend_from_slice(b"\x1b[>0;276;0c"),
            // XTWINOPS 18: the text area's size in characters
            (None, None, 't', 18) => {
                let (rows, cols) = screen.size();
                let _ = write_to(out, format_args!("\x1b[8;{};{}t", rows, cols));
            }
            // DECRQM: whether a private mode is on (1), off (2) or unknown (0)
            (Some(b'?'), Some(b'$'), 'p', mode) => {
                let on = |b: bool| if b { 1 } else { 2 };
                let state = match mode {
                    1 => on(screen.application_cursor()),
                    25 => on(!screen.hide_cursor()),
                    47 | 1047 | 1049 => on(screen.alternate_screen()),
                    2004 => on(screen.bracketed_paste()),
                    _ => 0,
                };
                let _ = write_to(out, format_args!("\x1b[?{mode};{state}$y"));
            }
            _ => {}
        }
    }

    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        // OSC 7501, the Program Status Protocol: the question whether this terminal reads it (yes), and the program's
        // reports, kept by record (`state=clear` removes the record and those under it; without an id, all)
        match params {
            [b"7501", b"?"] => {
                self.out.extend_from_slice(b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\");
                return;
            }
            [b"7501", payload] => {
                if let Some((id, report)) = outside::parse_report(payload) {
                    match report {
                        Some(r) => {
                            self.reports.insert(id, r);
                        }
                        None if id.is_empty() => self.reports.clear(),
                        None => self.reports.retain(|k, _| k != &id && !k.starts_with(&format!("{id}/"))),
                    }
                }
                return;
            }
            _ => {}
        }
        // OSC 10 and 11: the default foreground and background, as `rgb:rrrr/gggg/bbbb`
        let which = match params {
            [b"10", b"?"] => (10, self.fg),
            [b"11", b"?"] => (11, self.bg),
            _ => return,
        };
        let (n, (r, g, b)) = which;
        let _ = write_to(&mut self.out, format_args!("\x1b]{n};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\"));
    }
}

fn write_to(out: &mut Vec<u8>, args: std::fmt::Arguments) -> std::fmt::Result {
    let mut s = String::new();
    s.write_fmt(args)?;
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

/// The bytes a terminal (xterm) sends for a key: characters as UTF-8, Ctrl+letter as its control code, Alt as ESC
/// before the key, the arrows, Home, End, Page Up and Down, Insert, Delete and F1 to F12 as xterm's sequences, with
/// xterm's modifier number when Shift, Alt or Ctrl is held. `app_cursor`: the arrows as `ESC O A` (the program asked).
/// None for a key a terminal sends nothing for.
pub fn key_bytes(k: &KeyEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    // xterm's modifier parameter: 1 + Shift 1 + Alt 2 + Ctrl 4
    let m = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let mut out = Vec::new();
    let esc_if_alt = |out: &mut Vec<u8>| {
        if alt {
            out.push(0x1b);
        }
    };
    // `ESC [ 1 ; m X` with a modifier, else `ESC [ X` (or `ESC O X` in application mode)
    let letter = |x: u8, app: bool| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[1;{m}{}", x as char).into_bytes()
        } else if app {
            vec![0x1b, b'O', x]
        } else {
            vec![0x1b, b'[', x]
        }
    };
    // `ESC [ n ; m ~` with a modifier, else `ESC [ n ~`
    let tilde = |n: u8| -> Vec<u8> { if m > 1 { format!("\x1b[{n};{m}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() } };
    match k.code {
        // AltGr: Windows says Ctrl+Alt with the character it typed (`@`, `{`, `€` on many layouts)
        KeyCode::Char(c) if ctrl && alt && !c.is_ascii_alphanumeric() => out.extend_from_slice(c.to_string().as_bytes()),
        KeyCode::Char(c) if ctrl => {
            let code = match c.to_ascii_lowercase() {
                c @ 'a'..='z' => c as u8 - b'a' + 1,
                '@' | ' ' | '2' => 0,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '^' | '6' => 0x1e,
                '_' | '-' | '7' => 0x1f,
                '?' | '8' => 0x7f,
                _ => {
                    esc_if_alt(&mut out);
                    out.extend_from_slice(c.to_string().as_bytes());
                    return Some(out);
                }
            };
            esc_if_alt(&mut out);
            out.push(code);
        }
        KeyCode::Char(c) => {
            esc_if_alt(&mut out);
            out.extend_from_slice(c.to_string().as_bytes());
        }
        KeyCode::Enter => {
            esc_if_alt(&mut out);
            out.push(b'\r');
        }
        KeyCode::Tab if shift => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Tab => {
            esc_if_alt(&mut out);
            out.push(b'\t');
        }
        KeyCode::BackTab => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Backspace => {
            esc_if_alt(&mut out);
            out.push(if ctrl { 0x08 } else { 0x7f });
        }
        KeyCode::Esc => {
            esc_if_alt(&mut out);
            out.push(0x1b);
        }
        KeyCode::Up => out = letter(b'A', app_cursor),
        KeyCode::Down => out = letter(b'B', app_cursor),
        KeyCode::Right => out = letter(b'C', app_cursor),
        KeyCode::Left => out = letter(b'D', app_cursor),
        KeyCode::Home => out = letter(b'H', app_cursor),
        KeyCode::End => out = letter(b'F', app_cursor),
        KeyCode::Insert => out = tilde(2),
        KeyCode::Delete => out = tilde(3),
        KeyCode::PageUp => out = tilde(5),
        KeyCode::PageDown => out = tilde(6),
        KeyCode::F(n @ 1..=4) => out = letter(b'P' + n - 1, true),
        KeyCode::F(n @ 5..=12) => out = tilde([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)]),
        KeyCode::Null => out.push(0),
        _ => return None,
    }
    Some(out)
}

/// A paste as a terminal sends it: line breaks as Enter (CR), and between `ESC [200~` and `ESC [201~` when the program
/// asked for bracketed paste, so it takes it as one paste. The end marker is never sent inside it.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r").replace("\x1b[201~", "");
    if bracketed { format!("\x1b[200~{text}\x1b[201~").into_bytes() } else { text.into_bytes() }
}

/// The wheel as the program's own mouse report, when it asked for the mouse (`ESC [?1000h` and the like): `up` or
/// down at (col, row) in the pane, 0-based. None when it didn't ask: the wheel scrolls the history then.
pub fn wheel_bytes(e: &Emulator, up: bool, col: u16, row: u16) -> Option<Vec<u8>> {
    let screen = e.parser.screen();
    if screen.mouse_protocol_mode() == vt100::MouseProtocolMode::None {
        return None;
    }
    let button = if up { 64u16 } else { 65 };
    let (x, y) = (col + 1, row + 1);
    Some(match screen.mouse_protocol_encoding() {
        vt100::MouseProtocolEncoding::Sgr => format!("\x1b[<{button};{x};{y}M").into_bytes(),
        // the default and UTF-8 encodings: each number + 32 as one character (UTF-8 above 95 in UTF-8 mode)
        vt100::MouseProtocolEncoding::Utf8 => {
            let ch = |n: u16| char::from_u32(u32::from(n) + 32).unwrap_or(' ');
            format!("\x1b[M{}{}{}", ch(button), ch(x), ch(y)).into_bytes()
        }
        vt100::MouseProtocolEncoding::Default => {
            let b = |n: u16| (n + 32).min(255) as u8;
            vec![0x1b, b'[', b'M', b(button), b(x), b(y)]
        }
    })
}

/// Bytes as `terminal_input` takes them: UTF-8 text, or one character per byte (`binary`) when they aren't UTF-8.
pub fn input_text(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), false),
        Err(_) => (bytes.iter().map(|&b| char::from(b)).collect(), true),
    }
}
