//! Settings → Hersir Cloud (GA-415), as the window's (`src/components/CloudSettings.tsx`, `src/lib/cloud.ts`): this
//! computer's name (`cloud_set_name`), the account and its plan, the account page (`cloud_open_account`: Hersir opens it
//! in the browser), Sign out, the storage, the recovery code's date, your computers (Remove with `x`, after the window's
//! question), and Cloud Backup: on, how often, on quit, the last backup and Back up now (`cloud_save_settings`,
//! `cloud_back_up_now`).
//!
//! Left to the window, which says so here: signing in (`cloud_sign_in` opens the browser and waits for you there up to
//! 10 minutes, longer than the terminal waits for an answer), the recovery code's steps (it is shown once and typed
//! back), and restoring from Hersir Cloud. The window hears `cloud-changed`, which doesn't reach the terminal: while a
//! sign-in or a cloud backup runs this part ticks, and asks `cloud_status` at most every 2 seconds.
use super::data::{act_row, long, read, under, when};
use super::{Part, Row, WINDOW, confirm, field, note, said, value};
use crate::live::Changed;
use crate::text;
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::Cell;
use std::time::{Duration, Instant};

const ASK_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Plan {
    name: String,
    status: String,
    valid_until: Option<i64>,
    read_only_until: Option<i64>,
    quota_bytes: f64,
    used_bytes: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Step {
    step: String,
    done: f64,
    total: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LastBackup {
    at: i64,
    sent_bytes: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Failed {
    at: i64,
    message: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Backup {
    on: bool,
    every: String,
    on_quit: bool,
    running: Option<Step>,
    last: Option<LastBackup>,
    next: Option<i64>,
    last_error: Option<Failed>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    name: String,
    signed_in: bool,
    email: Option<String>,
    signing_in: bool,
    plan: Option<Plan>,
    key: String,
    recovery_made_at: Option<i64>,
    backup: Backup,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Computer {
    id: String,
    name: String,
    platform: String,
    app_version: String,
    last_seen_at: Option<i64>,
    online: bool,
    this: bool,
}

#[derive(Default)]
pub struct Cloud {
    status: Option<Result<Status, String>>,
    computers: Option<Result<Vec<Computer>, String>>,
    asked: Cell<Option<Instant>>,
    said: Option<(bool, String)>,
}

/// A date: "9 Nov 2027" needs the local calendar; the terminal says how far it is instead.
fn day(ms: i64, now: i64) -> String {
    when(ms, now)
}

/// The account's line after the email (`planLine`).
fn plan_line(p: Option<&Plan>, now: i64) -> String {
    match p {
        None => " · No plan".into(),
        Some(p) if p.name == "none" || p.status == "none" => " · No plan".into(),
        Some(p) if p.status == "lapsed" => match p.valid_until {
            Some(v) => format!(" · Personal ended {}", day(v, now)),
            None => " · Personal ended".into(),
        },
        Some(p) => match p.valid_until {
            Some(v) => format!(" · Personal, renews {}", day(v, now)),
            None => " · Personal".into(),
        },
    }
}

/// "1.4 of 10 GB" (`storageText`).
fn storage(p: &Plan) -> String {
    let gb = if p.quota_bytes > 0.0 && p.quota_bytes % 1e9 == 0.0 { 1e9 } else { 1024f64.powi(3) };
    let quota = p.quota_bytes / gb;
    let q = if quota.fract() == 0.0 { format!("{quota}") } else { format!("{quota:.1}") };
    format!("{:.1} of {q} GB", p.used_bytes / gb)
}

/// The step a cloud backup is at (`cloudStepText`).
fn step(r: &Step) -> String {
    let mb = |b: f64| (b / 1024f64.powi(2)).round() as i64;
    match r.step.as_str() {
        "copying" => "Copying your data…".into(),
        "chunking" => "Encrypting…".into(),
        "uploading" => format!("Uploading: {} of {} MB…", mb(r.done), mb(r.total)),
        "registering" => "Finishing…".into(),
        "downloading" => format!("Downloading: {} of {} MB…", mb(r.done), mb(r.total)),
        "checking" => "Checking the backup…".into(),
        other => format!("{other}…"),
    }
}

impl Cloud {
    fn status(&self) -> Option<&Status> {
        self.status.as_ref().and_then(|s| s.as_ref().ok())
    }

    fn take(&mut self, r: Result<Status, String>) -> Reply {
        match r {
            Ok(s) => {
                self.said = None;
                self.status = Some(Ok(s));
                Reply::Done
            }
            Err(e) => {
                self.said = Some((false, e.clone()));
                Reply::Say(e)
            }
        }
    }

    fn save(&mut self, change: Value, ctx: &Ctx) -> Reply {
        let got = read(ctx, "cloud_save_settings", json!({ "s": change }));
        self.take(got)
    }
}

impl Part for Cloud {
    fn key(&self) -> &'static str {
        "cloud"
    }
    fn title(&self) -> &'static str {
        "Hersir Cloud"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.status = Some(read(ctx, "cloud_status", json!({})));
        self.computers = match self.status() {
            Some(s) if s.signed_in => Some(read(ctx, "cloud_computers", json!({}))),
            _ => None,
        };
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.all || changed.any(&["cloud"]) {
            self.load(ctx);
        }
    }

    fn ticking(&self) -> bool {
        self.status().is_some_and(|s| s.signing_in || s.backup.running.is_some())
    }

    fn tick(&mut self, ctx: &Ctx) -> bool {
        if self.asked.get().is_some_and(|at| at.elapsed() < ASK_EVERY) {
            return false;
        }
        self.asked.set(Some(Instant::now()));
        let was_in = self.status().is_some_and(|s| s.signed_in);
        if let Ok(s) = read::<Status>(ctx, "cloud_status", json!({})) {
            let now_in = s.signed_in;
            self.status = Some(Ok(s));
            if now_in && !was_in {
                self.computers = Some(read(ctx, "cloud_computers", json!({})));
            }
        }
        true
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let now = ctx.data.now;
        let s = match &self.status {
            None => return Vec::new(),
            Some(Err(e)) => return note(&format!("Hersir Cloud can't be shown now: {e}"), w, t.danger()),
            Some(Ok(s)) => s,
        };
        let intro = if s.signed_in {
            "Encrypted backups of your data, kept off your computer. Hersir can't read them."
        } else {
            "Encrypted backups of your data, off your computer. Restore them on a new one."
        };
        let mut rows = note(intro, w, t.faint());
        rows.extend(said(&self.said, w, t));
        rows.push(act_row("name", "This computer's name", value(s.name.clone(), t), w, t));
        rows.extend(under("Your other computers and Hersir Cloud show this name.", t.faint(), w));
        if !s.signed_in {
            rows.extend(long("Personal plan", "€5 a month or €48 a year, VAT included. Hersir can't read what it stores.", t.dim(), w, t));
            if s.signing_in {
                rows.extend(long("Account", "Waiting for you to sign in in your browser…", t.text(), w, t));
                rows.extend(under("Use your password and authenticator code. No tab? Cancel and sign in again.", t.faint(), w));
                rows.push(act_row("cancel", "", vec![Span::styled("Cancel", t.text())], w, t));
            } else {
                rows.extend(long("Account", &format!("Signing in opens your browser and waits for you there. {WINDOW}"), t.text(), w, t));
            }
            rows.push(Row::gap());
            rows.push(super::heading("Restore from Hersir Cloud", w, t));
            rows.extend(note(&format!("It replaces the data on this computer, which Hersir saves first. {WINDOW}"), w, t.faint()));
            return rows;
        }
        // the account
        let lapsed = s.plan.as_ref().is_some_and(|p| p.status == "lapsed");
        let email = s.email.clone().unwrap_or_default();
        rows.extend(long("Account", &format!("{email}{}", plan_line(s.plan.as_ref(), now)), t.text(), w, t));
        if lapsed && let Some(p) = &s.plan {
            let ended = match p.valid_until {
                Some(v) => format!("Your plan ended {}", day(v, now)),
                None => "Your plan ended".into(),
            };
            let line = match p.read_only_until {
                Some(r) => format!("{ended}: backups can be restored until {}.", day(r, now)),
                None => format!("{ended}."),
            };
            rows.extend(under(&line, t.warning(), w));
            rows.extend(under("No new cloud backups until you renew; your data here is untouched.", t.faint(), w));
        }
        let page = if lapsed { "Renew on the account page" } else { "Account page" };
        rows.push(act_row("account", "", vec![Span::styled(page, t.link())], w, t));
        rows.push(act_row("signout", "", vec![Span::styled("Sign out", t.text())], w, t));
        if let Some(p) = &s.plan
            && p.quota_bytes > 0.0
        {
            rows.push(Row::text(field("Storage", value(storage(p), t), w, t)));
            if p.used_bytes >= p.quota_bytes {
                rows.extend(under(&format!("Hersir Cloud is full: {}.", storage(p)), t.warning(), w));
                rows.extend(under("Backups stop until there is room; older ones go after 90 days.", t.faint(), w));
            }
        }
        if s.key != "here" {
            rows.push(Row::gap());
            rows.push(super::heading("Cloud Backup", w, t));
            let what = if s.key == "missing" { "Save your recovery code first: Cloud Backup stays off until you have." } else { "Type your recovery code to use this account's backups here." };
            rows.extend(note(&format!("{what} {WINDOW}"), w, t.text()));
            return rows;
        }
        let made = s.recovery_made_at.map(|at| format!("Made {}", when(at, now))).unwrap_or_else(|| "Made".into());
        rows.push(Row::text(field("Recovery code", value(made, t), w, t)));
        rows.extend(under(&format!("Never kept on a computer. A new code replaces the old one. Make a new one: {WINDOW}"), t.faint(), w));
        // your computers
        rows.push(Row::gap());
        match &self.computers {
            None => {}
            Some(Err(e)) => rows.extend(long("Your computers", e, t.warning(), w, t)),
            Some(Ok(list)) if list.is_empty() => rows.push(Row::text(field("Your computers", vec![Span::styled("None yet.", t.faint())], w, t))),
            Some(Ok(list)) => {
                rows.push(Row::text(field("Your computers", vec![Span::styled("Each has its own sign-in. Removing one signs it out at once.", t.faint())], w, t)));
                for c in list {
                    let seen = if c.online { Some("online".to_string()) } else { c.last_seen_at.map(|at| format!("seen {}", when(at, now))) };
                    let mut parts: Vec<String> = Vec::new();
                    if !c.platform.trim().is_empty() {
                        parts.push(c.platform.trim().to_string());
                    }
                    if !c.app_version.trim().is_empty() {
                        parts.push(format!("Hersir {}", c.app_version.trim()));
                    }
                    parts.extend(seen);
                    let name = if c.this { format!("{} (this computer)", c.name) } else { c.name.clone() };
                    let line = text::cut_line(vec![Span::styled(name, t.text()), Span::styled(format!(" · {}", parts.join(" · ")), t.dim())], w);
                    rows.push(if c.this { Row::text(line) } else { Row::act(format!("computer:{}", c.id), line) });
                }
            }
        }
        // Cloud Backup
        rows.push(Row::gap());
        rows.push(super::heading("Cloud Backup", w, t));
        rows.extend(note("A copy of this computer's data, encrypted before it leaves, kept up to 90 days.", w, t.faint()));
        let b = &s.backup;
        if !b.on {
            rows.push(Row::text(field("Cloud Backup", vec![Span::styled("Off on this computer.", t.faint())], w, t)));
            rows.push(act_row("on", "", vec![Span::styled("Turn on Cloud Backup", t.strong())], w, t));
        } else {
            let every = if b.every == "manual" { "Only when I ask" } else { "Daily" };
            rows.push(act_row("every", "Back up", value(every, t), w, t));
            rows.push(act_row("quit", "Also when I quit", value(if b.on_quit { "On" } else { "Off" }, t), w, t));
        }
        let mut last = match &b.last {
            Some(l) => format!("{} · {} sent", when(l.at, now), text::bytes(l.sent_bytes)),
            None => "No backup yet".into(),
        };
        if b.every != "manual"
            && let Some(n) = b.next
        {
            last.push_str(&format!(" · next {}", if n <= now { "within the hour".to_string() } else { when(n, now) }));
        }
        rows.extend(long("Last backup", &last, t.text(), w, t));
        if let Some(e) = &b.last_error {
            let why = e.message.trim();
            let why = if why.is_empty() { String::new() } else if why.ends_with(['.', '!', '?']) { format!("{why} ") } else { format!("{why}. ") };
            rows.extend(under(&format!("{}: the backup failed. {why}Hersir tries again at the next backup, or back up now.", when(e.at, now)), t.danger(), w));
        }
        match &b.running {
            Some(r) => rows.extend(under(&step(r), t.text(), w)),
            None => rows.push(act_row("now", "", vec![Span::styled("Back up now", t.text())], w, t)),
        }
        rows.extend(note(&format!("Restoring a cloud backup: {WINDOW}"), w, t.faint()));
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        let Some(s) = self.status().cloned() else { return Reply::Done };
        match id {
            "name" => super::ask_text("This computer's name", "Name", s.name.clone(), |typed, ctx| {
                ctx.source.call("cloud_set_name", json!({ "name": typed })).map_err(|e| e.0)?;
                Ok(Reply::Wrote(&["cloud"]))
            }),
            "cancel" => {
                let r = ctx.source.call("cloud_cancel_sign_in", json!({}));
                self.load(ctx);
                r.err().map(|e| Reply::Say(e.0)).unwrap_or(Reply::Done)
            }
            "account" => match ctx.source.call("cloud_open_account", json!({})) {
                Ok(_) => Reply::Done,
                Err(e) => Reply::Say(e.0),
            },
            "signout" => {
                let got = read(ctx, "cloud_sign_out", json!({}));
                let r = self.take(got);
                self.computers = None;
                r
            }
            "on" => self.save(json!({ "on": true }), ctx),
            "every" => self.save(json!({ "every": if s.backup.every == "manual" { "daily" } else { "manual" } }), ctx),
            "quit" => self.save(json!({ "onQuit": !s.backup.on_quit }), ctx),
            "now" => {
                let got = read(ctx, "cloud_back_up_now", json!({}));
                self.take(got)
            }
            id if id.starts_with("computer:") => self.remove(id),
            _ => Reply::Done,
        }
    }

    fn key_on(&mut self, id: Option<&str>, k: ratatui::crossterm::event::KeyEvent, _ctx: &Ctx) -> Reply {
        match id {
            Some(id) if id.starts_with("computer:") && crate::keys::is(&k, 'x') => self.remove(id),
            _ => Reply::Ignored,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("name") => "Enter change the name".into(),
            Some("cancel") => "Enter cancel the sign-in".into(),
            Some("account") => "Enter open the account page in your browser".into(),
            Some("signout") => "Enter sign out".into(),
            Some("on") => "Enter turn on Cloud Backup".into(),
            Some("every" | "quit") => "Enter switch".into(),
            Some("now") => "Enter back up now".into(),
            Some(id) if id.starts_with("computer:") => "x remove this computer (asks first)".into(),
            _ => String::new(),
        }
    }
}

impl Cloud {
    /// Remove…: the window's question, then `cloud_remove_computer`.
    fn remove(&mut self, id: &str) -> Reply {
        let Some(c) = id
            .strip_prefix("computer:")
            .and_then(|c| self.computers.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.iter().find(|x| x.id == c)).cloned())
        else {
            return Reply::Done;
        };
        let name = if c.name.trim().is_empty() { "this computer".to_string() } else { c.name.trim().to_string() };
        let question = format!(
            "Remove {name}? It is signed out of Hersir Cloud at once and can no longer back up to it or restore from it. Its own data stays on it."
        );
        confirm(question, "Enter removes it · Esc keeps it", move |ctx| {
            ctx.source.call("cloud_remove_computer", json!({ "id": c.id, "lost": false })).map_err(|e| e.0)?;
            Ok(Reply::Wrote(&["cloud"]))
        })
    }
}
