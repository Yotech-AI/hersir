//! First start (GA-162): the onboarding a new install shows. It asks your name and your team's name and which coding CLIs
//! to use (Settings → Coding CLIs: `find_clis`, `save_clis`), then opens the main chat with a welcome message (HT-8).
//! HT-20: it no longer offers to import MCP servers: Hersir keeps none. The rest is `gizai_core::onboarding`.
use std::path::PathBuf;

use gizai_core::folders::{self, Places};
use gizai_core::onboarding::{self as core_onboarding, OnboardingInput};
use gizai_core::project_scan::{self, ProjectScan};

use crate::AppState;
use crate::chat::TurnSummary;
use crate::runs::Note;

/// Set to 1 for Hersir to start as if the onboarding was skipped: the scripts that start it on a new, empty data folder
/// (`scripts/smoke-cage.sh`, `run.sh` and the others), so they never stop at it. GIZAI_SKIP_ONBOARDING still works.
pub const SKIP_ENV: &str = "HERSIR_SKIP_ONBOARDING";

/// Whether the onboarding waits: on a new install, until it is finished or skipped. One that can't be read doesn't wait:
/// the seed made a working app already.
pub fn pending(st: &AppState) -> bool {
    core_onboarding::pending(&st.db).unwrap_or_else(|e| {
        eprintln!("hersir: reading whether the first start's onboarding waits failed: {e}");
        false
    })
}

/// Skip: the onboarding no longer waits; nothing else changes.
pub fn skip(st: &AppState) -> Result<(), String> {
    if core_onboarding::skip(&st.db).map_err(|e| e.to_string())? {
        (st.notify)(Note::RowsChanged("settings"));
    }
    Ok(())
}

/// When Hersir starts (`open_state`) with `HERSIR_SKIP_ONBOARDING=1` (or `GIZAI_SKIP_ONBOARDING=1`): the onboarding is
/// skipped, as `skip` does.
pub(crate) fn skip_at_start(db: &gizai_core::db::Db) {
    if gizai_agents::env::var(SKIP_ENV).is_some_and(|v| v.trim() == "1")
        && let Err(e) = core_onboarding::skip(db)
    {
        eprintln!("hersir: skipping the first start's onboarding ({SKIP_ENV}=1) failed: {e}");
    }
}

/// Finish: saves your name, the team's and the agents' coding CLI (`gizai_core::onboarding::finish`), then, when the
/// Chief can answer, sends the welcome message (`gizai_core::onboarding::WELCOME`, or the input's own first message) as
/// yours in the chat with the Chief (`chat::main_chat`, made now on a new install) and starts the Chief's answer to it.
/// Returns that chat's id, and a handle that resolves when the answer has ended. None when the Chief can't answer
/// (`lead_can_chat`), or its answer couldn't start (why goes to stderr): the names and the CLI are saved all the same.
pub async fn finish(st: &AppState, input: OnboardingInput) -> Result<Option<(String, tokio::task::JoinHandle<TurnSummary>)>, String> {
    let st2 = st.clone();
    let first = core_onboarding::first_message(&input).to_string();
    // Off the async threads: finding Claude Code may ask your login shell.
    let can_chat = tokio::task::spawn_blocking(move || -> Result<bool, String> {
        core_onboarding::finish(&st2.db, &st2.you_id, &input).map_err(|e| e.to_string())?;
        Ok(lead_can_chat(&st2))
    }).await.map_err(|e| e.to_string())??;
    (st.notify)(Note::RowsChanged("actors"));
    (st.notify)(Note::RowsChanged("teams"));
    if !can_chat {
        return Ok(None);
    }
    match crate::chat::send(st, None, first, None).await {
        Ok(started) => Ok(Some(started)),
        Err(e) => {
            eprintln!("hersir: the welcome message to the Chief could not be sent: {e}");
            Ok(None)
        }
    }
}

/// The git repositories in `folder` (`~/` is your home folder), each with the project that has its folder already. It
/// reads files only (`gizai_core::project_scan`).
pub fn scan_projects(st: &AppState, folder: &str) -> Result<ProjectScan, String> {
    let home = Places::without_checkouts(&st.db).home;
    // a path that isn't a full one goes on as typed: the scan says what to give instead
    let path = folders::normalize(folder, &home).unwrap_or_else(|| PathBuf::from(folder.trim()));
    let projects: Vec<(String, PathBuf)> = gizai_core::projects::list(&st.db).map_err(|e| e.to_string())?.into_iter()
        .filter_map(|p| Some((p.name, PathBuf::from(p.repo_path.filter(|r| !r.trim().is_empty())?))))
        .collect();
    Ok(project_scan::scan(&path, &projects))
}

/// The usual projects folder in your home folder that holds a repository (`project_scan::guess`).
pub fn projects_folder_guess(st: &AppState) -> Option<String> {
    let home = Places::without_checkouts(&st.db).home;
    if home.as_os_str().is_empty() {
        return None;
    }
    project_scan::guess(&home).map(|p| p.display().to_string())
}

/// Whether the Chief can answer in a new chat: an agent has Chat on, and the coding CLI it runs on is one the chat
/// offers without a problem (`chat::clis`: a Claude Code CLI whose program is found).
fn lead_can_chat(st: &AppState) -> bool {
    let Ok(Some(lead)) = gizai_core::team::chat_agent(&st.db) else {
        return false;
    };
    // HT-22: on its line (`runs_on::effective`)
    let Ok(lead) = gizai_core::runs_on::effective(&st.db, lead) else {
        return false;
    };
    let on = lead.adapter.as_deref().map(str::trim).filter(|a| !a.is_empty()).unwrap_or(gizai_core::clis::CLAUDE_CODE).to_string();
    crate::chat::clis(st).is_ok_and(|list| list.iter().any(|c| c.id == on && c.problem.is_none()))
}
