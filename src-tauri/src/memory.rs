//! Memory in Gizai's prompts (GA-19): the Memory block of the Chief's chat answers (`gizai_core::memory::prompt_block`).
//! HT-89: only the Chief's: a card's run, a Coordinator's turn, a board check and a look at a question get none, and a run's
//! `learned` lines are no longer saved (`runs::learned_note` shows them on the run).
//! At start-up, the notes agents kept in Claude Code's own memory come in (GA-85, `gizai_core::memory_import`).
use gizai_core::memory::{self, Context, Who};
use gizai_core::memory_import::{self, Report};
use gizai_core::team::Member;

use crate::AppState;

fn you(st: &AppState) -> String {
    gizai_core::users::list(&st.db).ok().and_then(|l| l.into_iter().find(|p| p.id == st.you_id)).map(|p| p.name)
        .unwrap_or_else(|| "the user".into())
}

/// The Chief's Memory block for a chat answer (HT-89: only the Chief's turns get one): `Chief/Notes` (made the first time) and its other
/// notes in full, then the paths of the rest. Empty when memory is off (Settings → Runs, or its agent form).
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

/// Claude Code's own memory notes into Gizai's memory, once per file (GA-85): the Markdown files in `projects/*/memory/`
/// of every Claude Code account in Settings → Coding CLIs (its CLAUDE_CONFIG_DIR, else Gizai's, else ~/.claude) become
/// notes in `Chief/Imported/`, from the folders of Gizai's own places only (`memory_import::places`: the projects'
/// linked folders, the cards' worktrees, the Chief's code copies and working folder), and `Chief/Notes` gets an
/// open thread to sort them. When Gizai starts, after the migrations; your home folder is $HOME (your profile folder on
/// Windows).
pub fn import_claude(st: &AppState) -> Report {
    let home = gizai_core::clis::home();
    let inherited = |name: &str| std::env::var(name).ok();
    let day = crate::tools::ymd(gizai_core::ids::now_ms());
    let done = memory_import::claude_dirs(&st.db, &home, &inherited)
        .and_then(|dirs| Ok((dirs, memory_import::places(&st.db, &st.data_dir)?)))
        .and_then(|(dirs, places)| memory_import::import(&st.db, &dirs, &places, &home, &st.you_id, &you(st), &day));
    match done {
        Ok(r) => {
            if !r.imported.is_empty() || !r.skipped.is_empty() {
                eprintln!("hersir: {} notes came from Claude Code's own memory into Chief/Imported/ ({} files could not; {} folders of other \
paths, with {} notes, were left out)", r.imported.len(), r.skipped.len(), r.left_out.folders, r.left_out.notes);
                (st.notify)(crate::runs::Note::RowsChanged("docs"));
            }
            r
        }
        Err(e) => {
            eprintln!("hersir: importing Claude Code's own memory notes failed: {e}");
            Report::default()
        }
    }
}
