//! What hersir-tui tells the terminal around it, without a plugin: Herdr, Zellij (0.46 and later) and Rex show it beside
//! their own panes, and any terminal shows the title and rings the bell. Each is a setting in `config.toml`.
//!
//! - **The status** (`status`, on by default): the Program Status Protocol, OSC 7501
//!   (`ESC ] 7501 ; state=…:kind=…:app=hersir:msg=<base64> ESC \`), written when it changes. `blocked` (needs you, with
//!   `kind=question`, or the Chief's own kind) while the Inbox has something or the Chief's CLI says it waits for you
//!   (its own OSC 7501 in the pane, `Reported`); `working` while the Chief's CLI or an agent works; `idle` otherwise.
//!   `state=clear` at the exit. Inside tmux it goes through tmux's passthrough (`ESC P tmux; … ESC \`), which reaches the
//!   terminal around tmux when tmux allows it (`set -g allow-passthrough on`) and is dropped otherwise.
//! - **The title** (`title`, on by default): "Hersir", with what needs you ("Hersir · 2 need you"), written when it
//!   changes. The terminal's own title is pushed on its title stack first (`CSI 22 t`) and popped at the exit (`CSI 23
//!   t`); a terminal without the stack gets an empty title at the exit, which it shows as its own default.
//! - **The bell** (`bell`, off by default): BEL once when something new needs you (a card, a chat, the Chief's CLI
//!   waiting) while the terminal isn't focused; hersir-tui asks for focus events then (`term::configure`), and a
//!   terminal that never reports them counts as not focused.
use crate::app::App;
use crate::config::Settings;
use base64::Engine;
use std::collections::BTreeSet;

/// What the Chief's CLI said about itself in its pane (its own OSC 7501), the part hersir-tui uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reported {
    /// idle, done or error: it waits for nothing and does nothing.
    Idle,
    Working,
    /// It can't go on until you act: `kind` permission, question or auth.
    Blocked { kind: Option<String> },
}

/// One OSC 7501 report's payload (what follows `7501;`): its record's id (empty: the root), and its state (None: `clear`).
/// None for a report the protocol says to ignore (no state, or one it doesn't know).
pub fn parse_report(payload: &[u8]) -> Option<(String, Option<Reported>)> {
    let text = std::str::from_utf8(payload).ok()?;
    let mut state = None;
    let mut kind = None;
    let mut id = String::new();
    for pair in text.split(':') {
        let Some((k, v)) = pair.split_once('=') else { continue };
        match k.trim() {
            "state" => state = Some(v.trim().to_string()),
            "kind" => kind = Some(v.trim().to_string()).filter(|k| ["permission", "question", "auth"].contains(&k.as_str())),
            "id" => id = v.trim().to_string(),
            _ => {}
        }
    }
    let reported = match state?.as_str() {
        "idle" | "done" | "error" => Some(Reported::Idle),
        "working" => Some(Reported::Working),
        "blocked" => Some(Reported::Blocked { kind }),
        "clear" => None,
        _ => return None,
    };
    Some((id, reported))
}

/// The reports a program made, by record: what all of them say together (blocked before working before idle).
pub fn together<'a>(reports: impl IntoIterator<Item = &'a Reported>) -> Option<Reported> {
    let mut out: Option<Reported> = None;
    for r in reports {
        let rank = |r: &Reported| match r {
            Reported::Idle => 0,
            Reported::Working => 1,
            Reported::Blocked { .. } => 2,
        };
        if out.as_ref().is_none_or(|o| rank(r) > rank(o)) {
            out = Some(r.clone());
        }
    }
    out
}

/// Hersir's state, as the terminal around it is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// `idle`, `working` or `blocked`.
    pub state: &'static str,
    /// With `blocked`: what kind of answer it waits for.
    pub kind: Option<String>,
    /// One line on it: "2 need you", "3 at work", "The Chief works".
    pub msg: Option<String>,
}

/// How many need you: what the Inbox counts, and the Chief's CLI when it waits for you.
pub fn needs(app: &App) -> usize {
    app.data.needs_count() + usize::from(matches!(app.chief_reported(), Some(Reported::Blocked { .. })))
}

/// "1 needs you", "2 need you".
fn need_you(n: usize) -> String {
    if n == 1 { "1 needs you".into() } else { format!("{n} need you") }
}

/// Hersir's state now: needs you while the Inbox has something or the Chief waits for you; working while the Chief or an
/// agent works; idle otherwise.
pub fn status(app: &App) -> Status {
    let chief = app.chief_reported();
    let n = needs(app);
    if n > 0 {
        let kind = match chief {
            Some(Reported::Blocked { kind: Some(k) }) if app.data.needs_count() == 0 => k,
            _ => "question".into(),
        };
        let msg = if app.data.needs_count() == 0 { "The Chief waits for you".to_string() } else { need_you(n) };
        return Status { state: "blocked", kind: Some(kind), msg: Some(msg) };
    }
    let agents = app.data.at_work();
    if agents > 0 || chief == Some(Reported::Working) {
        let msg = if agents > 0 { format!("{agents} at work") } else { "The Chief works".into() };
        return Status { state: "working", kind: None, msg: Some(msg) };
    }
    Status { state: "idle", kind: None, msg: None }
}

/// The title: "Hersir", with what needs you.
pub fn title(app: &App) -> String {
    match needs(app) {
        0 => "Hersir".into(),
        n => format!("Hersir · {}", need_you(n)),
    }
}

/// What needs you now, each by a key of its own (a card's id, a chat's, the Chief's CLI): the bell rings for a new one.
fn needing(app: &App) -> BTreeSet<String> {
    let d = &app.data;
    let mut out: BTreeSet<String> = d.tasks.iter().filter(|t| t.archived_at.is_none() && d.needs_you(t)).map(|t| format!("card:{}", t.id)).collect();
    out.extend(crate::inbox::waiting_chats(&d.chats).iter().map(|c| format!("chat:{}", c.id)));
    if matches!(app.chief_reported(), Some(Reported::Blocked { .. })) {
        out.insert("chief".into());
    }
    out
}

/// The OSC 7501 sequence for a status (`clear` without one), wrapped for tmux's passthrough inside tmux.
pub fn status_bytes(status: Option<&Status>, tmux: bool) -> Vec<u8> {
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
    let mut seq = String::from("\x1b]7501;");
    match status {
        None => seq.push_str("state=clear"),
        Some(s) => {
            seq.push_str("state=");
            seq.push_str(s.state);
            if let Some(k) = &s.kind {
                seq.push_str(":kind=");
                seq.push_str(k);
            }
            seq.push_str(":app=hersir");
            if let Some(m) = &s.msg {
                seq.push_str(":msg=");
                seq.push_str(&b64(m));
            }
        }
    }
    seq.push_str("\x1b\\");
    if tmux { passthrough(seq.as_bytes()) } else { seq.into_bytes() }
}

/// tmux's passthrough: `ESC P tmux;`, the sequence with each ESC doubled, `ESC \`.
pub fn passthrough(seq: &[u8]) -> Vec<u8> {
    let mut out = b"\x1bPtmux;".to_vec();
    for &b in seq {
        if b == 0x1b {
            out.push(0x1b);
        }
        out.push(b);
    }
    out.extend_from_slice(b"\x1b\\");
    out
}

/// OSC 2: the title, ended by BEL (which every terminal takes there; it rings nothing). Control characters are left out.
pub fn title_bytes(title: &str) -> Vec<u8> {
    let clean: String = title.chars().filter(|c| !c.is_control()).collect();
    format!("\x1b]2;{clean}\x07").into_bytes()
}

/// Pushes the terminal's own title on its stack, to pop at the exit.
pub const PUSH_TITLE: &[u8] = b"\x1b[22;0t";
pub const POP_TITLE: &[u8] = b"\x1b[23;0t";
pub const BELL: &[u8] = b"\x07";

/// What was told the terminal, so only a change is told again.
#[derive(Debug, Clone, Default)]
pub struct Outside {
    status: bool,
    title: bool,
    bell: bool,
    /// Inside tmux (`TMUX`): the status goes through its passthrough.
    tmux: bool,
    sent_status: Option<Status>,
    sent_title: Option<String>,
    /// What needed you at the last look; None before the first (which rings nothing).
    needed: Option<BTreeSet<String>>,
}

impl Outside {
    pub fn new(settings: &Settings, env: impl Fn(&str) -> Option<String>) -> Outside {
        Outside {
            status: settings.status,
            title: settings.title,
            bell: settings.bell,
            tmux: env("TMUX").is_some_and(|v| !v.is_empty()),
            ..Outside::default()
        }
    }

    /// The bytes to write for the app as it is now: the status and the title when they changed, the bell for something
    /// new that needs you while the terminal isn't focused (`App::terminal_focus`). Empty when nothing changed.
    pub fn update(&mut self, app: &App) -> Vec<u8> {
        let mut out = Vec::new();
        if self.status {
            let now = status(app);
            if self.sent_status.as_ref() != Some(&now) {
                out.extend(status_bytes(Some(&now), self.tmux));
                self.sent_status = Some(now);
            }
        }
        if self.title {
            let now = title(app);
            if self.sent_title.as_deref() != Some(now.as_str()) {
                if self.sent_title.is_none() {
                    out.extend_from_slice(PUSH_TITLE);
                }
                out.extend(title_bytes(&now));
                self.sent_title = Some(now);
            }
        }
        if self.bell {
            let now = needing(app);
            let new = self.needed.as_ref().is_some_and(|before| now.iter().any(|k| !before.contains(k)));
            if new && app.terminal_focus != Some(true) {
                out.extend_from_slice(BELL);
            }
            self.needed = Some(now);
        }
        out
    }

    /// What undoes it at the exit: the status cleared, the terminal's own title back.
    pub fn exit(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.sent_status.is_some() {
            out.extend(status_bytes(None, self.tmux));
        }
        if self.sent_title.is_some() {
            out.extend(title_bytes(""));
            out.extend_from_slice(POP_TITLE);
        }
        out
    }
}
