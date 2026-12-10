//! hersir-tui's settings (`config.toml`) and its own state (`state.toml`).
//!
//! - **`config.toml`** is yours: in `$XDG_CONFIG_HOME/hersir/` (default `~/.config/hersir/`) on Linux and macOS, in
//!   `%APPDATA%\Hersir\` on Windows; `--config <path>` reads another. hersir-tui only reads it, never writes it, so your
//!   comments stay. A missing file is every default. A wrong value says which in the status bar (`Loaded::problems`) and
//!   its default is used; a file that isn't TOML says where, and every setting is its default. `--print-config` prints
//!   every setting with its default and a comment (`print`).
//! - **`state.toml`** is hersir-tui's: in `$XDG_STATE_HOME/hersir/` (default `~/.local/state/hersir/`) on Linux and
//!   macOS, in `%LOCALAPPDATA%\Hersir\` on Windows. It keeps whether the sidebar was shown at the last close
//!   (`State`), written when that changes; a missing or broken one is the sidebar hidden.
use crate::bindings::Bindings;
use crate::theme::{Colors, Mode};
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// `theme`: the terminal's background decides and is drawn on (`Auto`), or dark or light on `island` (`Fixed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeSetting {
    #[default]
    Auto,
    Fixed(Mode),
}

/// `layout.chief`: where the Chief's pane is from 120 columns, or hidden until `>chief`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChiefSide {
    #[default]
    Left,
    Right,
    Off,
}

/// `layout.chief_width`: a third with 40 columns at least (`Auto`), a number of columns, or a share in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Width {
    #[default]
    Auto,
    Columns(u16),
    Percent(u16),
}

/// The Chief's pane's least width, side by side (`Auto`'s 40; what you set may go down to `NARROWEST`).
pub const CHIEF_MIN: u16 = 40;
/// The narrowest the Chief's pane, or the panes beside it, get from a width you set.
pub const NARROWEST: u16 = 20;

impl Width {
    /// The Chief's pane's columns out of `total`, side by side with the others (which keep `NARROWEST` at least).
    pub fn columns(&self, total: u16) -> u16 {
        let most = total.saturating_sub(NARROWEST + 1).max(1);
        match *self {
            Width::Auto => (total / 3).max(CHIEF_MIN),
            Width::Columns(c) => c.clamp(NARROWEST.min(most), most),
            Width::Percent(p) => ((u32::from(total) * u32::from(p) / 100) as u16).clamp(NARROWEST.min(most), most),
        }
    }
}

/// `layout.start`: the view hersir-tui opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Start {
    #[default]
    Board,
    Inbox,
    Chief,
}

/// Every setting, each its default until `config.toml` says otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeSetting,
    /// `color`: None is auto (from `COLORTERM` and `TERM`); `NO_COLOR` wins over it either way.
    pub color: Option<Colors>,
    pub mouse: bool,
    pub bell: bool,
    pub title: bool,
    pub status: bool,
    pub chief: ChiefSide,
    pub chief_width: Width,
    pub start: Start,
    pub keys: Bindings,
    /// `[chief] runs_on`: the coding CLI the Chief in the terminal runs on, by its name; None: the Chief's own Runs on.
    pub runs_on: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            theme: ThemeSetting::Auto,
            color: None,
            mouse: true,
            bell: false,
            title: true,
            status: true,
            chief: ChiefSide::Left,
            chief_width: Width::Auto,
            start: Start::Board,
            keys: Bindings::default(),
            runs_on: None,
        }
    }
}

/// The settings read, and a line for each value that was wrong (its default used instead).
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    pub settings: Settings,
    pub problems: Vec<String>,
}

/// `config.toml`'s place: `$XDG_CONFIG_HOME/hersir/config.toml` (an absolute `XDG_CONFIG_HOME`; else
/// `~/.config/hersir/config.toml`) on Linux and macOS, `%APPDATA%\Hersir\config.toml` on Windows. None without a home.
pub fn config_path(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if cfg!(windows) {
        return env("APPDATA").filter(|v| !v.is_empty()).map(|d| PathBuf::from(d).join("Hersir").join("config.toml"));
    }
    xdg(&env, "XDG_CONFIG_HOME", ".config").map(|d| d.join("hersir").join("config.toml"))
}

/// `state.toml`'s place: `$XDG_STATE_HOME/hersir/state.toml` (else `~/.local/state/hersir/state.toml`) on Linux and
/// macOS, `%LOCALAPPDATA%\Hersir\state.toml` on Windows.
pub fn state_path(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if cfg!(windows) {
        return env("LOCALAPPDATA").filter(|v| !v.is_empty()).map(|d| PathBuf::from(d).join("Hersir").join("state.toml"));
    }
    xdg(&env, "XDG_STATE_HOME", ".local/state").map(|d| d.join("hersir").join("state.toml"))
}

/// An XDG folder: the variable when it is an absolute path (the spec ignores a relative one), else `~/<fallback>`.
fn xdg(env: &impl Fn(&str) -> Option<String>, var: &str, fallback: &str) -> Option<PathBuf> {
    if let Some(dir) = env(var).filter(|d| Path::new(d).is_absolute()) {
        return Some(PathBuf::from(dir));
    }
    env("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(fallback))
}

/// Reads `path`: missing is every default, without a word; unreadable or not TOML says why, with every default.
pub fn load(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Loaded::default(),
        Err(e) => Loaded { settings: Settings::default(), problems: vec![format!("config.toml can't be read ({e}); every setting is its default")] },
    }
}

/// The settings in a `config.toml`'s text.
pub fn parse(text: &str) -> Loaded {
    let mut out = Loaded::default();
    let table: Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            let e: toml::de::Error = e;
            let at = e.span().map(|s| format!(" on line {}", text[..s.start.min(text.len())].lines().count().max(1))).unwrap_or_default();
            let why = e.message().lines().next().unwrap_or("").trim_end_matches('.').to_string();
            out.problems.push(format!("config.toml isn't valid TOML{at} ({why}); every setting is its default"));
            return out;
        }
    };
    let s = &mut out.settings;
    let p = &mut out.problems;
    for (key, value) in &table {
        match key.as_str() {
            "theme" => {
                if let Some(t) = choice(p, "theme", value, &["auto", "dark", "light"], "auto") {
                    s.theme = match t {
                        "dark" => ThemeSetting::Fixed(Mode::Dark),
                        "light" => ThemeSetting::Fixed(Mode::Light),
                        _ => ThemeSetting::Auto,
                    };
                }
            }
            "color" => {
                // 256 may come as a number
                let v = match value {
                    Value::Integer(256) => Value::String("256".into()),
                    v => v.clone(),
                };
                if let Some(c) = choice(p, "color", &v, &["auto", "truecolor", "256", "none"], "auto") {
                    s.color = match c {
                        "truecolor" => Some(Colors::TrueColor),
                        "256" => Some(Colors::Ansi256),
                        "none" => Some(Colors::Off),
                        _ => None,
                    };
                }
            }
            "mouse" => flag(p, "mouse", value, &mut s.mouse),
            "bell" => flag(p, "bell", value, &mut s.bell),
            "title" => flag(p, "title", value, &mut s.title),
            "status" => flag(p, "status", value, &mut s.status),
            "layout" => layout(p, value, s),
            "keys" => keys(p, value, s),
            "chief" => chief(p, value, s),
            other => p.push(format!("config.toml has no setting {other}")),
        }
    }
    out
}

/// One of `options` (a string), else a line saying so and None (the default stays).
fn choice<'a>(p: &mut Vec<String>, name: &str, value: &'a Value, options: &[&str], default: &str) -> Option<&'a str> {
    let list = match options {
        [.., last] => format!("{} or {last}", options[..options.len() - 1].join(", ")),
        [] => String::new(),
    };
    match value {
        Value::String(v) if options.contains(&v.as_str()) => Some(v.as_str()),
        other => {
            p.push(format!("config.toml: {name} is {list}, not {}; {default} is used", shown(other)));
            None
        }
    }
}

fn flag(p: &mut Vec<String>, name: &str, value: &Value, into: &mut bool) {
    match value {
        Value::Boolean(b) => *into = *b,
        other => p.push(format!("config.toml: {name} is true or false, not {}; {} is used", shown(other), *into)),
    }
}

/// A value as the file writes it: `"blue"`, `3`, `[…]`.
fn shown(v: &Value) -> String {
    match v {
        Value::Table(_) => "a table".into(),
        Value::Array(_) => "a list".into(),
        v => v.to_string(),
    }
}

fn table<'a>(p: &mut Vec<String>, name: &str, value: &'a Value) -> Option<&'a Table> {
    match value {
        Value::Table(t) => Some(t),
        other => {
            p.push(format!("config.toml: {name} is a table ([{name}]), not {}", shown(other)));
            None
        }
    }
}

fn layout(p: &mut Vec<String>, value: &Value, s: &mut Settings) {
    let Some(t) = table(p, "layout", value) else { return };
    for (key, value) in t {
        match key.as_str() {
            "chief" => {
                if let Some(c) = choice(p, "layout.chief", value, &["left", "right", "off"], "left") {
                    s.chief = match c {
                        "right" => ChiefSide::Right,
                        "off" => ChiefSide::Off,
                        _ => ChiefSide::Left,
                    };
                }
            }
            "chief_width" => match width(value) {
                Some(w) => s.chief_width = w,
                None => p.push(format!(
                    "config.toml: layout.chief_width is auto, a number of columns (50) or a share (\"40%\"), not {}; auto is used",
                    shown(value)
                )),
            },
            "start" => {
                if let Some(v) = choice(p, "layout.start", value, &["board", "inbox", "chief"], "board") {
                    s.start = match v {
                        "inbox" => Start::Inbox,
                        "chief" => Start::Chief,
                        _ => Start::Board,
                    };
                }
            }
            other => p.push(format!("config.toml has no setting layout.{other}")),
        }
    }
}

/// `auto`, columns (`50`, `"50"`) or a share (`"40%"`, 10 to 90).
fn width(v: &Value) -> Option<Width> {
    match v {
        Value::Integer(n) if (1..=1000).contains(n) => Some(Width::Columns(*n as u16)),
        Value::String(s) if s == "auto" => Some(Width::Auto),
        Value::String(s) => match s.trim().strip_suffix('%') {
            Some(pct) => pct.trim().parse::<u16>().ok().filter(|p| (10..=90).contains(p)).map(Width::Percent),
            None => s.trim().parse::<u16>().ok().filter(|n| (1..=1000).contains(n)).map(Width::Columns),
        },
        _ => None,
    }
}

fn keys(p: &mut Vec<String>, value: &Value, s: &mut Settings) {
    let Some(t) = table(p, "keys", value) else { return };
    let mut pairs = Vec::new();
    for (key, value) in t {
        match value {
            Value::String(to) => pairs.push((key.as_str(), to.as_str())),
            other => p.push(format!("config.toml: [keys] {key} takes a key in quotes, not {}; {key} stays", shown(other))),
        }
    }
    let (bindings, problems) = Bindings::from_pairs(pairs);
    s.keys = bindings;
    p.extend(problems.into_iter().map(|line| format!("config.toml: {line}")));
}

fn chief(p: &mut Vec<String>, value: &Value, s: &mut Settings) {
    let Some(t) = table(p, "chief", value) else { return };
    for (key, value) in t {
        match (key.as_str(), value) {
            ("runs_on", Value::String(name)) => s.runs_on = Some(name.trim().to_string()).filter(|n| !n.is_empty()),
            ("runs_on", other) => p.push(format!(
                "config.toml: chief.runs_on is a coding CLI's name in quotes (\"Codex\"), not {}; the Chief's own Runs on is used",
                shown(other)
            )),
            (other, _) => p.push(format!("config.toml has no setting chief.{other}")),
        }
    }
}

/// `--print-config`: every setting with its default and a line on what it does, as a `config.toml` to start from.
pub fn print() -> String {
    "# hersir-tui's settings. On Linux and macOS: $XDG_CONFIG_HOME/hersir/config.toml (by default
# ~/.config/hersir/config.toml); on Windows: %APPDATA%\\Hersir\\config.toml. hersir-tui --config <path> reads another
# file. Each setting below has its default; keep only the ones you change. hersir-tui never writes this file. A wrong
# value is named in the status bar, and its default is used.

# The colours: auto (light or dark from the terminal's background, and drawn on it), dark or light (on Hersir's own
# background). --theme overrides it.
theme = \"auto\"
# How many colours: auto (from COLORTERM and TERM), truecolor, 256 or none. NO_COLOR=1 always means none.
color = \"auto\"
# Clicks and the wheel. Off: the terminal selects text without Shift.
mouse = true
# The terminal's bell, once, when something new needs you while the terminal isn't focused.
bell = false
# The terminal's title: Hersir, with what needs you (\"Hersir · 2 need you\"); the terminal's own again at the end.
title = true
# Hersir's state for the terminal around it (Herdr, Zellij 0.46 or later, Rex) as OSC 7501: needs you, working or idle.
status = true

[layout]
# The Chief's pane, from 120 columns: left, right or off (hidden until >chief).
chief = \"left\"
# Its width: auto (a third, at least 40 columns), a number of columns (50) or a share (\"40%\").
chief_width = \"auto\"
# The view hersir-tui opens on: board, inbox or chief.
start = \"board\"

[keys]
# A key from the key list (?) moved to another: \"key\" = \"new key\". The new key does what the key did, and the key
# does nothing. For example the command key, also in the Chief's pane:
# \">\" = \"\\\\\"

[chief]
# The coding CLI the Chief in the terminal runs on, by its name in Settings → Coding CLIs (\"Codex\"); empty: the
# Chief's own Runs on in Hersir.
runs_on = \"\"
"
    .to_string()
}

/// hersir-tui's own state, kept between runs in `state.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    /// The sidebar was shown at the last close.
    pub sidebar: bool,
}

impl State {
    /// The state in `path`: missing, unreadable or broken is the default (the sidebar hidden).
    pub fn read(path: &Path) -> State {
        let Ok(text) = std::fs::read_to_string(path) else { return State::default() };
        let Ok(table) = text.parse::<Table>() else { return State::default() };
        State { sidebar: matches!(table.get("sidebar"), Some(Value::Boolean(true))) }
    }

    /// Writes it to `path` (its folder made when missing), whole or not at all.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = format!(
            "# hersir-tui's own state, written by hersir-tui: not a setting (those are in config.toml).\n\
             # Whether the sidebar was shown when hersir-tui closed.\nsidebar = {}\n",
            self.sidebar
        );
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }
}
