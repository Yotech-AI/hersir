//! HT-72: the Chief's heartbeat. Every `board_check_minutes` of the Chief (5 to 1440; empty or 0 is off) Hersir looks across all
//! projects, in code, for what is stuck (the app's `heartbeat::tick`), and the Chief gets a short turn only for what is new. It
//! comes on top of HT-64's wake-ups, which don't change: this only helps to keep things moving.
//!
//! What is stuck:
//! - A Coordinator that doesn't take its findings (`coordinator`): a finding still new for it `UNTAKEN_MS` after Hersir first saw
//!   it new (HT-64's `board::Burst`), with why when Hersir knows it (`Blocked`).
//! - A card that stands still (`card`): a finding its Coordinator saw that is still there `STANDS_STILL_MS` later: a run stopped
//!   part way that nobody continued, a hold nobody took off, or a card in an Auto column with no run (`free_slot`, `runs_full`).
//! - A card the Chief was told of before that is still stuck `STILL_STUCK_MS` later (`again`): the Chief tells you, once.
//!
//! Never stuck: what waits for you (a question escalated to you or asked of a person, a card waiting for your OK, commands for you
//! to run, a card in Review, a Manual column, a run you stopped), a card that waits for the cards it builds on, and a card with a
//! run working on it (`board::check` leaves those out already).
//!
//! What the Chief was given is kept on its own `board_check` runs, as a Coordinator's findings are (`board::seen`, with the
//! Chief's actor id): an item comes again only when it changes (`Stuck::stamp`). Nothing new: no turn, nothing spent.
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::board::{Finding, Seen};
use crate::db::Db;

/// The shortest heartbeat (minutes).
pub const MIN_MINUTES: i64 = 5;
/// The longest heartbeat (minutes): once a day.
pub const MAX_MINUTES: i64 = 1440;
/// A finding still new for its Coordinator this long after Hersir first saw it new: that Coordinator doesn't take its findings.
pub const UNTAKEN_MS: i64 = 30 * 60_000;
/// A finding its Coordinator saw that is still there this long after: the card stands still.
pub const STANDS_STILL_MS: i64 = 60 * 60_000;
/// A card the Chief was told of that is still stuck this long after: the Chief tells you, once.
pub const STILL_STUCK_MS: i64 = 60 * 60_000;
/// The most stuck items the Chief's turn names, then "and N more".
pub const PROMPT_ITEMS: usize = 8;
/// The most cards a Coordinator's line names among the findings it doesn't take.
const COORDINATOR_CARDS: usize = 3;
/// How many of an agent's latest board checks are read to see since when it saw a finding (`history`).
const HISTORY_RUNS: i64 = 200;
/// The minute timer's beats are a minute apart give or take a little: a beat a moment short of the interval counts as on time.
const BEAT_SLACK_MS: i64 = 5_000;

/// The heartbeat's interval in ms, from the Chief's `board_check_minutes`: None when it is off (empty or 0). A value outside
/// 5 to 1440 can't be saved (`team`), and counts as the nearest of the two.
pub fn every_ms(minutes: Option<i64>) -> Option<i64> {
    minutes.filter(|m| *m > 0).map(|m| m.clamp(MIN_MINUTES, MAX_MINUTES) * 60_000)
}

/// Whether the heartbeat beats at `now`: it is on, and its interval has passed since `checked_at` (`board_checked_at`).
pub fn due(minutes: Option<i64>, checked_at: Option<i64>, now: i64) -> bool {
    every_ms(minutes).is_some_and(|every| checked_at.is_none_or(|last| now - last + BEAT_SLACK_MS >= every))
}

/// Why a Coordinator can't take its findings, when Hersir knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocked {
    /// paused, budget, checks_paused, cli or busy.
    pub code: String,
    /// Why, in a sentence: "HT Coordinator is paused".
    pub why: String,
    /// What you can do: "resume it".
    pub todo: String,
}

/// Something stuck that the heartbeat found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stuck {
    /// `coordinator`: a Coordinator that doesn't take its findings. `card`: a card that stands still. `again`: a card the Chief
    /// was told of before that is still stuck.
    pub kind: String,
    /// coordinator: why it doesn't take them (`Blocked::code`), or `unknown`. card and again: the finding's kind and code, like
    /// `stopped:limit`.
    pub code: String,
    pub project_id: String,
    /// The project's key, like HT.
    pub project: String,
    pub coordinator_id: String,
    /// The Coordinator's name, like HT Coordinator.
    pub coordinator: String,
    /// The card (card and again), its identifier and its column.
    pub task_id: Option<String>,
    pub task: Option<String>,
    pub column: Option<String>,
    /// What is stuck, in a sentence: the finding's reason, or for a Coordinator the findings it doesn't take.
    pub what: String,
    /// Since when it is stuck (Unix ms).
    pub since: i64,
    /// Why its Coordinator can't run, when Hersir knows it (`Blocked::why`).
    pub why: Option<String>,
    /// What you can do about that (`Blocked::todo`).
    pub todo: Option<String>,
    /// card: when its Coordinator first saw it as it is now. again: when the Chief was first told of it. coordinator: when Hersir
    /// first saw its findings new.
    pub seen_at: i64,
    /// What makes it new again: the card's last change (the finding's `stamp`), or for a Coordinator when Hersir first saw its
    /// findings new, so a new spell of it comes again and the same one doesn't.
    pub stamp: i64,
}

impl Stuck {
    /// The same item at another beat.
    pub fn key(&self) -> String {
        match self.kind.as_str() {
            "coordinator" => format!("stuck:coordinator:{}:{}", self.project_id, self.code),
            kind => format!("stuck:{kind}:{}:{}", self.task_id.as_deref().unwrap_or_default(), self.code),
        }
    }

    /// The key it had as a card that stands still, before it came again (`again`): the Chief's runs keep both, so it stays seen.
    fn card_key(&self) -> String {
        format!("stuck:card:{}:{}", self.task_id.as_deref().unwrap_or_default(), self.code)
    }

    /// It is for you, not for a Coordinator: a Coordinator that doesn't take its findings, a card the Chief was told of before,
    /// or a card whose Coordinator can't run.
    pub fn for_you(&self) -> bool {
        self.kind != "card" || self.why.is_some()
    }

    /// The item in one line, for the Chief's turn: the card or Coordinator, what is stuck, for how long, and why when Hersir
    /// knows it.
    pub fn line(&self, now: i64) -> String {
        let card = || format!("{} ({}, {})", self.task.as_deref().unwrap_or_default(), self.column.as_deref().unwrap_or_default(), self.project);
        let blocked = match (&self.why, &self.todo) {
            (Some(why), Some(todo)) => format!(" {} can't run: {why}. What to do: {todo}.", self.coordinator),
            (Some(why), None) => format!(" {} can't run: {why}.", self.coordinator),
            _ => String::new(),
        };
        match self.kind.as_str() {
            "coordinator" => {
                let why = match &self.why {
                    Some(why) => format!(" Why: {why}.{}", self.todo.as_ref().map(|t| format!(" What to do: {t}.")).unwrap_or_default()),
                    None => " Why: Hersir doesn't know.".to_string(),
                };
                format!("{} ({}) {} for {}.{why}", self.coordinator, self.project, self.what, duration(now - self.since))
            }
            "again" => format!("{}: still stuck {} after you were told of it: {}. Stuck for {} in all; {} hasn't moved it.",
                               card(), duration(now - self.seen_at), self.what, duration(now - self.since), self.coordinator),
            _ => format!("{}: {}. Stuck for {}; {} saw it {} ago and it hasn't moved since.{blocked}",
                         card(), self.what, duration(now - self.since), self.coordinator, duration(now - self.seen_at)),
        }
    }
}

/// A span in words: "45 min", "2 h", "1 h 20 min", "3 days".
pub fn duration(ms: i64) -> String {
    let min = ms.max(0) / 60_000;
    match min {
        m if m < 60 => format!("{m} min"),
        m if m < 48 * 60 && m % 60 == 0 => format!("{} h", m / 60),
        m if m < 48 * 60 => format!("{} h {} min", m / 60, m % 60),
        m => format!("{} days", m / (24 * 60)),
    }
}

/// The lines of the Chief's turn for `items`: at most `PROMPT_ITEMS`, then "and N more".
pub fn lines(items: &[Stuck], now: i64) -> Vec<String> {
    let mut out: Vec<String> = items.iter().take(PROMPT_ITEMS).map(|i| i.line(now)).collect();
    if items.len() > PROMPT_ITEMS {
        out.push(format!("and {} more", items.len() - PROMPT_ITEMS));
    }
    out
}

/// What the Chief's turn remembers it was given (`board::create_run`'s `saw`): every item stuck now, and for one that came
/// again its key as a card too, so neither comes again until it changes.
pub fn saw_of(items: &[Stuck]) -> Vec<Seen> {
    let mut out: Vec<Seen> = vec![];
    for i in items {
        out.push(Seen { key: i.key(), stamp: i.stamp });
        if i.kind == "again" {
            out.push(Seen { key: i.card_key(), stamp: i.stamp });
        }
    }
    out
}

/// The items the Chief wasn't given yet, or that changed since (as `board::new_findings` for a Coordinator): what its latest
/// finished heartbeat turn saw is `seen`.
pub fn new_items(items: &[Stuck], seen: &[Seen]) -> Vec<Stuck> {
    items.iter().filter(|i| !seen.iter().any(|s| s.key == i.key() && s.stamp >= i.stamp)).cloned().collect()
}

/// An agent's latest finished board checks (its succeeded `board_check` runs), newest first, at most `HISTORY_RUNS`: when each
/// started and what it saw. A Coordinator's say which findings it saw; the Chief's which stuck items it was given.
pub fn history(db: &Db, agent_id: &str) -> Result<Vec<(i64, Vec<Seen>)>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT created_at, findings_json FROM runs WHERE agent_actor_id=?1 AND trigger='board_check' AND status='succeeded'
                                ORDER BY created_at DESC, rowid DESC LIMIT ?2")?;
        let rows = st.query_map(rusqlite::params![agent_id, HISTORY_RUNS], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let mut out = vec![];
        for row in rows {
            let (at, json) = row?;
            out.push((at, json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()));
        }
        Ok(out)
    })
}

/// In `history` (newest first): since when the agent has seen `key` as it is now (at `stamp` or later), check after check up to its
/// latest. None when its latest check didn't see it so.
pub fn first_seen(history: &[(i64, Vec<Seen>)], key: &str, stamp: i64) -> Option<i64> {
    let mut first = None;
    for (at, saw) in history {
        if !saw.iter().any(|s| s.key == key && s.stamp >= stamp) {
            break;
        }
        first = Some(*at);
    }
    first
}

/// A card that stands still when its finding stays: a run stopped part way (not by a person: that run is theirs to pick up), a
/// hold nobody took off (also one a person answered), or a card in an Auto column with no run.
fn stands_still(f: &Finding) -> bool {
    match f.kind.as_str() {
        "stopped" => f.code != "stopped",
        "held" | "answered" => true,
        "waiting" => matches!(f.code.as_str(), "free_slot" | "runs_full"),
        _ => false,
    }
}

/// A finding that is never stuck: it waits for you (a card in Review, a Manual column, a question for a person, commands for you
/// to run, something the Chief or a Coordinator asked you about it that still waits, `ITEM_WAITS`) or for the cards it builds on.
/// A card waiting for your OK, a question escalated to you and a card with a run working on it aren't findings at all
/// (`board::check`).
fn never_stuck(c: &Connection, f: &Finding) -> Result<bool> {
    if f.kind == "review" || !f.run_for_me.is_empty() || f.code == "builds_on_blocked" || (f.kind == "held" && f.code == "needs_decision") {
        return Ok(true);
    }
    if c.prepare_cached(ITEM_WAITS)?.query_row([&f.task_id], |_| Ok(())).optional()?.is_some() {
        return Ok(true);
    }
    let category: Option<String> = c.query_row(
        "SELECT s.category FROM tasks t JOIN workflow_states s ON s.id = t.state_id WHERE t.id=?1", [&f.task_id], |r| r.get(0)).optional()?;
    if category.is_none_or(|c| c == "review") {
        return Ok(true);
    }
    Ok(!crate::workflow::route(c, &f.task_id)?.auto)
}

/// Something asked of you about the card `?1` that still waits for you (an item of `chat::add_item`, in the main chat or a
/// Coordinator's thread): it is yours to answer.
const ITEM_WAITS: &str = "SELECT 1 FROM chat_messages m WHERE m.kind IS NOT NULL AND m.answered_at IS NULL AND m.dismissed_at IS NULL
    AND m.deleted_at IS NULL AND EXISTS (SELECT 1 FROM json_each(m.task_ids_json) j WHERE j.value = ?1) LIMIT 1";

/// One project for the heartbeat's look: its key, its Coordinator and its findings now (`board::check`).
#[derive(Debug, Clone)]
pub struct ProjectLook {
    pub id: String,
    pub key: String,
    pub coordinator_id: String,
    pub coordinator: String,
    pub findings: Vec<Finding>,
    /// When Hersir first saw findings of it new for its Coordinator, and still does (HT-64's `board::Burst::first`); None when
    /// none waits for it.
    pub new_since: Option<i64>,
}

/// What may be stuck in a project, before Hersir asks why its Coordinator can't run (which can cost a look for its CLI).
#[derive(Debug, Clone, Default)]
pub struct Candidates {
    /// The findings its Coordinator hasn't taken for `UNTAKEN_MS`, and since when (the latest of when Hersir first saw them new
    /// and when the first of them became what it is).
    pub untaken: Vec<Finding>,
    pub untaken_since: i64,
    /// The findings its Coordinator saw `STANDS_STILL_MS` ago or longer, still there: each with when it first saw it so.
    pub standing: Vec<(Finding, i64)>,
}

impl Candidates {
    pub fn is_empty(&self) -> bool {
        self.untaken.is_empty() && self.standing.is_empty()
    }
}

/// The project's findings that may be stuck at `now` (`Candidates`); those that are never stuck (`never_stuck`) are left out.
pub fn candidates(db: &Db, p: &ProjectLook, now: i64) -> Result<Candidates> {
    let mut eligible = vec![];
    db.read(|c| {
        for f in &p.findings {
            if !never_stuck(c, f)? {
                eligible.push(f.clone());
            }
        }
        Ok(())
    })?;
    if eligible.is_empty() {
        return Ok(Candidates::default());
    }
    let new = crate::board::new_findings(db, &p.coordinator_id, &eligible)?;
    let mut out = Candidates::default();
    if let Some(first) = p.new_since && !new.is_empty() {
        let since = new.iter().map(|f| first.max(f.since).max(f.changed_at)).min().unwrap_or(first);
        if now - since >= UNTAKEN_MS {
            out.untaken = new.clone();
            out.untaken_since = since;
        }
    }
    let history = history(db, &p.coordinator_id)?;
    for f in eligible.iter().filter(|f| stands_still(f) && !new.iter().any(|n| n.key() == f.key())) {
        if let Some(at) = first_seen(&history, &f.key(), f.stamp) && now - at >= STANDS_STILL_MS {
            out.standing.push((f.clone(), at));
        }
    }
    Ok(out)
}

/// The project's stuck items from its `candidates` at `now`: one for its Coordinator when it doesn't take its findings (`blocked`:
/// why it can't run, when Hersir knows it), and one per card that stands still (with that why too: then it is for you, not for
/// its Coordinator). `chief`: the Chief's heartbeat `history`: a card it was told of `STILL_STUCK_MS` ago or longer comes as
/// `again`, unless its Coordinator can't run.
pub fn items(p: &ProjectLook, c: &Candidates, blocked: Option<&Blocked>, chief: &[(i64, Vec<Seen>)], now: i64) -> Vec<Stuck> {
    let base = |kind: &str, code: String| Stuck {
        kind: kind.into(), code, project_id: p.id.clone(), project: p.key.clone(), coordinator_id: p.coordinator_id.clone(),
        coordinator: p.coordinator.clone(), task_id: None, task: None, column: None, what: String::new(), since: 0,
        why: blocked.map(|b| b.why.clone()), todo: blocked.map(|b| b.todo.clone()), seen_at: 0, stamp: 0,
    };
    let mut out = vec![];
    if !c.untaken.is_empty() {
        let mut cards: Vec<String> = c.untaken.iter().map(|f| f.task.clone()).collect();
        cards.dedup();
        let more = cards.len().saturating_sub(COORDINATOR_CARDS);
        cards.truncate(COORDINATOR_CARDS);
        let named = if more > 0 { format!("{} and {more} more", cards.join(", ")) } else { cards.join(", ") };
        let n = c.untaken.len();
        let first = p.new_since.unwrap_or(c.untaken_since);
        out.push(Stuck {
            what: format!("hasn't taken {n} new {} ({named})", if n == 1 { "finding" } else { "findings" }),
            since: c.untaken_since, seen_at: first, stamp: first,
            ..base("coordinator", blocked.map(|b| b.code.clone()).unwrap_or_else(|| "unknown".into()))
        });
    }
    for (f, seen_at) in &c.standing {
        let mut item = Stuck {
            task_id: Some(f.task_id.clone()), task: Some(f.task.clone()), column: Some(f.column.clone()), what: f.reason.clone(),
            since: f.since.min(*seen_at), seen_at: *seen_at, stamp: f.stamp,
            ..base("card", format!("{}:{}", f.kind, f.code))
        };
        if blocked.is_none() && let Some(told) = first_seen(chief, &item.key(), item.stamp) && now - told >= STILL_STUCK_MS {
            item.kind = "again".into();
            item.seen_at = told;
        }
        out.push(item);
    }
    out
}

/// The order the Chief's turn lists them in: Coordinators first, then cards that stand still, then those it was told of before.
pub fn sort(items: &mut [Stuck]) {
    let order = |k: &str| match k { "coordinator" => 0, "card" => 1, _ => 2 };
    items.sort_by_key(|i| order(&i.kind));
}

/// Whether `run_id` is a turn of the Chief's heartbeat: a board check of the Chief's (`board::create_run`: role lead, in no chat).
/// Its calls of Hersir's tools have the Chief's tools and a check's rules, hand_to_coordinator among them (the app's `tools`).
/// A Coordinator's board check runs in its own thread.
pub fn is_heartbeat_run(db: &Db, run_id: &str) -> Result<bool> {
    db.read(|c| {
        Ok(c.query_row("SELECT 1 FROM runs WHERE id=?1 AND trigger='board_check' AND chat_thread_id IS NULL AND role_key='lead'", [run_id],
                       |_| Ok(())).optional()?.is_some())
    })
}

/// When the run `run_id` started (its start, else when it was made); None when there is no such run.
pub fn run_started_at(db: &Db, run_id: &str) -> Result<Option<i64>> {
    db.read(|c| Ok(c.query_row("SELECT COALESCE(started_at, created_at) FROM runs WHERE id=?1", [run_id], |r| r.get(0)).optional()?))
}
