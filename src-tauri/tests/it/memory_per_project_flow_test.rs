//! GA-172 QA end to end: when Gizai started on data from before the notes per project, the learned lines in the agents'
//! Notes moved to their notes per project, once. HT-90 turned that off: Memory is the Chief's, so at the first start the
//! agents' notes move to the Chief's archive as they are (`Chief/Archive/Agents/<name>/…`), no learned line moves to a note
//! per project, and a second start changes no note.
#[path = "../support/data_lock.rs"]
mod data_lock;

use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{projects, seed, settings, team};
use gizai_lib::AppState;

/// Every note as you see it, by path, with its version.
fn versions(st: &AppState) -> Vec<(String, i64)> {
    let mut v: Vec<(String, i64)> = memory::list(&st.db, &Who::Person(st.you_id.clone())).unwrap().into_iter()
        .map(|n| (n.path, n.current_version)).collect();
    v.sort();
    v
}

/// A note in agent `agent`'s folder as a Hersir from before HT-90 kept it (`Agents/<name>/<title>`): new notes go in Chief/ only
/// now, so it is written there and put in place by SQL.
fn old_agent_note(db: &gizai_core::db::Db, you: &str, agent: &str, path: &str, body: &str) -> String {
    let id = memory::write(db, &Who::Person(you.into()), &format!("Chief/Old {}", path.replace('/', " - ")), body, None, None).unwrap().id;
    db.write(None, |w| {
        w.conn().execute("UPDATE docs SET path = ?2, title = ?3, scope = 'agent', owner_actor_id = ?4 WHERE id = ?1",
                         rusqlite::params![id, path, memory::title_of(path), agent])?;
        Ok(())
    }).unwrap();
    id
}

#[tokio::test]
async fn ht90_the_first_start_archives_the_agents_notes_as_they_are_moves_no_learned_line_per_project_and_a_second_start_changes_no_note() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let head = memory::agent_template("Backend Agent");
    let notes = format!("{head}\n- 2026-10-11 (GA-99): 2026-10-11 (GA-99): A GA line.\n- 2026-10-11 (MN-3): An MN line.\n\
- 2026-10-12 (ZZ-1): Of no project.\n- 2026-10-12 (GA-111): GA-111: Another GA line.\n");
    let group = format!("{}\n- 2026-10-12 (GA-12, Builder 2): The group's GA line.\n", memory::agent_template("Builder"));
    {
        // the data as Gizai 0.11.0 left it: one Notes per agent with the lines of every project, and no setting yet
        let db = gizai_core::db::Db::open(&data.join("gizai.db")).unwrap();
        let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
        let add = |name: &str, with: Option<String>| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: name.into(),
            role_key: "backend".into(), shares_memory_with: with, ..Default::default() }).unwrap();
        let be = add("Backend Agent", None);
        for (name, key) in [("Gizai", "GA"), ("Mono", "MN")] {
            projects::create(&db, &s.you_id, ProjectInput { name: name.into(), key: key.into(), ..Default::default() }).unwrap();
        }
        old_agent_note(&db, &s.you_id, &be, "Agents/Backend Agent/Notes", &notes);
        // a group whose owner was removed: at start its folder went to Builder 2 (GA-96); since HT-90 only the setting changes
        let builder = add("Builder", None);
        add("Builder 2", Some(builder.clone()));
        old_agent_note(&db, &s.you_id, &builder, "Agents/Builder/Notes", &group);
        db.write(None, |w| { w.conn().execute("UPDATE actors SET deleted_at = 5 WHERE id = ?1", [&builder])?; Ok(()) }).unwrap();
        assert!(settings::get::<serde_json::Value>(&db, "learned_by_project").unwrap().is_none());
        assert!(settings::get::<serde_json::Value>(&db, "memory_chief_only").unwrap().is_none());
    }

    let st = gizai_lib::test_state(tmp.path());
    let note = |st: &AppState, path: &str| memory::find(&st.db, path).unwrap().unwrap_or_else(|| panic!("{path} missing"));
    // HT-90: the agents' notes are in the Chief's archive, as they were: every line, in one note, no new version
    let be = note(&st, "Chief/Archive/Agents/Backend Agent/Notes");
    assert_eq!((be.body_md.as_str(), be.current_version), (notes.as_str(), 1));
    let builder = note(&st, "Chief/Archive/Agents/Builder/Notes");
    assert_eq!((builder.body_md.as_str(), builder.current_version), (group.as_str(), 1));
    // no learned line moved to a note per project, and GA-172's step didn't run
    let paths: Vec<String> = versions(&st).into_iter().map(|(p, _)| p).collect();
    assert_eq!(paths, ["Chief/Archive/Agents/Backend Agent/Notes", "Chief/Archive/Agents/Builder/Notes"]);
    assert!(settings::get::<serde_json::Value>(&st.db, "learned_by_project").unwrap().is_none());
    let set = settings::get::<serde_json::Value>(&st.db, "memory_chief_only").unwrap().expect("HT-90's move recorded");
    assert_eq!(set.get("moved"), Some(&serde_json::json!(2)), "{set}");
    let first = versions(&st);

    // a second start changes no note
    drop(st);
    data_lock::released(&data).await;
    let st = gizai_lib::test_state(tmp.path());
    assert_eq!(versions(&st), first);
    assert_eq!(settings::get::<serde_json::Value>(&st.db, "memory_chief_only").unwrap(), Some(set));
}
