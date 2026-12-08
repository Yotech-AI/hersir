//! Pictures in the terminal: whether this terminal draws images, and a screenshot ready to draw.
//!
//! ratatui-image asks the terminal (`Picker::from_query_stdio`) which of kitty's graphics protocol, iTerm2's inline images
//! and sixel it speaks, and the size of its character cells; kitty, Ghostty, WezTerm (through iTerm2's protocol), iTerm2
//! and foot answer. That takes the terminal's input for a moment, so the program asks once, when a view first wants
//! pictures (`App::wants_images`), with its own reading of keys paused. A terminal that answers none of the three gets
//! no pictures: the screenshots open in the system viewer instead (ratatui-image's half blocks show no text).
//!
//! **Inside tmux** pictures go through tmux's passthrough, and only when it is on already (`allow-passthrough` `on` or
//! `all`): hersir-tui never turns it on for you. Off (tmux's default), or a tmux too old to have it, means the system
//! viewer.
use image::DynamicImage;
use ratatui_image::picker::{Picker, ProtocolType};
use std::path::Path;
use std::process::{Command, Stdio};

/// What this terminal can do with pictures.
#[derive(Debug, Clone, Default)]
pub enum Images {
    /// Not asked yet: the program asks when a view wants pictures.
    #[default]
    Unknown,
    /// It draws none (or tmux doesn't pass them through): the system viewer shows them.
    No,
    /// It draws them, so.
    Draw(Picker),
}

impl Images {
    pub fn picker(&self) -> Option<&Picker> {
        match self {
            Images::Draw(p) => Some(p),
            _ => None,
        }
    }
}

/// Asks the terminal what it draws. Takes the terminal's input meanwhile: the caller has paused its own reading.
pub fn detect(env: impl Fn(&str) -> Option<String>) -> Images {
    if in_tmux(&env) && !tmux_passthrough(&env) {
        return Images::No;
    }
    match Picker::from_query_stdio() {
        Ok(picker) if picker.protocol_type() != ProtocolType::Halfblocks => Images::Draw(picker),
        _ => Images::No,
    }
}

/// Inside tmux: its TMUX variable, or a TERM it set.
pub fn in_tmux(env: &impl Fn(&str) -> Option<String>) -> bool {
    env("TMUX").is_some_and(|v| !v.is_empty()) || env("TERM").is_some_and(|t| t.starts_with("tmux")) || env("TERM_PROGRAM").as_deref() == Some("tmux")
}

/// Whether tmux passes pictures through to the terminal it runs in, for this pane: `allow-passthrough` is `on` or `all`.
fn tmux_passthrough(env: &impl Fn(&str) -> Option<String>) -> bool {
    let mut cmd = Command::new("tmux");
    cmd.args(["display-message", "-p"]);
    if let Some(pane) = env("TMUX_PANE").filter(|p| !p.is_empty()) {
        cmd.args(["-t", &pane]);
    }
    cmd.arg("#{allow-passthrough}").stdin(Stdio::null()).stderr(Stdio::null());
    match cmd.output() {
        Ok(out) if out.status.success() => passthrough_on(&String::from_utf8_lossy(&out.stdout)),
        _ => false,
    }
}

/// tmux's answer for `allow-passthrough`: `on` and `all` pass pictures through.
pub fn passthrough_on(value: &str) -> bool {
    matches!(value.trim(), "on" | "all")
}

/// A screenshot from its file, ready for a picker; why not as a sentence.
pub fn load(path: &Path) -> Result<DynamicImage, String> {
    image::ImageReader::open(path)
        .map_err(|e| format!("hersir-tui can't read the screenshot: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("hersir-tui can't read the screenshot: {e}"))?
        .decode()
        .map_err(|e| format!("hersir-tui can't show this screenshot: {e}"))
}
