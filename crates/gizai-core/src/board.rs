//! The Chief's board check, in code (no model): what on the board needs attention. Answered cards (a person's
//! comment after a "needs a decision" hold), other held cards, cards in an Auto column no agent will start (with why)
//! and cards in In progress whose run stopped part-way. Only To do, In progress and Testing count (cards in a Manual
//! column wait for Run by design), and paused, done and archived projects are left out. The Chief's scheduled check and
//! the `check_board` tool both use it, so they see the same thing. A card whose question is with the Chief (GA-70,
//! `questions`) is left out, and so is one whose question it escalated to the user, until they answer on the card.
//!
//! What each check saw is kept on its run (`runs.findings_json`): a finding is new when the Chief hasn't seen it
//! yet, or its card changed since (a comment, a run, a move, the hold), not counting the Chief's own changes.
//!
//! HT-47: on the heartbeat each project's Coordinator checks its own project's findings (`Finding::project_id`), in its own
//! thread (`create_run_in`): what it saw is kept on its own check runs, so a finding is new per project, and no Coordinator's
//! own changes count either.
//!
//! HT-64: Hersir looks every minute, and wakes a project's Coordinator once its new findings have settled (`Burst`). A card in
//! Review counts too while a refused merge holds it (`model::HOLD_MERGE_REFUSED`), and a check's message says which cards
//! reached Review, Deploy or Done since the Coordinator's last check (`reached`), which alone start no check.
//!
//! HT-110: CI running is never a reason to wake. A card in Review the Coordinator may merge isn't offered while the checks on its
//! pull request run (`Context::ci`, from the app's pull request check); when they end, the check notes it on the card
//! (`pulls::note_checks`), so its finding is new once, and says how they ended. A merge that had to wait no longer offers the card
//! again. A project with open findings, or with a QA-passed card whose CI has run that long (`long_ci`), whose Coordinator had no
//! check for `SAFETY_CHECK_MS` gets one quiet check (`safety_due`), once per quiet spell. A check's message lists the pull request
//! events since the last one (`pull_events`). What goes on by itself wakes no one (a run that moves a card on, a QA fail that sends
//! it back to its builder, a hold taken off, a column move): the next check's message lists it (`card_changes`).
use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::{Error, Result, builds_on, ids, runs, team, workflow};

/// An agent with a free slot takes a waiting card within this long (the queue pulls every minute).
pub const FREE_SLOT_GRACE_MS: i64 = 2 * 60_000;
/// "Runs at once" (Settings) full for this long is a finding, and so is a card held up this long by its project's Test
/// runs at once (GA-212).
pub const RUNS_FULL_MS: i64 = 60 * 60_000;
/// Failed checks in a row that pause the check.
pub const MAX_CHECK_FAILURES: i64 = 3;
/// Why a cancelled run ended when Hersir quit (the app's `STOPPED_BY_QUIT`), then what runs said before the rename
/// (GA-232): their rows keep it, such as the runs an update's quit stopped.
const STOPPED_BY_QUIT: [&str; 2] = ["Stopped because Hersir quit.", "Stopped because Gizai quit."];

/// Whether a cancelled run's error says it stopped because the app quit.
fn stopped_by_quit(error: Option<&str>) -> bool {
    error.is_some_and(|e| STOPPED_BY_QUIT.contains(&e))
}

/// What the check needs to know beyond the database.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub now: i64,
    /// Agents whose pull is paused (after a start that couldn't work or a failed run), with why.
    pub pull_paused: HashMap<String, String>,
    /// Settings → agents paused.
    pub agents_paused: bool,
    /// Settings → Runs at once.
    pub max_concurrent: i64,
    /// The Chief: its own comments and changes don't make a finding new.
    pub lead_id: Option<String>,
    /// GA-202: since when no run starts for want of memory, and why ("Waiting for memory: …", Settings → Runs → Memory for
    /// agent runs). Meanwhile a free slot isn't a finding; after an hour the wait is.
    pub memory_wait: Option<(i64, String)>,
    /// GA-369: since when the queue has held cards because this computer is busy, and why ("Waiting: this computer is
    /// busy (…)"). Meanwhile a free slot isn't a finding; after an hour the wait is.
    pub busy_wait: Option<(i64, String)>,
    /// HT-110: per card (its id), how the checks on its open pull request stand, as Hersir's pull request check last saw them. A
    /// card in Review the Coordinator may merge isn't offered while they run (`Ci::running`); a card without one is offered as
    /// before.
    pub ci: HashMap<String, Ci>,
}

/// HT-110: how the checks on a card's open pull request stand, as Hersir's pull request check last saw them (`Context::ci`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ci {
    /// The pull request's number.
    pub number: u64,
    /// Its checks still run, or haven't started or settled on GitHub yet: its card isn't offered for a merge.
    pub running: bool,
    /// How they ended, once they did.
    pub ended: Option<CiEnd>,
    /// Since when its checks run (Unix ms), as the pull request check first saw them run (a job that waits for a runner counts):
    /// after `SAFETY_CHECK_MS` its project gets a safety check (`long_ci`). None while they don't run, or only settle.
    pub running_since: Option<i64>,
}

/// HT-110: how the checks on a pull request ended.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CiEnd {
    /// passed, failed or cancelled (a check was cancelled, like a job no runner picked up, and none failed).
    pub result: String,
    /// The checks that failed or were cancelled, as GitHub names them ("CI / macos-15"); empty when they passed.
    pub checks: Vec<String>,
}

impl CiEnd {
    /// "CI on pull request #459 passed", "CI on pull request #459 failed: CI / macos-15", "CI on pull request #459 was cancelled:
    /// CI / macos-15".
    pub fn words(&self, number: u64) -> String {
        let how = match self.result.as_str() {
            "passed" => "passed".to_string(),
            "cancelled" => "was cancelled".to_string(),
            other => other.to_string(),
        };
        let checks = if self.checks.is_empty() { String::new() } else { format!(": {}", self.checks.join(", ")) };
        format!("CI on pull request #{number} {how}{checks}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    pub id: String,
    pub agent: String,
    pub status: String,
    /// What started it: `nudge` is a Continue (a person's or the Chief's), `result_nudge` Gizai's own nudge after a
    /// run ended without its result line.
    pub trigger: String,
    pub outcome: Option<String>,
    pub error: Option<String>,
    pub ended_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// answered | held | waiting | stopped | review
    pub kind: String,
    /// Why, as a code. held: the hold. waiting: no_agents, testing_off, agents_paused, paused, budget, pull_paused,
    /// stopped_run, free_slot, runs_full, memory, busy (this computer is busy, GA-369), test_runs_full (its project's
    /// Test runs at once, GA-212) or
    /// builds_on_blocked (a card it builds on is on hold or cancelled, GA-228) or batch_qa_failed (HT-111: QA failed a batch's
    /// QA card, and the cards it named went back to their builders). stopped:
    /// limit, failed, no_result, stopped (by a person) or quit. review: may_merge (the Chief may merge it, GA-86).
    pub code: String,
    pub task_id: String,
    /// The card's identifier, like GA-12.
    pub task: String,
    pub title: String,
    pub column: String,
    /// Since when (Unix ms): the answer, the hold, the card's last change, the run's end.
    pub since: i64,
    /// The agent involved: the one that asked, ran or would start it.
    pub agent_id: Option<String>,
    pub agent: Option<String>,
    /// What is wrong, in a sentence.
    pub reason: String,
    pub hold: Option<String>,
    pub hold_reason: Option<String>,
    /// Answered: the person's comment.
    pub answer: Option<String>,
    pub last_run: Option<LastRun>,
    /// The card's last change not made by the Chief (`changes.seq`).
    pub stamp: i64,
    /// Held: the commands its last run asks the user to run ("Run this for me", GA-31; `Task::run_for_me`). The user
    /// runs them and presses Done, continue in the Inbox.
    #[serde(default)]
    pub run_for_me: Vec<String>,
    /// HT-47: the card's project, whose Coordinator checks it; None for a card in no project.
    #[serde(default)]
    pub project_id: Option<String>,
    /// HT-64: when the card last changed, not counting the Chief's or a Coordinator's changes (Unix ms; the time of `stamp`, 0
    /// without one): the change that made the finding new, which `Burst` waits to settle.
    #[serde(default)]
    pub changed_at: i64,
}

impl Finding {
    /// The same finding in another check: the same card, kind and code.
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.task_id, self.kind, self.code)
    }
}

/// A finding a check saw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub key: String,
    pub stamp: i64,
}

pub fn seen_of(findings: &[Finding]) -> Vec<Seen> {
    findings.iter().map(|f| Seen { key: f.key(), stamp: f.stamp }).collect()
}

struct Agent {
    name: String,
    status: String,
    max_runs: i64,
    /// Its card runs at work now.
    busy: i64,
    /// When its last card run ended (a slot freed up).
    free_since: i64,
}

struct Card {
    id: String,
    identifier: String,
    title: String,
    column: String,
    category: String,
    hold: Option<String>,
    hold_reason: Option<String>,
    hold_at: i64,
    created_at: i64,
    run_for_me: Vec<String>,
    /// On hold for a decision: what the Chief did with its question (GA-70), as `questions` keeps it.
    lead: Option<String>,
    /// Pinned to a person, who does it by hand (GA-111, `workflow::start_by_hand`).
    by_hand: bool,
    /// Its project, the project's name and its Test runs at once (GA-212).
    project_id: Option<String>,
    project: Option<String>,
    test_runs_at_once: Option<i64>,
    /// GA-261: on GA-101's hold (`model::HOLD_WAITING_FOR_OK`), which only you take off.
    waits_for_your_ok: bool,
}

/// Everything on the board that needs attention now, answered cards first, then held, stopped and waiting ones.
pub fn check(db: &Db, cx: &Context) -> Result<Vec<Finding>> {
    // HT-49: a monthly budget as saved no longer counts
    let mut agents: HashMap<String, Agent> = HashMap::new();
    for (_, m) in team::all_agents(db)? {
        agents.insert(m.actor_id.clone(), Agent {
            name: m.name, status: m.status, max_runs: m.max_runs.max(1), busy: 0, free_since: 0,
        });
    }
    db.read(|c| {
        // Card runs at work, per agent and in all ("Runs at once"), and since when every slot has been taken.
        let mut st = c.prepare("SELECT agent_actor_id, count(*), max(COALESCE(started_at, created_at)) FROM runs
                                WHERE task_id IS NOT NULL AND status IN ('queued','running','waiting_approval') GROUP BY agent_actor_id")?;
        let (mut all, mut full_since) = (0i64, 0i64);
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))? {
            let (agent, n, latest) = row?;
            all += n;
            full_since = full_since.max(latest);
            if let Some(a) = agents.get_mut(&agent) {
                a.busy = n;
            }
        }
        let mut st = c.prepare("SELECT agent_actor_id, max(ended_at) FROM runs WHERE task_id IS NOT NULL AND ended_at IS NOT NULL GROUP BY agent_actor_id")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)))? {
            let (agent, ended) = row?;
            if let Some(a) = agents.get_mut(&agent) {
                a.free_since = ended.unwrap_or(0);
            }
        }
        let runs_full = cx.max_concurrent > 0 && all >= cx.max_concurrent;

        let mut st = c.prepare(
            "SELECT t.id, t.identifier, t.title, s.name, s.category, t.hold, t.hold_reason, COALESCE(t.hold_at, t.updated_at), t.created_at,
                    CASE WHEN t.hold IS NOT NULL THEN (SELECT json_extract(r.outcome_json, '$.run_for_me') FROM runs r
                      WHERE r.task_id = t.id AND r.deleted_at IS NULL ORDER BY r.created_at DESC, r.id DESC LIMIT 1) END,
                    CASE WHEN t.hold = 'needs_decision' THEN (SELECT json_extract(r.outcome_json, '$.lead.state') FROM runs r
                      WHERE r.task_id = t.id AND r.deleted_at IS NULL AND json_extract(r.outcome_json, '$.lead') IS NOT NULL
                      ORDER BY r.created_at DESC, r.id DESC LIMIT 1) END,
                    EXISTS (SELECT 1 FROM actors pa WHERE pa.id = t.pinned_actor_id AND pa.kind = 'person'),
                    p.id, p.name, p.test_runs_at_once, t.hold IS NOT NULL AND t.hold_kind IS ?1
             FROM tasks t JOIN workflow_states s ON s.id = t.state_id LEFT JOIN projects p ON p.id = t.project_id
             WHERE t.deleted_at IS NULL
               AND (s.category IN ('ready','in_progress','testing') OR (s.category = 'review' AND t.hold IS NOT NULL AND t.hold_kind IS ?2))
               AND (p.id IS NULL OR (p.deleted_at IS NULL AND p.status NOT IN ('archived','done','paused')))
             ORDER BY s.sort_key, t.sort_key, t.created_at")?;
        let cards = st.query_map([crate::model::HOLD_WAITING_FOR_OK, crate::model::HOLD_MERGE_REFUSED], |r| Ok(Card {
            id: r.get(0)?, identifier: r.get(1)?, title: r.get(2)?, column: r.get(3)?, category: r.get(4)?, hold: r.get(5)?,
            hold_reason: r.get(6)?, hold_at: r.get(7)?, created_at: r.get(8)?, run_for_me: runs::commands_of(r.get(9)?), lead: r.get(10)?,
            by_hand: r.get::<_, i64>(11)? != 0, project_id: r.get(12)?, project: r.get(13)?, test_runs_at_once: r.get(14)?,
            waits_for_your_ok: r.get::<_, i64>(15)? != 0,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?;

        // GA-212: per project, its cards in a test run (a run at work on a card in a Testing column) and when the latest of
        // those runs started.
        let mut testing: HashMap<String, (Vec<String>, i64)> = HashMap::new();
        let mut st = c.prepare(
            "SELECT t.project_id, t.identifier, max(COALESCE(r.started_at, r.created_at)) FROM runs r
             JOIN tasks t ON t.id = r.task_id JOIN workflow_states s ON s.id = t.state_id
             WHERE r.status IN ('queued','running','waiting_approval') AND s.category = 'testing' AND t.project_id IS NOT NULL
             GROUP BY t.id")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
            let (project, card, started) = row?;
            let (cards, latest) = testing.entry(project).or_default();
            cards.push(card);
            *latest = (*latest).max(started);
        }

        let mut out = vec![];
        for card in cards {
            // GA-70: a question that is with the Chief is its own run's to handle, not a check's.
            if matches!(card.lead.as_deref(), Some("asking" | "answering")) {
                continue;
            }
            let active: i64 = c.query_row("SELECT count(*) FROM runs WHERE task_id=?1 AND status IN ('queued','running','waiting_approval')",
                                          [&card.id], |r| r.get(0))?;
            if active > 0 {
                continue;
            }
            let (stamp, changed_at) = stamp(c, &card.id, cx.lead_id.as_deref())?;
            let last = last_run(c, &card.id)?;
            let base = |kind: &str, code: &str, since: i64, agent: Option<(String, String)>, reason: String| Finding {
                kind: kind.into(), code: code.into(), task_id: card.id.clone(), task: card.identifier.clone(), title: card.title.clone(),
                column: card.column.clone(), since, agent_id: agent.as_ref().map(|a| a.0.clone()), agent: agent.map(|a| a.1), reason,
                hold: card.hold.clone(), hold_reason: card.hold_reason.clone(), answer: None,
                last_run: last.as_ref().map(|(r, _)| r.clone()), stamp, run_for_me: card.run_for_me.clone(), project_id: card.project_id.clone(),
                changed_at,
            };
            let last_agent = last.as_ref().map(|(r, a)| (a.clone(), r.agent.clone()));

            if let Some(hold) = &card.hold {
                // GA-261: GA-101's hold waits for your OK after a tool from outside Hersir, and only you take it off: a
                // check has nothing to do there, also once you commented.
                if card.waits_for_your_ok {
                    continue;
                }
                // A person's comment after a "needs a decision" hold may answer it.
                let answer: Option<(String, i64)> = if hold == "needs_decision" {
                    c.query_row(
                        "SELECT c.body_md, c.created_at FROM comments c JOIN actors a ON a.id = c.author_actor_id
                         WHERE c.task_id=?1 AND c.deleted_at IS NULL AND a.kind='person' AND c.created_at > ?2
                         ORDER BY c.created_at DESC, c.rowid DESC LIMIT 1",
                        rusqlite::params![card.id, card.hold_at], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
                } else {
                    None
                };
                let f = match answer {
                    Some((body, at)) => Finding {
                        answer: Some(body),
                        ..base("answered", "answered", at, last_agent, "A person answered after the card was put on hold".into())
                    },
                    // GA-70: the Chief already looked at this question and asked the user (the Inbox), or its limits
                    // sent it to them (no loops): it waits for them.
                    None if matches!(card.lead.as_deref(), Some("escalated" | "limit")) => continue,
                    None => {
                        let why = card.hold_reason.clone().filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "no reason given".into());
                        base("held", hold, card.hold_at, last_agent, format!("On hold ({hold}): {why}"))
                    }
                };
                out.push(f);
                continue;
            }

            // GA-111: a card pinned to a person is theirs to do by hand: no agent waits for it, and a run on it that ended
            // part-way is theirs to pick up too.
            if card.by_hand {
                continue;
            }

            // HT-111: a batch whose QA failed: the cards QA named went back to their builders, and the batch's QA card waits for
            // them in Testing (it builds on every card of the batch, which isn't a finding of its own). A finding for its
            // Coordinator until QA runs on it again. The batch's other cards that wait for their turn are no finding: they build
            // on the card before them (`builds_on`).
            if card.category == "testing" && let Some((r, agent_id)) = &last && r.outcome.as_deref() == Some("qa_fail")
                && let Some((batch_id, name)) = crate::batches::qa_of_in(c, &card.id)? {
                let b = crate::batches::get_in(c, &batch_id)?;
                let back: Vec<String> = b.cards.iter().filter(|x| !x.merged).map(|x| x.identifier.clone()).collect();
                let reason = if back.is_empty() {
                    format!("QA failed the batch {name}; its cards are all merged into {} again, so its QA runs again", b.branch)
                } else {
                    format!("QA failed the batch {name}: {} went back to {}, and its QA runs again once {} merged into {}",
                            crate::util::and_list(&back), if back.len() == 1 { "its builder" } else { "their builders" },
                            if back.len() == 1 { "it is" } else { "they are" }, b.branch)
                };
                out.push(base("waiting", "batch_qa_failed", r.ended_at.unwrap_or(changed_at), Some((agent_id.clone(), r.agent.clone())), reason));
                continue;
            }

            // In progress with a run that ended part-way.
            if card.category == "in_progress" && let Some((r, agent_id)) = &last {
                let stopped = match (r.status.as_str(), r.outcome.as_deref()) {
                    ("timed_out", _) => Some(("limit", format!("Its run stopped at a limit: {}", r.error.clone().unwrap_or_default()))),
                    ("cancelled", _) if stopped_by_quit(r.error.as_deref()) => Some(("quit", "Its run stopped because Hersir quit".to_string())),
                    ("cancelled", _) => Some(("stopped", "A person stopped its run".to_string())),
                    ("failed", _) => Some(("failed", format!("Its run failed: {}", r.error.clone().unwrap_or_else(|| "no error saved".into())))),
                    ("succeeded", Some("no_result")) => Some(("no_result", "Its run ended without a result".to_string())),
                    _ => None,
                };
                if let Some((code, reason)) = stopped {
                    out.push(base("stopped", code, r.ended_at.unwrap_or(changed_at), Some((agent_id.clone(), r.agent.clone())), reason));
                    continue;
                }
            }

            // Waiting: no agent will start it.
            let since = changed_at.max(card.created_at);
            let route = workflow::route(c, &card.id)?;
            // GA-228: in an Auto column, a card that builds on cards not merged yet waits for them by design. Only a card
            // it waits for that is on hold or cancelled, so it holds this one up for good, is a finding.
            if route.auto {
                let waits = builds_on::waits_for_in(c, &card.id)?;
                if !waits.is_empty() {
                    if let Some(reason) = builds_on::blocked_reason(&card.identifier, &waits) {
                        out.push(base("waiting", "builds_on_blocked", since, None, reason));
                    }
                    continue;
                }
            }
            if let Some((r, agent_id)) = &last && r.status == "cancelled" {
                let reason = if stopped_by_quit(r.error.as_deref()) { "Its last run stopped because Hersir quit" } else { "A person stopped its last run" };
                out.push(base("waiting", "stopped_run", since, Some((agent_id.clone(), r.agent.clone())),
                              format!("{reason}: the queue doesn't start it again until Run or Continue")));
                continue;
            }
            if !route.auto {
                // A Manual column: only a person's Run starts its cards.
                continue;
            }
            if route.testing_off {
                out.push(base("waiting", "testing_off", since, None,
                              format!("Its Testing switch is off, so no QA run starts in {}: move it on, or turn Testing on", route.column)));
                continue;
            }
            if route.agents.is_empty() {
                let f = match &route.person {
                    Some(p) => {
                        let name: String = c.query_row("SELECT name FROM actors WHERE id=?1", [p], |r| r.get(0)).unwrap_or_default();
                        base("waiting", "no_agents", since, None,
                             format!("It is assigned to {name}, a person, and no agent is on {}: put one on it on the Team page", route.column))
                    }
                    None => base("waiting", "no_agents", since, None, format!("No agent is on {}: put one on it on the Team page", route.column)),
                };
                out.push(f);
                continue;
            }
            let mut first_blocker: Option<(String, String, String)> = None;
            let mut free: Option<(String, i64)> = None;
            let mut waits_only = false;
            for id in &route.agents {
                let Some(a) = agents.get(id) else { continue };
                let blocker = if cx.agents_paused {
                    Some(("agents_paused", "Agents are paused in Settings".to_string()))
                } else if a.status != "active" {
                    Some(("paused", format!("{} is paused", a.name)))
                } else if let Some(why) = cx.pull_paused.get(id) {
                    Some(("pull_paused", format!("{} stopped taking cards: {why}", a.name)))
                } else {
                    None
                };
                match blocker {
                    Some((code, reason)) => {
                        if first_blocker.is_none() {
                            first_blocker = Some((id.clone(), code.to_string(), reason));
                        }
                    }
                    None if a.busy >= a.max_runs => waits_only = true,
                    None => {
                        let grace = FREE_SLOT_GRACE_MS;
                        let free_for = cx.now - a.free_since.max(since);
                        if free_for > grace {
                            free.get_or_insert((id.clone(), free_for));
                        } else {
                            waits_only = true;
                        }
                    }
                }
            }
            let agent_of = |id: &str| Some((id.to_string(), agents.get(id).map(|a| a.name.clone()).unwrap_or_default()));
            // GA-212: in Testing, its project's Test runs at once is full: the project's cards in a test run, and since when
            // the card has waited for them (its last change, or the latest of those runs' start when that came later).
            let test_runs_full = || {
                let limit = card.test_runs_at_once.filter(|n| *n >= 1 && card.category == "testing")?;
                let (cards, latest) = testing.get(card.project_id.as_deref()?)?;
                if (cards.len() as i64) < limit {
                    return None;
                }
                let mut cards = cards.clone();
                workflow::by_number(&mut cards);
                Some((workflow::TestRunsFull { project: card.project.clone().unwrap_or_default(), limit, cards }, since.max(*latest)))
            };
            if let Some((id, free_for)) = free {
                if runs_full {
                    if cx.now - full_since > RUNS_FULL_MS {
                        out.push(base("waiting", "runs_full", full_since, agent_of(&id),
                                      format!("\"Runs at once\" (Settings) has been full ({} runs) for over an hour", cx.max_concurrent)));
                    }
                } else if let Some((short_since, why)) = &cx.memory_wait {
                    if cx.now - short_since > RUNS_FULL_MS {
                        let detail = why.strip_prefix("Waiting for memory: ").unwrap_or(why);
                        out.push(base("waiting", "memory", *short_since, agent_of(&id),
                                      format!("Hersir has been waiting for memory for over an hour: {detail}")));
                    }
                } else if let Some((busy_since, why)) = &cx.busy_wait {
                    if cx.now - busy_since > RUNS_FULL_MS {
                        let detail = why.strip_prefix("Waiting: ").unwrap_or(why);
                        out.push(base("waiting", "busy", *busy_since, agent_of(&id),
                                      format!("Hersir has held new runs for over an hour: {detail}")));
                    }
                } else if let Some((full, waits_since)) = test_runs_full() {
                    if cx.now - waits_since > RUNS_FULL_MS {
                        out.push(base("waiting", "test_runs_full", waits_since, agent_of(&id), full.waited()));
                    }
                } else {
                    let name = agents.get(&id).map(|a| a.name.clone()).unwrap_or_default();
                    out.push(base("waiting", "free_slot", since, agent_of(&id),
                                  format!("{name} has had a free slot for {} min and didn't take it", free_for / 60_000)));
                }
            } else if !waits_only && let Some((id, code, reason)) = first_blocker {
                out.push(base("waiting", &code, since, agent_of(&id), reason));
            } else if !waits_only {
                out.push(base("waiting", "no_agents", since, None, "The agent it is assigned or pinned to is no longer on the team".into()));
            }
        }
        out.extend(may_merge(c, cx)?);
        // HT-140: a card of a shared project that isn't this computer's (another member's, or assigned to you from elsewhere and
        // not taken here) is no finding: the board check, the Coordinator and the heartbeat read it, and leave it
        let mut kept = Vec::with_capacity(out.len());
        for f in out {
            if crate::cloud_claims::mine_in(c, &f.task_id)? {
                kept.push(f);
            }
        }
        let mut out = kept;
        let order = |k: &str| match k { "answered" => 0, "held" => 1, "stopped" => 2, _ => 3 };
        out.sort_by_key(|f| order(&f.kind));
        Ok(out)
    })
}

/// The key of a card's "may merge" finding (`Finding::key`).
pub fn may_merge_key(task_id: &str) -> String {
    format!("{task_id}:review:may_merge")
}

/// Cards in Review the Chief may merge (GA-86): kind `review`, code `may_merge`. Testing on, not on hold, no run at
/// work, the latest QA verdict `qa_pass`, in an open project on GitHub whose Chief may merge switch is on, and no
/// release under way in it (`pulls::release_under_way`): after the release the finding comes back, new. Whether GitHub
/// can merge it and its checks are green, merge_pull_request asks GitHub itself. HT-110: not while the checks on its pull
/// request run (`Context::ci`); once they ended, its reason says how. Without a known check state it is offered as before.
fn may_merge(c: &Connection, cx: &Context) -> Result<Vec<Finding>> {
    let mut out = vec![];
    for MergeCard { id, identifier, title, column, project, qa_ended: ended, qa_agent_id: agent_id, qa_agent: agent } in merge_cards(c)? {
        // HT-110: CI running is no reason to wake its Coordinator: the card waits until its checks have ended
        let ci = cx.ci.get(&id);
        if ci.is_some_and(|ci| ci.running) {
            continue;
        }
        let reason = match ci.and_then(|ci| ci.ended.as_ref().map(|e| (e, e.words(ci.number)))) {
            Some((end, words)) if end.result == "passed" =>
                format!("QA passed it, {words}, and its project lets you merge: merge_pull_request merges its pull request"),
            Some((_, words)) => format!("QA passed it, but {words}: merge_pull_request merges it only once every check on it passed"),
            None => "QA passed it and its project lets you merge: merge_pull_request merges its pull request once every check on it succeeded".into(),
        };
        let (stamp, changed_at) = stamp(c, &id, cx.lead_id.as_deref())?;
        out.push(Finding {
            kind: "review".into(), code: "may_merge".into(), task_id: id.clone(), task: identifier, title, column, since: ended.unwrap_or(changed_at),
            agent_id: Some(agent_id), agent: Some(agent),
            reason,
            hold: None, hold_reason: None, answer: None, last_run: last_run(c, &id)?.map(|(r, _)| r), stamp, run_for_me: vec![],
            project_id: Some(project), changed_at,
        });
    }
    Ok(out)
}

/// A card in Review the Chief may merge (`may_merge`), before what Hersir knows of the checks on its pull request.
struct MergeCard {
    id: String,
    identifier: String,
    title: String,
    column: String,
    project: String,
    /// When QA passed it (its run's end).
    qa_ended: Option<i64>,
    /// The QA agent that passed it: its id and name.
    qa_agent_id: String,
    qa_agent: String,
}

/// The cards `may_merge` offers when the checks on their pull requests don't hold them back (`Context::ci`): in Review, Testing
/// on, not on hold, no run at work, the latest QA verdict `qa_pass`, in an open project on GitHub whose Chief may merge switch is
/// on, and no release under way in it.
fn merge_cards(c: &Connection) -> Result<Vec<MergeCard>> {
    let mut st = c.prepare(
        "SELECT t.id, t.identifier, t.title, s.name, p.id FROM tasks t JOIN workflow_states s ON s.id = t.state_id
         JOIN projects p ON p.id = t.project_id
         WHERE t.deleted_at IS NULL AND s.category = 'review' AND t.testing = 1 AND t.hold IS NULL AND coalesce(t.branch, '') <> ''
           AND p.deleted_at IS NULL AND p.lead_may_merge = 1 AND p.status NOT IN ('archived','done','paused')
           AND EXISTS (SELECT 1 FROM repos r WHERE r.project_id = p.id AND r.deleted_at IS NULL AND r.provider = 'github')
         ORDER BY s.sort_key, t.sort_key, t.created_at")?;
    let cards = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?,
                                         r.get::<_, String>(4)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = vec![];
    for (id, identifier, title, column, project) in cards {
        let active: i64 = c.query_row("SELECT count(*) FROM runs WHERE task_id=?1 AND status IN ('queued','running','waiting_approval')",
                                      [&id], |r| r.get(0))?;
        if active > 0 || crate::pulls::release_in(c, &project)?.is_some() {
            continue;
        }
        let qa: Option<(String, Option<i64>, String, String)> = c.query_row(
            "SELECT r.outcome, r.ended_at, r.agent_actor_id, a.name FROM runs r JOIN actors a ON a.id = r.agent_actor_id
             WHERE r.task_id=?1 AND r.deleted_at IS NULL AND r.outcome IN ('qa_pass','qa_fail') ORDER BY r.created_at DESC, r.id DESC LIMIT 1",
            [&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
        let Some((outcome, qa_ended, qa_agent_id, qa_agent)) = qa else { continue };
        if outcome != "qa_pass" {
            continue;
        }
        out.push(MergeCard { id, identifier, title, column, project, qa_ended, qa_agent_id, qa_agent });
    }
    Ok(out)
}

/// The card's last change not made by `lead` (its own row, its comments and its runs): (`changes.seq`, Unix ms). The
/// newest of three lookups by index (GA-191): the card's own changes (`changes_row`), its comments' (`comments_task`) and
/// its runs' (`runs_task`), each newest first. HT-47: nor by a project's Coordinator, which checks its project's board now:
/// what it does in a check, a look at a question or a chat turn doesn't make its own finding new.
fn stamp(c: &Connection, task_id: &str, lead: Option<&str>) -> Result<(i64, i64)> {
    const NOT_LEAD: &str = "(ch.actor_id IS NULL OR ((?2 IS NULL OR ch.actor_id <> ?2)
        AND ch.actor_id NOT IN (SELECT actor_id FROM agent_configs WHERE coordinator_of IS NOT NULL)))";
    let lookups = [
        format!("SELECT ch.seq, ch.hlc FROM changes ch WHERE ch.row_id = ?1 AND {NOT_LEAD} ORDER BY ch.seq DESC LIMIT 1"),
        format!("SELECT ch.seq, ch.hlc FROM comments m JOIN changes ch ON ch.row_id = m.id WHERE m.task_id = ?1 AND {NOT_LEAD}
                 ORDER BY ch.seq DESC LIMIT 1"),
        format!("SELECT ch.seq, ch.hlc FROM runs r JOIN changes ch ON ch.row_id = r.id WHERE r.task_id = ?1 AND {NOT_LEAD}
                 ORDER BY ch.seq DESC LIMIT 1"),
    ];
    let mut row: Option<(i64, String)> = None;
    for sql in &lookups {
        let found: Option<(i64, String)> = c.prepare_cached(sql)?
            .query_row(rusqlite::params![task_id, lead], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if let Some(f) = found && row.as_ref().is_none_or(|(seq, _)| f.0 > *seq) {
            row = Some(f);
        }
    }
    Ok(match row {
        Some((seq, hlc)) => (seq, hlc.split('-').next().and_then(|s| s.parse().ok()).unwrap_or(0)),
        None => (0, 0),
    })
}

/// The card's latest run and its agent's id.
fn last_run(c: &Connection, task_id: &str) -> Result<Option<(LastRun, String)>> {
    Ok(c.query_row(
        "SELECT r.id, a.name, r.status, r.outcome, r.error, r.ended_at, r.agent_actor_id, r.trigger, r.nudged FROM runs r
         JOIN actors a ON a.id = r.agent_actor_id
         WHERE r.task_id=?1 AND r.deleted_at IS NULL ORDER BY r.created_at DESC, r.id DESC LIMIT 1",
        [task_id],
        |r| Ok((LastRun { id: r.get(0)?, agent: r.get(1)?, status: r.get(2)?, trigger: runs::reported_trigger(r.get(7)?, r.get::<_, i64>(8)? != 0),
                          outcome: r.get(3)?, error: r.get(4)?, ended_at: r.get(5)? }, r.get(6)?)),
    ).optional()?)
}

/// What the agent's last finished check saw (its latest succeeded `board_check` run); a failed check doesn't count, so
/// its findings stay new.
pub fn seen(db: &Db, agent_id: &str) -> Result<Vec<Seen>> {
    db.read(|c| {
        let json: Option<Option<String>> = c.query_row(
            "SELECT findings_json FROM runs WHERE agent_actor_id=?1 AND trigger='board_check' AND status='succeeded'
             ORDER BY created_at DESC, rowid DESC LIMIT 1", [agent_id], |r| r.get(0)).optional()?;
        Ok(json.flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
    })
}

/// The findings the agent hasn't seen yet, or whose card changed since it saw them.
pub fn new_findings(db: &Db, agent_id: &str, findings: &[Finding]) -> Result<Vec<Finding>> {
    let seen = seen(db, agent_id)?;
    Ok(findings.iter().filter(|f| !seen.iter().any(|s| s.key == f.key() && s.stamp >= f.stamp)).cloned().collect())
}

/// Records a queued check of the Chief: no card and no chat, and every finding it sees.
pub fn create_run(db: &Db, agent_id: &str, session_id: &str, cwd: &str, log_path: &str, saw: &[Seen]) -> Result<String> {
    create_run_in(db, agent_id, None, session_id, cwd, log_path, saw)
}

/// HT-47: `create_run` for a check in the chat thread `thread_id`: a project's Coordinator's, in its own thread. The run is
/// in that thread (`chat_thread_id`), with no card, and with its agent's role: `coordinator` for a Coordinator, else `lead`.
pub fn create_run_in(db: &Db, agent_id: &str, thread_id: Option<&str>, session_id: &str, cwd: &str, log_path: &str, saw: &[Seen])
    -> Result<String> {
    let json = serde_json::to_string(saw)?;
    db.write(Some(agent_id), |w| {
        let c = w.conn();
        let now = ids::now_ms();
        let (adapter, model): (String, Option<String>) = c.query_row(
            "SELECT adapter, model FROM agent_configs WHERE actor_id=?1", [agent_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?.ok_or_else(|| Error::NotFound(format!("agent {agent_id}")))?;
        let role = if crate::coordinator::project_of_in(c, agent_id)?.is_some() { crate::coordinator::ROLE } else { "lead" };
        let id = ids::new_id();
        c.execute(
            "INSERT INTO runs(id, created_at, updated_at, created_by, updated_by, org_id, agent_actor_id, chat_thread_id, trigger, role_key, adapter,
                              model, status, cwd, worktree_path, session_id, log_path, findings_json)
             VALUES (?1, ?2, ?2, ?3, ?3, ?4, ?3, ?5, 'board_check', ?6, ?7, ?8, 'queued', ?9, ?9, ?10, ?11, ?12)",
            rusqlite::params![id, now, agent_id, crate::util::org_id(c)?, thread_id, role, adapter, model, cwd, session_id, log_path, json],
        )?;
        w.insert("runs", &id, serde_json::json!({"agent": agent_id, "trigger": "board_check", "findings": saw.len(), "chat": thread_id}))?;
        Ok(id)
    })
}

/// Records the end of a check: its cost (it counts toward the agent's budget), its summary (its last message) and,
/// for the pause, whether it succeeded. Three failed checks in a row pause the check (`board_check_paused`) until the
/// agent is changed or resumed. Returns why it paused, when this check paused it.
#[allow(clippy::too_many_arguments)]
pub fn finish_run(db: &Db, run_id: &str, status: &str, cost_usd_micros: i64, input_tokens: i64, output_tokens: i64, error: Option<&str>,
                  summary: Option<&str>) -> Result<Option<String>> {
    if !["succeeded", "failed", "cancelled", "timed_out"].contains(&status) {
        return Err(Error::Invalid(format!("a run can't finish as {status}")));
    }
    db.write(None, |w| {
        let c = w.conn();
        let now = ids::now_ms();
        let agent: String = c.query_row("SELECT agent_actor_id FROM runs WHERE id=?1 AND trigger='board_check'", [run_id], |r| r.get(0))
            .optional()?.ok_or_else(|| Error::NotFound(format!("board check {run_id}")))?;
        c.execute(
            "UPDATE runs SET status=?2, cost_usd_micros=?3, input_tokens=?4, output_tokens=?5, error=?6, summary_md=?7, ended_at=?8, updated_at=?8,
                    version=version+1 WHERE id=?1",
            rusqlite::params![run_id, status, cost_usd_micros, input_tokens, output_tokens, error, summary, now])?;
        w.update("runs", run_id, serde_json::json!({"status": status, "cost_usd_micros": cost_usd_micros}))?;
        // A check stopped because Gizai quit is no failure, and no success either: its findings stay new.
        let paused = match status {
            "succeeded" => { c.execute("UPDATE agent_configs SET board_check_failures=0 WHERE actor_id=?1", [&agent])?; None }
            "cancelled" => None,
            _ => {
                let n: i64 = c.query_row("UPDATE agent_configs SET board_check_failures=board_check_failures+1 WHERE actor_id=?1 RETURNING board_check_failures",
                                         [&agent], |r| r.get(0))?;
                if n >= MAX_CHECK_FAILURES {
                    let why = format!("{MAX_CHECK_FAILURES} board checks in a row failed. The last one: {}",
                                      error.map(str::trim).filter(|e| !e.is_empty()).unwrap_or("no error saved"));
                    c.execute("UPDATE agent_configs SET board_check_paused=?2 WHERE actor_id=?1 AND board_check_paused IS NULL", rusqlite::params![agent, why])?;
                    w.update("agent_configs", &agent, serde_json::json!({"board_check_paused": why}))?;
                    Some(why)
                } else {
                    None
                }
            }
        };
        Ok(paused)
    })
}

/// When the Chief last looked at the board (the interval counts from here). HT-64: the Coordinators' checks don't wait for
/// the Chief's interval, so nothing calls this now; it stays for the Chief's heartbeat (HT-72).
pub fn touch(db: &Db, agent_id: &str, at: i64) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET board_checked_at=?2 WHERE actor_id=?1", rusqlite::params![agent_id, at])?;
        Ok(())
    })
}

/// HT-64: a project's board has had no new finding for this long: its Coordinator's check starts.
pub const QUIET_MS: i64 = 2 * 60_000;
/// HT-64: …or this long after Hersir saw the first new finding at the latest, also while new ones keep coming.
pub const LATEST_MS: i64 = 10 * 60_000;
/// HT-64: the timer's beats are a minute apart give or take a little, so a beat a moment short of `QUIET_MS` or `LATEST_MS`
/// counts as on time (else a burst would wait a whole minute more).
const BEAT_SLACK_MS: i64 = 5_000;

/// HT-64: a project's new findings that wait for its Coordinator's check, so that a burst of changes (QA moves one card and
/// holds another) goes in one check. Hersir keeps one per project while it has new findings (`note`, once a minute); the check
/// starts once the project has had no new finding for `QUIET_MS` (counted from the latest change that made one new,
/// `Finding::changed_at`), or `LATEST_MS` after Hersir saw the first one at the latest.
#[derive(Debug, Clone, Default)]
pub struct Burst {
    /// When Hersir first saw one of these findings new (the beat, Unix ms); 0 before the first note.
    first: i64,
    /// The latest change that made one of them new (Unix ms, never later than the beat that saw it).
    last: i64,
    /// The new findings it saw last (`Finding::key` → `Finding::stamp`).
    seen: HashMap<String, i64>,
}

impl Burst {
    /// Notes the project's new findings `new` at the beat `now`, and says whether its check is due. A finding is new to the burst
    /// when the burst hasn't seen it yet, or its card changed since; a finding that went away isn't, and the next note forgets
    /// it. A finding whose card changed long ago (a free slot nobody took, after its grace) is due at once, unless one that just
    /// changed makes the burst wait.
    pub fn note(&mut self, now: i64, new: &[Finding]) -> bool {
        if self.first == 0 {
            self.first = now;
        }
        for f in new {
            if self.seen.get(&f.key()).is_none_or(|stamp| *stamp < f.stamp) {
                self.last = self.last.max(f.changed_at.min(now));
            }
        }
        self.seen = new.iter().map(|f| (f.key(), f.stamp)).collect();
        self.due(now)
    }

    /// Whether the check is due at `now`: no new finding for `QUIET_MS`, or `LATEST_MS` since Hersir saw the first.
    pub fn due(&self, now: i64) -> bool {
        now - self.last + BEAT_SLACK_MS >= QUIET_MS || now - self.first + BEAT_SLACK_MS >= LATEST_MS
    }

    /// When Hersir first saw one of the burst's findings new (Unix ms).
    pub fn first(&self) -> i64 {
        self.first
    }
}

/// HT-64: a card of a project that reached Review, Deploy or Done (`reached`). A check's message tells its Coordinator, but
/// alone it starts no check: it goes along with the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reached {
    pub task_id: String,
    /// The card's identifier, like HT-55.
    pub task: String,
    pub title: String,
    /// The column it is in now, and its category: review, deploy or done.
    pub column: String,
    pub category: String,
    /// When it moved there (Unix ms).
    pub at: i64,
    /// Its pull request is merged.
    pub merged: bool,
    /// Its latest QA verdict is qa_pass.
    pub qa_passed: bool,
}

impl Reached {
    /// The card in words, one line: "HT-55 passed QA: waits for your review", "HT-54 merged".
    pub fn line(&self) -> String {
        let id = &self.task;
        match self.category.as_str() {
            "review" if self.qa_passed => format!("{id} passed QA: waits for your review"),
            "review" => format!("{id} is in {}: waits for your review", self.column),
            "deploy" if self.merged => format!("{id} merged: waits in {}", self.column),
            "done" if self.merged => format!("{id} merged"),
            "done" => format!("{id} is done"),
            _ => format!("{id} moved to {}", self.column),
        }
    }
}

/// HT-64: the cards of the project `project_id` that moved into a Review, Deploy or Done column after `since` (Unix ms) and are
/// there still, the earliest move first. Archived cards are left out.
pub fn reached(db: &Db, project_id: &str, since: i64) -> Result<Vec<Reached>> {
    db.read(|c| {
        // A move is a change of the card's column (`tasks::move_in`: {"column": [from, to]}); its time is its clock's first part.
        // A card moved after `since` changed after it too, so `updated_at` leaves the others out before any change is read.
        let mut st = c.prepare(
            "SELECT t.id, t.identifier, t.title, s.name, s.category, COALESCE(t.pr_state, '') = 'merged',
                    (SELECT max(CAST(substr(ch.hlc, 1, instr(ch.hlc, '-') - 1) AS INTEGER)) FROM changes ch
                      WHERE ch.row_id = t.id AND ch.table_name = 'tasks'
                        AND CASE WHEN json_valid(ch.diff_json) THEN json_extract(ch.diff_json, '$.column[1]') END = s.name),
                    (SELECT r.outcome FROM runs r WHERE r.task_id = t.id AND r.deleted_at IS NULL AND r.outcome IN ('qa_pass','qa_fail')
                      ORDER BY r.created_at DESC, r.id DESC LIMIT 1)
             FROM tasks t JOIN workflow_states s ON s.id = t.state_id
             WHERE t.project_id = ?1 AND t.deleted_at IS NULL AND s.category IN ('review','deploy','done') AND t.updated_at > ?2")?;
        let rows = st.query_map(rusqlite::params![project_id, since], |r| Ok((Reached {
            task_id: r.get(0)?, task: r.get(1)?, title: r.get(2)?, column: r.get(3)?, category: r.get(4)?, at: r.get::<_, Option<i64>>(6)?.unwrap_or(0),
            merged: r.get::<_, i64>(5)? != 0, qa_passed: false,
        }, r.get::<_, Option<String>>(7)?)))?;
        let mut out = vec![];
        for row in rows {
            let (mut card, qa) = row?;
            if card.at > since {
                card.qa_passed = qa.as_deref() == Some("qa_pass");
                out.push(card);
            }
        }
        out.sort_by_key(|r| r.at);
        Ok(out)
    })
}

/// HT-64: when the agent's last finished check started (its latest succeeded `board_check` run, as `seen`); None before its
/// first.
pub fn last_check_at(db: &Db, agent_id: &str) -> Result<Option<i64>> {
    db.read(|c| {
        Ok(c.query_row("SELECT created_at FROM runs WHERE agent_actor_id=?1 AND trigger='board_check' AND status='succeeded'
                        ORDER BY created_at DESC, rowid DESC LIMIT 1", [agent_id], |r| r.get(0)).optional()?)
    })
}

/// HT-110: the cards the board check offers for a merge (`may_merge`) when it doesn't know how their pull requests' checks stand,
/// by id: Hersir's pull request check follows those checks (the app's `pulls::follow_ci`), and only those, so that costs a call
/// of GitHub's only where it counts.
pub fn may_merge_cards(db: &Db) -> Result<std::collections::HashSet<String>> {
    db.read(|c| Ok(may_merge(c, &Context::default())?.into_iter().map(|f| f.task_id).collect()))
}

/// HT-110: a project with open findings whose Coordinator had no board check for this long gets one quiet check, a safety check
/// (`safety_due`), even with nothing new.
pub const SAFETY_CHECK_MS: i64 = 2 * 60 * 60_000;

/// HT-110: what a safety check keeps among what it saw (`Seen::key`, next to its findings), so the next one waits for a check of
/// another kind first (`last_check`). No finding has this key.
pub const SAFETY_SEEN: &str = "safety_check";

/// HT-110: whether a project with open findings and nothing new gets a safety check at `now`, from its Coordinator's last board
/// check (`last_check`: when it started, and whether it was a safety check): that check started `SAFETY_CHECK_MS` ago or longer,
/// and wasn't a safety check itself, so a quiet spell gets one and no more. None (no check yet): its findings are all new anyway.
pub fn safety_due(last: Option<(i64, bool)>, now: i64) -> bool {
    matches!(last, Some((at, false)) if now - at + BEAT_SLACK_MS >= SAFETY_CHECK_MS)
}

/// HT-110: `safety_due` for a project with a card whose CI has run that long (`long_ci`): also before its Coordinator's first
/// check, as such a card is no finding.
pub fn safety_due_for_ci(last: Option<(i64, bool)>, now: i64) -> bool {
    last.is_none() || safety_due(last, now)
}

/// HT-110: a card in Review that QA passed, which its Coordinator may merge, whose pull request's checks have run for
/// `SAFETY_CHECK_MS` or longer (`long_ci`). A job that waits for a runner counts as running until GitHub cancels it, after 24
/// hours at most. CI running is no finding, but such a card gets its project a safety check.
#[derive(Debug, Clone, PartialEq)]
pub struct LongCi {
    pub task_id: String,
    /// The card's identifier, like HT-12.
    pub task: String,
    pub title: String,
    pub column: String,
    pub project_id: String,
    /// Its pull request's number.
    pub number: u64,
    /// Since when its checks run (Unix ms).
    pub since: i64,
}

impl LongCi {
    /// The card in words, at `now`: "HT-12 (Review): QA passed it, but CI on pull request #459 has run for 2 h 10 min and
    /// hasn't ended (a job may still wait for a runner)".
    pub fn line(&self, now: i64) -> String {
        format!("{} ({}): QA passed it, but CI on pull request #{} has run for {} and hasn't ended (a job may still wait for a runner)",
                self.task, self.column, self.number, crate::heartbeat::duration(now - self.since))
    }
}

/// HT-110: the cards the board check would offer for a merge (`may_merge`) whose pull request's checks have run for
/// `SAFETY_CHECK_MS` or longer at `cx.now`, as the pull request check saw them (`Context::ci`, `Ci::running_since`), in the
/// board's order.
pub fn long_ci(db: &Db, cx: &Context) -> Result<Vec<LongCi>> {
    let long = |ci: &Ci| ci.running.then_some(ci.running_since).flatten()
        .filter(|since| cx.now - since + BEAT_SLACK_MS >= SAFETY_CHECK_MS);
    if !cx.ci.values().any(|ci| long(ci).is_some()) {
        return Ok(vec![]);
    }
    db.read(|c| {
        let mut out = vec![];
        for card in merge_cards(c)? {
            let Some(ci) = cx.ci.get(&card.id) else { continue };
            let Some(since) = long(ci) else { continue };
            out.push(LongCi { task_id: card.id, task: card.identifier, title: card.title, column: card.column, project_id: card.project,
                              number: ci.number, since });
        }
        Ok(out)
    })
}

/// HT-110: the agent's latest board check, whatever became of it (a failed one counts, so a safety check doesn't start again
/// every minute): when it started, and whether it was a safety check (`SAFETY_SEEN`). None before its first.
pub fn last_check(db: &Db, agent_id: &str) -> Result<Option<(i64, bool)>> {
    db.read(|c| {
        let row: Option<(i64, Option<String>)> = c.query_row(
            "SELECT created_at, findings_json FROM runs WHERE agent_actor_id=?1 AND trigger='board_check' ORDER BY created_at DESC, rowid DESC LIMIT 1",
            [agent_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        Ok(row.map(|(at, json)| {
            let saw: Vec<Seen> = json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
            (at, saw.iter().any(|s| s.key == SAFETY_SEEN))
        }))
    })
}

/// HT-110: the key of a card's activity entry that says how the checks on its pull request ended (`pulls::note_checks`).
pub const CI_ENDED: &str = "ciEnded";

/// HT-110: something that happened to a card's pull request, for a check's message (`pull_events`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullEvent {
    pub task_id: String,
    /// The card's identifier, like HT-12.
    pub task: String,
    /// ci_ended or closed
    pub kind: String,
    /// When (Unix ms).
    pub at: i64,
    /// What happened, without the card: "CI on pull request #459 failed: CI / macos-15", "pull request #459 was closed without
    /// a merge".
    pub what: String,
}

impl PullEvent {
    /// The event in one line: "HT-12: CI on pull request #459 failed: CI / macos-15".
    pub fn line(&self) -> String {
        format!("{}: {}", self.task, self.what)
    }
}

/// A pull request's number, from its link (…/pull/459 on GitHub, …/pull-requests/12 on Bitbucket).
fn number_of(url: &str) -> Option<u64> {
    url.trim_end_matches('/').rsplit('/').next()?.parse().ok()
}

/// HT-110: what happened to the pull requests of the project `project_id`'s cards after `since` (Unix ms), the earliest first: the
/// checks on one ended (`CI_ENDED`, noted by the pull request check: passed, failed or cancelled, with the checks that failed),
/// or one was closed without a merge. A conflict is a hold (a finding of its own) and a merge a card that reached Deploy or
/// Done (`reached`). Read from the cards' changes, newest first until the first that is older.
pub fn pull_events(db: &Db, project_id: &str, since: i64) -> Result<Vec<PullEvent>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT hlc, row_id, diff_json FROM changes WHERE table_name = 'tasks' AND op = 'update' ORDER BY seq DESC")?;
        let mut rows = st.query([])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let hlc: String = r.get(0)?;
            let at: i64 = hlc.split('-').next().and_then(|t| t.parse().ok()).unwrap_or(0);
            if at <= since {
                break;
            }
            let Some(diff) = r.get::<_, Option<String>>(2)?.and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok()) else { continue };
            let url = diff.get("pullRequest").and_then(|u| u.as_str()).unwrap_or_default();
            let n = number_of(url).map(|n| format!("pull request #{n}")).unwrap_or_else(|| "its pull request".into());
            let (kind, what) = if let Some(end) = diff.get(CI_ENDED).and_then(|e| serde_json::from_value::<CiEnd>(e.clone()).ok()) {
                ("ci_ended", end.words(number_of(url).unwrap_or(0)).replace("pull request #0", &n))
            } else if diff.get("prState").and_then(|s| s.as_str()) == Some("closed") {
                ("closed", format!("{n} was closed without a merge"))
            } else {
                continue;
            };
            let task_id: String = r.get(1)?;
            let card: Option<String> = c.query_row("SELECT identifier FROM tasks WHERE id=?1 AND project_id=?2 AND deleted_at IS NULL",
                                                   [&task_id, project_id], |r| r.get(0)).optional()?;
            if let Some(task) = card {
                out.push(PullEvent { task_id, task, kind: kind.into(), at, what });
            }
        }
        out.reverse();
        Ok(out)
    })
}

/// HT-110: a change to a project's card that wakes no one, because it goes on by itself, for the next check's message
/// (`card_changes`): the card changed column (a run moved it on, QA failed it and sent it back to its builder, a person moved
/// it), or its hold came off. A move into Review, Deploy or Done is a card that reached it (`reached`), a merge too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardChange {
    pub task_id: String,
    /// The card's identifier, like HT-12.
    pub task: String,
    /// moved, qa_failed or hold_off
    pub kind: String,
    /// When (Unix ms).
    pub at: i64,
    /// What happened, after the card's identifier: "moved from In progress to Testing after Backend Agent's run", "moved from To
    /// do to In progress: Backend Agent started on it", "moved from Testing to To do by Sam", "failed QA: back in In
    /// progress", "came off hold: its pull request can merge again", "came off hold: taken off by Sam".
    pub what: String,
}

impl CardChange {
    /// The change in one line: "HT-12 failed QA: back in In progress".
    pub fn line(&self) -> String {
        format!("{} {}", self.task, self.what)
    }
}

/// HT-110: the changes to the project `project_id`'s cards after `since` (Unix ms) that wake no one (`CardChange`), the earliest
/// first, one per card and kind: its latest move, when it is still in that column and that isn't Review, Deploy or Done, and the
/// latest time its hold came off, when it has none now. The Chief's (`lead`) and the Coordinators' own changes are left out: they
/// know what they did. Read from the cards' changes, newest first until the first that is older: a move is `{"column": [from,
/// to]}` (`tasks::move_in`), a hold taken off `{"hold": ""}` (a patch) or `{"hold": null, "released": why}`.
pub fn card_changes(db: &Db, project_id: &str, since: i64, lead: Option<&str>) -> Result<Vec<CardChange>> {
    db.read(|c| {
        let mut st = c.prepare(
            "SELECT ch.hlc, ch.row_id, ch.diff_json, ch.actor_id,
                    ch.actor_id IS NOT NULL AND (ch.actor_id IS ?1 OR ch.actor_id IN (SELECT actor_id FROM agent_configs WHERE coordinator_of IS NOT NULL))
             FROM changes ch WHERE ch.table_name = 'tasks' AND ch.op = 'update' ORDER BY ch.seq DESC")?;
        let mut rows = st.query([lead])?;
        let (mut moved, mut released) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let hlc: String = r.get(0)?;
            let at: i64 = hlc.split('-').next().and_then(|t| t.parse().ok()).unwrap_or(0);
            if at <= since {
                break;
            }
            let Some(diff) = r.get::<_, Option<String>>(2)?.and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok()) else { continue };
            let task_id: String = r.get(1)?;
            let actor: Option<String> = r.get(3)?;
            let own = r.get::<_, i64>(4)? != 0;
            let column = diff.get("column").and_then(|c| c.as_array()).filter(|c| c.len() == 2)
                .map(|c| (c[0].as_str().unwrap_or_default().to_string(), c[1].as_str().unwrap_or_default().to_string()));
            let off = diff.get("hold").and_then(|h| h.as_str()) == Some("") || diff.get("released").is_some();
            // the newest of each kind per card; an own change hides the older ones too
            let column = column.filter(|_| moved.insert(task_id.clone())).filter(|_| !own);
            let off = off && released.insert(task_id.clone()) && !own;
            if column.is_none() && !off {
                continue;
            }
            let card: Option<(String, String, String, bool)> = c.query_row(
                "SELECT t.identifier, s.name, s.category, t.hold IS NOT NULL FROM tasks t JOIN workflow_states s ON s.id = t.state_id
                 WHERE t.id = ?1 AND t.project_id = ?2 AND t.deleted_at IS NULL",
                [&task_id, project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
            let Some((task, now_in, category, held)) = card else { continue };
            let by: Option<(String, String)> = match &actor {
                Some(a) => c.query_row("SELECT kind, name FROM actors WHERE id = ?1", [a], |r| Ok((r.get(0)?, r.get(1)?))).optional()?,
                None => None,
            };
            if let Some((from, to)) = column
                && to == now_in && !matches!(category.as_str(), "review" | "deploy" | "done") {
                let (kind, what) = match &by {
                    Some((kind, name)) if kind == "agent" => {
                        // an agent moves a card when its run starts (`workflow::move_on_start`) and with its run's verdict
                        // (`workflow::apply_outcome`), where QA's fail sends the card back
                        let run: Option<(String, Option<String>)> = c.query_row(
                            "SELECT status, outcome FROM runs WHERE task_id = ?1 AND agent_actor_id = ?2 AND deleted_at IS NULL
                             ORDER BY created_at DESC, id DESC LIMIT 1",
                            rusqlite::params![task_id, actor], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                        match run {
                            Some((_, Some(outcome))) if outcome == "qa_fail" => ("qa_failed", format!("failed QA: back in {to}")),
                            Some((status, _)) if matches!(status.as_str(), "queued" | "running" | "waiting_approval") =>
                                ("moved", format!("moved from {from} to {to}: {name} started on it")),
                            _ => ("moved", format!("moved from {from} to {to} after {name}'s run")),
                        }
                    }
                    Some((_, name)) => ("moved", format!("moved from {from} to {to} by {name}")),
                    None => ("moved", format!("moved from {from} to {to}")),
                };
                out.push(CardChange { task_id: task_id.clone(), task: task.clone(), kind: kind.into(), at, what });
            }
            // in Deploy or Done its hold is nobody's business: a merge says itself (`reached`)
            if off && !held && !matches!(category.as_str(), "deploy" | "done") {
                let why = match diff.get("released").and_then(|w| w.as_str()) {
                    Some("can merge") => "its pull request can merge again".to_string(),
                    Some(why) => why.to_string(),
                    None => match &by {
                        Some((_, name)) => format!("taken off by {name}"),
                        None => "taken off".to_string(),
                    },
                };
                out.push(CardChange { task_id, task, kind: "hold_off".into(), at, what: format!("came off hold: {why}") });
            }
        }
        out.reverse();
        Ok(out)
    })
}
