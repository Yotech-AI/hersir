//! The daily check of app.hersir.dev (GA-401; docs/research/hersir-cloud-personal.md 3.13, "The PWA's code"). A web
//! app's code comes from its server every time, so whoever controls app.hersir.dev could serve code that uses the phones'
//! keys. While *Use from other devices* is on, this computer checks once a day that app.hersir.dev serves exactly the
//! files of a signed release (`gizai_agents::web_check`: the list it serves, every file it names, and the list against
//! the release's signature, with the release keys built into Hersir).
//! - When a check finds a difference, Settings → Hersir Cloud shows `web_mismatch`, word for word: "app.hersir.dev serves
//!   files that aren't in Hersir X.Y.Z's signed release. Remove your phones until this is explained." (`mismatch_text`),
//!   where X.Y.Z is the release app.hersir.dev says it serves (or, when it serves no list Hersir can read, the latest
//!   release this computer knows of). It stays until a check finds the signed files again, also after a restart, and
//!   shows only while the switch is on.
//! - Being unable to reach it (or GitHub) isn't a mismatch: such a check changes nothing, and the next one comes an hour
//!   later. So does the next check after a mismatch; after a check that passes, the next comes a day later.
//! - When: 2 minutes after Hersir starts, then every 10 minutes Hersir looks whether a check is due, by the wall clock,
//!   so the hours the computer slept count too (`tick`, from `crate::start`). Headless test runs don't check, unless
//!   HERSIR_WEB_URL points the check at a local server; a test can also point it anywhere with
//!   `Remote::set_web_places` and run it with `check`.
use std::time::Duration;

use gizai_agents::web_check::{self, Outcome, Places};
use gizai_core::{ids, settings};
use serde::{Deserialize, Serialize};

use super::{Problem, is_on, lock};
use crate::AppState;

/// The first look whether a check is due waits this long after Hersir starts, so starting stays quick…
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(2 * 60);
/// …then Hersir looks this often.
pub const TICK: Duration = Duration::from_secs(10 * 60);
/// A check that passed is done again after a day…
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// …and one that couldn't reach app.hersir.dev, or found a mismatch, after an hour.
pub const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

/// This computer's setting with the last check (`WebCheck`).
pub const LAST_KEY: &str = "remote_web_check";

/// The problem's kind on Settings → Hersir Cloud.
pub const KIND: &str = "web_mismatch";

/// What Settings → Hersir Cloud says, word for word, when app.hersir.dev serves files that aren't in release `version`'s
/// signed PWA.
pub fn mismatch_text(version: &str) -> String {
    format!("app.hersir.dev serves files that aren't in Hersir {version}'s signed release. Remove your phones until this is explained.")
}

/// The last check, as this computer keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebCheck {
    /// When it ran (ms).
    pub at: i64,
    /// "matches", "mismatch" or "unreachable".
    pub result: String,
    /// The release app.hersir.dev said it serves, when it said one Hersir could read.
    pub version: Option<String>,
    /// Why it didn't pass, in a few words.
    pub why: Option<String>,
    /// While a mismatch stands: the release the warning names. A check that can't reach app.hersir.dev keeps it; only a
    /// check that passes ends it.
    pub mismatch: Option<String>,
}

/// The last check. None: none yet.
pub fn last(st: &AppState) -> Option<WebCheck> {
    settings::get(&st.db, LAST_KEY).ok().flatten()
}

/// `web_mismatch` with its sentence, while a mismatch stands and *Use from other devices* is on.
pub fn problem(st: &AppState) -> Option<Problem> {
    if !is_on(st) {
        return None;
    }
    let version = last(st)?.mismatch?;
    Some(Problem { kind: KIND.into(), message: mismatch_text(&version) })
}

/// Whether a check is due at `now` (ms): *Use from other devices* is on, and the last check is a day old (an hour, when
/// it didn't pass), or there is none, or the clock went back.
pub fn due(st: &AppState, now: i64) -> bool {
    is_on(st) && last(st).is_none_or(|l| {
        let wait = if l.result == "matches" { CHECK_EVERY } else { RETRY_AFTER };
        l.at > now || now - l.at >= wait.as_millis() as i64
    })
}

/// The automatic check (`crate::start`, every `TICK`): checks when one is due. Returns whether it checked.
pub fn tick(st: &AppState, now: i64) -> bool {
    if !due(st, now) {
        return false;
    }
    check(st);
    true
}

/// Where the check reads: what a test set (`Remote::set_web_places`), else app.hersir.dev, GitHub and the built-in keys
/// (or HERSIR_WEB_URL, HERSIR_BUILDS_URL and HERSIR_RELEASE_SIGNERS).
pub fn places(st: &AppState) -> Places {
    lock(&st.remote.web_places).clone().unwrap_or_else(Places::from_env)
}

/// Checks app.hersir.dev now, whether or not the switch is on or a check is due, keeps what it found and tells the window
/// when the warning comes or goes. One check at a time: a second waits for the first. Takes up to a few minutes on a
/// slow connection (each request may take 30 seconds), so never on the main thread.
pub fn check(st: &AppState) -> WebCheck {
    let _one = lock(&st.remote.web_checking);
    let outcome = web_check::check(&places(st));
    let before = last(st);
    let at = ids::now_ms();
    let found = match outcome {
        Outcome::Matches { version } => WebCheck { at, result: "matches".into(), version: Some(version), why: None, mismatch: None },
        Outcome::Mismatch { version, why } => {
            let named = version.clone().unwrap_or_else(|| known_version(st));
            eprintln!("hersir: app.hersir.dev serves files that aren't in Hersir {named}'s signed release: {why}");
            WebCheck { at, result: "mismatch".into(), version, why: Some(why), mismatch: Some(named) }
        }
        Outcome::Unreachable(why) => {
            let mismatch = before.as_ref().and_then(|b| b.mismatch.clone());
            WebCheck { at, result: "unreachable".into(), version: None, why: Some(why), mismatch }
        }
    };
    if let Err(e) = settings::set(&st.db, LAST_KEY, &found) {
        eprintln!("hersir: keeping the check of app.hersir.dev failed: {e}");
    }
    if before.and_then(|b| b.mismatch) != found.mismatch {
        super::changed(st);
    }
    found
}

/// The release the warning names when app.hersir.dev serves no list Hersir can read: the latest one the release check
/// found, else this Hersir's own version.
fn known_version(st: &AppState) -> String {
    crate::update::last_check(st).and_then(|l| l.latest).map(|r| r.version).unwrap_or_else(|| super::this_version(st))
}
