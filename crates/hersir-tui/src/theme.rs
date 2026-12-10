//! Colours, from Hersir's own tokens (`design/tokens.json`), dark and light, in truecolor or the nearest of 256 colours;
//! no colour at all with `NO_COLOR`. `config.toml`'s `theme` and `color` choose them, auto by default: light or dark from
//! the terminal's background (`mode_of`, `mode_from_colorfgbg`), the colours from `COLORTERM` and `TERM` (`colors_from`).
//! On auto, when the terminal said its background, the screen is drawn on it (`Ground::Terminal`, `pick`); a fixed theme
//! paints `island`. `design/terminal.md` → Colours says which token draws what. As in the window, teal
//! (`live`) means only "an agent works on it now", gold (`needs`) only "needs you", and blue (`focus`, `accent`) is focus
//! and links.
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    /// The tokens' own values (`COLORTERM=truecolor` or `24bit`).
    TrueColor,
    /// The nearest of the terminal's 256 colours.
    Ansi256,
    /// No colour (`NO_COLOR`): bold, underline and reverse only.
    Off,
}

/// The tokens the terminal uses, as 0xRRGGBB.
struct Palette {
    bg: u32,
    side: u32,
    raised: u32,
    float: u32,
    selected: u32,
    line_2: u32,
    text: u32,
    text_2: u32,
    text_3: u32,
    accent: u32,
    focus: u32,
    live: u32,
    needs: u32,
    success: u32,
    warning: u32,
    danger: u32,
    /// diff-add, diff-del: an added and a removed line's number and mark, and the counts.
    diff_add: u32,
    diff_del: u32,
    /// diff-add-soft, diff-del-soft: behind an added and a removed line (their rgba over `bg`).
    diff_add_soft: u32,
    diff_del_soft: u32,
    /// diff-fold: the bar of folded unchanged lines.
    diff_fold: u32,
}

/// design/tokens.json, dark: `bg` is `island`.
const DARK: Palette = Palette {
    bg: 0x181a1c,
    side: 0x141519,
    raised: 0x1f2125,
    float: 0x22242a,
    selected: 0x2e3138,
    line_2: 0x3f434a,
    text: 0xededf0,
    text_2: 0xa5a8b1,
    text_3: 0x8a8e98,
    accent: 0x6f97ff,
    focus: 0x8aabff,
    live: 0x2fd3c6,
    needs: 0xf2a53a,
    success: 0x4cc38a,
    warning: 0xdcd839,
    danger: 0xf2706b,
    diff_add: 0x4cc38a,
    diff_del: 0xf2706b,
    // rgba(76, 195, 138, 0.10) and rgba(242, 112, 107, 0.10) over #181a1c
    diff_add_soft: 0x1d2b27,
    diff_del_soft: 0x2e2324,
    diff_fold: 0x202228,
};

/// design/tokens.json, light. `raised` is white there, like the island; a card on the board shows on `side` instead.
const LIGHT: Palette = Palette {
    bg: 0xffffff,
    side: 0xf3f4f7,
    raised: 0xf0f2f5,
    float: 0xffffff,
    selected: 0xe6e9f0,
    line_2: 0xd0d3da,
    text: 0x14161b,
    text_2: 0x4b4f59,
    text_3: 0x636772,
    accent: 0x2f5bdb,
    focus: 0x2f5bdb,
    live: 0x0b7d73,
    needs: 0x9a5800,
    success: 0x1a7f4e,
    warning: 0x756a18,
    danger: 0xc93530,
    diff_add: 0x167347,
    diff_del: 0xb42d29,
    // rgba(40, 180, 90, 0.10) and rgba(230, 60, 50, 0.08) over white
    diff_add_soft: 0xeaf8ef,
    diff_del_soft: 0xfdefef,
    diff_fold: 0xf1f3f8,
};

/// What the screen is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// Hersir's own `island`: with a fixed theme, and when the terminal didn't say its background.
    Island,
    /// The terminal's own background (Reset), with the theme on auto and the background known: its colour when the
    /// terminal answered OSC 11, None when only `COLORFGBG` said it is dark or light.
    Terminal(Option<(u8, u8, u8)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub mode: Mode,
    pub colors: Colors,
    pub ground: Ground,
}

impl Theme {
    /// A theme on Hersir's own `island`.
    pub fn new(mode: Mode, colors: Colors) -> Theme {
        Theme { mode, colors, ground: Ground::Island }
    }

    /// The same theme drawn on `ground`.
    pub fn on(self, ground: Ground) -> Theme {
        Theme { ground, ..self }
    }

    /// The colours this terminal takes, from its environment: `NO_COLOR` (set and not empty) turns them off, else as
    /// `colors_from` says.
    pub fn detect(mode: Mode, env: impl Fn(&str) -> Option<String>) -> Theme {
        Theme::chosen(mode, None, env)
    }

    /// The colours `config.toml`'s `color` chose (None: auto, `colors_from`); `NO_COLOR` (set and not empty) wins over
    /// either.
    pub fn chosen(mode: Mode, color: Option<Colors>, env: impl Fn(&str) -> Option<String>) -> Theme {
        let colors = if env("NO_COLOR").is_some_and(|v| !v.is_empty()) { Colors::Off } else { color.unwrap_or_else(|| colors_from(&env)) };
        Theme::new(mode, colors)
    }

    fn palette(&self) -> &'static Palette {
        match self.mode {
            Mode::Dark => &DARK,
            Mode::Light => &LIGHT,
        }
    }

    pub fn has_color(&self) -> bool {
        self.colors != Colors::Off
    }

    fn color(&self, hex: u32) -> Color {
        let (r, g, b) = ((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
        match self.colors {
            Colors::TrueColor => Color::Rgb(r, g, b),
            Colors::Ansi256 => Color::Indexed(nearest_256(r, g, b)),
            Colors::Off => Color::Reset,
        }
    }

    /// A colour a program in the Chief's pane asked for: itself with truecolor, else the nearest of 256; none without
    /// colour.
    pub fn rgb(&self, r: u8, g: u8, b: u8) -> Color {
        self.color(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
    }

    /// The colour of plain text (`text`) and of the screen (`island`, or the terminal's own on its own ground), as a
    /// program in the Chief's pane draws with its default colours: Reset without colour.
    pub fn text_color(&self) -> Color {
        self.color(self.palette().text)
    }

    pub fn screen_color(&self) -> Color {
        match self.ground {
            Ground::Island => self.color(self.palette().bg),
            Ground::Terminal(_) => Color::Reset,
        }
    }

    /// `text` and the screen's colour as (r, g, b), for a program that asks its terminal's colours (OSC 10 and 11): the
    /// terminal's own background when it said it (OSC 11), else `island`.
    pub fn text_rgb(&self) -> (u8, u8, u8) {
        split(self.palette().text)
    }

    pub fn screen_rgb(&self) -> (u8, u8, u8) {
        match self.ground {
            Ground::Terminal(Some(rgb)) => rgb,
            Ground::Island | Ground::Terminal(None) => split(self.palette().bg),
        }
    }

    fn fg(&self, hex: u32) -> Style {
        if self.has_color() { Style::new().fg(self.color(hex)) } else { Style::new() }
    }

    fn bg(&self, hex: u32) -> Style {
        if self.has_color() { Style::new().bg(self.color(hex)) } else { Style::new() }
    }

    /// A project's or a label's own colour (`#6f97ff`), for its dot; `text-3` when it has none or isn't one.
    pub fn swatch(&self, hex: Option<&str>) -> Style {
        match hex.and_then(|h| u32::from_str_radix(h.trim().trim_start_matches('#'), 16).ok().filter(|_| h.trim().trim_start_matches('#').len() == 6)) {
            Some(v) => self.fg(v),
            None => self.faint(),
        }
    }

    /// The screen: `text` on `island`, or on the terminal's own background (Reset) on its own ground.
    pub fn base(&self) -> Style {
        let p = self.palette();
        let ground = if self.has_color() { Style::new().bg(self.screen_color()) } else { Style::new() };
        self.fg(p.text).patch(ground)
    }

    /// Plain text: `text`.
    pub fn text(&self) -> Style {
        self.fg(self.palette().text)
    }

    /// Headings and titles: bold `text`.
    pub fn strong(&self) -> Style {
        self.text().add_modifier(Modifier::BOLD)
    }

    /// Secondary text (ids, who has it, a comment's author): `text-2`.
    pub fn dim(&self) -> Style {
        self.fg(self.palette().text_2)
    }

    /// Faint text (labels, counts, "No cards"): `text-3`.
    pub fn faint(&self) -> Style {
        self.fg(self.palette().text_3)
    }

    /// An agent works on it now: `live` (teal).
    pub fn live(&self) -> Style {
        self.fg(self.palette().live)
    }

    /// Needs you: `needs` (gold).
    pub fn needs(&self) -> Style {
        self.fg(self.palette().needs)
    }

    /// What has the focus (the focused pane's name, the focused column's name): bold `focus` (blue).
    pub fn focus(&self) -> Style {
        self.fg(self.palette().focus).add_modifier(Modifier::BOLD)
    }

    /// A link: underlined `accent`.
    pub fn link(&self) -> Style {
        self.fg(self.palette().accent).add_modifier(Modifier::UNDERLINED)
    }

    /// Urgent priority (`pr-urgent`) and a failed run: `danger`.
    pub fn danger(&self) -> Style {
        self.fg(self.palette().danger)
    }

    /// A run that ended well: `success`.
    pub fn success(&self) -> Style {
        self.fg(self.palette().success)
    }

    /// A run that hit a limit: `warning`.
    pub fn warning(&self) -> Style {
        self.fg(self.palette().warning)
    }

    /// Rules and the line between panes: `line-2`.
    pub fn rule(&self) -> Style {
        self.fg(self.palette().line_2)
    }

    /// The selected card or line: a `selected` fill, bold while its pane has the focus; reversed without colour.
    pub fn selected(&self, focused: bool) -> Style {
        let s = if self.has_color() { self.bg(self.palette().selected) } else { Style::new().add_modifier(Modifier::REVERSED) };
        if focused { s.add_modifier(Modifier::BOLD) } else { s }
    }

    /// A code block: on `side` (a recess), as in the window.
    pub fn code(&self) -> Style {
        self.text().patch(self.bg(self.palette().side))
    }

    /// Code in a line of text: on `raised`.
    pub fn code_inline(&self) -> Style {
        self.text().patch(self.bg(self.palette().raised))
    }

    /// An added line's number and mark, and + counts: `diff-add`.
    pub fn added(&self) -> Style {
        self.fg(self.palette().diff_add)
    }

    /// A removed line's number and mark, and − counts: `diff-del`.
    pub fn removed(&self) -> Style {
        self.fg(self.palette().diff_del)
    }

    /// Behind an added line: `diff-add-soft` (nothing without colour: its + says it).
    pub fn added_line(&self) -> Style {
        self.bg(self.palette().diff_add_soft)
    }

    /// Behind a removed line: `diff-del-soft`.
    pub fn removed_line(&self) -> Style {
        self.bg(self.palette().diff_del_soft)
    }

    /// Folded unchanged lines: `text-2` on `diff-fold`.
    pub fn fold(&self) -> Style {
        self.dim().patch(self.bg(self.palette().diff_fold))
    }

    /// What floats (the keys, a picker): `text` on `float`.
    pub fn float(&self) -> Style {
        self.fg(self.palette().text).patch(self.bg(self.palette().float))
    }
}

/// How many colours the terminal takes, from its environment (`color = "auto"`):
/// - `COLORTERM` `truecolor` or `24bit` (most terminals set it, and tmux, Zellij and Herdr pass it on): the tokens' values;
/// - else `TERM` ending in `-direct` or naming a terminal that draws 24-bit colour (`xterm-kitty`, `xterm-ghostty`,
///   `alacritty`, `wezterm`, `foot`, `contour`), or `TERM_PROGRAM` `iTerm.app`, `WezTerm`, `ghostty` or `vscode`, or
///   Windows Terminal (`WT_SESSION`): the tokens' values;
/// - `TERM=dumb`: none;
/// - anything else (`xterm-256color`, `tmux-256color`, `screen-256color`, Apple's Terminal, the Linux console): the nearest
///   of 256. Inside tmux `TERM` is tmux's own and tmux sets `COLORTERM=truecolor` (3.8 does), drawing the nearest of 256
///   itself for a terminal outside it that has no 24-bit colour.
pub fn colors_from(env: &impl Fn(&str) -> Option<String>) -> Colors {
    if env("COLORTERM").is_some_and(|v| v == "truecolor" || v == "24bit") {
        return Colors::TrueColor;
    }
    let term = env("TERM").unwrap_or_default();
    if term == "dumb" {
        return Colors::Off;
    }
    const DIRECT: &[&str] = &["xterm-kitty", "xterm-ghostty", "ghostty", "alacritty", "wezterm", "foot", "foot-extra", "contour"];
    let program = env("TERM_PROGRAM").unwrap_or_default();
    if term.ends_with("-direct")
        || DIRECT.contains(&term.as_str())
        || ["iTerm.app", "WezTerm", "ghostty", "vscode"].contains(&program.as_str())
        || env("WT_SESSION").is_some_and(|v| !v.is_empty())
    {
        return Colors::TrueColor;
    }
    Colors::Ansi256
}

/// Light or dark from the terminal's background colour, as it answers OSC 11 (`term::background`): light when its
/// luminance is past the middle.
pub fn mode_of(bg: (u8, u8, u8)) -> Mode {
    let (r, g, b) = (f32::from(bg.0), f32::from(bg.1), f32::from(bg.2));
    if 0.2126 * r + 0.7152 * g + 0.0722 * b > 127.5 { Mode::Light } else { Mode::Dark }
}

/// Light or dark from `COLORFGBG` (`15;0`, `0;default;15`: the last number is the background, of the 16 colours), which
/// Konsole, rxvt and some others set. None when unset or unclear.
pub fn mode_from_colorfgbg(env: &impl Fn(&str) -> Option<String>) -> Option<Mode> {
    let v = env("COLORFGBG")?;
    let bg: u8 = v.rsplit(';').next()?.trim().parse().ok()?;
    Some(if bg == 7 || (9..=15).contains(&bg) { Mode::Light } else { Mode::Dark })
}

/// Dark or light, and what the screen is drawn on, from the first that says it: a fixed theme (`--theme`, or
/// config.toml's `theme = "dark"` or `"light"`), the terminal's background as it answers OSC 11 (`ask`, only called
/// when the theme isn't fixed), `COLORFGBG`, else dark. When the terminal said its background (OSC 11 or `COLORFGBG`)
/// hersir-tui draws on it; a fixed theme and a background nobody said paint `island`, so the text stays readable.
pub fn pick(fixed: Option<Mode>, ask: impl FnOnce() -> Option<(u8, u8, u8)>, env: &impl Fn(&str) -> Option<String>) -> (Mode, Ground) {
    if let Some(mode) = fixed {
        return (mode, Ground::Island);
    }
    if let Some(bg) = ask() {
        return (mode_of(bg), Ground::Terminal(Some(bg)));
    }
    match mode_from_colorfgbg(env) {
        Some(mode) => (mode, Ground::Terminal(None)),
        None => (Mode::Dark, Ground::Island),
    }
}

/// An OSC 11 answer's colour: `ESC ] 11 ; rgb:RRRR/GGGG/BBBB` (1 to 4 hex digits each), ended by BEL or `ESC \`, anywhere
/// in `bytes`.
pub fn parse_background(bytes: &[u8]) -> Option<(u8, u8, u8)> {
    let text = String::from_utf8_lossy(bytes);
    let at = text.find("\x1b]11;rgb:")?;
    let rest = &text[at + "\x1b]11;rgb:".len()..];
    let end = rest.find(['\x07', '\x1b'])?;
    let mut parts = rest[..end].split('/').map(|h| {
        let n = u32::from_str_radix(h, 16).ok()?;
        let max = (1u32 << (4 * h.len().clamp(1, 4))) - 1;
        Some((n * 255 / max) as u8)
    });
    Some((parts.next()??, parts.next()??, parts.next()??))
}

fn split(hex: u32) -> (u8, u8, u8) {
    ((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The nearest colour of the 256 (the 6×6×6 cube and the 24 greys; the first 16 are the terminal's own theme, so never).
pub fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let near = |v: u8| -> usize { (0..6).min_by_key(|&i| (LEVELS[i] - v as i32).abs()).unwrap_or(0) };
    let (ri, gi, bi) = (near(r), near(g), near(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    // the greys: 232 is 8, each next one 10 lighter, 255 is 238
    let avg = (r as i32 + g as i32 + b as i32) / 3;
    let step = ((avg - 8).max(0) / 10).min(23);
    let grey = 8 + step * 10;
    let dist = |(x, y, z): (i32, i32, i32)| {
        let (dr, dg, db) = (x - r as i32, y - g as i32, z - b as i32);
        dr * dr + dg * dg + db * db
    };
    if dist((grey, grey, grey)) < dist(cube) { 232 + step as u8 } else { 16 + (36 * ri + 6 * gi + bi) as u8 }
}
