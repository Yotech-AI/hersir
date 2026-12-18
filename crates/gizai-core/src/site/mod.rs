//! HT-155: a project's website. Its address (`projects.website_url`) is checked when it is saved (`check_url`): http://
//! or https:// with a host. What its page's `<head>` says (`ProjectSite`, kept as JSON in `projects.site_json`) and its
//! icon (`projects.site_icon`, a 64 × 64 PNG as a data URL) are read here, in Rust, never in the webview: in the
//! background after a save that changes the address, and again on Refresh (`read`, then `store`).
//!
//! The read is safe against SSRF (`net`): only http(s); each host is resolved once and every address it resolves to is
//! checked (`Guard`), then ureq connects only to those checked addresses; each redirect (at most 3) and each icon is
//! checked the same way. It stops after 8 seconds in all, reads at most 512 KB of the page and stops at `</head>`, and at
//! most 256 KB of each icon. The icon is decoded and drawn again as a 64 × 64 PNG (`icon`), so only pixels are kept; an
//! SVG is drawn by resvg, without scripts, text, images or anything outside the file. `imageUrl` (og:image) is kept as
//! text and never fetched.
//!
//! Tests read from a local test server, on this computer: `Guard::loopback_for_tests` lets them, in a debug build only.

mod head;
mod icon;
mod net;

use crate::db::Db;
use crate::{Error, Result, ids};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// A website address that isn't http(s) with a host, word for word (the project form and Hersir's tools show it).
pub const NOT_HTTP: &str = "Use a website address that starts with http:// or https://.";
/// `ProjectSite::error`, one line each, word for word: the site didn't answer (no connection, a time-out, an error status,
/// more than 3 redirects).
pub const DIDNT_ANSWER: &str = "The site didn't answer.";
/// Its answer isn't HTML (Content-Type).
pub const NO_PAGE: &str = "The site sent no web page.";
/// None of its icons could be read.
pub const NO_ICON: &str = "The site has no icon.";
/// 512 KB of its page read without the end of `<head>`.
pub const TOO_BIG: &str = "The page is too big to read.";
/// The address, a redirect or an icon is on this computer or a local network (`Guard`).
pub const NOT_ALLOWED: &str = "That address isn't allowed.";

/// The whole read stops after this long: the page, its redirects and its icons.
pub const TOTAL: Duration = Duration::from_secs(8);
/// At most this many redirects are followed, for the page and for each icon.
pub const MAX_REDIRECTS: usize = 3;
/// At most this much of the page is read (it stops at `</head>` before).
pub const PAGE_LIMIT: usize = 512 * 1024;
/// At most this much of each icon is read; a bigger one is skipped.
pub const ICON_LIMIT: usize = 256 * 1024;
/// The icon kept: a PNG of `ICON_SIZE` × `ICON_SIZE` pixels, of at most `ICON_BYTES` bytes.
pub const ICON_SIZE: u32 = 64;
pub const ICON_BYTES: usize = 16 * 1024;
/// Each text read from the page is cut at this many characters.
pub const TEXT_CHARS: usize = 300;
/// The user agent of every request.
pub const USER_AGENT: &str = "Hersir (+https://hersir.dev)";
/// The longest website address kept.
const URL_CHARS: usize = 2048;

/// What the project's website said when it was last read (`Project::site`; None: never read).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSite {
    /// og:title, else `<title>`.
    pub title: Option<String>,
    /// og:description, else `<meta name=description>`.
    pub description: Option<String>,
    /// og:site_name.
    pub site_name: Option<String>,
    /// og:image as an absolute http(s) address: kept as text, never fetched.
    pub image_url: Option<String>,
    /// When it was read (ms).
    pub fetched_at: i64,
    /// One short line for the project page (the constants above), or None.
    pub error: Option<String>,
}

/// What one read of a website gave: what its page said, and its icon as a data URL (None: none could be read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteRead {
    pub site: ProjectSite,
    pub icon: Option<String>,
}

/// Which addresses a read may connect to. `strict` refuses this computer and local networks: loopback, private
/// (10/8, 172.16/12, 192.168/16), link-local (169.254/16, fe80::/10), unique local (fc00::/7), CGNAT (100.64/10),
/// multicast, unspecified and reserved addresses, and the name `localhost`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Guard {
    loopback: bool,
}

/// The variable a debug build of Hersir reads for `Guard::from_env` (headless UI tests and QA runs against a local server).
pub const LOOPBACK_VAR: &str = "HERSIR_SITE_LOOPBACK";

impl Guard {
    /// The app's: only addresses on the internet.
    pub const fn strict() -> Guard {
        Guard { loopback: false }
    }

    /// Tests only: addresses on this computer too (127.0.0.0/8, ::1, `localhost`), for a local test server; every other
    /// rule stays. A debug build only: in a release build it is `strict`, so a release build never reads from this
    /// computer.
    pub fn loopback_for_tests() -> Guard {
        #[cfg(debug_assertions)]
        {
            Guard { loopback: true }
        }
        #[cfg(not(debug_assertions))]
        {
            Guard::strict()
        }
    }

    /// `strict`, unless a debug build runs with HERSIR_SITE_LOOPBACK=1 (`loopback_for_tests`). A release build never reads
    /// the variable.
    pub fn from_env() -> Guard {
        #[cfg(debug_assertions)]
        {
            if std::env::var_os(LOOPBACK_VAR).is_some_and(|v| v == "1") {
                return Guard::loopback_for_tests();
            }
        }
        Guard::strict()
    }

    /// Whether this guard lets a read connect to `ip`.
    pub fn allows(&self, ip: IpAddr) -> bool {
        net::allowed(ip, self.loopback)
    }

    /// Whether this guard lets a read look up the name `host` (`localhost` and names under it are this computer's).
    pub fn allows_name(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.loopback || !(host == "localhost" || host.ends_with(".localhost"))
    }
}

/// A website address as typed, checked: trimmed; "" is None (no website); otherwise it starts with http:// or https://
/// and has a host, else `NOT_HTTP` and nothing is saved.
pub fn check_url(raw: &str) -> Result<Option<String>> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let lower = s.get(..8).unwrap_or(s).to_ascii_lowercase();
    let ok = (lower.starts_with("http://") || lower.starts_with("https://"))
        && s.chars().count() <= URL_CHARS
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
        && url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty()));
    if ok { Ok(Some(s.to_string())) } else { Err(Error::Invalid(NOT_HTTP.into())) }
}

impl ProjectSite {
    fn failed(error: &str) -> ProjectSite {
        ProjectSite { title: None, description: None, site_name: None, image_url: None, fetched_at: ids::now_ms(), error: Some(error.into()) }
    }
}

/// Reads the website at `url` (checked by `check_url`) through `guard`: its page's `<head>`, then its icon. Never fails:
/// what went wrong is `site.error`. A page that can't be read has no icon looked for. Takes at most `TOTAL`.
pub fn read(url: &str, guard: Guard) -> SiteRead {
    let deadline = Instant::now() + TOTAL;
    let Ok(start) = url::Url::parse(url) else {
        return SiteRead { site: ProjectSite::failed(NOT_ALLOWED), icon: None };
    };
    let page = match net::page(&start, guard, deadline) {
        Ok(p) => p,
        Err(e) => return SiteRead { site: ProjectSite::failed(e.line()), icon: None },
    };
    let head = head::parse(&page.html, &page.url);
    let icon = icon::first(&head.icons, guard, deadline);
    let site = ProjectSite {
        title: head.title,
        description: head.description,
        site_name: head.site_name,
        image_url: head.image_url,
        fetched_at: ids::now_ms(),
        error: icon.is_none().then(|| NO_ICON.to_string()),
    };
    SiteRead { site, icon }
}

/// Keeps what `read` gave for project `id` when its address is still `url`: a save that changed it meanwhile has cleared
/// what was read and starts a read of its own, so this one is dropped. True when kept. The project's `updated_at` and
/// `version` stay: nothing a person or a workspace shares changed.
pub fn store(db: &Db, id: &str, url: &str, read: &SiteRead) -> Result<bool> {
    let json = serde_json::to_string(&read.site)?;
    db.write(None, |w| {
        let n = w.conn().execute(
            "UPDATE projects SET site_json=?3, site_icon=?4 WHERE id=?1 AND website_url=?2 AND deleted_at IS NULL",
            rusqlite::params![id, url, json, read.icon],
        )?;
        if n == 0 {
            return Ok(false);
        }
        // What was read, without the icon's data
        w.update("projects", id, serde_json::json!({
            "site": {"title": read.site.title, "error": read.site.error}, "siteIcon": read.icon.is_some(),
        }))?;
        Ok(true)
    })
}

/// The project's website as saved, and whether it was read since (None: no website).
pub fn pending(db: &Db, id: &str) -> Result<Option<(String, bool)>> {
    use rusqlite::OptionalExtension;
    db.read(|c| {
        let row: Option<(Option<String>, bool)> = c
            .query_row("SELECT website_url, site_json IS NOT NULL FROM projects WHERE id=?1 AND deleted_at IS NULL", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        Ok(row.and_then(|(url, read)| url.filter(|u| !u.is_empty()).map(|u| (u, read))))
    })
}
