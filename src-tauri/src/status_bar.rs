//! HT-25: the status bar on top of the chat. One chip per project: what runs there now, on which CLI, model and effort,
//! since when and on how many cards, and what of it waits for you.
//!
//! - `asks`: something of the project waits for your answer (what the Chief asked about its cards, HT-7);
//! - `hold`: one of its cards is on hold for you (`tasks::needs_you`);
//! - `working`: a builder runs on one of its cards, or HT-45 its Coordinator answers in its own thread; `testing`: only the
//!   QA Agent does;
//! - `review`: cards wait for your review (`tasks::needs_you`: in Review unless another person has it, while its pull
//!   request isn't merged or closed; HT-93: never in Deploy);
//! - `idle`: none of these.
//!
//! In that order: asks, hold, working and testing (the longest running first), review, idle. The CLI and model are those
//! of the live runs (`runs.adapter`, `runs.model`), the effort that of the line they run on (HT-22, `runs_on::resolve`);
//! when they differ, those most runs use. HT-22: a project without a live run shows its own line (Settings → Defaults →
//! Per project), else the agents' default.
//! `waiting` counts the project's entries of `waiting()` (HT-12, `waiting.rs`): what the Chief asks about its cards and
//! its cards in `tasks::needs_you`. The UI reads it again on the notices the board uses ("runs", "tasks", …).
use std::collections::{HashMap, HashSet};

use gizai_core::model::Project;
use gizai_core::{clis, projects, team};
use serde::Serialize;

use crate::AppState;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStatus {
    pub project: ProjectRef,
    /// asks | hold | working | testing | review | idle
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cli_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The start of the oldest live run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_ms: Option<i64>,
    /// Cards with a live or starting run.
    pub active_cards: i64,
    /// What waits for you in this project.
    pub waiting: i64,
}

/// A live or starting run, as the bar needs it.
#[derive(Debug, Clone, Default)]
pub struct RunLine {
    pub project_id: String,
    pub task_id: String,
    /// Its role: "qa" for the QA Agent.
    pub role: String,
    /// The CLI's id (Settings → Coding CLIs).
    pub adapter: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// When it started; None for a run that is still starting.
    pub since_ms: Option<i64>,
}

/// What waits for you, per project.
#[derive(Debug, Clone, Default)]
pub struct Waits {
    /// The Chief's items about the project's cards.
    pub asks: i64,
    /// Its cards on hold for you.
    pub held: i64,
    /// Its cards in Review waiting for your review.
    pub review: i64,
}

/// The order of the states: asks, hold, working and testing, review, idle.
fn rank(state: &str) -> u8 {
    match state {
        "asks" => 0,
        "hold" => 1,
        "working" | "testing" => 2,
        "review" => 3,
        _ => 4,
    }
}

/// The value most of `values` have (the first of those when two tie); None when none has one.
fn most<'a>(values: impl Iterator<Item = Option<&'a str>>) -> Option<String> {
    let mut counts: Vec<(&str, usize)> = vec![];
    for v in values.flatten().filter(|v| !v.trim().is_empty()) {
        match counts.iter_mut().find(|(x, _)| *x == v) {
            Some((_, n)) => *n += 1,
            None => counts.push((v, 1)),
        }
    }
    let top = counts.iter().map(|(_, n)| *n).max()?;
    counts.into_iter().find(|(_, n)| *n == top).map(|(v, _)| v.to_string())
}

/// The bar from its parts: the projects, the live and starting runs, what waits per project, and the CLIs (id → kind and
/// name). Pure, so tests can give it any state. A project without a live run shows its own line (`Project::runs_on`), else
/// none: `build_with` gives the agents' default too.
pub fn build(projects: &[Project], runs: &[RunLine], waits: &HashMap<String, Waits>, clis: &[clis::Cli]) -> Vec<ProjectStatus> {
    build_with(projects, runs, waits, clis, None)
}

/// `build`, with `agents` (the agents' default of Settings → Defaults) for a project without a live run or a line of its own.
pub fn build_with(projects: &[Project], runs: &[RunLine], waits: &HashMap<String, Waits>, clis: &[clis::Cli],
                  agents: Option<&gizai_core::runs_on::RunsOn>) -> Vec<ProjectStatus> {
    let cli_of = |a: &str| clis.iter().find(|c| c.id == a).cloned()
        .unwrap_or_else(|| clis::Cli { id: a.into(), name: a.into(), kind: "other".into(), ..Default::default() });
    let mut out: Vec<ProjectStatus> = projects.iter().filter(|p| p.status != "done" && p.status != "archived").map(|p| {
        let mine: Vec<&RunLine> = runs.iter().filter(|r| r.project_id == p.id).collect();
        let w = waits.get(&p.id).cloned().unwrap_or_default();
        // HT-45: a Coordinator's turn is on no card
        let cards: HashSet<&str> = mine.iter().map(|r| r.task_id.as_str()).filter(|t| !t.is_empty()).collect();
        let builder = mine.iter().any(|r| r.role != "qa");
        let state = if w.asks > 0 { "asks" } else if w.held > 0 { "hold" } else if builder { "working" }
            else if !mine.is_empty() { "testing" } else if w.review > 0 { "review" } else { "idle" };
        let adapter = most(mine.iter().map(|r| Some(r.adapter.as_deref().filter(|a| !a.is_empty()).unwrap_or(clis::CLAUDE_CODE))));
        let (cli, model, effort) = if mine.is_empty() {
            // HT-22: no live run: the project's own line, else the agents' default
            match p.runs_on.as_ref().or(agents) {
                Some(line) => (Some(cli_of(&line.cli)), line.model.clone(), line.effort.clone()),
                None => (None, None, None),
            }
        } else {
            (adapter.as_deref().map(cli_of), most(mine.iter().map(|r| r.model.as_deref())), most(mine.iter().map(|r| r.effort.as_deref())))
        };
        ProjectStatus {
            project: ProjectRef { id: p.id.clone(), name: p.name.clone(), color: p.color.clone().filter(|c| !c.is_empty()) },
            state: state.into(),
            cli_kind: cli.as_ref().map(|c| c.kind.clone()),
            account: cli.as_ref().map(|c| c.name.clone()),
            model,
            effort,
            since_ms: mine.iter().filter_map(|r| r.since_ms).min(),
            active_cards: cards.len() as i64,
            waiting: w.asks + w.held + w.review,
        }
    }).collect();
    // stable: projects of one rank keep the list's order (the newest project first), running ones the longest running first
    out.sort_by(|a, b| rank(&a.state).cmp(&rank(&b.state))
        .then_with(|| if rank(&a.state) == 2 { a.since_ms.unwrap_or(i64::MAX).cmp(&b.since_ms.unwrap_or(i64::MAX)) } else { std::cmp::Ordering::Equal }));
    out
}

/// What waits for you per project (HT-12): the project's entries of `waiting()` (`waiting::entries`; an item of the
/// Chief's counts in the project of the first card it is about).
fn waits(st: &AppState) -> Result<HashMap<String, Waits>, String> {
    Ok(crate::waiting::per_project(&crate::waiting::entries(st, false)?))
}

/// The live runs (`runs::live`) and the starting ones (`runs::starting_runs`) with their project, role, CLI, model and effort.
fn run_lines(st: &AppState) -> Result<Vec<RunLine>, String> {
    let live = crate::runs::live(st);
    let starting = crate::runs::starting_runs(st);
    if live.is_empty() && starting.is_empty() {
        return Ok(vec![]);
    }
    let roles: HashMap<String, (String, Option<String>)> = team::all_agents(&st.db).map_err(|e| e.to_string())?.into_iter()
        .map(|(_, m)| (m.actor_id.clone(), (m.role_key.clone(), m.effort.clone()))).collect();
    let mut out = vec![];
    st.db.read(|c| {
        let mut q = c.prepare_cached(
            "SELECT t.project_id, r.role_key, r.adapter, r.model, COALESCE(r.started_at, r.created_at)
               FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = ?1")?;
        for l in &live {
            let row = q.query_row([&l.run_id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?,
                                                       r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, i64>(4)?)));
            let Ok((Some(project), role, adapter, model, since)) = row else { continue };
            let (agent_role, effort) = roles.get(&l.agent_id).cloned().unwrap_or_default();
            // HT-22: the effort of the line the run is on
            let effort = gizai_core::runs_on::resolve_in(c, &l.task_id, Some(&l.agent_id)).ok().map(|r| r.effort).unwrap_or(effort);
            out.push(RunLine { project_id: project, task_id: l.task_id.clone(), role: role.unwrap_or(agent_role), adapter, model, effort,
                               since_ms: Some(since) });
        }
        let mut card = c.prepare_cached(
            "SELECT t.project_id, g.adapter, g.model FROM tasks t LEFT JOIN agent_configs g ON g.actor_id = ?2 WHERE t.id = ?1")?;
        for (task, agent) in &starting {
            if live.iter().any(|l| &l.task_id == task) {
                continue;
            }
            let row = card.query_row([task, agent], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)));
            let Ok((Some(project), adapter, model)) = row else { continue };
            let (role, effort) = roles.get(agent).cloned().unwrap_or_default();
            // HT-22: the line it starts on (`runs_on::resolve`)
            let (adapter, model, effort) = match gizai_core::runs_on::resolve_in(c, task, Some(agent)) {
                Ok(r) => (Some(r.cli), r.model, r.effort),
                Err(_) => (adapter, model, effort),
            };
            out.push(RunLine { project_id: project, task_id: task.clone(), role, adapter, model, effort, since_ms: None });
        }
        Ok(())
    }).map_err(|e| e.to_string())?;
    Ok(out)
}

/// HT-45: the turns of the projects' Coordinators under way in their own threads (`chat::live_threads`), as a line each: its
/// project counts as working while one runs (also while it starts), on the CLI and model of its run (else its agent's), with
/// its agent's effort. On no card (`task_id` empty), so it adds none to the project's cards.
fn coordinator_lines(st: &AppState) -> Vec<RunLine> {
    let mut out = vec![];
    for (thread, run) in crate::chat::live_threads(st) {
        let Ok(Some(project)) = gizai_core::coordinator::thread_project(&st.db, &thread) else { continue };
        // HT-22: on its line (`runs_on::effective`: on Default the coordinators line)
        let agent = gizai_core::coordinator::of(&st.db, &project).ok().flatten().and_then(|a| gizai_core::runs_on::effective(&st.db, a).ok());
        let row: Option<(Option<String>, Option<String>, i64)> = (!run.is_empty()).then(|| st.db.read(|c| Ok(c.query_row(
            "SELECT adapter, model, COALESCE(started_at, created_at) FROM runs WHERE id = ?1", [&run],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok())).ok().flatten()).flatten();
        let (adapter, model, since) = match row {
            Some((a, m, s)) => (a, m, Some(s)),
            None => (None, None, None),
        };
        out.push(RunLine {
            project_id: project,
            task_id: String::new(),
            role: gizai_core::coordinator::ROLE.into(),
            adapter: adapter.or_else(|| agent.as_ref().and_then(|a| a.adapter.clone())),
            model: model.or_else(|| agent.as_ref().and_then(|a| a.model.clone())),
            effort: agent.and_then(|a| a.effort),
            since_ms: since,
        });
    }
    out
}

/// The bar as it is now.
pub fn status_bar(st: &AppState) -> Result<Vec<ProjectStatus>, String> {
    let list = projects::list(&st.db).map_err(|e| e.to_string())?;
    let mut runs = run_lines(st)?;
    runs.extend(coordinator_lines(st));
    let waits = waits(st)?;
    let clis = clis::list(&st.db).map_err(|e| e.to_string())?;
    let agents = gizai_core::runs_on::defaults(&st.db).map_err(|e| e.to_string())?.agents;
    Ok(build_with(&list, &runs, &waits, &clis, Some(&agents)))
}
