//! The board check. HT-64: Hersir watches the boards itself: once a minute (`lib.rs`) it looks at them in code
//! (`gizai_core::board::check`, no model), and wakes only the project's Coordinator when something happens there. Nothing new:
//! nothing starts and nothing is spent. HT-47: per project, by its Coordinator: a project whose Coordinator hasn't seen one of
//! its findings yet gets a check in that Coordinator's own thread (`chat::start_check`), which posts in the main chat only when it
//! did something or asked you something. HT-64: once the project's new findings have settled (`core_board::Burst`), so a burst
//! of changes goes in one check. Settings → Runs → watch the boards (`runs::watch_boards`) off: no checks at all. The Chief's
//! own chat turns run no check, and the Coordinators' checks don't wait for the Chief's interval (`board_check_minutes`).
//! HT-110: CI running is never a reason to wake: a card in Review waits while the checks on its pull request run
//! (`pulls::ci_states`), and its finding is new once when they end. A project with open findings, or with a QA-passed card whose CI
//! has run that long (`core_board::long_ci`), whose Coordinator had no check for `core_board::SAFETY_CHECK_MS` gets one quiet safety
//! check per quiet spell (`safety_prompt`). A check's message starts with what changed since the last one, pull request events and
//! the changes that woke no one (`core_board::card_changes`) included, and says the rest is unchanged.
use std::collections::HashSet;

use gizai_core::board::{self as core_board, CardChange, Context, Finding, LongCi, PullEvent, Reached};
use gizai_core::model::Project;
use gizai_core::{coordinator, ids, projects, settings, team};
use serde_json::{Value, json};

use crate::AppState;
use crate::chat::{self, CheckSummary};

/// What the check knows beyond the database: the agents' paused pulls, Settings, the Chief.
pub fn context(st: &AppState, now: i64) -> Context {
    let lead = team::chat_agent(&st.db).ok().flatten().map(|m| m.actor_id);
    let s = crate::runs::get_settings(st);
    Context {
        now, pull_paused: crate::runs::pull_paused_all(st), agents_paused: s.agents_paused, max_concurrent: s.max_concurrent_runs as i64, lead_id: lead,
        memory_wait: crate::run_memory::waiting_since(st),
        busy_wait: crate::run_cpu::waiting_since(st),
        ci: crate::pulls::ci_states(st),
    }
}

/// Everything on the board that needs attention now.
pub fn findings(st: &AppState, now: i64) -> Result<Vec<Finding>, String> {
    core_board::check(&st.db, &context(st, now)).map_err(|e| e.to_string())
}

/// "2026-10-08 14:05 UTC".
pub(crate) fn when(ms: i64) -> String {
    let rem = ms.rem_euclid(86_400_000);
    format!("{} {:02}:{:02} UTC", crate::tools::ymd(ms), rem / 3_600_000, rem / 60_000 % 60)
}

fn finding_json(f: &Finding) -> Value {
    let mut v = json!({
        "kind": f.kind, "why": f.code, "task": f.task, "title": f.title, "column": f.column, "since": when(f.since), "agent": f.agent,
        "reason": f.reason, "hold": f.hold, "hold_reason": f.hold_reason, "answer": f.answer,
        "last_run": f.last_run.as_ref().map(|r| json!({"agent": r.agent, "status": r.status, "trigger": r.trigger, "outcome": r.outcome,
                                                       "error": r.error, "ended": r.ended_at.map(when)})),
    });
    // "Run this for me" (GA-31): what the agent asks the user to run, shown in their Inbox with Done, continue.
    if !f.run_for_me.is_empty() {
        v["run_for_me"] = json!(f.run_for_me);
    }
    v
}

/// The agents' slots: per agent its cards at once, the cards it runs now and whether its pull is paused (and why), and
/// "Runs at once" (Settings) with what is free.
pub fn slots_json(st: &AppState) -> Value {
    let live = crate::runs::live(st);
    let s = crate::runs::get_settings(st);
    let ident = |id: &str| gizai_core::tasks::get(&st.db, id).map(|t| t.identifier).unwrap_or_default();
    let agents: Vec<Value> = team::all_agents(&st.db).unwrap_or_default().into_iter().map(|(_, m)| {
        let mine: Vec<String> = live.iter().filter(|r| r.agent_id == m.actor_id).map(|r| ident(&r.task_id)).collect();
        json!({
            "name": m.name, "role": m.role_key, "status": m.status, "columns": gizai_core::columns::of_agent(&st.db, &m.actor_id).unwrap_or_default(),
            "cards_at_once": m.max_runs, "working_on": mine,
            "free_slots": (m.max_runs.max(1) - mine.len() as i64).max(0), "pull_paused": crate::runs::pull_paused(st, &m.actor_id),
        })
    }).collect();
    // GA-369: while this computer is busy the queue starts no card, and neither do you
    let busy = crate::run_cpu::waiting_since(st).map(|(_, why)| why);
    let free = if busy.is_some() { 0 } else { (s.max_concurrent_runs as usize).saturating_sub(live.len()) };
    json!({
        "runs_at_once": {"max": s.max_concurrent_runs, "working": live.len(), "free": free},
        // GA-202: why no run starts now for want of memory (Settings → Runs → Memory for agent runs), else null
        "waiting_for_memory": crate::run_memory::waiting_since(st).map(|(_, why)| why),
        // GA-369: why the queue starts no card now: this computer is busy ("Waiting: this computer is busy (…)"), else null
        "computer_busy": busy,
        "agents_paused": s.agents_paused,
        "agents": agents,
    })
}

/// The `check_board` tool: the findings, then the agents' slots.
pub fn check_json(st: &AppState) -> Result<Value, String> {
    let all = findings(st, ids::now_ms())?;
    let mut v = slots_json(st);
    v["findings"] = Value::Array(all.iter().map(finding_json).collect());
    v["count"] = json!(all.len());
    Ok(v)
}

/// The check run's message of the Coordinator `agent_id` of the project `project_id`. HT-64: it starts with what happened since
/// that Coordinator's last check, one line per card in words (`happened`): its new findings, and the cards that reached Review,
/// Deploy or Done (`core_board::reached`). HT-110: and what happened to the cards' pull requests (`core_board::pull_events`: CI
/// ended, with how; one closed without a merge), and the changes that woke no one (`core_board::card_changes`: a column move, a
/// QA fail, a hold taken off), then that the rest is unchanged. Then the new findings in full, how many it saw before, and the
/// free slots.
pub fn check_prompt(st: &AppState, agent_id: &str, project_id: &str, all: &[Finding], new: &[Finding]) -> String {
    let now = ids::now_ms();
    let last = core_board::last_check_at(&st.db, agent_id).ok().flatten();
    let since = last.unwrap_or(now - FIRST_LOOK_BACK_MS);
    let reached = core_board::reached(&st.db, project_id, since).unwrap_or_default();
    let events = core_board::pull_events(&st.db, project_id, since).unwrap_or_default();
    let lead = team::chat_agent(&st.db).ok().flatten().map(|m| m.actor_id);
    let changes = core_board::card_changes(&st.db, project_id, since, lead.as_deref()).unwrap_or_default();
    let heading = match last {
        Some(at) => format!("What happened since your last check ({}):", when(at)),
        None => "What happened in the last 24 hours (your first check):".to_string(),
    };
    let lines: Vec<String> = happened_with(new, &reached, &events, &changes).into_iter().map(|l| format!("- {l}")).collect();
    let rest = if last.is_some() {
        "Everything else on the board is as it was at your last check: you don't need to read the whole board again.\n\n"
    } else {
        ""
    };
    let new_json: Vec<Value> = new.iter().map(finding_json).collect();
    format!(
        "Board check, {now}. {heading}\n\n{lines}\n\n\
         {rest}{n} new finding(s) since your last check, to handle by your rules:\n\n```json\n{new}\n```\n\n\
         {seen} other finding(s) you saw before are unchanged (check_board lists everything).\n\n\
         The free slots now (never start more runs than these allow):\n\n```json\n{slots}\n```",
        now = when(now), lines = lines.join("\n"), n = new.len(), new = serde_json::to_string_pretty(&new_json).unwrap_or_default(),
        seen = all.len() - new.len(), slots = serde_json::to_string_pretty(&slots_json(st)).unwrap_or_default(),
    )
}

/// HT-110: the message of a safety check (`check_project`): nothing changed on the project's board since its Coordinator's last
/// check, `last` (Unix ms), but its findings `all` are still open, or CI on a card QA passed has run for long (`long`). It says so,
/// and that saying nothing is fine; then the findings, the cards whose CI still runs, and the free slots.
pub fn safety_prompt(st: &AppState, all: &[Finding], long: &[LongCi], last: Option<i64>) -> String {
    let now = ids::now_ms();
    let quiet = match last {
        Some(at) => format!("since your last check ({}), {} ago", when(at), gizai_core::heartbeat::duration(now - at)),
        None => "and you have had no check yet".to_string(),
    };
    let still = match (all.len(), long.len()) {
        (n, 0) => format!("{n} finding(s) are still open"),
        (0, c) => format!("CI on {c} card(s) QA passed has run for {} or longer", gizai_core::heartbeat::duration(core_board::SAFETY_CHECK_MS)),
        (n, c) => format!("{n} finding(s) are still open, and CI on {c} card(s) QA passed has run for {} or longer",
                          gizai_core::heartbeat::duration(core_board::SAFETY_CHECK_MS)),
    };
    let open = if all.is_empty() {
        String::new()
    } else {
        let open: Vec<Value> = all.iter().map(finding_json).collect();
        format!("The open findings:\n\n```json\n{}\n```\n\n", serde_json::to_string_pretty(&open).unwrap_or_default())
    };
    let ci = if long.is_empty() {
        String::new()
    } else {
        // GitHub cancels a job no runner picked up after 24 hours at most: that end wakes the Coordinator like any other
        let lines: Vec<String> = long.iter().map(|c| format!("- {}", c.line(now))).collect();
        format!("Cards whose CI still runs (when it ends, passed, failed or cancelled, Hersir offers the card to you again):\n\n{}\n\n",
                lines.join("\n"))
    };
    format!(
        "Safety check, {now}. Nothing changed on the board {quiet}, but {still}. This is only a safety check: \
         look whether one of them is stuck and needs you to act by your rules. When nothing needs doing, say so in one short sentence \
         and do nothing else: saying nothing is fine.\n\n\
         {open}{ci}\
         The free slots now (never start more runs than these allow):\n\n```json\n{slots}\n```",
        now = when(now), slots = serde_json::to_string_pretty(&slots_json(st)).unwrap_or_default(),
    )
}

/// HT-64: what happened since the Coordinator's last check, one line per card, in words: each new finding ("HT-12 (Review): On
/// hold (merge_conflict): …"), then each card that reached Review, Deploy or Done and has no new finding ("HT-55 passed QA:
/// waits for your review", "HT-54 merged"). At most `HAPPENED_LINES`, then how many more.
pub fn happened(new: &[Finding], reached: &[Reached]) -> Vec<String> {
    happened_with(new, reached, &[], &[])
}

/// HT-110: `happened`, with what happened to the cards' pull requests (`events`, the earliest first) after the new findings: "HT-12:
/// CI on pull request #459 failed: CI / macos-15", "HT-14: pull request #461 was closed without a merge". An event a new finding
/// already says (a card offered for a merge says how its CI ended) isn't said twice. Then, with the cards that reached Review,
/// Deploy or Done, the earliest first, the changes that woke no one (`changes`): "HT-12 failed QA: back in In progress", "HT-13
/// moved from In progress to Testing after Backend Agent's run", "HT-14 came off hold: taken off by Jeffrey"; a card with a new
/// finding is said by that finding.
pub fn happened_with(new: &[Finding], reached: &[Reached], events: &[PullEvent], changes: &[CardChange]) -> Vec<String> {
    let mut lines: Vec<String> = new.iter().map(|f| format!("{} ({}): {}", f.task, f.column, f.reason)).collect();
    for e in events {
        let said = new.iter().any(|f| f.task_id == e.task_id && f.reason.contains(&e.what));
        let line = e.line();
        if !said && !lines.contains(&line) {
            lines.push(line);
        }
    }
    let unsaid = |task_id: &str| !new.iter().any(|f| f.task_id == task_id);
    let mut moves: Vec<(i64, String)> = reached.iter().filter(|r| unsaid(&r.task_id)).map(|r| (r.at, r.line())).collect();
    moves.extend(changes.iter().filter(|c| unsaid(&c.task_id)).map(|c| (c.at, c.line())));
    // stable: reached first when at the same moment
    moves.sort_by_key(|(at, _)| *at);
    lines.extend(moves.into_iter().map(|(_, line)| line));
    if lines.len() > HAPPENED_LINES {
        let more = lines.len() - HAPPENED_LINES;
        lines.truncate(HAPPENED_LINES);
        lines.push(format!("and {more} more"));
    }
    lines
}

/// HT-64: the most cards a check's message names in what happened (`happened`).
const HAPPENED_LINES: usize = 30;
/// HT-64: a Coordinator's first check tells the cards that reached Review, Deploy or Done in this long before it.
const FIRST_LOOK_BACK_MS: i64 = 24 * 60 * 60_000;


/// HT-47: the line a project's board check shows in its Coordinator's thread, as Hersir's request there (HT-48's Projects tab
/// shows it while the check runs): "Board check of HT, 2026-12-14 14:05 UTC: 2 new findings: HT-12 (held), HT-14 (waiting)."
/// At most `REQUEST_CARDS` cards are named.
pub fn check_request(project_key: &str, new: &[Finding]) -> String {
    let named: Vec<String> = new.iter().take(REQUEST_CARDS).map(|f| format!("{} ({})", f.task, f.kind)).collect();
    let more = new.len().saturating_sub(REQUEST_CARDS);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    let findings = if new.len() == 1 { "finding" } else { "findings" };
    format!("Board check of {project_key}, {}: {} new {findings}: {}{more}.", when(ids::now_ms()), new.len(), named.join(", "))
}

/// HT-110: the line a safety check shows in its Coordinator's thread, as Hersir's request there: "Safety check of HT, 2026-12-15
/// 16:05 UTC: nothing new for 2 h, 3 findings still open." With cards QA passed whose CI has run long (`long`): "…, CI still runs
/// on HT-12 after 2 h." Without a check before (`quiet_ms` None): "no check yet".
pub fn safety_request(project_key: &str, open: usize, long: &[LongCi], quiet_ms: Option<i64>) -> String {
    let mut parts = vec![match quiet_ms {
        Some(ms) => format!("nothing new for {}", gizai_core::heartbeat::duration(ms)),
        None => "no check yet".to_string(),
    }];
    if open > 0 || long.is_empty() {
        parts.push(format!("{open} {} still open", if open == 1 { "finding" } else { "findings" }));
    }
    if !long.is_empty() {
        let cards: Vec<&str> = long.iter().take(REQUEST_CARDS).map(|c| c.task.as_str()).collect();
        let more = long.len().saturating_sub(REQUEST_CARDS);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        parts.push(format!("CI still runs on {}{more} after {}", cards.join(", "), gizai_core::heartbeat::duration(core_board::SAFETY_CHECK_MS)));
    }
    format!("Safety check of {project_key}, {}: {}.", when(ids::now_ms()), parts.join(", "))
}

/// HT-47: the most cards a board check's request names (`check_request`).
const REQUEST_CARDS: usize = 8;

/// Why no check may run now, for any project: watching the boards is off in Settings (HT-64), agents are paused in Settings, or
/// Hersir is quitting. HT-47: a Coordinator that is paused or over its budget, and a project whose check still runs, are skipped
/// one by one (`check_project`).
pub(crate) fn blocked(st: &AppState) -> Option<String> {
    if !crate::runs::watch_boards(st) {
        return Some("watching the boards is off in Settings".into());
    }
    if settings::get::<bool>(&st.db, "agents_paused").ok().flatten().unwrap_or(false) {
        return Some("agents are paused in Settings".into());
    }
    if crate::runs::is_closing(st) {
        return Some("Hersir is quitting".into());
    }
    None
}

/// One beat (`tick_all`), once a minute: Hersir looks at the boards in code (HT-64: the Coordinators' checks don't wait for
/// the Chief's interval).
/// HT-47: per project, its findings go to its Coordinator: a project with findings its Coordinator hasn't seen yet (or whose card
/// changed since) gets one check, in that Coordinator's own thread (`chat::start_check`); a project with nothing new gets none,
/// and costs nothing. HT-64: the check starts once the project has had no new finding for two minutes, or ten minutes after the
/// first new one at the latest (`core_board::Burst`), so a burst of changes goes in one check. Returns the handles of the checks
/// that started, one per project, in the projects' order. The look at the board reads the database (and finding the CLI can
/// start your login shell), so it runs on a thread that may wait, not on the async runtime's (GA-191).
pub async fn tick_all(st: &AppState, now: i64) -> Vec<tokio::task::JoinHandle<CheckSummary>> {
    let st = st.clone();
    tokio::task::spawn_blocking(move || tick_now(&st, now)).await.unwrap_or_default()
}

/// `tick_all`, with the handle of the first check that started (in the projects' order), for a board with one project; the
/// others run all the same. None: no check started.
pub async fn tick(st: &AppState, now: i64) -> Option<tokio::task::JoinHandle<CheckSummary>> {
    tick_all(st, now).await.into_iter().next()
}

fn tick_now(st: &AppState, now: i64) -> Vec<tokio::task::JoinHandle<CheckSummary>> {
    if blocked(st).is_some() {
        // Nothing waits meanwhile: once checks may run again, what is new then starts its own burst.
        st.chat.bursts.lock().unwrap().clear();
        return vec![];
    }
    let cx = context(st, now);
    let all = match core_board::check(&st.db, &cx) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("hersir: the board check failed: {e}");
            return vec![];
        }
    };
    // HT-110: QA-passed cards whose CI has run for long: no finding, but their project's safety check counts them
    let long = core_board::long_ci(&st.db, &cx).unwrap_or_else(|e| {
        eprintln!("hersir: the board check couldn't read how long CI has run: {e}");
        vec![]
    });
    let mut started = vec![];
    let mut with_findings = HashSet::new();
    // In the projects' order; a card in no project has no Coordinator to check it.
    for project in projects::list(&st.db).unwrap_or_default() {
        let mine: Vec<Finding> = all.iter().filter(|f| f.project_id.as_deref() == Some(project.id.as_str())).cloned().collect();
        let long: Vec<LongCi> = long.iter().filter(|c| c.project_id == project.id).cloned().collect();
        if mine.is_empty() && long.is_empty() {
            continue;
        }
        if !mine.is_empty() {
            with_findings.insert(project.id.clone());
        }
        match check_project(st, &project, &mine, &long, now) {
            Ok(Some(h)) => started.push(h),
            Ok(None) => {}
            Err(e) => eprintln!("hersir: {}'s board check couldn't start: {e}", project.key),
        }
    }
    // HT-64: a project with no finding left has nothing waiting
    st.chat.bursts.lock().unwrap().retain(|p, _| with_findings.contains(p));
    started
}

/// HT-47: the board check of `project` with its findings `mine`, when its Coordinator hasn't seen one of them yet (or its card
/// changed since): it starts in the Coordinator's own thread (`chat::start_check`). HT-64: once its new findings have settled
/// (`core_board::Burst::note`, at the beat `now`): until then they wait. None, and nothing spent, when there is nothing new, when
/// they wait, or when it can't run now: the Coordinator is paused or over its budget, its checks paused after three failures in
/// a row (until it is changed or resumed), or its check from before, or a turn in its thread, still runs. Its findings stay new
/// then, so a later beat offers them again; what came while its check ran starts a burst of its own once that check ended. A
/// project without a Coordinator gets one first. HT-110: with nothing new, a safety check once the Coordinator's last check is
/// `core_board::SAFETY_CHECK_MS` old and wasn't one itself (`core_board::safety_due`), for its open findings or for its cards QA
/// passed whose CI has run that long (`long`, also before its first check): its message says so (`safety_prompt`), and its run
/// keeps `core_board::SAFETY_SEEN` among what it saw.
fn check_project(st: &AppState, project: &Project, mine: &[Finding], long: &[LongCi], now: i64)
    -> Result<Option<tokio::task::JoinHandle<CheckSummary>>, String> {
    if chat::checking_project(st, &project.id) {
        return Ok(None);
    }
    let agent = match crate::coordinator::of(st, &project.id)? {
        Some(a) => a,
        None => {
            crate::coordinator::after_save(st, &st.you_id, &project.id);
            crate::coordinator::of(st, &project.id)?.ok_or_else(|| format!("{} has no Coordinator", project.key))?
        }
    };
    let new = core_board::new_findings(&st.db, &agent.actor_id, mine).map_err(|e| e.to_string())?;
    // HT-110: nothing new: a safety check when the Coordinator had none for a while, else nothing
    let last = if new.is_empty() { core_board::last_check(&st.db, &agent.actor_id).map_err(|e| e.to_string())? } else { None };
    let safety = new.is_empty()
        && ((!mine.is_empty() && core_board::safety_due(last, now)) || (!long.is_empty() && core_board::safety_due_for_ci(last, now)));
    let last = last.map(|(at, _)| at);
    let due = {
        let mut bursts = st.chat.bursts.lock().unwrap();
        if new.is_empty() {
            bursts.remove(&project.id);
            if !safety {
                return Ok(None);
            }
            true
        } else {
            bursts.entry(project.id.clone()).or_default().note(now, &new)
        }
    };
    if !due || agent.board_check_paused.is_some() || chat::ready(st, agent.clone()).is_err() {
        return Ok(None);
    }
    if let Some(thread) = coordinator::thread_id(&st.db, &project.id).map_err(|e| e.to_string())?
        && chat::answering(st, &thread) {
        return Ok(None);
    }
    let (prompt, request) = if safety {
        (safety_prompt(st, mine, long, last), safety_request(&project.key, mine.len(), long, last.map(|at| now - at)))
    } else {
        (check_prompt(st, &agent.actor_id, &project.id, mine, &new), check_request(&project.key, &new))
    };
    let mut saw = core_board::seen_of(mine);
    if safety {
        saw.push(core_board::Seen { key: core_board::SAFETY_SEEN.into(), stamp: 0 });
    }
    let started = chat::start_check(st, project, prompt, request, saw)?;
    st.chat.bursts.lock().unwrap().remove(&project.id);
    Ok(Some(started))
}
