//! HT-30: show_progress, the Chief's read tool for "how far is this project?". Its result is what the chat shows as the
//! progress block under the answer (src/components/chat/ProgressBlock.tsx, Figma frame 27), and it is saved with the
//! answer, so an old answer's block keeps the numbers of its moment (`at`).
//!
//! - `columns`: the project's cards per column, furthest along first (Done, Deploy, Review, Testing, In progress, To do,
//!   Backlog as the board names them), each column with cards once; cancelled and archived cards are left out, so the
//!   columns add up to `open` plus `done`.
//! - `running`: the cards an agent runs on now (live runs), the longest running first (at most `RUNNING_MAX`;
//!   `running_count` says how many): the agent, its role, the newest
//!   step of its run ("Edit: src/checkout/Shipping.tsx") and its minutes.
//! - `state`: working while a builder runs on one of its cards, testing while only QA does, else idle; `minutes` since the
//!   oldest of those runs started. `cli`, `model` and `effort`: those most of the live runs use.
//! - `tokens_today`: the tokens (input with cache, and output) of the runs on its cards that started today (UTC, as the
//!   Usage page's Today); `sent_back_today`: the cards QA sent back today (a run that ended qa_fail); `waiting`: what of
//!   it waits for the user, as `tasks::needs_you` picks it (its cards on hold for them; HT-83: every card in Review
//!   unless another person reviews it, HT-93: while its pull request isn't merged or closed, and none in Deploy), and what
//!   the Chief asked them about its cards.
use std::collections::{HashMap, HashSet};

use gizai_core::model::{Task, TaskFilter};
use gizai_core::{chat as core_chat, clis, ids, tasks, team, usage};
use serde_json::{Value, json};

use super::{Args, Cx, err, resolve};

/// show_progress's definition: only reads (`super::tool` marks it).
pub(super) const DESCRIPTION: &str = "How far a project is now, for the user: its cards per column (furthest along first; \
    cancelled and archived left out), the cards an agent runs on now (agent, newest step, minutes), today's tokens, how many cards QA \
    sent back today and how many things wait for the user. Use it when the user asks how far a project is. Hersir shows the result \
    as a block under your answer: don't repeat its numbers, say in a sentence or two what stands out.";

/// A column with cards, as the block's strip and legend show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnCount {
    pub name: String,
    pub category: String,
    pub cards: i64,
}

/// The project's cards per column, furthest along first: `cards` come in the board's order (`tasks::list`, by column),
/// so the columns are taken in that order and turned round. Cancelled and archived cards are left out.
pub fn columns(cards: &[Task]) -> Vec<ColumnCount> {
    let mut out: Vec<(String, ColumnCount)> = vec![];
    for t in cards.iter().filter(|t| t.archived_at.is_none() && t.state_category != "cancelled") {
        match out.iter_mut().find(|(id, _)| *id == t.state_id) {
            Some((_, c)) => c.cards += 1,
            None => out.push((t.state_id.clone(), ColumnCount { name: t.state_name.clone(), category: t.state_category.clone(), cards: 1 })),
        }
    }
    out.into_iter().rev().map(|(_, c)| c).collect()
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

/// The running cards the result lists (`running_count` says how many run): with the rest, it stays well under the 4000
/// characters a chat keeps of a tool's result (`chat::MAX_TOOL_RESULT`), so the block always has whole JSON.
pub const RUNNING_MAX: usize = 8;
/// A step's text and a card's title, at most this many characters.
const STEP_MAX: usize = 100;

/// At most `n` characters, never splitting one.
fn cut(text: &str, n: usize) -> String {
    match text.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

/// Whole minutes from `since` to `now`, at least 0.
fn minutes(since: i64, now: i64) -> i64 {
    ((now - since) / 60_000).max(0)
}

/// A live run on one of the project's cards.
struct Running {
    card: Task,
    agent: String,
    role: String,
    adapter: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    since: i64,
    step: Option<String>,
}

pub(super) fn show_progress(cx: &Cx, a: &Args) -> Result<Value, String> {
    let p = resolve::project(cx, &a.req("project")?)?;
    let db = cx.db();
    let now = ids::now_ms();
    let cards = tasks::list(db, &TaskFilter { project_id: Some(p.id.clone()), open_only: false }).map_err(err)?;
    let cols = columns(&cards);
    let done: i64 = cols.iter().filter(|c| c.category == "done").map(|c| c.cards).sum();
    let open: i64 = cols.iter().filter(|c| c.category != "done").map(|c| c.cards).sum();

    // the live runs on its cards, the longest running first
    let by_id: HashMap<&str, &Task> = cards.iter().map(|t| (t.id.as_str(), t)).collect();
    let agents: HashMap<String, team::Member> = team::all_agents(db).map_err(err)?.into_iter()
        .map(|(_, m)| (m.actor_id.clone(), m)).collect();
    let mut running: Vec<Running> = vec![];
    for l in crate::runs::live(cx.st) {
        let Some(card) = by_id.get(l.task_id.as_str()) else { continue };
        let row = db.read(|c| Ok(c.query_row("SELECT role_key, adapter, model, COALESCE(started_at, created_at) FROM runs WHERE id = ?1",
            [&l.run_id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?,
                                 r.get::<_, i64>(3)?)))?));
        let Ok((role, adapter, model, since)) = row else { continue };
        let agent = agents.get(&l.agent_id);
        running.push(Running {
            card: (*card).clone(),
            agent: agent.map(|m| m.name.clone()).unwrap_or_default(),
            role: role.or_else(|| agent.map(|m| m.role_key.clone())).unwrap_or_default(),
            adapter: adapter.filter(|a| !a.is_empty()),
            model: model.filter(|m| !m.is_empty()),
            // HT-22: the effort of the line its run is on (`runs_on::resolve`)
            effort: gizai_core::runs_on::resolve(db, &l.task_id, Some(&l.agent_id)).ok().and_then(|r| r.effort)
                .or_else(|| agent.and_then(|m| m.effort.clone())).filter(|e| !e.is_empty()),
            since,
            step: crate::runs::latest_step(cx.st, &l.run_id),
        });
    }
    running.sort_by_key(|r| r.since);
    let state = if running.iter().any(|r| r.role != "qa") { "working" } else if !running.is_empty() { "testing" } else { "idle" };
    let adapter = most(running.iter().map(|r| Some(r.adapter.as_deref().unwrap_or(clis::CLAUDE_CODE))));
    let cli = match adapter {
        Some(id) => {
            let found = clis::list(db).map_err(err)?.into_iter().find(|c| c.id == id);
            Some(match found {
                Some(c) => json!({"kind": c.kind, "name": c.name}),
                None => json!({"kind": "other", "name": id}),
            })
        }
        None => None,
    };

    // today's tokens and the cards QA sent back today, over its cards
    let (today, _) = usage::period_range("today", now).map_err(err)?;
    let (tokens_today, sent_back_today) = db.read(|c| {
        let tokens: i64 = c.query_row(
            "SELECT COALESCE(SUM(COALESCE(r.input_tokens, 0) + COALESCE(r.output_tokens, 0)), 0) FROM runs r JOIN tasks t ON t.id = r.task_id
              WHERE t.project_id = ?1 AND r.deleted_at IS NULL AND COALESCE(r.started_at, r.created_at) >= ?2",
            rusqlite::params![p.id, today], |r| r.get(0))?;
        let back: i64 = c.query_row(
            "SELECT COUNT(DISTINCT r.task_id) FROM runs r JOIN tasks t ON t.id = r.task_id
              WHERE t.project_id = ?1 AND r.deleted_at IS NULL AND r.outcome = 'qa_fail' AND COALESCE(r.ended_at, r.updated_at) >= ?2",
            rusqlite::params![p.id, today], |r| r.get(0))?;
        Ok((tokens, back))
    }).map_err(err)?;

    // what of it waits for the user: its cards in needs_you, and what the Chief asked them about its cards
    let mine: HashSet<&str> = cards.iter().map(|t| t.id.as_str()).collect();
    let held = tasks::needs_you(db, &cx.st.you_id).map_err(err)?.into_iter().filter(|t| t.project_id.as_deref() == Some(&p.id)).count();
    let asked = core_chat::waiting_items(db).map_err(err)?.into_iter()
        .filter(|i| i.ask.task_ids.iter().any(|t| mine.contains(t.as_str()))).count();

    Ok(json!({
        "project": {"id": p.id, "key": p.key, "name": p.name, "color": p.color.filter(|c| !c.is_empty())},
        "at": now,
        "state": state,
        "minutes": running.first().map(|r| minutes(r.since, now)),
        "cli": cli,
        "model": most(running.iter().map(|r| r.model.as_deref())),
        "effort": most(running.iter().map(|r| r.effort.as_deref())),
        "columns": cols.iter().map(|c| json!({"name": c.name, "category": c.category, "cards": c.cards})).collect::<Vec<_>>(),
        "open": open,
        "done": done,
        "running_count": running.len(),
        "running": running.iter().take(RUNNING_MAX).map(|r| json!({
            "task": r.card.identifier, "title": cut(&r.card.title, STEP_MAX), "column": r.card.state_name, "agent": r.agent, "role": r.role,
            "step": r.step.as_deref().map(|s| cut(s, STEP_MAX)), "minutes": minutes(r.since, now),
        })).collect::<Vec<_>>(),
        "tokens_today": tokens_today,
        "sent_back_today": sent_back_today,
        "waiting": held + asked,
    }))
}
