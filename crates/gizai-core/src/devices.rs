//! This computer's name (GA-386): the `name` of its `devices` row (`is_self = 1`), which Hersir Cloud, Remote's other
//! computers and the backups show.
//!
//! - **A new install** names it after the computer (`real_name`): on macOS its Computer Name (`scutil --get
//!   ComputerName`, else its host name without `.local`), on Linux its host name (`gethostname`, else `/etc/hostname`), on
//!   Windows `COMPUTERNAME`. Only when none gives a name is it "Hersir on Linux" (`fallback_name`), as Hersir Cloud's
//!   computer list says. Before GA-386 it took `$HOSTNAME`, which an app started from the desktop doesn't get, so many
//!   computers are called "this machine" (`OLD_NAME`): that name, or none, becomes the computer's own at the next start
//!   (`Db::open`, `needs_name`). A name the person set stays.
//! - **Renaming** (`rename`, Settings → Hersir Cloud): the name is trimmed, then 1 to 60 characters (`NAME_MAX`) without
//!   line breaks, tabs or other control characters. Anything else is refused with its sentence, and nothing changes.
use std::sync::OnceLock;

use rusqlite::OptionalExtension;

use crate::db::Db;
use crate::{Error, Result};

/// The most characters a computer's name has.
pub const NAME_MAX: usize = 60;
/// The name Hersir gave a computer before GA-386 when `$HOSTNAME` wasn't set.
pub const OLD_NAME: &str = "this machine";

/// The refusals, word for word: an empty name…
pub const NAME_EMPTY: &str = "Type a name for this computer.";
/// …one over 60 characters…
pub const NAME_TOO_LONG: &str = "A computer's name can be at most 60 characters.";
/// …and one with a line break, a tab or another control character.
pub const NAME_CONTROL: &str = "A computer's name can't have line breaks or tabs.";

/// The system as people read it: "Linux", "macOS", "Windows".
pub fn system_name() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        other => other,
    }
}

/// The name when the computer gives none: "Hersir on Linux".
pub fn fallback_name() -> String {
    format!("Hersir on {}", system_name())
}

/// The name a new install gives this computer: its own (`real_name`), else "Hersir on Linux".
pub fn new_name() -> String {
    real_name().unwrap_or_else(fallback_name)
}

/// Whether this computer's name is one Hersir gave it without knowing better (`OLD_NAME`, or none), so the next start
/// gives it its real one. Any other name stays, whoever set it.
pub fn needs_name(name: &str) -> bool {
    let name = name.trim();
    name.is_empty() || name == OLD_NAME
}

/// The computer's own name, as its system knows it (see the module); None when the system gives none Hersir can use.
/// Asked once per start: the name doesn't change while Hersir runs.
pub fn real_name() -> Option<String> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(ask_system).clone()
}

/// A name from the system as Hersir keeps it: trimmed, without control characters, cut to 60 characters. None for no
/// name, and for the names a computer has before anyone named it: "localhost", "localhost.localdomain" and Linux's
/// "(none)".
pub fn usable(raw: &str) -> Option<String> {
    let name: String = raw.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(NAME_MAX).collect();
    let name = name.trim_end().to_string();
    let unnamed = ["localhost", "localhost.localdomain", "(none)"].iter().any(|n| name.eq_ignore_ascii_case(n));
    (!name.is_empty() && !unnamed).then_some(name)
}

/// The host name in `/etc/hostname`'s text: its first line that isn't empty or a comment.
pub fn from_hostname_file(text: &str) -> Option<String> {
    text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).and_then(usable)
}

#[cfg(target_os = "macos")]
fn ask_system() -> Option<String> {
    // the Computer Name (System Settings → General → Sharing), as people named their Mac; `scutil` is in every macOS.
    // std's Command, not gizai_agents::os::command: core doesn't start programs through it, and macOS needs none of its
    // Windows care.
    let named = std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| usable(&String::from_utf8_lossy(&o.stdout)));
    named.or_else(|| host_name().and_then(|h| usable(h.strip_suffix(".local").unwrap_or(&h))))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn ask_system() -> Option<String> {
    host_name().and_then(|h| usable(&h)).or_else(|| std::fs::read_to_string("/etc/hostname").ok().and_then(|t| from_hostname_file(&t)))
}

#[cfg(windows)]
fn ask_system() -> Option<String> {
    std::env::var("COMPUTERNAME").ok().and_then(|n| usable(&n))
}

#[cfg(not(any(unix, windows)))]
fn ask_system() -> Option<String> {
    None
}

/// `gethostname`: the computer's host name, as the kernel has it.
#[cfg(unix)]
fn host_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: gethostname writes at most buf.len() bytes into buf, which is ours.
    let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if r != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}

/// A name typed for this computer, as it is kept: trimmed, 1 to 60 characters, no control characters. Else the
/// refusal's sentence.
pub fn checked(name: &str) -> std::result::Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NAME_EMPTY);
    }
    if name.chars().any(char::is_control) {
        return Err(NAME_CONTROL);
    }
    if name.chars().count() > NAME_MAX {
        return Err(NAME_TOO_LONG);
    }
    Ok(name.to_string())
}

/// This computer's name as its `devices` row has it (None: the row has none, which `Db::open` never leaves).
pub fn this_name(db: &Db) -> Option<String> {
    let id = db.device_id().to_string();
    db.read(|c| Ok(c.query_row("SELECT name FROM devices WHERE id = ?1", [&id], |r| r.get::<_, String>(0)).optional()?))
        .ok()
        .flatten()
}

/// Renames this computer (Settings → Hersir Cloud): `name` as `checked` keeps it goes into its `devices` row. The name
/// now, and whether it changed. A refused name changes nothing (`Error::Invalid` with the sentence).
pub fn rename(db: &Db, name: &str) -> Result<(String, bool)> {
    let name = checked(name).map_err(|m| Error::Invalid(m.into()))?;
    let id = db.device_id().to_string();
    let changed = db.write(None, |w| {
        let n = w.conn().execute("UPDATE devices SET name = ?2 WHERE id = ?1 AND name IS NOT ?2", rusqlite::params![id, name])?;
        Ok(n > 0)
    })?;
    Ok((name, changed))
}
