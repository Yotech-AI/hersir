//! GA-68 QA: what the Memory page asks of core. `list_with_text` (every note the asker may read, with its text, by path)
//! and `recent` (Recently changed: each note's last saved version, newest first, with who wrote it: a person, an agent,
//! and the run and its card when a run's result wrote it).
use gizai_core::db::Db;
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{ids, projects, runs, seed, tasks, team};

struct F {
    db: Db,
    you: String,
    lead: String,
    be: String,
}

/// A Team Lead (Chat on), a Backend Agent and a QA Agent. HT-90: no agent has notes of its own.
fn setup() -> F {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let add = |name: &str, role: &str, chat: bool| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: name.into(), role_key: role.into(), chat_enabled: chat.then_some(true), ..Default::default() }).unwrap();
    let lead = add("Team Lead", "lead", true);
    let be = add("Backend Agent", "backend", false);
    add("QA Agent", "qa", false);
    F { you: s.you_id, lead, be, db }
}

impl F {
    fn you(&self) -> Who { Who::Person(self.you.clone()) }
    fn be(&self) -> Who { Who::Agent(self.be.clone()) }
    fn lead(&self) -> Who { Who::Lead(self.lead.clone()) }
    /// Every saved version of the notes moves to `at` + its place in `order` (milliseconds), so "newest" is certain.
    fn stamp(&self, order: &[&str]) {
        for (i, path) in order.iter().enumerate() {
            let id = memory::find(&self.db, path).unwrap().unwrap().id;
            self.db.write(None, |w| {
                w.conn().execute("UPDATE doc_versions SET created_at = ?1 + version WHERE doc_id = ?2", rusqlite::params![1_000_000 + 1000 * i as i64, id])?;
                Ok(())
            }).unwrap();
        }
    }
}

#[test]
fn list_with_text_gives_every_note_the_asker_may_read_with_its_text_and_list_gives_the_same_notes_without() {
    // HT-90: Memory is the Chief's, so every note is in Chief/ (or its archive) and an agent reads none.
    let f = setup();
    memory::write(&f.db, &f.you(), "Chief/Rust style", "Use clippy. [[Deploy steps]]", None, None).unwrap();
    memory::write(&f.db, &f.you(), "Chief/Workflows/Deploy steps", "# Deploy steps\n\n## Rollback\n", None, None).unwrap();
    memory::write(&f.db, &f.lead(), "Chief/Plans", "Private to the lead.", None, None).unwrap();
    let old = memory::write(&f.db, &f.you(), "Chief/Old", "Archived.", None, None).unwrap();
    memory::move_note(&f.db, &f.you(), &old.id, "Chief/Archive/", false).unwrap();

    // a person reads every note, by path (case ignored), each with its text, the archive's too
    let all = memory::list_with_text(&f.db, &f.you()).unwrap();
    let paths: Vec<&str> = all.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(paths, ["Chief/Archive/Old", "Chief/Plans", "Chief/Rust style", "Chief/Workflows/Deploy steps"]);
    let style = all.iter().find(|n| n.path == "Chief/Rust style").unwrap();
    assert_eq!(style.body_md, "Use clippy. [[Deploy steps]]");
    assert_eq!(style.chars, style.body_md.len() as i64);
    assert_eq!((style.scope.as_str(), style.owner_id.as_deref()), ("agent", Some(f.lead.as_str())), "the Chief's");
    assert!(all.iter().all(|n| !n.body_md.is_empty()), "every note has its text: {all:?}");
    assert!(memory::find(&f.db, "Agents/Backend Agent/Notes").unwrap().is_none(), "no agent has notes of its own");

    // `list` is the same notes in the same order, without their text
    let plain = memory::list(&f.db, &f.you()).unwrap();
    assert_eq!(plain.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(), paths);
    assert!(plain.iter().all(|n| n.body_md.is_empty()));
    assert_eq!(plain.iter().map(|n| n.chars).collect::<Vec<_>>(), all.iter().map(|n| n.chars).collect::<Vec<_>>());

    // the Chief reads them all too; an agent none
    assert_eq!(memory::list_with_text(&f.db, &f.lead()).unwrap().len(), 4);
    assert!(memory::list_with_text(&f.db, &f.be()).unwrap().is_empty());
}

#[test]
fn recent_lists_each_note_once_by_its_last_saved_version_newest_first_with_who_wrote_it() {
    let f = setup();
    let style = memory::write(&f.db, &f.you(), "Chief/Rust style", "Use clippy.", None, None).unwrap();
    memory::write(&f.db, &f.lead(), "Chief/Use SQLite", "Local data.", None, None).unwrap();
    // a second version of Rust style, by the Team Lead
    memory::write(&f.db, &f.lead(), "Chief/Rust style", "Use clippy and rustfmt.", Some(style.version), None).unwrap();
    // the Chief writes a note in a run on KADE-1: the run is kept on the version
    let project = projects::create(&f.db, &f.you, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let card = tasks::create(&f.db, &f.you, TaskInput { project_id: project, title: "Export".into(), ..Default::default() }).unwrap();
    let kade1 = tasks::get(&f.db, &card).unwrap();
    assert_eq!(kade1.identifier, "KADE-1");
    let run = runs::create(&f.db, &f.lead, &kade1.id, "lead", &ids::new_id(), "/tmp", "/tmp", "b", "/tmp/l").unwrap();
    memory::write(&f.db, &f.lead(), "Chief/KADE", "Run the fake CLI in tests.", None, Some(&run)).unwrap();
    f.stamp(&["Chief/Use SQLite", "Chief/Rust style", "Chief/KADE"]);

    let recent = memory::recent(&f.db, &f.you(), 30).unwrap();
    let rows: Vec<(&str, i64, Option<&str>, Option<&str>)> = recent.iter()
        .map(|c| (c.note.path.as_str(), c.version, c.author_name.as_deref(), c.author_kind.as_deref())).collect();
    assert_eq!(rows, [
        ("Chief/KADE", 1, Some("Team Lead"), Some("agent")),
        ("Chief/Rust style", 2, Some("Team Lead"), Some("agent")),
        ("Chief/Use SQLite", 1, Some("Team Lead"), Some("agent")),
    ]);
    // the run and its card are on the version a run wrote, and on no other
    let by_run = &recent[0];
    assert_eq!(by_run.author_id.as_deref(), Some(f.lead.as_str()));
    assert_eq!((by_run.run_id.as_deref(), by_run.task_id.as_deref(), by_run.task_identifier.as_deref()), (Some(run.as_str()), Some(kade1.id.as_str()), Some("KADE-1")));
    assert!(recent[1..].iter().all(|c| c.run_id.is_none() && c.task_id.is_none() && c.task_identifier.is_none()));
    // newest first, and `at` is when the last version was saved
    assert!(recent.windows(2).all(|w| w[0].at > w[1].at), "{:?}", recent.iter().map(|c| c.at).collect::<Vec<_>>());
    assert_eq!(recent[1].at, 1_000_000 + 1000 + 2);
    // the note comes without its text, as `list` gives it
    assert!(recent.iter().all(|c| c.note.body_md.is_empty()));
    assert_eq!(recent[1].note.current_version, 2);
}

#[test]
fn recent_says_a_person_wrote_a_note_keeps_to_what_the_asker_may_read_and_to_the_limit() {
    let f = setup();
    memory::write(&f.db, &f.you(), "Chief/Flaky tests", "Wait for the lock.", None, None).unwrap();
    memory::write(&f.db, &f.lead(), "Chief/Plans", "Private to the lead.", None, None).unwrap();
    memory::write(&f.db, &f.you(), "Chief/Setup", "Two Coordinators.", None, None).unwrap();
    f.stamp(&["Chief/Setup", "Chief/Flaky tests", "Chief/Plans"]);

    let all = memory::recent(&f.db, &f.you(), 30).unwrap();
    assert_eq!(all.iter().map(|c| c.note.path.as_str()).collect::<Vec<_>>(), ["Chief/Plans", "Chief/Flaky tests", "Chief/Setup"]);
    let flaky = &all[1];
    assert_eq!((flaky.author_id.as_deref(), flaky.author_name.as_deref(), flaky.author_kind.as_deref()), (Some(f.you.as_str()), Some("Jeffrey"), Some("person")));

    // an agent sees none of them (HT-90: Memory is the Chief's)
    assert!(memory::recent(&f.db, &f.be(), 30).unwrap().is_empty());

    // at most `limit`, the newest; a limit of 0 still gives one
    let two: Vec<String> = memory::recent(&f.db, &f.you(), 2).unwrap().into_iter().map(|c| c.note.path).collect();
    assert_eq!(two, ["Chief/Plans", "Chief/Flaky tests"]);
    assert_eq!(memory::recent(&f.db, &f.you(), 0).unwrap().len(), 1);
}

#[test]
fn recent_with_versions_at_the_same_moment_orders_them_by_path_and_a_moved_note_keeps_its_history() {
    let f = setup();
    memory::write(&f.db, &f.you(), "Chief/b note", "b", None, None).unwrap();
    memory::write(&f.db, &f.you(), "Chief/A note", "a", None, None).unwrap();
    let a = memory::find(&f.db, "Chief/A note").unwrap().unwrap();
    f.db.write(None, |w| { w.conn().execute("UPDATE doc_versions SET created_at = 5", [])?; Ok(()) }).unwrap();
    let same: Vec<String> = memory::recent(&f.db, &f.you(), 30).unwrap().into_iter().map(|c| c.note.path).collect();
    assert_eq!(same, ["Chief/A note", "Chief/b note"]);

    // the Memory page's drag and rename: a move keeps the note, its last version and its author, into the archive too
    memory::move_note(&f.db, &f.you(), &a.id, "Chief/Archive/", false).unwrap();
    let moved = memory::recent(&f.db, &f.you(), 30).unwrap().into_iter().find(|c| c.note.id == a.id).unwrap();
    assert_eq!((moved.note.path.as_str(), moved.version, moved.author_name.as_deref()), ("Chief/Archive/A note", 1, Some("Jeffrey")));
}

#[test]
fn search_path_with_a_slash_at_the_end_keeps_to_that_folder_and_without_one_matches_every_path_that_starts_with_it() {
    // The Memory page searches with path:"<folder>/" (scopedQuery); the Chief's memory_search tool takes the same query.
    // HT-90: path:"Chief/Archive" keeps to the archive.
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = Who::Lead(team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap());
    let you = Who::Person(s.you_id.clone());
    // a subfolder whose name starts as another's does
    memory::write(&db, &you, "Chief/Rust/Style", "What we learned about style.", None, None).unwrap();
    memory::write(&db, &you, "Chief/Rust guide/Intro", "What we learned first.", None, None).unwrap();
    let old = memory::write(&db, &you, "Chief/Old lesson", "What we learned before.", None, None).unwrap();
    memory::move_note(&db, &you, &old.id, "Chief/Archive/Lessons/Old lesson", false).unwrap();
    let paths = |who: &Who, q: &str| {
        let mut p: Vec<String> = memory::search(&db, who, q, 50).unwrap().into_iter().map(|h| h.note.path).collect();
        p.sort();
        p
    };

    assert_eq!(paths(&you, "learned path:Chief/Rust"), ["Chief/Rust guide/Intro", "Chief/Rust/Style"], "without a / at the end: every path that starts with it");
    assert_eq!(paths(&you, "learned path:Chief/Rust/"), ["Chief/Rust/Style"], "with one: only that folder");
    assert_eq!(paths(&you, "path:\"Chief/Rust guide/\" learned"), ["Chief/Rust guide/Intro"]);
    assert_eq!(paths(&you, "learned path:\"chief/RUST/\""), ["Chief/Rust/Style"], "case ignored");
    assert_eq!(paths(&you, "learned path:\"/Chief/Rust//\""), ["Chief/Rust/Style"], "extra slashes are one");
    assert_eq!(paths(&you, "learned path:\" Chief/Rust/ \""), ["Chief/Rust/Style"], "spaces around are dropped");
    assert_eq!(paths(&you, "learned path:Chief/"), ["Chief/Archive/Lessons/Old lesson", "Chief/Rust guide/Intro", "Chief/Rust/Style"],
               "a folder has its subfolders' notes, the archive's too");
    assert_eq!(paths(&you, "learned path:\"Chief/Archive\""), ["Chief/Archive/Lessons/Old lesson"], "the archive only");
    assert!(paths(&you, "learned path:Chief/Rust/Style/").is_empty(), "a / at the end means a folder: a note is not one");
    assert_eq!(paths(&you, "path:Chief/Rust/Style"), ["Chief/Rust/Style"], "without one a note's own path still finds it");
    // path:/ alone keeps no folder: every note with the word, as before
    assert_eq!(paths(&you, "learned path:/").len(), paths(&you, "learned").len());
    assert_eq!(paths(&you, "learned").len(), 3);
    // only a path: filter, no words
    assert_eq!(paths(&you, "path:\"Chief/Archive/\""), ["Chief/Archive/Lessons/Old lesson"]);
    // the Chief's memory_search tool: the same rule
    assert_eq!(paths(&lead, "learned path:\"Chief/Rust/\""), ["Chief/Rust/Style"]);
    assert_eq!(paths(&lead, "learned path:\"Chief/Rust\"").len(), 2);
}

/// The same names as `agentFolder` in src/lib/memory.test.ts: the Memory page finds an agent's folder by it.
#[test]
fn folder_name_of_names_with_unicode_spaces_and_control_characters_matches_the_memory_pages_agent_folder() {
    let cases = [
        ("\u{85}QA\u{85}", "QA"),
        ("\u{a0}QA\u{3000}", "QA"),
        ("QA\u{2028}", "QA"),
        ("\u{b}QA\u{c}", "QA"),
        ("\u{feff}QA", "\u{feff}QA"),
        ("a\u{200b}b", "a\u{200b}b"),
        ("\u{1c}QA", "-QA"),
        ("Bot\u{85}One", "Bot-One"),
        ("Bot\u{9f}One", "Bot-One"),
        ("QA\u{85}.", "QA-"),
        (". \u{85}QA", "-QA"),
        ("\u{85}.QA", "QA"),
        (" .\u{85}. QA", "-. QA"),
        ("\u{85}", "Agent"),
    ];
    for (name, want) in cases {
        assert_eq!(memory::folder_name(name), want, "{name:?}");
    }
}
