//! HT-72: the Chief's heartbeat, on top of HT-64's wake-ups (`board`), which don't change. Every N minutes (the Chief's
//! `board_check_minutes`, 5 to 1440; empty or 0 is off), while watching the boards is on (Settings → Runs, HT-64), agents aren't
//! paused in Settings and Hersir isn't quitting, Hersir stamps `board_checked_at` and looks across all projects, in code, for what
//! is stuck (`look`, `gizai_core::heartbeat`). No model runs for this look. Only what the Chief wasn't given yet, or what changed
//! since, gets it one short turn (`chat::start_heartbeat`); with nothing new there is no turn and nothing is spent. Three failed
//! turns in a row pause the heartbeat (`board_check_paused`); changing the interval (or anything else of the Chief's, or resuming
//! it) starts it again (`team::update_agent`). The minute timer in `lib.rs` calls `tick` after HT-64's `board::tick_all`.
//! HT-73: each beat also posts a summary of what moved on the boards in a quiet main chat, in code (`board_summary::post`).
use gizai_core::board::Finding;
use gizai_core::heartbeat::{self as core_hb, Blocked, ProjectLook, Stuck};
use gizai_core::model::Project;
use gizai_core::team::Member;
use gizai_core::{board as core_board, projects, runs as core_runs, team};

use crate::AppState;
use crate::chat::{self, HeartbeatSummary};

/// One minute's beat: when the Chief's heartbeat is due (`heartbeat::due`) and may beat (on, not paused after failures, watching the
/// boards on, agents not paused, Hersir not quitting, no turn of it still running, and the Chief can answer: not paused, not over
/// its budget), Hersir stamps `board_checked_at` and looks; what is new starts one turn of the Chief. Returns its handle when one
/// started. The look reads the database (and finding a Coordinator's CLI can start your login shell), so it runs on a thread that
/// may wait, not on the async runtime's (GA-191).
pub async fn tick(st: &AppState, now: i64) -> Option<tokio::task::JoinHandle<HeartbeatSummary>> {
    let st = st.clone();
    tokio::task::spawn_blocking(move || tick_now(&st, now)).await.ok().flatten()
}

fn tick_now(st: &AppState, now: i64) -> Option<tokio::task::JoinHandle<HeartbeatSummary>> {
    let chief = team::chat_agent(&st.db).ok().flatten()?;
    if chief.board_check_paused.is_some() || !core_hb::due(chief.board_check_minutes, chief.board_checked_at, now) {
        return None;
    }
    if crate::board::blocked(st).is_some() || chat::heartbeat_running(st) {
        return None;
    }
    // The Chief paused or over its budget: the beat waits, and costs nothing.
    let chief = chat::ready(st, chief).ok()?;
    if let Err(e) = core_board::touch(&st.db, &chief.actor_id, now) {
        eprintln!("hersir: stamping the Chief's heartbeat failed: {e}");
        return None;
    }
    // HT-73: a quiet main chat gets a summary of what moved on the boards, built in code: no turn, nothing spent
    crate::board_summary::post(st, now);
    let items = match look(st, now) {
        Ok(items) => items,
        Err(e) => {
            eprintln!("hersir: the Chief's heartbeat couldn't look at the boards: {e}");
            return None;
        }
    };
    let seen = core_board::seen(&st.db, &chief.actor_id).unwrap_or_default();
    let new = core_hb::new_items(&items, &seen);
    if new.is_empty() {
        return None;
    }
    let for_you: Vec<String> = new.iter().filter(|i| i.for_you()).map(|i| i.line(now)).collect();
    match chat::start_heartbeat(st, chief, prompt(&new, now), for_you, core_hb::saw_of(&items)) {
        Ok(h) => Some(h),
        Err(e) => {
            eprintln!("hersir: the Chief's heartbeat couldn't start: {e}");
            None
        }
    }
}

/// The message of a turn of the Chief's heartbeat: the stuck items it wasn't told of yet (`new`), one line each, at most
/// `heartbeat::PROMPT_ITEMS`, then "and N more".
pub fn prompt(new: &[Stuck], now: i64) -> String {
    let lines: Vec<String> = core_hb::lines(new, now).into_iter().map(|l| format!("- {l}")).collect();
    format!(
        "Heartbeat, {when}. What Hersir found stuck on the boards that you weren't told of yet:\n\n{lines}\n\n\
         Handle each line by your rules, then end with your one or two lines, or with \"{quiet}\".",
        when = crate::board::when(now), lines = lines.join("\n"), quiet = chat::HEARTBEAT_QUIET,
    )
}

/// What is stuck across all projects at `now`, in code (`gizai_core::heartbeat`), Coordinators first: per project with findings,
/// its Coordinator when it doesn't take them, and its cards that stand still, with why its Coordinator can't run when Hersir knows
/// it (`blocked`). A card the Chief was told of that is still stuck comes as `again`. A Coordinator with a turn in its thread
/// within a chat answer's time limit takes its findings once that turn ends: it isn't stuck.
pub fn look(st: &AppState, now: i64) -> Result<Vec<Stuck>, String> {
    let all = crate::board::findings(st, now)?;
    let chief = team::chat_agent(&st.db).map_err(|e| e.to_string())?;
    let told = match &chief {
        Some(c) => core_hb::history(&st.db, &c.actor_id).map_err(|e| e.to_string())?,
        None => vec![],
    };
    let mut out = vec![];
    for project in projects::list(&st.db).map_err(|e| e.to_string())? {
        let mine: Vec<Finding> = all.iter().filter(|f| f.project_id.as_deref() == Some(project.id.as_str())).cloned().collect();
        if mine.is_empty() {
            continue;
        }
        // A project without a Coordinator gets one at the next board beat (`board::check_project`)
        let Some(agent) = crate::coordinator::of(st, &project.id)? else { continue };
        let new_since = st.chat.bursts.lock().unwrap().get(&project.id).map(|b| b.first()).filter(|f| *f > 0);
        let p = ProjectLook { id: project.id.clone(), key: project.key.clone(), coordinator_id: agent.actor_id.clone(), coordinator: agent.name.clone(),
                              findings: mine, new_since };
        let mut c = core_hb::candidates(&st.db, &p, now).map_err(|e| e.to_string())?;
        if c.is_empty() {
            continue;
        }
        let turn = turn_age(st, &project, now);
        let why = blocked(st, &agent, turn, now);
        if why.is_none() && turn.is_some() {
            c.untaken.clear();
        }
        out.extend(core_hb::items(&p, &c, why.as_ref(), &told, now));
    }
    core_hb::sort(&mut out);
    Ok(out)
}

/// How long the turn in the Coordinator's thread of `project` has run at `now` (ms): a chat turn, its board check or its look at a
/// question. None when none runs there; one still starting counts as just started.
fn turn_age(st: &AppState, project: &Project, now: i64) -> Option<i64> {
    let thread = gizai_core::coordinator::thread_id(&st.db, &project.id).ok().flatten()?;
    if !chat::answering(st, &thread) {
        return None;
    }
    let started = chat::live_run(st, &thread).and_then(|r| core_hb::run_started_at(&st.db, &r).ok().flatten()).unwrap_or(now);
    Some((now - started).max(0))
}

/// Why the Coordinator `agent` can't take its findings, when Hersir knows it: it is paused, over its budget, its checks paused after
/// three failures, its CLI isn't ready, or a turn has run in its thread (`turn`, its age) for longer than a chat answer's time limit.
/// Each with what you can do.
fn blocked(st: &AppState, agent: &Member, turn: Option<i64>, now: i64) -> Option<Blocked> {
    let name = &agent.name;
    let b = |code: &str, why: String, todo: String| Some(Blocked { code: code.into(), why, todo });
    if agent.status != "active" {
        return b("paused", format!("{name} is paused"), format!("resume {name} on the Team page"));
    }
    if let Some(budget) = agent.budget_usd_micros {
        let spent = core_runs::agent_spend_since(&st.db, &agent.actor_id, core_runs::month_start_ms(now)).unwrap_or(0);
        if spent >= budget {
            return b("budget", format!("{name} has used its monthly budget (${:.2} of ${:.2})", spent as f64 / 1e6, budget as f64 / 1e6),
                     format!("raise {name}'s monthly budget in its settings"));
        }
    }
    if let Some(why) = &agent.board_check_paused {
        return b("checks_paused", format!("its board checks paused after failures: {}", why.trim_end_matches('.')),
                 format!("look at its last failed check in its thread, then change or resume {name} to start its checks again"));
    }
    if let Err(e) = chat::question_ready(st, agent) {
        return b("cli", format!("its CLI isn't ready: {}", e.trim_end_matches('.')),
                 format!("set {name}'s Runs on to a Claude Code CLI that works (its settings, or Settings → Defaults)"));
    }
    let limit = i64::try_from(chat::caps(st).max_time.as_millis()).unwrap_or(i64::MAX);
    if let Some(age) = turn && age > limit {
        return b("busy", format!("a turn has run in its thread for {}, longer than a chat answer's limit of {}", core_hb::duration(age),
                                 core_hb::duration(limit)),
                 format!("look at {name}'s thread, and stop that turn if it hangs"));
    }
    None
}
