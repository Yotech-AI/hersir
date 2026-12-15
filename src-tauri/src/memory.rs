//! Memory in Gizai's prompts (GA-19): the Memory block of the Chief's chat answers (`gizai_core::memory::prompt_block`).
//! HT-89: only the Chief's: a card's run, a Coordinator's turn, a board check and a look at a question get none, and a run's
//! `learned` lines are no longer saved (`runs::learned_note` shows them on the run).
//! HT-90: Memory is the Chief's, at most 10,000 characters in `Chief/`, all of which go into every Chief turn; the rest is in
//! `Chief/Archive/`. Claude Code's own memory is no longer imported at start (GA-85 did that).
use gizai_core::memory::{self, Context, Who};
use gizai_core::team::Member;

use crate::AppState;

fn you(st: &AppState) -> String {
    gizai_core::users::list(&st.db).ok().and_then(|l| l.into_iter().find(|p| p.id == st.you_id)).map(|p| p.name)
        .unwrap_or_else(|| "the user".into())
}

/// The Chief's Memory block for a chat answer (HT-89: only the Chief's turns get one): `Memory: {chars} of 10,000 characters.`, then
/// `Chief/Notes` (made the first time) and its other live notes in full; nothing from `Chief/Archive/` (HT-90). Empty when memory is
/// off (Settings → Runs).
pub fn lead_block(st: &AppState, agent: &Member) -> String {
    if !memory::agent_uses(&st.db, &agent.actor_id) {
        return String::new();
    }
    if let Err(e) = memory::ensure_lead_notes(&st.db, &agent.actor_id, &you(st)) {
        eprintln!("hersir: making Chief/Notes failed: {e}");
    }
    match memory::prompt_block(&st.db, &Who::Lead(agent.actor_id.clone()), &Context::default()) {
        Ok(b) => b.text,
        Err(e) => {
            eprintln!("hersir: reading memory for the Chief's prompt failed: {e}");
            String::new()
        }
    }
}
