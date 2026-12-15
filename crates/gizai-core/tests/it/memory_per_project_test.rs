//! GA-172 QA: an agent's learned lines per project, in core. HT-90 QA: Memory is the Chief's, so `memory::learned` (a run's
//! learned lines in `Agents/<folder>/<KEY>`, without a caller since HT-89) can't write there any more and `learned_to_projects`
//! no longer runs at start; the agents' old notes are in `Chief/Archive/Agents/`. Their tests went (the HT-90 tests in
//! ht90_chief_memory_test.rs cover the move). What stays: the labels taken off a line (`unlabelled`) and each old shared
//! folder's type (`folder_type`).
use gizai_core::memory;

#[test]
fn unlabelled_takes_off_a_leading_label_as_often_as_it_repeats() {
    for (text, want) in [
        ("2026-10-12 (GA-111): x", "x"),
        ("2026-10-12 (GA-111, Backend Agent): 2026-10-12 (GA-111): 2026-10-12: x", "x"),
        ("2026-10-11: 2026-10-11 GA-99: x", "x"),
        ("2026-10-11 GA-99: x", "x"),
        ("2026-10-11  GA-99:   x", "x"),
        ("  2026-10-11: x", "x"),
        ("2026-10-12 (answered by Team Lead): x", "x"),
        // stay
        ("GA-99: x", "GA-99: x"),
        ("MN: tests take a minute", "MN: tests take a minute"),
        ("2026-10-24 the token expires", "2026-10-24 the token expires"),
        ("2026-10-12:30 x", "2026-10-12:30 x"),
        ("2026-10-12 GA-99 x", "2026-10-12 GA-99 x"),
        ("2026-10-12 (GA-111 x", "2026-10-12 (GA-111 x"),
        ("2026-1-12: x", "2026-1-12: x"),
        ("x 2026-10-12: y", "x 2026-10-12: y"),
    ] {
        assert_eq!(memory::unlabelled(text), want, "{text}");
    }
}

#[test]
fn folder_type_names_each_shared_folders_type() {
    for (folder, kind) in [("Decisions", "decision"), ("Standards", "standard"), ("Lessons", "lesson"), ("Workflows", "workflow"),
                           ("Projects", "project"), ("Clients", "client"), ("Deployments", "deployment"), ("Dependencies", "dependency"),
                           ("decisions", "decision")] {
        assert_eq!(memory::folder_type(folder), Some(kind), "{folder}");
    }
    for other in ["Agents", "Team Lead", "Notes", ""] {
        assert_eq!(memory::folder_type(other), None, "{other}");
    }
}
