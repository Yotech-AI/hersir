//! Settings → Updates (GA-415), as the window's (`src/components/UpdateSettings.tsx`, `src/lib/update.ts`): this version
//! and what the last release check found, Update to <version> (`start_update`: it builds, backs up and installs in the
//! background, its steps come with `update-changed`), Stop while it gets or builds it, Restart Hersir once it is installed
//! (`restart_gizai`: Hersir restarts and hersir-tui reconnects by itself), and Check for new releases (on or off) with
//! Check now. A Hersir from a package manager says its package updates it, and shows the command.
use super::data::{act_row, long, read, restart_ask, restarted, under};
use super::{Part, Row, confirm, note, said};
use crate::handoff::Handoff;
use crate::live::Changed;
use crate::text;
use crate::theme::Theme;
use crate::views::{Ctx, Reply};
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Release {
    version: String,
    tag: String,
    url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Problem {
    what: String,
    fix: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Job {
    version: String,
    step: String,
    log: String,
    backup: Option<String>,
    problem: Option<String>,
    unchanged: bool,
    from_source: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    current: String,
    auto_check: bool,
    checking: bool,
    checked_at: Option<i64>,
    latest: Option<Release>,
    problem: Option<Problem>,
    available: Option<Release>,
    unsigned: Option<Release>,
    installed: Option<String>,
    install_to: Option<String>,
    cannot_install: Option<String>,
    package: Option<String>,
    update_command: Option<String>,
    job: Option<Job>,
}

fn running(job: &Job) -> bool {
    matches!(job.step.as_str(), "source" | "download" | "build" | "backup" | "install")
}

fn can_stop(job: &Job) -> bool {
    matches!(job.step.as_str(), "source" | "download" | "build")
}

/// Where an update is (`stepText`).
fn step(job: &Job) -> String {
    let v = &job.version;
    match job.step.as_str() {
        "source" => format!("Getting {v}…"),
        "download" => format!("Downloading {v}…"),
        "build" => format!("Building {v}…"),
        "backup" => "Backing up your data…".into(),
        "install" => format!("Installing {v}…"),
        "installed" => format!("Installed {v}"),
        "failed" => format!("Update to {v} failed"),
        "stopped" => format!("Update to {v} stopped"),
        other => other.to_string(),
    }
}

/// Settings → Updates' text for a package's Hersir (`packageText`).
fn package_text(pkg: &str) -> String {
    let who = match pkg {
        "aur" => "From the AUR, so yay",
        "homebrew" => "From Homebrew, so brew",
        "scoop" => "From Scoop, so scoop",
        _ => "Its package manager",
    };
    format!("{who} updates it. Hersir tells you when a release is out.")
}

/// What the last check found, and whether it failed (`checkLine`).
fn check_line(s: &Status, now: i64) -> (String, bool) {
    let when = s.checked_at.map(|at| format!(" (checked {})", text::ago(at, now))).unwrap_or_default();
    if s.checking {
        return ("Asking GitHub for the latest release…".into(), false);
    }
    if let Some(p) = &s.problem {
        let what = match &p.fix {
            Some(fix) => format!("{}. {fix}", p.what),
            None => p.what.clone(),
        };
        return (format!("The last check didn't work{when}: {what}"), true);
    }
    if let Some(v) = &s.installed {
        return (format!("Version {v} is installed. Restart Hersir to use it."), false);
    }
    if let Some(r) = &s.available {
        return (format!("Version {} is out{when}.", r.version), false);
    }
    if let Some(r) = &s.unsigned {
        return (format!("{} is out, but not signed yet.", r.tag), false);
    }
    if s.checked_at.is_none() {
        return ("Not checked yet.".into(), false);
    }
    if s.latest.is_none() {
        return (format!("There is no release on GitHub yet{when}."), false);
    }
    (format!("This is the latest version{when}."), false)
}

#[derive(Default)]
pub struct Updates {
    status: Option<Result<Status, String>>,
    said: Option<(bool, String)>,
}

impl Updates {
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
}

impl Part for Updates {
    fn key(&self) -> &'static str {
        "updates"
    }
    fn title(&self) -> &'static str {
        "Updates"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.status = Some(read(ctx, "update_status", json!({})));
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.event("update-changed") {
            self.load(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let s = match &self.status {
            None => return Vec::new(),
            Some(Err(e)) => return note(&format!("Updates can't be shown now: {e}"), w, t.danger()),
            Some(Ok(s)) => s,
        };
        let intro = match &s.package {
            Some(p) => package_text(p),
            None => "Signed releases from GitHub. If an update fails, this version keeps working.".into(),
        };
        let mut rows = note(&intro, w, t.faint());
        rows.extend(said(&self.said, w, t));
        let (line, failed) = check_line(s, ctx.data.now);
        rows.extend(long("Version", &format!("Hersir {}. {line}", s.current), if failed { t.danger() } else { t.text() }, w, t));
        if let Some(r) = &s.available
            && r.url.as_deref().is_some_and(|u| u.starts_with("https://"))
        {
            rows.push(act_row("release", "", vec![Span::styled(format!("Release {} on GitHub", r.version), t.link())], w, t));
        }
        let job = s.job.as_ref();
        if job.is_some() || s.available.is_some() || s.installed.is_some() {
            rows.push(Row::gap());
            match job {
                Some(j) if running(j) => {
                    let more = match j.step.as_str() {
                        "build" => " The first build takes a while; later ones are quicker. You can keep working.",
                        "download" => " You can keep working.",
                        _ => "",
                    };
                    rows.extend(long("Update", &format!("{}{more}", step(j)), t.text(), w, t));
                    if let Some(f) = &j.from_source {
                        rows.extend(under(&format!("{f}."), t.faint(), w));
                    }
                    if can_stop(j) {
                        rows.push(act_row("stop", "", vec![Span::styled("Stop", t.text())], w, t));
                    }
                    if let Some(b) = &j.backup {
                        rows.extend(under(&format!("Your data was backed up to {b}"), t.faint(), w));
                    }
                }
                _ if job.is_some_and(|j| j.step == "installed") || s.installed.is_some() => {
                    let v = job.filter(|j| j.step == "installed").map(|j| j.version.clone()).or(s.installed.clone()).unwrap_or_default();
                    rows.extend(long("Update", &format!("Version {v} is installed. Restart Hersir to use it."), t.success(), w, t));
                    if let Some(j) = job.filter(|j| j.step == "installed") {
                        if let Some(p) = &j.problem {
                            rows.extend(under(p, t.warning(), w));
                        }
                        if let Some(b) = &j.backup {
                            rows.extend(under(&format!("Your data was backed up to {b}"), t.faint(), w));
                        }
                    }
                    rows.push(act_row("restart", "", vec![Span::styled("Restart Hersir", t.strong())], w, t));
                }
                _ => {
                    if let Some(j) = job.filter(|j| j.step == "failed") {
                        let after = if j.unchanged {
                            format!("Hersir {} is still installed and works as before.", s.current)
                        } else {
                            "The installer stopped partway, so the installed Hersir may not start: try again, or run ./install.sh from a checkout of production.".into()
                        };
                        let why = j.problem.clone().unwrap_or_else(|| "it failed".into());
                        rows.extend(long("Update", &format!("The update to {} didn't work: {why}. {after}", j.version), t.danger(), w, t));
                        rows.extend(under(&format!("Everything it did is in {}", j.log), t.faint(), w));
                    }
                    if let Some(j) = job.filter(|j| j.step == "stopped") {
                        rows.extend(long("Update", &format!("The update to {} was stopped. Hersir {} is still installed.", j.version, s.current), t.text(), w, t));
                    }
                    if let Some(r) = &s.available {
                        match &s.cannot_install {
                            Some(why) => {
                                rows.extend(long("Update", why, t.text(), w, t));
                                if let Some(cmd) = s.package.as_ref().and(s.update_command.as_ref()) {
                                    rows.extend(under(cmd, t.code_inline(), w));
                                }
                            }
                            None => {
                                let again = job.is_some_and(|j| j.step == "failed" && j.version == r.version);
                                let words = if again { "Try again".to_string() } else { format!("Update to {}", r.version) };
                                rows.push(act_row("update", if job.is_some_and(|j| j.step == "failed" || j.step == "stopped") { "" } else { "Update" }, vec![Span::styled(words, t.strong())], w, t));
                            }
                        }
                    }
                }
            }
            if let Some(to) = &s.install_to {
                rows.extend(under(&format!("Installs into {to}."), t.faint(), w));
            }
        }
        rows.push(Row::gap());
        rows.push(act_row("auto", "New releases", vec![Span::styled(if s.auto_check { "Checked automatically" } else { "Not checked automatically" }, t.text())], w, t));
        rows.extend(under("Every six hours. Hersir sends nothing about you or your work.", t.faint(), w));
        let check = if s.checking { "Checking…" } else { "Check now" };
        rows.push(act_row("check", "", vec![Span::styled(check, t.text())], w, t));
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        let Some(Ok(s)) = self.status.clone() else { return Reply::Done };
        match id {
            "release" => match s.available.and_then(|r| r.url) {
                Some(url) => Reply::Hand(Handoff::Browser { url }),
                None => Reply::Done,
            },
            "update" => match s.available {
                Some(r) => {
                    let got = read(ctx, "start_update", json!({ "version": r.version }));
                    self.take(got)
                }
                None => Reply::Done,
            },
            "stop" => {
                let got = read(ctx, "stop_update", json!({}));
                self.take(got)
            }
            "auto" => {
                let got = read(ctx, "set_update_auto_check", json!({ "on": !s.auto_check }));
                self.take(got)
            }
            "check" if !s.checking => {
                let got = read(ctx, "check_for_updates", json!({}));
                self.take(got)
            }
            "restart" => {
                let go = |ctx: &Ctx| restarted(ctx.source.call("restart_gizai", json!({})).map_err(|e| e.0)).map(|_| Reply::Done);
                match restart_ask(ctx) {
                    Some(ask) => confirm(ask, "Enter restarts · Esc doesn't", go),
                    None => match go(ctx) {
                        Ok(r) => {
                            self.said = Some((true, "Hersir restarts with the new version; hersir-tui reconnects.".into()));
                            r
                        }
                        Err(e) => {
                            self.said = Some((false, e.clone()));
                            Reply::Say(e)
                        }
                    },
                }
            }
            _ => Reply::Done,
        }
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("release") => "Enter open it in the browser".into(),
            Some("update") => "Enter update: it builds in the background, backs up your data and installs".into(),
            Some("stop") => "Enter stop the update".into(),
            Some("restart") => "Enter restart Hersir: hersir-tui reconnects".into(),
            Some("auto") => "Enter switch".into(),
            Some("check") => "Enter check now".into(),
            _ => String::new(),
        }
    }
}
