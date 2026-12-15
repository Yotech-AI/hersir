//! HT-88 QA: what a Coordinator's session was told of its project's AGENTS.md (`chat::SessionState::told_agents_md`) is kept
//! with the chat, in the `told_memory` column after a line break, so it needs no migration; a session from before HT-88, and
//! the Chief's, have none.
use gizai_core::chat::{self, SessionState};
use gizai_core::model::*;
use gizai_core::{db::Db, seed, team};

fn thread() -> (Db, String) {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let th = chat::create_thread(&db, &s.you_id, &lead, "Hi").unwrap();
    (db, th)
}

fn column(db: &Db, th: &str) -> Option<String> {
    db.read(|c| Ok(c.query_row("SELECT told_memory FROM chat_threads WHERE id=?1", [th], |r| r.get(0))?)).unwrap()
}

fn state(told_memory: Option<&str>, told_agents_md: Option<&str>) -> SessionState {
    SessionState { at: Some(1), context_tokens: Some(2), window: Some(3), told_day: Some("2026-12-15".into()),
                   told_memory: told_memory.map(String::from), told_agents_md: told_agents_md.map(String::from), told_team_rules: None }
}

#[test]
fn what_a_session_was_told_of_memory_and_agents_md_comes_back_as_it_was_recorded() {
    let (db, th) = thread();
    // a new chat: nothing told
    let s = chat::session_state(&db, &th).unwrap();
    assert_eq!((s.told_memory, s.told_agents_md), (None, None));

    // a Coordinator's: both fingerprints, in the one column
    let (mem, md) = ("a1b2".repeat(16), "c3d4".repeat(16));
    chat::record_session_state(&db, &th, &state(Some(&mem), Some(&md))).unwrap();
    let back = chat::session_state(&db, &th).unwrap();
    assert_eq!((back.told_memory.as_deref(), back.told_agents_md.as_deref()), (Some(mem.as_str()), Some(md.as_str())));
    assert_eq!((back.at, back.context_tokens, back.window, back.told_day.as_deref()), (Some(1), Some(2), Some(3), Some("2026-12-15")));
    assert_eq!(column(&db, &th), Some(format!("{mem}\n{md}")));

    // told there is none (empty), with an empty Memory block (empty too)
    chat::record_session_state(&db, &th, &state(Some(""), Some(""))).unwrap();
    let back = chat::session_state(&db, &th).unwrap();
    assert_eq!((back.told_memory.as_deref(), back.told_agents_md.as_deref()), (Some(""), Some("")));

    // the Chief's: Memory only, the column as before HT-88
    chat::record_session_state(&db, &th, &state(Some(&mem), None)).unwrap();
    assert_eq!(column(&db, &th), Some(mem.clone()));
    let back = chat::session_state(&db, &th).unwrap();
    assert_eq!((back.told_memory.as_deref(), back.told_agents_md), (Some(mem.as_str()), None));

    // nothing told at all
    chat::record_session_state(&db, &th, &state(None, None)).unwrap();
    assert_eq!(column(&db, &th), None);
    let back = chat::session_state(&db, &th).unwrap();
    assert_eq!((back.told_memory, back.told_agents_md), (None, None));
}

#[test]
fn a_session_recorded_before_ht88_reads_as_told_its_memory_and_nothing_of_agents_md() {
    let (db, th) = thread();
    // as an older build wrote it: the Memory's fingerprint alone
    db.write(None, |w| {
        w.conn().execute("UPDATE chat_threads SET session_at=5, told_day='2026-12-14', told_memory='ab12' WHERE id=?1", [&th])?;
        Ok(())
    }).unwrap();
    let s = chat::session_state(&db, &th).unwrap();
    assert_eq!((s.told_memory.as_deref(), s.told_agents_md.as_deref()), (Some("ab12"), None));
}
