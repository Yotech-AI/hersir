//! HT-22: Settings → Defaults. What a run starts on: a coding CLI (an account of Settings → Coding CLIs), a model and an
//! effort, together "a line". Hersir only picks these; the CLI's own settings, MCP servers and logins do the rest.
//!
//! - The setting `runs_on_defaults` has three lines: the chief line, the coordinators line and the agents' line (`Defaults`).
//! - A project can have its own line (`projects.runs_on_json`, Settings → Defaults → Per project); without one it follows
//!   the agents' line.
//! - A card can have its own pick (`tasks.runs_on_json`; HT-23 sets it for a card made from a request on another model).
//! - An agent either has its own line (its Runs on, Model and Effort, `agent_configs.adapter`, `model`, `effort`) or is on
//!   "Default" (`agent_configs.runs_on_default`), which new agents start with.
//!
//! A card's run uses, in this order (A10): the card's own pick, the agent's own, the project's, the agents' default
//! (`resolve`). The Chief on Default uses the chief line, a Coordinator on Default the coordinators line (`agent_line`);
//! neither follows a project's line. "Answer on another account" after a usage limit moves the Chief's line to that
//! account (`chief_moves_to`).
//!
//! The upgrade to this (migration 0032, `upgrade`) fills the setting from what the agents ran on before and puts on Default
//! only those whose own line is the same, so every agent and the Chief run on what they ran on before.
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::team::Member;
use crate::{Error, Result, clis, ids, settings};

/// The setting with the three lines.
pub const KEY: &str = "runs_on_defaults";

/// Where a resolved line comes from (`Resolved::from`).
pub const FROM_CARD: &str = "card";
pub const FROM_AGENT: &str = "agent";
pub const FROM_PROJECT: &str = "project";
pub const FROM_DEFAULT: &str = "default";

/// A line: the coding CLI, the model and the effort a run starts on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunsOn {
    /// The coding CLI's id (Settings → Coding CLIs): "claude_code" for the built-in Claude Code; empty reads as that.
    pub cli: String,
    /// The model, as the CLI takes it ("opus", "claude-opus-5-5", "gpt-5-codex"); None: the CLI's own default.
    pub model: Option<String>,
    /// The effort (Claude Code's low to max, Codex's minimal to xhigh); None: the CLI's own default.
    pub effort: Option<String>,
}

impl RunsOn {
    /// The built-in Claude Code, its own model and effort: the lines before anything was picked.
    pub fn builtin() -> RunsOn {
        RunsOn { cli: clis::CLAUDE_CODE.into(), model: None, effort: None }
    }

    /// Trimmed: an empty CLI is the built-in Claude Code, an empty model or effort is None, an effort in lower case.
    pub fn tidy(self) -> RunsOn {
        let cli = self.cli.trim();
        RunsOn {
            cli: if cli.is_empty() { clis::CLAUDE_CODE.into() } else { cli.to_string() },
            model: self.model.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()),
            effort: self.effort.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()),
        }
    }

    /// An agent's own line: its Runs on, Model and Effort as saved.
    pub fn own(m: &Member) -> RunsOn {
        RunsOn { cli: m.adapter.clone().unwrap_or_default(), model: m.model.clone(), effort: m.effort.clone() }.tidy()
    }
}

/// Settings → Defaults: what the Chief, the Coordinators and the agents start on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Defaults {
    pub chief: RunsOn,
    pub coordinators: RunsOn,
    pub agents: RunsOn,
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults { chief: RunsOn::builtin(), coordinators: RunsOn::builtin(), agents: RunsOn::builtin() }
    }
}

impl Defaults {
    fn tidy(self) -> Defaults {
        Defaults { chief: self.chief.tidy(), coordinators: self.coordinators.tidy(), agents: self.agents.tidy() }
    }
}

/// The line a run uses, and where it comes from: "card", "agent", "project" or "default".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub cli: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub from: String,
}

impl Resolved {
    fn of(line: RunsOn, from: &str) -> Resolved {
        let line = line.tidy();
        Resolved { cli: line.cli, model: line.model, effort: line.effort, from: from.into() }
    }

    /// The line without where it comes from.
    pub fn line(&self) -> RunsOn {
        RunsOn { cli: self.cli.clone(), model: self.model.clone(), effort: self.effort.clone() }
    }
}

/// The three lines (Settings → Defaults). Before the upgrade filled them (or when the setting can't be read), each is the
/// built-in Claude Code with its own model and effort.
pub fn defaults(db: &Db) -> Result<Defaults> {
    db.read(defaults_in)
}

/// `defaults` on a connection that is open already.
pub(crate) fn defaults_in(c: &Connection) -> Result<Defaults> {
    Ok(settings::get_in::<Defaults>(c, KEY)?.map(Defaults::tidy).unwrap_or_default())
}

/// Saves the three lines, as `actor`. Refuses a CLI that isn't in Settings → Coding CLIs, an effort its CLI doesn't take,
/// and for the Chief and the Coordinators a CLI that isn't Claude Code (their chat needs it). Returns them as saved.
pub fn set_defaults(db: &Db, actor: &str, d: Defaults) -> Result<Defaults> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let d = Defaults {
            chief: clean_in(c, d.chief, "The Chief", true)?,
            coordinators: clean_in(c, d.coordinators, "Coordinators", true)?,
            agents: clean_in(c, d.agents, "Agents", false)?,
        };
        settings::set_in(w, KEY, &d)?;
        w.update("settings", KEY, serde_json::to_value(&d)?)?;
        Ok(d)
    })
}

/// A line as it is saved: tidied, its CLI in Settings → Coding CLIs, its effort one its CLI takes, for `chat` (the Chief,
/// the Coordinators) a Claude Code CLI. `who` starts a refusal ("Agents: …", "HT: …").
fn clean_in(c: &Connection, line: RunsOn, who: &str, chat: bool) -> Result<RunsOn> {
    let line = line.tidy();
    let cli = clis::list_in(c)?.into_iter().find(|x| x.id == line.cli)
        .ok_or_else(|| Error::Invalid(format!("{who}: there is no coding CLI with id {}: Settings → Coding CLIs lists them", line.cli)))?;
    if chat && let Some(why) = clis::chat_problem(&cli) {
        return Err(Error::Invalid(format!("{who}: {why}, not {}", cli.name)));
    }
    if let Some(m) = &line.model
        && (m.chars().count() > 200 || m.contains(['\n', '\r', '\0']))
    {
        return Err(Error::Invalid(format!("{who}: a model is one line of at most 200 characters")));
    }
    if let Some(e) = &line.effort {
        let levels = clis::efforts(&cli.kind);
        if levels.is_empty() {
            return Err(Error::Invalid(format!("{who}: {} takes no effort level: leave effort empty", cli.name)));
        }
        if !levels.contains(&e.as_str()) {
            return Err(Error::Invalid(format!("{who}: effort is {}, not {e}", levels.join(", "))));
        }
    }
    Ok(line)
}

fn parse(raw: Option<String>) -> Option<RunsOn> {
    raw.filter(|j| !j.trim().is_empty()).and_then(|j| serde_json::from_str::<RunsOn>(&j).ok()).map(RunsOn::tidy)
}

/// The project's own line (Settings → Defaults → Per project); None: it follows the agents' line.
pub fn project(db: &Db, project_id: &str) -> Result<Option<RunsOn>> {
    db.read(|c| project_in(c, project_id))
}

/// `project` on a connection that is open already.
pub(crate) fn project_in(c: &Connection, project_id: &str) -> Result<Option<RunsOn>> {
    let raw: Option<Option<String>> = c.query_row("SELECT runs_on_json FROM projects WHERE id=?1 AND deleted_at IS NULL", [project_id], |r| r.get(0))
        .optional()?;
    match raw {
        Some(raw) => Ok(parse(raw)),
        None => Err(Error::NotFound(format!("project {project_id}"))),
    }
}

/// Gives the project its own line, or None: Default again (the agents' line), as `actor`. Refuses a CLI that isn't in
/// Settings → Coding CLIs and an effort its CLI doesn't take. Returns the line as saved.
pub fn set_project(db: &Db, actor: &str, project_id: &str, line: Option<RunsOn>) -> Result<Option<RunsOn>> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let key: String = c.query_row("SELECT key FROM projects WHERE id=?1 AND deleted_at IS NULL", [project_id], |r| r.get(0))
            .optional()?.ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
        let line = match line {
            Some(l) => Some(clean_in(c, l, &key, false)?),
            None => None,
        };
        let json = line.as_ref().map(serde_json::to_string).transpose()?;
        c.execute("UPDATE projects SET runs_on_json=?2, updated_at=?3, version=version+1 WHERE id=?1",
                  rusqlite::params![project_id, json, ids::now_ms()])?;
        w.update("projects", project_id, serde_json::json!({"runs_on": line}))?;
        Ok(line)
    })
}

/// The card's own pick; None: it has none, or its CLI is no longer in Settings → Coding CLIs.
pub fn card(db: &Db, task_id: &str) -> Result<Option<RunsOn>> {
    db.read(|c| Ok(card_in(c, task_id)?.1))
}

/// The card's project and its own pick (`card`), on a connection that is open already.
fn card_in(c: &Connection, task_id: &str) -> Result<(Option<String>, Option<RunsOn>)> {
    let (project, raw): (Option<String>, Option<String>) = c.query_row(
        "SELECT project_id, runs_on_json FROM tasks WHERE id=?1 AND deleted_at IS NULL", [task_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?.ok_or_else(|| Error::NotFound(format!("task {task_id}")))?;
    let line = match parse(raw) {
        Some(l) if clis::kind_in(c, &l.cli)?.is_some() => Some(l),
        _ => None,
    };
    Ok((project, line))
}

/// Gives the card its own pick, or None: none again, as `actor` (HT-23: a card made from a request on another model).
/// Refuses a CLI that isn't in Settings → Coding CLIs and an effort its CLI doesn't take. Returns the pick as saved.
pub fn set_card(db: &Db, actor: &str, task_id: &str, line: Option<RunsOn>) -> Result<Option<RunsOn>> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let ident: String = c.query_row("SELECT identifier FROM tasks WHERE id=?1 AND deleted_at IS NULL", [task_id], |r| r.get(0))
            .optional()?.ok_or_else(|| Error::NotFound(format!("task {task_id}")))?;
        let line = match line {
            Some(l) => Some(clean_in(c, l, &ident, false)?),
            None => None,
        };
        let json = line.as_ref().map(serde_json::to_string).transpose()?;
        c.execute("UPDATE tasks SET runs_on_json=?2 WHERE id=?1", rusqlite::params![task_id, json])?;
        w.update("tasks", task_id, serde_json::json!({"runs_on": line}))?;
        Ok(line)
    })
}

/// The line `m` runs on when no card picks its own, for a run on a card of `project_id` (None: on no card): its own; on
/// Default the chief line for the Chief (the agent with Chat), the coordinators line for a Coordinator, else the
/// project's own line, else the agents' line.
pub fn agent_line(db: &Db, m: &Member, project_id: Option<&str>) -> Result<Resolved> {
    db.read(|c| agent_line_in(c, m, project_id))
}

/// `agent_line` on a connection that is open already.
pub(crate) fn agent_line_in(c: &Connection, m: &Member, project_id: Option<&str>) -> Result<Resolved> {
    if !m.runs_on_default {
        return Ok(Resolved::of(RunsOn::own(m), FROM_AGENT));
    }
    let d = defaults_in(c)?;
    if m.chat_enabled {
        return Ok(Resolved::of(d.chief, FROM_DEFAULT));
    }
    if m.coordinator_of.is_some() {
        return Ok(Resolved::of(d.coordinators, FROM_DEFAULT));
    }
    if let Some(p) = project_id
        && let Some(line) = project_in(c, p).ok().flatten()
    {
        return Ok(Resolved::of(line, FROM_PROJECT));
    }
    Ok(Resolved::of(d.agents, FROM_DEFAULT))
}

/// `m` as a run of it outside a card sees it (a chat turn, a board check, a look at a question): its `adapter`, `model` and
/// `effort` are those of its line (`agent_line`, on no card). Only for starting runs: its settings as saved are `m`.
pub fn effective(db: &Db, m: Member) -> Result<Member> {
    let line = agent_line(db, &m, None)?;
    Ok(with_line(m, &line))
}

/// `m` with the `adapter`, `model` and `effort` of `line`.
pub fn with_line(m: Member, line: &Resolved) -> Member {
    Member { adapter: Some(line.cli.clone()), model: line.model.clone(), effort: line.effort.clone(), ..m }
}

/// The agent `agent_id` (a team's agent that isn't deleted), on a connection that is open already.
fn member_in(c: &Connection, agent_id: &str) -> Result<Option<Member>> {
    Ok(c.query_row(&format!("{} WHERE a.id=?1 AND a.kind='agent' AND m.deleted_at IS NULL AND a.deleted_at IS NULL LIMIT 1", crate::team::MEMBER_SELECT),
                   [agent_id], crate::team::member_row).optional()?)
}

/// What the next run on the card `task_id` runs on (A10): the card's own pick, else the agent's own line, else the card's
/// project's line, else the agents' default (the Chief and a Coordinator on Default: their own line, `agent_line`). The
/// agent is `agent_id`, else the one Run would start (`workflow::run_agent`); with none, the card's pick, the project's
/// line or the agents' line.
pub fn resolve(db: &Db, task_id: &str, agent_id: Option<&str>) -> Result<Resolved> {
    db.read(|c| resolve_in(c, task_id, agent_id))
}

/// `resolve` on a connection that is open already.
pub fn resolve_in(c: &Connection, task_id: &str, agent_id: Option<&str>) -> Result<Resolved> {
    let (project, own) = card_in(c, task_id)?;
    if let Some(line) = own {
        return Ok(Resolved::of(line, FROM_CARD));
    }
    let agent = match agent_id {
        Some(a) => Some(a.to_string()),
        None => crate::workflow::run_agent_in(c, task_id)?.map(|(a, _)| a),
    };
    if let Some(m) = agent.as_deref().map(|a| member_in(c, a)).transpose()?.flatten() {
        return agent_line_in(c, &m, project.as_deref());
    }
    if let Some(line) = project.as_deref().and_then(|p| project_in(c, p).ok().flatten()) {
        return Ok(Resolved::of(line, FROM_PROJECT));
    }
    Ok(Resolved::of(defaults_in(c)?.agents, FROM_DEFAULT))
}

/// The line the agent `agent_id` runs on outside a card (a chat turn, a board check, a look at a question), as
/// `agent_line` with no project, on a connection that is open already. None: no such agent.
pub(crate) fn agent_id_line_in(c: &Connection, agent_id: &str) -> Result<Option<Resolved>> {
    member_in(c, agent_id)?.map(|m| agent_line_in(c, &m, None)).transpose()
}

/// What the Chief runs on: the Chief's line (`agent_line`); without a Chief, the chief line.
pub fn chief(db: &Db) -> Result<Resolved> {
    db.read(|c| match crate::team::chat_agent_in(c)? {
        Some(m) => agent_line_in(c, &m, None),
        None => Ok(Resolved::of(defaults_in(c)?.chief, FROM_DEFAULT)),
    })
}

/// HT-65: what the next answer in the chat `thread_id` runs on: the chat's own Runs on (`chat_threads.cli`, while that CLI
/// is still in Settings → Coding CLIs) with its agent's model and effort, else its agent's own line, else its default line
/// (the chief line for the Chief's chats, the coordinators line for a Coordinator's). The same line its turn starts on
/// (`chat::runs_on` with the agent as `effective` sees it).
pub fn thread(db: &Db, thread_id: &str) -> Result<RunsOn> {
    db.read(|c| {
        let (own, project): (Option<String>, Option<String>) = c.query_row(
            "SELECT cli, coordinator_of FROM chat_threads WHERE id=?1 AND deleted_at IS NULL", [thread_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?.ok_or_else(|| Error::NotFound(format!("chat {thread_id}")))?;
        let agent = match project.as_deref() {
            Some(p) => crate::coordinator::member_in(c, p)?,
            None => crate::team::chat_agent_in(c)?,
        };
        let line = match agent {
            Some(m) => agent_line_in(c, &m, None)?.line(),
            None => {
                let d = defaults_in(c)?;
                if project.is_some() { d.coordinators } else { d.chief }
            }
        };
        with_own_cli_in(c, own, line)
    })
}

/// `line` on a chat's own Runs on `own` (`chat_threads.cli`), while that CLI is still in Settings → Coding CLIs: its CLI
/// with the line's model and effort.
fn with_own_cli_in(c: &Connection, own: Option<String>, line: RunsOn) -> Result<RunsOn> {
    let own = own.map(|id| id.trim().to_string()).filter(|id| !id.is_empty());
    match own {
        Some(id) if clis::kind_in(c, &id)?.is_some() => Ok(RunsOn { cli: id, ..line }.tidy()),
        _ => Ok(line.tidy()),
    }
}

/// HT-59: how many Coordinators' next turns run on a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineCount {
    pub line: RunsOn,
    pub n: usize,
}

/// HT-59: what the Coordinators' next turns run on, for their pill under the chat's text box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinatorsLine {
    /// The line every Coordinator's next turn runs on; None when they differ. With no Coordinator: the coordinators line.
    pub line: Option<RunsOn>,
    /// How many run on each line, the line most run on first (the first Coordinator's line first when two tie).
    pub counts: Vec<LineCount>,
}

/// HT-59: what each Coordinator's next turn runs on, as `thread` gives it for its conversation: its conversation's own
/// Runs on with its line's model and effort, else its own line, else the coordinators line. Counts every Coordinator that
/// isn't deleted, archived projects' too (a pick puts them all on Default).
pub fn coordinators(db: &Db) -> Result<CoordinatorsLine> {
    db.read(|c| {
        let members: Vec<Member> = {
            let mut st = c.prepare(&format!(
                "{} WHERE a.kind='agent' AND g.coordinator_of IS NOT NULL AND m.deleted_at IS NULL AND a.deleted_at IS NULL
                  ORDER BY g.created_at, a.rowid", crate::team::MEMBER_SELECT))?;
            st.query_map([], crate::team::member_row)?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut counts: Vec<LineCount> = vec![];
        let mut seen = std::collections::HashSet::new();
        for m in members {
            // one agent may be in more than one team: count it once
            if !seen.insert(m.actor_id.clone()) {
                continue;
            }
            let Some(project) = m.coordinator_of.clone() else { continue };
            let own: Option<String> = c.query_row(
                "SELECT cli FROM chat_threads WHERE coordinator_of=?1 AND deleted_at IS NULL", [&project], |r| r.get(0))
                .optional()?.flatten();
            let line = with_own_cli_in(c, own, agent_line_in(c, &m, None)?.line())?;
            match counts.iter_mut().find(|x| x.line == line) {
                Some(x) => x.n += 1,
                None => counts.push(LineCount { line, n: 1 }),
            }
        }
        // stable: a tie keeps the first Coordinator's line first
        counts.sort_by_key(|x| std::cmp::Reverse(x.n));
        let line = match counts.as_slice() {
            [] => Some(defaults_in(c)?.coordinators),
            [one] => Some(one.line.clone()),
            _ => None,
        };
        Ok(CoordinatorsLine { line, counts })
    })
}

/// HT-59: the Coordinators' pill under the chat's text box. In one write, as `actor`: the coordinators line becomes `line`,
/// every Coordinator goes on Default, and each Coordinator's conversation's own Runs on is cleared, so every Coordinator's
/// next turn runs on `line` (one answering now finishes on the line it started on). Refuses what `set_chief` refuses, and
/// changes nothing then. Returns the line as saved.
pub fn set_coordinators(db: &Db, actor: &str, line: RunsOn) -> Result<RunsOn> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let line = clean_in(c, line, "Coordinators", true)?;
        let mut d = defaults_in(c)?;
        d.coordinators = line.clone();
        settings::set_in(w, KEY, &d)?;
        w.update("settings", KEY, serde_json::to_value(&d)?)?;
        let own: Vec<String> = {
            let mut st = w.conn().prepare("SELECT actor_id FROM agent_configs WHERE coordinator_of IS NOT NULL AND runs_on_default=0")?;
            st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let now = ids::now_ms();
        for id in own {
            w.conn().execute("UPDATE agent_configs SET runs_on_default=1, updated_at=?2, version=version+1 WHERE actor_id=?1",
                             rusqlite::params![id, now])?;
            w.update("agent_configs", &id, serde_json::json!({"runs_on_default": true}))?;
        }
        let threads: Vec<String> = {
            let mut st = w.conn().prepare("SELECT id FROM chat_threads WHERE coordinator_of IS NOT NULL AND cli IS NOT NULL")?;
            st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in threads {
            w.conn().execute("UPDATE chat_threads SET cli=NULL WHERE id=?1", [&id])?;
            w.update("chat_threads", &id, serde_json::json!({"cli": null}))?;
        }
        Ok(line)
    })
}

/// HT-71: the pill under a Coordinator's text box. In one write, as `actor`: the Coordinator of `project_id` gets `line` as
/// its own line (its Runs on, Model and Effort, off Default), or with None goes on Default (the coordinators line); its
/// conversation's own Runs on is cleared. Refuses, changing nothing, as `set_chief` does (a CLI not in Settings → Coding
/// CLIs or not Claude Code, an effort its CLI doesn't take), and a project without a Coordinator. Returns its line now.
pub fn set_coordinator(db: &Db, actor: &str, project_id: &str, line: Option<RunsOn>) -> Result<RunsOn> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let key: String = c.query_row("SELECT key FROM projects WHERE id=?1 AND deleted_at IS NULL", [project_id], |r| r.get(0))
            .optional()?.ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
        let m = crate::coordinator::member_in(c, project_id)?
            .ok_or_else(|| Error::NotFound(format!("{key} has no Coordinator")))?;
        let now = ids::now_ms();
        let saved = match line {
            Some(l) => {
                let l = clean_in(c, l, &format!("{key} Coordinator"), true)?;
                w.conn().execute("UPDATE agent_configs SET adapter=?2, model=?3, effort=?4, runs_on_default=0, updated_at=?5, version=version+1 WHERE actor_id=?1",
                                 rusqlite::params![m.actor_id, l.cli, l.model, l.effort, now])?;
                w.update("agent_configs", &m.actor_id, serde_json::json!({"adapter": l.cli, "model": l.model, "effort": l.effort, "runs_on_default": false}))?;
                l
            }
            None => {
                w.conn().execute("UPDATE agent_configs SET runs_on_default=1, updated_at=?2, version=version+1 WHERE actor_id=?1",
                                 rusqlite::params![m.actor_id, now])?;
                w.update("agent_configs", &m.actor_id, serde_json::json!({"runs_on_default": true}))?;
                defaults_in(w.conn())?.coordinators
            }
        };
        let threads: Vec<String> = {
            let mut st = w.conn().prepare("SELECT id FROM chat_threads WHERE coordinator_of=?1 AND cli IS NOT NULL")?;
            st.query_map([project_id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in threads {
            w.conn().execute("UPDATE chat_threads SET cli=NULL WHERE id=?1", [&id])?;
            w.update("chat_threads", &id, serde_json::json!({"cli": null}))?;
        }
        Ok(saved)
    })
}

/// HT-65: the pill under the chat's text box. In one write, as `actor`: the chief line becomes `line`, the Chief goes on
/// Default, and the main chat's own Runs on is cleared, so the Chief's next answer runs on `line`. Refuses, changing
/// nothing, a CLI that isn't in Settings → Coding CLIs, one that can't run the chat (`clis::chat_problem`'s words) and an
/// effort that CLI doesn't take. Returns the line as saved.
pub fn set_chief(db: &Db, actor: &str, line: RunsOn) -> Result<RunsOn> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        let line = clean_in(c, line, "The Chief", true)?;
        let mut d = defaults_in(c)?;
        d.chief = line.clone();
        settings::set_in(w, KEY, &d)?;
        w.update("settings", KEY, serde_json::to_value(&d)?)?;
        if let Some(m) = crate::team::chat_agent_in(w.conn())?
            && !m.runs_on_default
        {
            w.conn().execute("UPDATE agent_configs SET runs_on_default=1, updated_at=?2, version=version+1 WHERE actor_id=?1",
                             rusqlite::params![m.actor_id, ids::now_ms()])?;
            w.update("agent_configs", &m.actor_id, serde_json::json!({"runs_on_default": true}))?;
        }
        if let Some(main) = crate::chat::main_thread_in(w.conn())? {
            let n = w.conn().execute("UPDATE chat_threads SET cli=NULL WHERE id=?1 AND cli IS NOT NULL", [&main])?;
            if n > 0 {
                w.update("chat_threads", &main, serde_json::json!({"cli": null}))?;
            }
        }
        Ok(line)
    })
}

/// "Answer on another account" after a usage limit: the Chief's line moves to the CLI `cli`, its model and effort stay
/// (the chat is on Claude Code, whose accounts take the same ones). The Chief on Default (or no Chief): the chief line; on
/// its own line: its own Runs on. Refuses a CLI that isn't a Claude Code one in Settings → Coding CLIs. Returns the
/// Chief's line as it is now.
pub fn chief_moves_to(db: &Db, actor: &str, cli: &str) -> Result<Resolved> {
    db.write(Some(actor), |w| {
        let c = w.conn();
        match crate::team::chat_agent_in(c)? {
            Some(m) if !m.runs_on_default => {
                let line = clean_in(c, RunsOn { cli: cli.into(), ..RunsOn::own(&m) }, &m.name, true)?;
                c.execute("UPDATE agent_configs SET adapter=?2, updated_at=?3, version=version+1 WHERE actor_id=?1",
                          rusqlite::params![m.actor_id, line.cli, ids::now_ms()])?;
                w.update("agent_configs", &m.actor_id, serde_json::json!({"adapter": line.cli}))?;
                Ok(Resolved::of(line, FROM_AGENT))
            }
            _ => {
                let mut d = defaults_in(c)?;
                d.chief = clean_in(c, RunsOn { cli: cli.into(), ..d.chief }, "The Chief", true)?;
                settings::set_in(w, KEY, &d)?;
                w.update("settings", KEY, serde_json::to_value(&d)?)?;
                Ok(Resolved::of(d.chief, FROM_DEFAULT))
            }
        }
    })
}

/// The CLIs the three lines and the projects' own lines run on, as (the CLI's id, what runs on it: "The Chief",
/// "Coordinators", "Agents" or a project's key), for Settings → Coding CLIs, which keeps a CLI one of them uses.
pub fn users_of_clis(db: &Db) -> Result<Vec<(String, String)>> {
    db.read(|c| {
        let d = defaults_in(c)?;
        let mut out = vec![(d.chief.cli, "The Chief".to_string()), (d.coordinators.cli, "Coordinators".to_string()),
                           (d.agents.cli, "Agents".to_string())];
        let mut st = c.prepare("SELECT key, runs_on_json FROM projects WHERE deleted_at IS NULL AND runs_on_json IS NOT NULL ORDER BY key")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        out.extend(rows.into_iter().filter_map(|(key, raw)| parse(raw).map(|l| (l.cli, key))));
        Ok(out)
    })
}

/// Migration 0032's hook, once on upgrade: fills `runs_on_defaults` from what the agents run on now, and puts on Default
/// the agents whose own line is the same as their default's, so each runs on what it ran on before.
/// - The chief line: the Chief's own line (the built-in Claude Code without a Chief); the Chief goes on Default.
/// - The coordinators line: the same (HT-44 made each Coordinator on the Chief's line); a Coordinator still on it goes on
///   Default, one changed since keeps its own.
/// - The agents' line: the line most of the other agents have (the first made of those when two tie; the built-in Claude
///   Code without any); those on it go on Default, the others keep their own.
///
/// A new install has no agents yet: its lines are the built-in Claude Code until the seed sets them (`seed`).
pub(crate) fn upgrade(tx: &rusqlite::Transaction) -> rusqlite_migration::HookResult {
    struct Row { id: String, line: RunsOn, chat: bool, coordinator: bool }
    let rows: Vec<Row> = {
        let mut st = tx.prepare(
            "SELECT g.actor_id, g.adapter, g.model, g.effort, COALESCE(g.chat_enabled, 0), g.coordinator_of IS NOT NULL
               FROM agent_configs g JOIN actors a ON a.id = g.actor_id
              WHERE a.deleted_at IS NULL AND a.kind = 'agent'
              ORDER BY COALESCE(g.chat_enabled, 0) DESC, g.updated_at DESC, g.created_at, a.rowid")?;
        st.query_map([], |r| Ok(Row {
            id: r.get(0)?,
            line: RunsOn { cli: r.get::<_, Option<String>>(1)?.unwrap_or_default(), model: r.get(2)?, effort: r.get(3)? }.tidy(),
            chat: r.get::<_, i64>(4)? != 0, coordinator: r.get::<_, i64>(5)? != 0,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?
    };
    // The Chief: the agent with Chat most lately changed (`team::chat_agent`), the first row.
    let chief = rows.iter().find(|r| r.chat);
    let chief_line = chief.map(|r| r.line.clone()).unwrap_or_else(RunsOn::builtin);
    let board: Vec<&Row> = rows.iter().filter(|r| !r.chat && !r.coordinator).collect();
    // the board's agents in the order they were made, so the first made wins a tie
    let mut made: Vec<&Row> = board.clone();
    let order: std::collections::HashMap<String, i64> = {
        let mut st = tx.prepare("SELECT g.actor_id, g.created_at FROM agent_configs g")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
    };
    made.sort_by_key(|r| order.get(&r.id).copied().unwrap_or(i64::MAX));
    let mut counts: Vec<(RunsOn, usize)> = vec![];
    for r in &made {
        match counts.iter_mut().find(|(l, _)| *l == r.line) {
            Some((_, n)) => *n += 1,
            None => counts.push((r.line.clone(), 1)),
        }
    }
    let top = counts.iter().map(|(_, n)| *n).max().unwrap_or(0);
    let agents_line = counts.into_iter().find(|(_, n)| *n == top).map(|(l, _)| l).unwrap_or_else(RunsOn::builtin);
    let d = Defaults { chief: chief_line.clone(), coordinators: chief_line.clone(), agents: agents_line.clone() };
    let json = serde_json::to_string(&d).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    tx.execute("INSERT INTO settings(key, org_id, value_json, updated_at) VALUES (?1, '', ?2, ?3) ON CONFLICT(key, org_id) DO NOTHING",
               rusqlite::params![KEY, json, ids::now_ms()])?;
    let on_default = rows.iter().filter(|r| {
        if r.chat {
            chief.is_some_and(|c| c.id == r.id)
        } else if r.coordinator {
            r.line == d.coordinators
        } else {
            r.line == d.agents
        }
    });
    for r in on_default {
        tx.execute("UPDATE agent_configs SET runs_on_default = 1 WHERE actor_id = ?1", [&r.id])?;
    }
    Ok(())
}

// ---------- HT-23: another model for one request ----------

/// HT-23: the key in a chat message's meta that holds the picks sent with it: for each project named with @ whose pill was
/// changed, the line its cards run on (`{"runs_on_picks": {"<project id>": {"cli": …, "model": …, "effort": …}}}`). The
/// answer to that message (its turn) stamps it on the cards it makes for that project (`tasks::create_picked`), and a
/// hand-over to that project's Coordinator carries it to the Coordinator's turn. The next message has none.
pub const PICKS: &str = "runs_on_picks";

/// A pick as the text box sends it: the project, by its key (as an @ link names it) or its id, and the line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub project: String,
    pub runs_on: RunsOn,
}

/// The picks a message's `meta` carries (`PICKS`), by project id; none for a message without them. A line that can't be
/// read is left out.
pub fn picks_of(meta: Option<&serde_json::Value>) -> std::collections::HashMap<String, RunsOn> {
    meta.and_then(|m| m.get(PICKS)).and_then(serde_json::Value::as_object).map(|o| {
        o.iter().filter_map(|(p, v)| serde_json::from_value::<RunsOn>(v.clone()).ok().map(|l| (p.clone(), l.tidy()))).collect()
    }).unwrap_or_default()
}

/// `meta` with `picks` (by project id) under `PICKS`; `meta` as it is when there are none. A meta that isn't an object
/// becomes one.
pub fn with_picks(meta: Option<serde_json::Value>, picks: &std::collections::HashMap<String, RunsOn>) -> Option<serde_json::Value> {
    if picks.is_empty() {
        return meta;
    }
    let mut o = meta.and_then(|m| m.as_object().cloned()).unwrap_or_default();
    o.insert(PICKS.into(), serde_json::to_value(picks).unwrap_or_default());
    Some(serde_json::Value::Object(o))
}

/// The picks sent with a message, checked before anything is saved: each project named by its key or id (an archived one
/// too, which refuses work later itself), its line one `set_card` takes (a CLI in Settings → Coding CLIs, an effort that CLI
/// takes). By project id; a project picked twice keeps the last. Refused, naming the project, when one isn't right.
pub fn check_picks(db: &Db, picks: Vec<Pick>) -> Result<std::collections::HashMap<String, RunsOn>> {
    if picks.is_empty() {
        return Ok(Default::default());
    }
    db.read(|c| {
        let mut out = std::collections::HashMap::new();
        for p in picks {
            let name = p.project.trim();
            let (id, key): (String, String) = c.query_row(
                "SELECT id, key FROM projects WHERE (id=?1 OR key=upper(?1)) AND deleted_at IS NULL ORDER BY id=?1 DESC LIMIT 1", [name],
                |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?.ok_or_else(|| Error::NotFound(format!("project {name}")))?;
            out.insert(id, clean_in(c, p.runs_on, &key, false)?);
        }
        Ok(out)
    })
}

/// HT-23: gives the card `task_id` the pick `line` in the write `w` under way, as `set_card` does: the card made with it
/// (`tasks::create_picked`) never runs without it. `ident` names the card in a refusal.
pub(crate) fn stamp_in(w: &crate::db::Writer, task_id: &str, ident: &str, line: RunsOn) -> Result<RunsOn> {
    let line = clean_in(w.conn(), line, ident, false)?;
    w.conn().execute("UPDATE tasks SET runs_on_json=?2 WHERE id=?1", rusqlite::params![task_id, serde_json::to_string(&line)?])?;
    w.update("tasks", task_id, serde_json::json!({"runs_on": line}))?;
    Ok(line)
}
