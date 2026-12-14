//! The board check on the Chief's heartbeat. Once a minute (`lib.rs`), when its interval has passed, Gizai looks
//! at the board in code (`gizai_core::board::check`); only findings not seen yet start the model. Nothing new: nothing starts
//! and nothing is spent. HT-47: per project, by its Coordinator: a project whose Coordinator hasn't seen one of its findings yet
//! gets a check in that Coordinator's own thread (`chat::start_check`), which posts in the main chat only when it did something
//! or asked you something. The Chief's own chat turns run no check.
use gizai_core::board::{self as core_board, Context, Finding};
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

/// The check run's message: the new findings, how many it saw before, and the free slots.
pub fn check_prompt(st: &AppState, all: &[Finding], new: &[Finding]) -> String {
    let new_json: Vec<Value> = new.iter().map(finding_json).collect();
    format!(
        "Board check, {now}. {n} new finding(s) since your last check, to handle by your rules:\n\n```json\n{new}\n```\n\n\
         {seen} other finding(s) you saw before are unchanged (check_board lists everything).\n\n\
         The free slots now (never start more runs than these allow):\n\n```json\n{slots}\n```",
        now = when(ids::now_ms()), n = new.len(), new = serde_json::to_string_pretty(&new_json).unwrap_or_default(),
        seen = all.len() - new.len(), slots = serde_json::to_string_pretty(&slots_json(st)).unwrap_or_default(),
    )
}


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

/// HT-47: the most cards a board check's request names (`check_request`).
const REQUEST_CARDS: usize = 8;

/// Why no check may run now, for any project: agents are paused in Settings, or Hersir is quitting. HT-47: a Coordinator that is
/// paused or over its budget, and a project whose check still runs, are skipped one by one (`check_project`).
fn blocked(st: &AppState) -> Option<String> {
    if settings::get::<bool>(&st.db, "agents_paused").ok().flatten().unwrap_or(false) {
        return Some("agents are paused in Settings".into());
    }
    if crate::runs::is_closing(st) {
        return Some("Hersir is quitting".into());
    }
    None
}

/// One beat (`tick_all`): when the Chief's board check is on (`board_check_minutes`, HT-49 moves it), not paused after failures from before
/// HT-47, and its interval has passed, Gizai looks at the board. HT-47: per project, its findings go to its Coordinator: a
/// project with findings its Coordinator hasn't seen yet (or whose card changed since) gets one check, in that Coordinator's
/// own thread (`chat::start_check`); a project with nothing new gets none, and costs nothing. Returns the handles of the checks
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
    let Some(chief) = team::chat_agent(&st.db).ok().flatten() else { return vec![] };
    let Some(every) = chief.board_check_minutes.filter(|m| *m > 0).map(|m| m * 60_000) else { return vec![] };
    if chief.board_check_paused.is_some() || matches!(chief.board_checked_at, Some(last) if now - last < every) {
        return vec![];
    }
    if blocked(st).is_some() {
        return vec![];
    }
    let _ = core_board::touch(&st.db, &chief.actor_id, now);
    let all = match findings(st, now) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("hersir: the board check failed: {e}");
            return vec![];
        }
    };
    let mut started = vec![];
    // In the projects' order; a card in no project has no Coordinator to check it.
    for project in projects::list(&st.db).unwrap_or_default() {
        let mine: Vec<Finding> = all.iter().filter(|f| f.project_id.as_deref() == Some(project.id.as_str())).cloned().collect();
        if mine.is_empty() {
            continue;
        }
        match check_project(st, &project, &mine) {
            Ok(Some(h)) => started.push(h),
            Ok(None) => {}
            Err(e) => eprintln!("hersir: {}'s board check couldn't start: {e}", project.key),
        }
    }
    started
}

/// HT-47: the board check of `project` with its findings `mine`, when its Coordinator hasn't seen one of them yet (or its card
/// changed since): it starts in the Coordinator's own thread (`chat::start_check`). None, and nothing spent, when there is
/// nothing new, or when it can't run now: the Coordinator is paused or over its budget, its checks paused after three failures
/// in a row (until it is changed or resumed), or its check from before, or a turn in its thread, still runs. Its findings stay
/// new then, so the next beat offers them again. A project without a Coordinator gets one first.
fn check_project(st: &AppState, project: &Project, mine: &[Finding]) -> Result<Option<tokio::task::JoinHandle<CheckSummary>>, String> {
    let agent = match crate::coordinator::of(st, &project.id)? {
        Some(a) => a,
        None => {
            crate::coordinator::after_save(st, &st.you_id, &project.id);
            crate::coordinator::of(st, &project.id)?.ok_or_else(|| format!("{} has no Coordinator", project.key))?
        }
    };
    if agent.board_check_paused.is_some() || chat::checking_project(st, &project.id) || chat::ready(st, agent.clone()).is_err() {
        return Ok(None);
    }
    if let Some(thread) = coordinator::thread_id(&st.db, &project.id).map_err(|e| e.to_string())?
        && chat::answering(st, &thread) {
        return Ok(None);
    }
    let new = core_board::new_findings(&st.db, &agent.actor_id, mine).map_err(|e| e.to_string())?;
    if new.is_empty() {
        return Ok(None);
    }
    let prompt = check_prompt(st, mine, &new);
    let request = check_request(&project.key, &new);
    chat::start_check(st, project, prompt, request, core_board::seen_of(mine)).map(Some)
}
