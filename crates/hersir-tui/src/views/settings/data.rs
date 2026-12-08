//! Settings → Data and backups (GA-415): where Hersir keeps its data, and the backups as the window's Settings → General
//! → Backups has them (`src/components/BackupSettings.tsx`, `src/lib/backups.ts`, `src/lib/restore.ts`): the folder,
//! when, how many are kept, the last and next backup, Back up now, the backups in the folder, and Restore on one.
//!
//! Restore asks first, with the window's words and that Hersir restarts to finish (`confirm`); then `start_restore`
//! checks the backup and saves today's data (its steps come with `restore-changed`), and once it is ready Restart now
//! (`restart_to_restore`) restarts Hersir with the backup's data. hersir-tui reconnects by itself (`hersir.rs`).
//! Restore from another folder is the window's (it picks a folder in a dialog).
use super::{Part, Row, WINDOW, confirm, field, heading, note, said, value};
use crate::text::{self, wrap};
use crate::theme::Theme;
use crate::live::Changed;
use crate::views::{Ctx, Reply};
use ratatui::crossterm::event::KeyEvent;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// A moment, from now: "5h ago", "in 3h", "within the hour". (The window says the clock time; the terminal has no time
/// zone of its own to say it in.)
pub(super) fn when(ms: i64, now: i64) -> String {
    if ms <= now {
        return text::ago(ms, now);
    }
    let m = ((ms - now) as f64 / 60_000.0).round() as i64;
    if m < 60 {
        format!("in {}m", m.max(1))
    } else if m < 24 * 60 {
        format!("in {}h", (m as f64 / 60.0).round() as i64)
    } else {
        let d = (m as f64 / 1440.0).round() as i64;
        if d == 1 { "tomorrow".into() } else { format!("in {d}d") }
    }
}

/// A value that may take more than a line: its name in the name column, the text wrapped under itself.
pub(super) fn long(name: &str, s: &str, style: Style, w: usize, t: &Theme) -> Vec<Row> {
    let label = super::LABEL.min(w / 2).max(1);
    let pad = vec![Span::raw(" ".repeat(label))];
    let first = vec![Span::styled(text::pad(&text::cut(name, label.saturating_sub(1)), label), t.faint())];
    wrap(&[Span::styled(s.to_string(), style)], w, &first, &pad).into_iter().map(Row::text).collect()
}

/// A row to act on: its words after the name column (or from the start without a name).
pub(super) fn act_row(id: impl Into<String>, name: &str, words: Vec<Span<'static>>, w: usize, t: &Theme) -> Row {
    Row::act(id, field(name, words, w, t))
}

/// Text under the name column, wrapped (a hint, a warning).
pub(super) fn under(s: &str, style: Style, w: usize) -> Vec<Row> {
    let label = super::LABEL.min(w / 2).max(1);
    let pad = vec![Span::raw(" ".repeat(label))];
    wrap(&[Span::styled(s.to_string(), style)], w, &pad, &pad).into_iter().map(Row::text).collect()
}

/// Asks Hersir `cmd` and reads its answer.
pub(super) fn read<T: DeserializeOwned>(ctx: &Ctx, cmd: &str, args: Value) -> Result<T, String> {
    let v = ctx.source.call(cmd, args).map_err(|e| e.0)?;
    serde_json::from_value(v).map_err(|e| format!("Hersir's answer to {cmd} didn't fit: {e}"))
}

/// What a restart's call answers: Hersir quits as it answers, so a lost connection is how it went well.
pub(super) fn restarted(r: Result<Value, String>) -> Result<(), String> {
    match r {
        Ok(_) => Ok(()),
        Err(e) if e == "The connection to Hersir ended." || e.starts_with("Hersir isn't connected") => Ok(()),
        Err(e) => Err(e),
    }
}

/// Agents at work stop when Hersir restarts: the window's RestartButton asks once more first.
pub(super) fn restart_ask(ctx: &Ctx) -> Option<String> {
    let n = ctx.data.at_work();
    match n {
        0 => None,
        1 => Some("An agent is at work: restarting stops it. Restart anyway?".into()),
        n => Some(format!("{n} agents are at work: restarting stops them. Restart anyway?")),
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    folder: Option<String>,
    every: String,
    on_quit: bool,
    keep: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Running {
    step: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Last {
    made_at: i64,
    bytes: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Failed {
    at: i64,
    message: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Status {
    settings: Settings,
    folder: Option<String>,
    folder_problem: Option<String>,
    running: Option<Running>,
    last: Option<Last>,
    last_error: Option<Failed>,
    next: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    name: String,
    reason: String,
    made_at: i64,
    device_name: String,
    this_computer: bool,
    db_bytes: i64,
    files_bytes: i64,
    restorable: bool,
    problem: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Outcome {
    ok: bool,
    snapshot: String,
    from_computer: String,
    message: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Restore {
    state: String,
    snapshot: Option<Entry>,
    step: Option<String>,
    error: Option<String>,
    result: Option<Outcome>,
}

#[derive(Default)]
pub struct Data {
    dir: Option<String>,
    status: Option<Result<Status, String>>,
    list: Option<Result<Vec<Entry>, String>>,
    restore: Option<Restore>,
    /// The backup whose Restore asks now: its question shows above it until the next key here.
    asking: Option<String>,
    said: Option<(bool, String)>,
}

/// Why a backup was made, in words (`reasonText`).
fn reason(r: &str) -> String {
    match r {
        "daily" => "Daily".into(),
        "weekly" => "Weekly".into(),
        "manual" => "By hand".into(),
        "quit" => "On quit".into(),
        "before-restore" => "Before a restore".into(),
        other => other.to_string(),
    }
}

/// The step a backup is at, in words (`stepText`).
fn step(s: &str) -> String {
    match s {
        "database" => "Copying the database…".into(),
        "files" => "Copying your files…".into(),
        "compress" => "Compressing the database…".into(),
        "manifest" => "Writing its manifest…".into(),
        "keep" => "Removing older backups…".into(),
        other => format!("{other}…"),
    }
}

/// "from work-laptop" for another computer's backup (`fromText`).
fn from(e: &Entry) -> Option<String> {
    if e.this_computer {
        return None;
    }
    let name = e.device_name.trim();
    Some(if name.is_empty() || name == "this machine" { "from another computer".into() } else { format!("from {name}") })
}

const EVERY: &[(&str, &str)] = &[("daily", "Daily"), ("weekly", "Weekly"), ("manual", "Only when I ask")];

fn restoring(r: &Option<Restore>) -> bool {
    r.as_ref().is_some_and(|r| matches!(r.state.as_str(), "checking" | "saving" | "staging"))
}

impl Data {
    fn status(&self) -> Option<&Status> {
        self.status.as_ref().and_then(|s| s.as_ref().ok())
    }

    fn load_backups(&mut self, ctx: &Ctx) {
        self.status = Some(read(ctx, "backup_status", json!({})));
        self.list = match self.status() {
            Some(s) if s.settings.folder.is_some() => Some(read(ctx, "list_backups", json!({ "folder": null }))),
            _ => None,
        };
    }

    fn load_restore(&mut self, ctx: &Ctx) {
        self.restore = read(ctx, "restore_status", json!({})).ok();
    }

    /// Saves the backups' settings with `change` (the window's `saveBackupSettings`), at once.
    fn save(&mut self, change: Value, ctx: &Ctx) -> Reply {
        let Some(s) = self.status() else { return Reply::Done };
        let mut settings = json!({ "folder": s.settings.folder, "every": s.settings.every, "onQuit": s.settings.on_quit, "keep": s.settings.keep });
        if let (Some(obj), Some(ch)) = (settings.as_object_mut(), change.as_object()) {
            for (k, v) in ch {
                obj.insert(k.clone(), v.clone());
            }
        }
        match ctx.source.call("save_backup_settings", json!({ "settings": settings })) {
            Ok(_) => {
                self.said = None;
                self.load_backups(ctx);
                Reply::Done
            }
            Err(e) => {
                self.said = Some((false, e.0.clone()));
                Reply::Say(e.0)
            }
        }
    }

    /// The confirm's text (`confirmText`): what will happen.
    fn confirm_text(&self, e: &Entry, ctx: &Ctx) -> String {
        let save_to = match self.status() {
            Some(s) if s.folder.is_some() && s.folder_problem.is_none() => s.folder.clone().unwrap_or_default(),
            _ => self.status().and_then(|s| s.settings.folder.clone()).unwrap_or_default(),
        };
        format!(
            "{}, {}, {}. Hersir first saves today's data as a backup in {save_to}. After a restart, Hersir shows your data as it was \
             then: what changed since, also until the restart, is not kept. Keys and passwords stay as they are on this computer. \
             Agents are paused afterwards.",
            reason(&e.reason),
            when(e.made_at, ctx.data.now),
            from(e).unwrap_or_else(|| "from this computer".into())
        )
    }
}

impl Part for Data {
    fn key(&self) -> &'static str {
        "backups"
    }
    fn title(&self) -> &'static str {
        "Data and backups"
    }

    fn load(&mut self, ctx: &Ctx) {
        self.dir = super::get_settings(ctx.source).ok().and_then(|s| s.get("dataDir").and_then(Value::as_str).map(str::to_string));
        self.load_backups(ctx);
        self.load_restore(ctx);
        self.asking = None;
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.all {
            self.load(ctx);
            return;
        }
        if changed.event("backups-changed") || changed.any(&["backups"]) {
            self.load_backups(ctx);
            self.asking = None;
        }
        if changed.event("restore-changed") || changed.any(&["backups"]) {
            self.load_restore(ctx);
        }
    }

    fn rows(&self, w: usize, t: &Theme, ctx: &Ctx) -> Vec<Row> {
        let now = ctx.data.now;
        let mut rows = note("Everything Hersir stores lives in this folder on this computer.", w, t.faint());
        match &self.dir {
            Some(dir) => {
                let dir = dir.trim_end_matches('/');
                rows.extend(long("Data folder", dir, t.text(), w, t));
                rows.extend(long("Worktrees", &format!("{dir}/worktrees"), t.text(), w, t));
                rows.extend(long("Run logs", &format!("{dir}/runs"), t.text(), w, t));
            }
            None => rows.push(Row::text(field("Data folder", vec![Span::styled("Unknown", t.faint())], w, t))),
        }
        rows.push(Row::gap());
        rows.push(heading("Backups", w, t));
        rows.extend(note("Copies of your data in a folder you choose; keys and passwords are left out.", w, t.faint()));
        rows.extend(said(&self.said, w, t));
        let status = match &self.status {
            None => return rows,
            Some(Err(e)) => {
                rows.extend(note(&format!("The backups can't be shown now: {e}"), w, t.danger()));
                return rows;
            }
            Some(Ok(s)) => s,
        };
        // how the last restore went, after the restart, until Dismiss
        if let Some(r) = self.restore.as_ref().and_then(|r| r.result.as_ref()) {
            let text = if r.ok {
                format!(
                    "Restored the backup {} from {}. Agents are paused: resume them in Settings → Runs and limits. Today's data was saved as a backup first.",
                    r.snapshot,
                    if r.from_computer.trim().is_empty() { "another computer" } else { r.from_computer.trim() }
                )
            } else {
                format!("The restore failed: {}. Hersir started with today's data.", r.message.trim_end_matches(['.', ' ']))
            };
            rows.extend(note(&text, w, if r.ok { t.success() } else { t.danger() }));
            rows.push(Row::act("dismiss", Line::from(Span::styled("Dismiss", t.text()))));
        }
        // the folder is a row to act on: its first line is the row, the rest of a long path under it
        let (folder, style) = match &status.folder {
            Some(f) => (f.clone(), t.text()),
            None => ("Not set: Hersir makes no backups.".to_string(), t.faint()),
        };
        let mut lines = long("Folder", &folder, style, w, t).into_iter();
        if let Some(first) = lines.next() {
            rows.push(Row::act("folder", first.line));
        }
        rows.extend(lines);
        if let Some(p) = &status.folder_problem {
            rows.extend(under(p, t.warning(), w));
        }
        let every = EVERY.iter().find(|(k, _)| *k == status.settings.every).map(|(_, v)| *v).unwrap_or("Daily");
        rows.push(act_row("every", "When", value(every, t), w, t));
        let quit = if status.settings.on_quit { "On" } else { "Off" };
        rows.push(act_row("quit", "Also when I quit", value(quit, t), w, t));
        rows.push(act_row("keep", "Keep", value(format!("{} backups", status.settings.keep), t), w, t));
        // the last and the next
        let last = match &status.last {
            Some(l) => format!("Last backup: {} ({})", when(l.made_at, now), text::bytes(l.bytes)),
            None => "No backup yet".into(),
        };
        let next = if status.folder.is_none() {
            None
        } else if status.settings.every == "manual" {
            Some("Next: when you ask".to_string())
        } else {
            match status.next {
                Some(n) if n <= now => Some("Next: within the hour".into()),
                Some(n) => Some(format!("Next: {}", when(n, now))),
                None if status.folder_problem.is_some() => Some("Next: once the folder can be used again".into()),
                None => Some("Next: when you ask".into()),
            }
        };
        let both = match next {
            Some(n) => format!("{last} · {n}"),
            None => last,
        };
        rows.extend(long("Last and next", &both, t.text(), w, t));
        if let Some(e) = &status.last_error {
            rows.extend(under(&format!("The last backup failed ({}): {}", when(e.at, now), e.message), t.danger(), w));
        }
        match &status.running {
            Some(r) => rows.extend(under(&step(&r.step), t.text(), w)),
            None if status.folder.is_some() => rows.push(act_row("now", "", vec![Span::styled("Back up now", t.text())], w, t)),
            None => {}
        }
        // a restore that runs, failed, or is ready for its restart
        if let Some(r) = &self.restore {
            if restoring(&self.restore) {
                rows.extend(long("Restore", &format!("{}…", r.step.clone().unwrap_or_else(|| "Starting the restore".into())), t.text(), w, t));
                rows.push(act_row("cancel", "", vec![Span::styled("Cancel restore", t.text())], w, t));
            } else if r.state == "failed" {
                let why = r.error.clone().unwrap_or_else(|| "Hersir didn't say why.".into());
                rows.extend(long("Restore", &format!("The restore failed: {why}"), t.danger(), w, t));
                rows.push(act_row("cancel", "", vec![Span::styled("Dismiss", t.text())], w, t));
            } else if r.state == "ready" {
                let ready = match &r.snapshot {
                    Some(s) => format!("Restore ready: {}", when(s.made_at, now)),
                    None => "Restore ready".into(),
                };
                rows.extend(long("Restore", &ready, t.success(), w, t));
                rows.push(act_row("restart", "", vec![Span::styled("Restart now", t.strong())], w, t));
                rows.push(act_row("cancel", "", vec![Span::styled("Cancel restore", t.text())], w, t));
            }
        }
        // the backups in the folder
        rows.push(Row::gap());
        if status.settings.folder.is_none() {
            rows.push(Row::text(field("Backups", vec![Span::styled("Choose a folder to see its backups.", t.faint())], w, t)));
            return rows;
        }
        match &self.list {
            None => rows.push(Row::text(field("Backups", vec![Span::styled("Reading the folder…", t.faint())], w, t))),
            Some(Err(e)) if status.folder_problem.is_some() => {
                let _ = e;
                rows.push(Row::text(field("Backups", vec![Span::styled("They show once the folder can be used again.", t.faint())], w, t)));
            }
            Some(Err(e)) => rows.extend(long("Backups", e, t.warning(), w, t)),
            Some(Ok(list)) if list.is_empty() => {
                rows.push(Row::text(field("Backups", vec![Span::styled("No backups in this folder yet.", t.faint())], w, t)))
            }
            Some(Ok(list)) => {
                rows.extend(long("Backups", "Newest first, from every computer that backs up to this folder.", t.faint(), w, t));
                for e in list {
                    let mut what = reason(&e.reason);
                    if let Some(f) = from(e) {
                        what.push_str(&format!(" · {f}"));
                    }
                    let left = vec![Span::styled(text::pad(&when(e.made_at, now), 11), t.text()), Span::styled(what, t.dim())];
                    let right = vec![Span::styled(text::bytes(e.db_bytes + e.files_bytes), t.faint())];
                    if self.asking.as_deref() == Some(e.name.as_str()) {
                        rows.push(heading("Restore this backup?", w, t));
                        rows.extend(note(&self.confirm_text(e, ctx), w, t.warning()));
                    }
                    let line = crate::parts::row(left, right, w);
                    if e.restorable {
                        rows.push(Row::act(format!("backup:{}", e.name), line));
                    } else {
                        rows.push(Row::text(line));
                        let why = e.problem.clone().unwrap_or_else(|| "It can't be restored.".into());
                        let pad = vec![Span::raw("  ")];
                        rows.extend(wrap(&[Span::styled(why, t.warning())], w, &pad, &pad).into_iter().map(Row::text));
                    }
                }
            }
        }
        rows.extend(note(&format!("Restore from another folder: {WINDOW}"), w, t.faint()));
        rows
    }

    fn enter(&mut self, id: &str, ctx: &Ctx) -> Reply {
        self.asking = None;
        let Some(status) = self.status().cloned() else { return Reply::Done };
        match id {
            "folder" => {
                let now = status.settings.folder.clone().unwrap_or_default();
                super::ask_text("Backups folder", "Folder", now, |typed, ctx| {
                    let folder = if typed.is_empty() { Value::Null } else { json!(typed) };
                    let s: Status = read(ctx, "backup_status", json!({}))?;
                    let settings = json!({ "folder": folder, "every": s.settings.every, "onQuit": s.settings.on_quit, "keep": s.settings.keep });
                    ctx.source.call("save_backup_settings", json!({ "settings": settings })).map_err(|e| e.0)?;
                    Ok(Reply::Wrote(&["backups"]))
                })
            }
            "every" => {
                let at = EVERY.iter().position(|(k, _)| *k == status.settings.every).unwrap_or(0);
                let next = EVERY[(at + 1) % EVERY.len()].0;
                self.save(json!({ "every": next }), ctx)
            }
            "quit" => self.save(json!({ "onQuit": !status.settings.on_quit }), ctx),
            "keep" => super::ask_text("Keep", "Keep", status.settings.keep.to_string(), |typed, ctx| {
                let keep = super::whole(typed, "Keep", 1, 100)?;
                let s: Status = read(ctx, "backup_status", json!({}))?;
                let settings = json!({ "folder": s.settings.folder, "every": s.settings.every, "onQuit": s.settings.on_quit, "keep": keep });
                ctx.source.call("save_backup_settings", json!({ "settings": settings })).map_err(|e| e.0)?;
                Ok(Reply::Wrote(&["backups"]))
            }),
            "now" => match ctx.source.call("back_up_now", json!({})) {
                Ok(_) => {
                    self.said = None;
                    self.load_backups(ctx);
                    Reply::Done
                }
                Err(e) => {
                    self.said = Some((false, e.0.clone()));
                    Reply::Say(e.0)
                }
            },
            "dismiss" => {
                let r = ctx.source.call("dismiss_restore_result", json!({}));
                self.load_restore(ctx);
                r.err().map(|e| Reply::Say(e.0)).unwrap_or(Reply::Done)
            }
            "cancel" => {
                let r = ctx.source.call("cancel_restore", json!({}));
                self.load_restore(ctx);
                r.err().map(|e| Reply::Say(e.0)).unwrap_or(Reply::Done)
            }
            "restart" => {
                let go = |ctx: &Ctx| restarted(ctx.source.call("restart_to_restore", json!({})).map_err(|e| e.0)).map(|_| Reply::Done);
                match restart_ask(ctx) {
                    Some(ask) => confirm(ask, "Enter restarts · Esc doesn't", go),
                    None => {
                        self.said = Some((true, "Hersir restarts with the backup's data; hersir-tui reconnects.".into()));
                        match go(ctx) {
                            Ok(r) => r,
                            Err(e) => {
                                self.said = Some((false, e.clone()));
                                Reply::Say(e)
                            }
                        }
                    }
                }
            }
            id => {
                let Some(name) = id.strip_prefix("backup:") else { return Reply::Done };
                if restoring(&self.restore) || status.running.is_some() {
                    return Reply::Say("A backup or a restore runs now: wait for it to end.".into());
                }
                let Some(folder) = status.settings.folder.clone() else { return Reply::Done };
                let Some(entry) = self.list.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.iter().find(|e| e.name == name)) else {
                    return Reply::Done;
                };
                self.asking = Some(name.to_string());
                let question = format!("Restore the backup of {}? Hersir restarts to finish.", when(entry.made_at, ctx.data.now));
                let name = name.to_string();
                confirm(question, "Enter restores · Esc keeps today's data", move |ctx| {
                    ctx.source.call("start_restore", json!({ "folder": folder, "name": name })).map_err(|e| e.0)?;
                    Ok(Reply::Wrote(&["backups"]))
                })
            }
        }
    }

    fn key_on(&mut self, _id: Option<&str>, _k: KeyEvent, _ctx: &Ctx) -> Reply {
        self.asking = None;
        Reply::Ignored
    }

    fn hint(&self, id: Option<&str>) -> String {
        match id {
            Some("folder") => "Enter change the folder (empty: no backups)".into(),
            Some("every" | "quit") => "Enter switch".into(),
            Some("keep") => "Enter change".into(),
            Some("now") => "Enter make a backup now".into(),
            Some("restart") => "Enter restart Hersir with the backup's data".into(),
            Some("cancel") => "Enter cancel the restore".into(),
            Some("dismiss") => "Enter dismiss".into(),
            Some(id) if id.starts_with("backup:") => "Enter restore this backup (asks first)".into(),
            _ => String::new(),
        }
    }
}
