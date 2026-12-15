//! HT-73: a quiet chat shows what moved on the boards, by itself. At each beat of the Chief's heartbeat (HT-72, `heartbeat::tick`)
//! Hersir posts one summary in the main chat when the chat has been quiet and something moved (`post`): built from the boards in
//! code (`gizai_core::board_summary`), as a message of the Chief's, with no model turn, so nothing is spent. It doesn't go to the
//! Chief's CLI session (`chat::turn` leaves it out) and isn't a message of yours. A beat that posts nothing costs nothing.
use std::collections::HashMap;

use gizai_core::board_summary::{self as core_summary, Live, Summary};
use gizai_core::chat::{self as core_chat, ChatMessage};
use gizai_core::team;

use crate::AppState;

/// A beat at `now` (Unix ms): posts one summary in the main chat when all of these hold, and returns it; else nothing.
/// - There is a Chief and a main chat, no turn runs there and nothing waits in its queue.
/// - Your last message there (without one, the chat's start) is at least 30 minutes old, and no summary came since it, unless 5
///   cards changed column or finished since that summary (`core_summary::since`).
/// - Something changed on the boards since your last message, or since the last summary when that came later
///   (`core_summary::changed_since`).
/// - It has at least 3 rows over all projects (`rows`).
///
/// Blocking: it reads the database.
pub fn post(st: &AppState, now: i64) -> Option<ChatMessage> {
    let chief = team::chat_agent(&st.db).ok().flatten()?;
    let main = core_chat::main_thread_id(&st.db).ok().flatten()?;
    if crate::chat::answering(st, &main) || !core_chat::queue(&st.db, &main).ok()?.is_empty() {
        return None;
    }
    let quiet = core_summary::quiet(&st.db, &main).ok()?;
    let since = core_summary::since(&st.db, &quiet, now).ok().flatten()?;
    if !core_summary::changed_since(&st.db, since).ok()? {
        return None;
    }
    let summary = match rows(st, since) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("hersir: the summary of the boards couldn't read them: {e}");
            return None;
        }
    };
    if !summary.enough() {
        return None;
    }
    crate::chat::post_summary(st, &main, &chief.actor_id, summary.text(), summary.meta())
}

/// What a summary since `since` holds now: the cards with a run working and their agents (`runs::live`), what waits for you as
/// Waiting for you counts it (`waiting::entries`: a question, an OK or a review, each with its card; a card on hold is its own
/// group), what is on hold besides, and what finished since (`core_summary::projects`).
pub fn rows(st: &AppState, since: i64) -> Result<Summary, String> {
    let names: HashMap<String, String> = team::all_agents(&st.db).map_err(|e| e.to_string())?.into_iter()
        .map(|(_, m)| (m.actor_id, m.name)).collect();
    let running: Vec<Live> = crate::runs::live(st).into_iter()
        .map(|l| Live { agent: names.get(&l.agent_id).cloned().unwrap_or_default(), task_id: l.task_id })
        .collect();
    let waiting: Vec<String> = crate::waiting::entries(st, false)?.into_iter()
        .filter(|w| !matches!(w.kind.as_str(), "hold" | "run_for_me"))
        .filter_map(|w| w.card.map(|c| c.id))
        .collect();
    let projects = core_summary::projects(&st.db, &running, &waiting, since).map_err(|e| e.to_string())?;
    Ok(Summary { since, projects })
}
