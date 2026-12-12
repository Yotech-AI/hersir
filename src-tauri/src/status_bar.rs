//! HT-25: the status bar on top of the chat. One chip per project: what runs there now, on which CLI, model and effort,
//! since when and on how many cards, and what of it waits for you.
//!
//! - `asks`: something of the project waits for your answer (what the Chief asked about its cards, HT-7);
//! - `hold`: one of its cards is on hold for you (`tasks::needs_you`);
//! - `working`: a builder runs on one of its cards; `testing`: only the QA Agent does;
//! - `review`: cards wait for your review (`tasks::needs_you`, Review or Deploy);
//! - `idle`: none of these.
//!
//! In that order: asks, hold, working and testing (the longest running first), review, idle. The CLI and model are those
//! of the live runs (`runs.adapter`, `runs.model`), the effort their agents'; when they differ, those most runs use.
//! `waiting` counts the Chief's items about the project's cards and its cards in `tasks::needs_you` (HT-12 makes it
//! the entries of `waiting()`). The UI reads it again on the notices the board uses ("runs", "tasks", …).
use std::collections::{HashMap, HashSet};

use gizai_core::model::{Project, Task};
use gizai_core::{chat as core_chat, clis, projects, tasks, team};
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
    /// Its cards in Review or Deploy waiting for you.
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
/// name). Pure, so tests can give it any state.
pub fn build(projects: &[Project], runs: &[RunLine], waits: &HashMap<String, Waits>, clis: &[clis::Cli]) -> Vec<ProjectStatus> {
    let mut out: Vec<ProjectStatus> = projects.iter().filter(|p| p.status != "done" && p.status != "archived").map(|p| {
        let mine: Vec<&RunLine> = runs.iter().filter(|r| r.project_id == p.id).collect();
        let w = waits.get(&p.id).cloned().unwrap_or_default();
        let cards: HashSet<&str> = mine.iter().map(|r| r.task_id.as_str()).collect();
        let builder = mine.iter().any(|r| r.role != "qa");
        let state = if w.asks > 0 { "asks" } else if w.held > 0 { "hold" } else if builder { "working" }
            else if !mine.is_empty() { "testing" } else if w.review > 0 { "review" } else { "idle" };
        let adapter = most(mine.iter().map(|r| Some(r.adapter.as_deref().filter(|a| !a.is_empty()).unwrap_or(clis::CLAUDE_CODE))));
        let cli = adapter.as_deref().map(|a| clis.iter().find(|c| c.id == a).cloned()
            .unwrap_or_else(|| clis::Cli { id: a.into(), name: a.into(), kind: "other".into(), ..Default::default() }));
        ProjectStatus {
            project: ProjectRef { id: p.id.clone(), name: p.name.clone(), color: p.color.clone().filter(|c| !c.is_empty()) },
            state: state.into(),
            cli_kind: cli.as_ref().map(|c| c.kind.clone()),
            account: cli.as_ref().map(|c| c.name.clone()),
            model: most(mine.iter().map(|r| r.model.as_deref())),
            effort: most(mine.iter().map(|r| r.effort.as_deref())),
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

/// What waits for you per project: the Chief's waiting items about its cards (an item about cards of two projects counts
/// in both) and its cards in `tasks::needs_you`.
fn waits(st: &AppState) -> Result<HashMap<String, Waits>, String> {
    let needs: Vec<Task> = tasks::needs_you(&st.db, &st.you_id).map_err(|e| e.to_string())?;
    let mut out: HashMap<String, Waits> = HashMap::new();
    for t in &needs {
        let Some(p) = &t.project_id else { continue };
        let w = out.entry(p.clone()).or_default();
        if t.hold.is_some() { w.held += 1 } else { w.review += 1 }
    }
    let items = core_chat::waiting_items(&st.db).map_err(|e| e.to_string())?;
    let ids: HashSet<&str> = items.iter().flat_map(|i| i.ask.task_ids.iter().map(String::as_str)).collect();
    let project_of = projects_of(st, &ids.into_iter().map(String::from).collect::<Vec<_>>())?;
    for i in &items {
        let ps: HashSet<&String> = i.ask.task_ids.iter().filter_map(|t| project_of.get(t)).collect();
        for p in ps {
            out.entry(p.clone()).or_default().asks += 1;
        }
    }
    Ok(out)
}

/// The project of each of these cards (archived ones too).
fn projects_of(st: &AppState, cards: &[String]) -> Result<HashMap<String, String>, String> {
    if cards.is_empty() {
        return Ok(HashMap::new());
    }
    st.db.read(|c| {
        let mut q = c.prepare_cached("SELECT project_id FROM tasks WHERE id = ?1")?;
        let mut out = HashMap::new();
        for id in cards {
            if let Ok(Some(p)) = q.query_row([id], |r| r.get::<_, Option<String>>(0)) {
                out.insert(id.clone(), p);
            }
        }
        Ok(out)
    }).map_err(|e| e.to_string())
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
            out.push(RunLine { project_id: project, task_id: task.clone(), role, adapter, model, effort, since_ms: None });
        }
        Ok(())
    }).map_err(|e| e.to_string())?;
    Ok(out)
}

/// The bar as it is now.
pub fn status_bar(st: &AppState) -> Result<Vec<ProjectStatus>, String> {
    let list = projects::list(&st.db).map_err(|e| e.to_string())?;
    let runs = run_lines(st)?;
    let waits = waits(st)?;
    let clis = clis::list(&st.db).map_err(|e| e.to_string())?;
    Ok(build(&list, &runs, &waits, &clis))
}
