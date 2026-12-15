//! HT-90 QA: Memory is the Chief's, with a limit of 10,000 characters; the rest moves to its archive. In core: the folders
//! (`Chief/` and its read-only `Chief/Archive/`, a new note anywhere else refused, naming the folder), the one-time move at
//! start (`memory::chief_only`: after a backup, every note outside `Chief/` to `Chief/Archive/<its path>` and `Chief/Imported/`
//! to `Chief/Archive/Imported/`, with their versions, the links still finding their notes, once per database, all or
//! nothing), the limit (`memory::LIMIT`, refused with `memory::FULL`, a save that shrinks goes through: memory_write,
//! memory_append, a save on the Memory page and a move out of the archive), the Chief's Memory block (the count, its live
//! notes in full, no archived note, no list of paths), `memory::size`, and the Chief's new line about Memory with its
//! one-time step at start (`seed::chief_memory_in_instructions`).
use std::cell::Cell;

use gizai_core::db::Db;
use gizai_core::memory::{self, Context, Who};
use gizai_core::model::*;
use gizai_core::{docs, projects, seed, settings, team};

struct F {
    db: Db,
    you: String,
    team: String,
    lead: String,
    be: String,
    project: String,
}

/// The Chief (Chat on), a Backend Agent and a project, as an install from before HT-90 has them.
fn setup() -> F {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let add = |name: &str, role: &str, chat: bool| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: name.into(), role_key: role.into(), chat_enabled: chat.then_some(true), ..Default::default() }).unwrap();
    let lead = add("Chief", "lead", true);
    let be = add("Backend Agent", "backend", false);
    let project = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    F { you: s.you_id, team: s.team_id, lead, be, project, db }
}

impl F {
    fn lead(&self) -> Who { Who::Lead(self.lead.clone()) }
    fn you(&self) -> Who { Who::Person(self.you.clone()) }
    fn be(&self) -> Who { Who::Agent(self.be.clone()) }
    fn write(&self, path: &str, body: &str) -> memory::Saved {
        memory::write(&self.db, &self.lead(), path, body, None, None).unwrap()
    }
    /// A note as a database from before HT-90 holds it, at `path` (a shared folder, an agent's folder or `Chief/Imported/`),
    /// with `versions` texts, each saved as a version of its own: written in `Chief/`, then given its old path, scope and
    /// owner by SQL, as the folders it was in can't be written any more.
    fn legacy(&self, path: &str, owner: Option<&str>, versions: &[&str]) -> String {
        let title = memory::title_of(path);
        let tmp = format!("Chief/QA tmp {}", self.db.read(|c| Ok(c.query_row("SELECT count(*) FROM docs", [], |r| r.get::<_, i64>(0))?)).unwrap());
        let id = memory::write(&self.db, &self.lead(), &tmp, versions[0], None, None).unwrap().id;
        for (i, text) in versions.iter().enumerate().skip(1) {
            memory::write(&self.db, &self.lead(), &tmp, text, Some(i as i64), None).unwrap();
        }
        let scope = if owner.is_some() || path.starts_with("Chief/") { "agent" } else { "shared" };
        let owner = owner.map(str::to_string).or_else(|| path.starts_with("Chief/").then(|| self.lead.clone()));
        self.db.write(None, |w| {
            w.conn().execute("UPDATE docs SET path = ?2, title = ?3, scope = ?4, owner_actor_id = ?5 WHERE id = ?1",
                             rusqlite::params![id, path, title, scope, owner])?;
            Ok(())
        }).unwrap();
        id
    }
    /// A doc's or note's row: (path, text, current version, versions kept).
    fn row(&self, id: &str) -> (String, String, i64, i64) {
        self.db.read(|c| Ok(c.query_row(
            "SELECT COALESCE(path, ''), body_md, current_version, (SELECT count(*) FROM doc_versions v WHERE v.doc_id = d.id) FROM docs d WHERE id = ?1",
            [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?)).unwrap()
    }
    fn path(&self, id: &str) -> String { self.row(id).0 }
    fn body(&self, id: &str) -> String { self.row(id).1 }
    fn paths(&self) -> Vec<String> {
        memory::list(&self.db, &self.you()).unwrap().into_iter().map(|n| n.path).collect()
    }
    /// Every doc's and note's (id, path, text, version, versions), and the setting: what the move may change.
    fn state(&self) -> (Vec<(String, String, String, i64, i64)>, Option<serde_json::Value>) {
        let docs = self.db.read(|c| {
            let mut st = c.prepare("SELECT id, COALESCE(path, ''), body_md, current_version, (SELECT count(*) FROM doc_versions v WHERE v.doc_id = d.id)
                                    FROM docs d ORDER BY id")?;
            Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap();
        (docs, settings::get(&self.db, "memory_chief_only").unwrap())
    }
    /// Which notes and docs each wikilink in the text of `id` finds, as `doc_links` has them.
    fn links(&self, id: &str) -> Vec<String> {
        let mut v: Vec<String> = memory::links_from(&self.db, id).unwrap().into_iter().filter(|l| l.kind != "task").map(|l| l.target_id).collect();
        v.sort();
        v
    }
    fn move_all(&self) -> gizai_core::Result<Option<memory::ChiefOnly>> {
        memory::chief_only(&self.db, &self.you, || Ok(()))
    }
}

fn err<T: std::fmt::Debug>(r: gizai_core::Result<T>) -> String {
    r.unwrap_err().to_string()
}

/// A text of `n` characters.
fn text(n: usize) -> String {
    "x".repeat(n)
}

// ---- The folders ----

#[test]
fn the_folders_are_chief_and_its_archive_and_a_new_note_anywhere_else_is_refused_naming_the_folder() {
    assert_eq!((memory::LEAD, memory::ARCHIVE, memory::LIMIT), ("Chief", "Chief/Archive", 10_000));
    assert_eq!(memory::FULL, "Memory is full (10,000 characters): make a note shorter or move it to Chief/Archive/ first.");
    assert!(memory::archived("Chief/Archive/Projects/HT") && memory::archived("chief/archive/x") && !memory::archived("Chief/Archived notes"));
    assert!(memory::live("Chief/Notes") && memory::live("chief/Sub/Note") && !memory::live("Chief/Archive/Notes") && !memory::live("Projects/HT"));
    let f = setup();
    for (path, folder) in [("Projects/HT", "Projects/"), ("Standards/Rust style", "Standards/"), ("Decisions/Kade", "Decisions/"),
                           ("Agents/Backend Agent/Notes", "Agents/"), ("Random/Thing", "Random/")] {
        for who in [f.lead(), f.you()] {
            let e = err(memory::write(&f.db, &who, path, "x", None, None));
            assert!(e.contains(&format!("{folder} is not a memory folder")) && e.contains("Chief/"), "{path}: {e}");
            let e = err(memory::append(&f.db, &who, path, None, "x", None));
            assert!(e.contains(&format!("{folder} is not a memory folder")), "{path}: {e}");
        }
    }
    assert!(f.paths().is_empty(), "nothing was made: {:?}", f.paths());
    // Chief/ takes a note, the old Team Lead/ path finds Chief/, and the path is made tidy
    assert_eq!(f.write(" /chief/ Preferences.md ", "Short answers.").path, "Chief/Preferences");
    assert_eq!(f.write("Team Lead/Setup", "Two Coordinators.").path, "Chief/Setup");
    // an agent writes no note at all (HT-89, HT-90)
    let e = err(memory::write(&f.db, &f.be(), "Chief/Mine", "x", None, None));
    assert!(e.contains("Memory is the Chief's"), "{e}");
}

#[test]
fn archived_notes_are_read_only_and_move_only_out_of_the_archive_for_the_chief_and_people() {
    let f = setup();
    let old = f.write("Chief/Old plan", "The plan of last year.");
    let moved = memory::move_note(&f.db, &f.lead(), "Chief/Old plan", "Chief/Archive/", false).unwrap();
    assert_eq!((moved.id.as_str(), moved.path.as_str()), (old.id.as_str(), "Chief/Archive/Old plan"), "into the archive with memory_move");
    // read only: no change, no append, no new note there, no save on the Memory page, no rename, no move inside the archive
    let e = err(memory::write(&f.db, &f.lead(), "Chief/Archive/Old plan", "New text.", Some(1), None));
    assert!(e.contains("Chief/Archive/Old plan is in Chief/Archive/, which is read only"), "{e}");
    assert!(err(memory::append(&f.db, &f.lead(), "Chief/Archive/Old plan", None, "More.", None)).contains("read only"));
    assert!(err(memory::write(&f.db, &f.you(), "Chief/Archive/New", "x", None, None)).contains("read only"));
    assert!(err(memory::append(&f.db, &f.you(), "Chief/Archive/New", None, "x", None)).contains("read only"));
    assert!(err(docs::save(&f.db, &f.you, &old.id, "Edited on the Memory page.", 1)).contains("read only"));
    assert!(err(memory::move_note(&f.db, &f.you(), &old.id, "Chief/Archive/Sub/Old plan", false)).contains("read only"));
    let copy = f.write("Chief/Copy me", "x");
    assert!(err(memory::move_note(&f.db, &f.lead(), &copy.id, "Chief/Archive/", true)).contains("read only"), "a copy never goes into it");
    assert_eq!(f.body(&old.id), "The plan of last year.");
    // search and read still find it
    assert_eq!(memory::get(&f.db, &f.lead(), "Chief/Archive/Old plan").unwrap().id, old.id);
    let hits = memory::search(&f.db, &f.lead(), "\"plan of last year\"", 20).unwrap();
    assert_eq!(hits.iter().map(|h| h.note.path.as_str()).collect::<Vec<_>>(), ["Chief/Archive/Old plan"]);
    let hits = memory::search(&f.db, &f.lead(), "path:\"Chief/Archive\"", 20).unwrap();
    assert_eq!(hits.iter().map(|h| h.note.path.as_str()).collect::<Vec<_>>(), ["Chief/Archive/Old plan"], "the archive only");
    // the Chief and people move one out again
    assert_eq!(memory::move_note(&f.db, &f.you(), &old.id, "Chief/", false).unwrap().path, "Chief/Old plan");
    memory::move_note(&f.db, &f.lead(), &old.id, "Chief/Archive/", false).unwrap();
    assert_eq!(memory::move_note(&f.db, &f.lead(), &old.id, "Chief/Plans/Old plan", false).unwrap().path, "Chief/Plans/Old plan");
    // an agent can't read it or move it
    assert!(memory::get(&f.db, &f.be(), &old.id).is_err());
    assert!(memory::move_note(&f.db, &f.be(), &old.id, "Chief/Archive/", false).is_err());
}

// ---- The limit ----

#[test]
fn a_write_append_or_save_past_10000_characters_is_refused_with_the_sentence_and_one_that_shrinks_the_notes_is_saved() {
    let f = setup();
    let big = f.write("Chief/Big", &text(9_000));
    assert_eq!(memory::size(&f.db).unwrap(), 9_000);
    // memory_write: a new note that would pass the limit, and a longer version of one
    assert_eq!(err(memory::write(&f.db, &f.lead(), "Chief/Small", &text(1_001), None, None)), memory::FULL);
    assert!(memory::find(&f.db, "Chief/Small").unwrap().is_none(), "nothing saved");
    let small = f.write("Chief/Small", &text(1_000));
    assert_eq!(memory::size(&f.db).unwrap(), 10_000, "exactly the limit is fine");
    assert_eq!(err(memory::write(&f.db, &f.lead(), "Chief/Small", &text(1_001), Some(1), None)), memory::FULL);
    // memory_append: on a note, and making one
    assert_eq!(err(memory::append(&f.db, &f.lead(), "Chief/Small", None, "one more line", None)), memory::FULL);
    assert_eq!(err(memory::append(&f.db, &f.you(), "Chief/Another", Some("Open threads"), "x", None)), memory::FULL);
    // a save on the Memory page
    assert_eq!(err(docs::save(&f.db, &f.you, &big.id, &text(9_001), 1)), memory::FULL);
    // a copy in Chief/
    assert_eq!(err(memory::move_note(&f.db, &f.lead(), &small.id, "Chief/Small copy", true)), memory::FULL);
    assert_eq!((f.body(&big.id).len(), f.body(&small.id).len()), (9_000, 1_000), "nothing changed");
    assert_eq!(memory::size(&f.db).unwrap(), 10_000);

    // one that makes the notes shorter is saved, by every way in
    assert_eq!(memory::write(&f.db, &f.lead(), "Chief/Small", &text(500), Some(1), None).unwrap().version, 2);
    assert_eq!(docs::save(&f.db, &f.you, &big.id, &text(8_000), 1).unwrap(), 2);
    assert_eq!(memory::size(&f.db).unwrap(), 8_500);
    assert!(memory::append(&f.db, &f.lead(), "Chief/Small", None, &text(100), None).is_ok(), "within the limit again");
    // what is archived doesn't count, and moving room out makes room
    memory::move_note(&f.db, &f.lead(), &big.id, "Chief/Archive/", false).unwrap();
    assert!(memory::size(&f.db).unwrap() < 1_000, "{}", memory::size(&f.db).unwrap());
    let other = f.write("Chief/Other", &text(9_000));
    // a move out of the archive that would pass it is refused, and changes nothing
    assert_eq!(err(memory::move_note(&f.db, &f.lead(), &big.id, "Chief/", false)), memory::FULL);
    assert_eq!(f.path(&big.id), "Chief/Archive/Big");
    // a move within Chief/ keeps the count and goes through
    assert_eq!(memory::move_note(&f.db, &f.lead(), &other.id, "Chief/Sub/Other", false).unwrap().path, "Chief/Sub/Other");
}

#[test]
fn notes_already_over_the_limit_can_still_be_made_shorter_but_not_longer() {
    let f = setup();
    let a = f.write("Chief/A", &text(6_000));
    f.write("Chief/B", &text(4_000));
    // over the limit, as data from before HT-90 or a person's import may be
    f.db.write(None, |w| { w.conn().execute("UPDATE docs SET body_md = ?2 WHERE id = ?1", [&a.id, &text(8_000)])?; Ok(()) }).unwrap();
    assert_eq!(memory::size(&f.db).unwrap(), 12_000);
    assert_eq!(err(memory::write(&f.db, &f.lead(), "Chief/B", &text(4_001), Some(1), None)), memory::FULL);
    assert_eq!(err(memory::write(&f.db, &f.lead(), "Chief/C", "x", None, None)), memory::FULL);
    assert_eq!(memory::write(&f.db, &f.lead(), "Chief/B", &text(3_000), Some(1), None).unwrap().version, 2, "shorter: saved, though still over");
    assert_eq!(memory::size(&f.db).unwrap(), 11_000);
    assert!(docs::save(&f.db, &f.you, &a.id, &text(7_999), 1).is_ok());
}

#[test]
fn what_hersir_itself_adds_and_the_chiefs_first_notes_arent_held_to_the_limit() {
    let f = setup();
    f.write("Chief/Big", &text(10_000));
    // Chief/Notes is made the first time it is needed, also when Memory is full
    let notes = memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    assert_eq!(f.path(&notes), "Chief/Notes");
    assert!(memory::size(&f.db).unwrap() > 10_000);
}

#[test]
fn memory_size_counts_the_characters_of_the_live_notes_in_chief_only() {
    let f = setup();
    assert_eq!(memory::size(&f.db).unwrap(), 0);
    f.write("Chief/Preferences", "Short answers, in English.");
    f.write("Chief/Sub/Setup", "Twee Coördinatoren, één Chief.");
    let gone = f.write("Chief/Gone", &text(500));
    memory::move_note(&f.db, &f.lead(), &gone.id, "Chief/Archive/", false).unwrap();
    f.legacy("Projects/HT", None, &["# HT\n\nA project note from before."]);
    assert_eq!(memory::size(&f.db).unwrap(), "Short answers, in English.".chars().count() + "Twee Coördinatoren, één Chief.".chars().count(),
               "characters, not bytes; no archived note and no note outside Chief/");
}

// ---- The Chief's Memory block ----

#[test]
fn the_chiefs_block_starts_with_the_count_then_every_live_note_in_full_and_no_archived_note_or_list_of_paths() {
    let f = setup();
    let notes = memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    let notes_len = f.body(&notes).chars().count();
    let pref = format!("# Preferences\n\n{}", "Plain words. ".repeat(100));
    f.write("Chief/Preferences", pref.trim());
    let rest = 3_114 - notes_len - pref.trim().chars().count();
    f.write("Chief/Setup/Coordinators", &text(rest));
    assert_eq!(memory::size(&f.db).unwrap(), 3_114);
    let old = f.write("Chief/Old plan", "THE ARCHIVED PLAN.");
    memory::move_note(&f.db, &f.lead(), &old.id, "Chief/Archive/", false).unwrap();
    f.legacy("Chief/Archive/Projects/HT", None, &["THE ARCHIVED PROJECT NOTE."]);
    f.legacy("Chief/Archive/Imported/proj/file", None, &["---\nsource: claude-code\n---\nFROM CLAUDE CODE."]);

    for who in [f.lead(), f.you()] {
        let b = memory::prompt_block(&f.db, &who, &Context::default()).unwrap();
        assert!(b.text.starts_with("## Memory\n\nMemory: 3,114 of 10,000 characters.\n"), "{}", &b.text[..200.min(b.text.len())]);
        assert!(b.text.contains("A project's decision goes in record_decision, not in `Decisions/`"), "{}", b.text);
        assert_eq!(b.given.iter().map(|g| g.path.as_str()).collect::<Vec<_>>(), ["Chief/Notes", "Chief/Preferences", "Chief/Setup/Coordinators"],
                   "Notes first, then by path");
        assert!(b.given.iter().all(|g| g.chars == g.shown), "in full: {:?}", b.given);
        assert!(b.text.contains(pref.trim()) && b.text.contains(&text(rest)), "every live note in full");
        for gone in ["THE ARCHIVED PLAN", "THE ARCHIVED PROJECT NOTE", "FROM CLAUDE CODE", "### Chief/Archive", "Other notes", "Imported",
                     "Cut here", "memory_list shows them all"] {
            assert!(!b.text.contains(gone), "{gone} is in the block: {}", b.text);
        }
    }
    // a Chief with more than 10,000 characters (from before HT-90) still gets them all, counted as they are
    f.db.write(None, |w| { w.conn().execute("UPDATE docs SET body_md = ?1 WHERE path = 'Chief/Setup/Coordinators'", [&text(12_000)])?; Ok(()) }).unwrap();
    let b = memory::prompt_block(&f.db, &f.lead(), &Context::default()).unwrap();
    let count = memory::size(&f.db).unwrap();
    assert!(b.text.contains(&format!("Memory: {},{:03} of 10,000 characters.", count / 1000, count % 1000)), "{}", &b.text[..120]);
    assert!(b.text.contains(&text(12_000)), "not cut");
}

#[test]
fn an_agents_block_has_no_note_of_the_chief_or_its_archive() {
    let f = setup();
    memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    f.write("Chief/Preferences", "PRIVATE TO THE CHIEF.");
    f.legacy("Chief/Archive/Agents/Backend Agent/Notes", None, &["# Notes\n\n## Learned\n\n- 2026-10-10 (HT-1): OLD LINE."]);
    let cx = Context { role: "backend".into(), project: Some(("HT".into(), "Hersir trimmed".into())), client: None };
    let b = memory::prompt_block(&f.db, &f.be(), &cx).unwrap();
    assert!(!b.text.contains("PRIVATE TO THE CHIEF") && !b.text.contains("OLD LINE"), "{}", b.text);
    assert!(b.given.is_empty(), "{:?}", b.given);
}

// ---- The one-time move at start ----

/// The data of an install from before HT-90: the Chief's live notes, notes in the shared folders and an agent's folder,
/// Claude Code's imported notes, a note already in the archive with the path another one moves to, and links between them
/// and from a project's doc. Returns the ids by name.
fn before_ht90(f: &F) -> std::collections::BTreeMap<&'static str, String> {
    let mut ids = std::collections::BTreeMap::new();
    // the targets first, so each link finds its note when it is saved
    let notes = memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    ids.insert("rust", f.legacy("Standards/Rust style", None, &["---\ntype: standard\n---\n# Rust style\n\nv1", "---\ntype: standard\n---\n# Rust style\n\nrustfmt. See [[Notes]]."]));
    ids.insert("ht", f.legacy("Projects/HT", None, &["---\ntype: project\nproject: HT\n---\n# HT\n\nThe trimmed Hersir. [[Rust style]]"]));
    ids.insert("decision", f.legacy("Decisions/HT", None, &["---\ntype: decision\nproject: HT\n---\n# HT\n\n- 2026-12-01: one chat."]));
    ids.insert("gotchas", f.legacy("Agents/QA Agent/Gotchas", Some(&f.be), &["# Gotchas\n\nThe ui-test start fails by chance."]));
    ids.insert("qa", f.legacy("Agents/QA Agent/Notes", Some(&f.be), &["# Notes\n\n## Learned\n\n- 2026-12-02 (HT-9): run vitest by file. [[Gotchas]]"]));
    ids.insert("imported", f.legacy("Chief/Imported/proj/file", None, &["---\nsource: claude-code\n---\nFrom Claude Code."]));
    ids.insert("clash", f.legacy("Chief/Archive/Lessons/Fish", None, &["# Fish\n\nAlready archived by hand."]));
    ids.insert("fish", f.legacy("Lessons/Fish", None, &["# Fish\n\nCommands for Jefsev work in fish."]));
    memory::append(&f.db, &f.lead(), "Chief/Notes", Some("Open threads"),
                   "- [[Projects/HT]], [[Rust style|the style]], [[Agents/QA Agent/Notes#Learned]] and ![[Decisions/HT]].", None).unwrap();
    ids.insert("notes", notes);
    ids.insert("pref", f.write("Chief/Preferences", "Short answers. [[Lessons/Fish]]").id);
    let doc = docs::create(&f.db, &f.you, &f.project, "Requirements").unwrap();
    docs::save(&f.db, &f.you, &doc, "# Requirements\n\nSee [[Rust style]] and [[Projects/HT]].", 1).unwrap();
    ids.insert("doc", doc);
    ids
}

#[test]
fn the_move_puts_every_note_outside_chief_in_its_archive_with_its_versions_and_every_link_still_finds_its_note() {
    let f = setup();
    let ids = before_ht90(&f);
    let links_before: Vec<(&str, Vec<String>)> = ids.iter().map(|(k, id)| (*k, f.links(id))).collect();
    assert!(links_before.iter().find(|(k, _)| *k == "notes").unwrap().1.len() >= 4, "{links_before:?}");
    let rows_before: Vec<(String, String, i64, i64)> = ids.values().map(|id| f.row(id)).collect();

    let called = Cell::new(0);
    let done = memory::chief_only(&f.db, &f.you, || { called.set(called.get() + 1); Ok(()) }).unwrap().expect("it ran");
    assert_eq!(called.get(), 1, "the database is backed up first, once");
    assert_eq!(done.moved, 7, "{done:?}");
    assert_eq!(done.renamed, vec![("Lessons/Fish".to_string(), "Chief/Archive/Lessons/Fish (moved)".to_string())]);

    let want = [("rust", "Chief/Archive/Standards/Rust style"), ("ht", "Chief/Archive/Projects/HT"), ("decision", "Chief/Archive/Decisions/HT"),
                ("qa", "Chief/Archive/Agents/QA Agent/Notes"), ("gotchas", "Chief/Archive/Agents/QA Agent/Gotchas"),
                ("imported", "Chief/Archive/Imported/proj/file"), ("clash", "Chief/Archive/Lessons/Fish"), ("fish", "Chief/Archive/Lessons/Fish (moved)"),
                ("notes", "Chief/Notes"), ("pref", "Chief/Preferences")];
    for (k, path) in want {
        assert_eq!(f.path(&ids[k]), path, "{k}");
    }
    assert!(f.paths().iter().all(|p| p.starts_with("Chief/")), "every note is in Chief/: {:?}", f.paths());
    assert_eq!(f.paths().iter().filter(|p| memory::live(p)).collect::<Vec<_>>(), ["Chief/Notes", "Chief/Preferences"]);
    // their versions and texts are kept (a text changes only where a link had to be rewritten)
    for ((k, id), (_, body, version, versions)) in ids.iter().zip(rows_before) {
        let (_, now_body, now_version, now_versions) = f.row(id);
        if now_body == body {
            assert_eq!((now_version, now_versions), (version, versions), "{k}: versions kept");
        } else {
            assert!(now_versions >= versions && now_version >= version, "{k}: a new version for the rewritten link");
        }
        assert!(!now_body.is_empty(), "{k}");
    }
    assert_eq!(f.row(&ids["rust"]).3, 2, "both versions of Rust style are there");
    assert_eq!(docs::version_body(&f.db, &ids["rust"], 1).unwrap(), "---\ntype: standard\n---\n# Rust style\n\nv1");
    // every link finds the note it found before, from every note and from the project's doc
    for (k, before) in &links_before {
        assert_eq!(&f.links(&ids[k]), before, "the links of {k}");
    }
    let notes = memory::get(&f.db, &f.lead(), "Chief/Notes").unwrap();
    let all = memory::list(&f.db, &f.you()).unwrap();
    let found = |text: &str, target: &str| {
        let l = memory::wikilinks(text).into_iter().find(|l| l.target == target).unwrap_or_else(|| panic!("no link to {target} in {text}"));
        all[memory::resolve(&all, &l.target, "Chief").unwrap_or_else(|| panic!("{target} finds no note"))].id.clone()
    };
    for (target, k) in [("Projects/HT", "ht"), ("Rust style", "rust"), ("Agents/QA Agent/Notes", "qa"), ("Decisions/HT", "decision")] {
        assert_eq!(found(&notes.body_md, target), ids[k], "{target} in Chief/Notes");
    }
    // a link by path that would now find the note that was in the archive already points at the moved one
    let pref = f.body(&ids["pref"]);
    assert_eq!(pref, "Short answers. [[Chief/Archive/Lessons/Fish (moved)]]");
    // the backlinks follow: the archived Rust style is linked from the doc, Chief/Notes and Projects/HT
    let back: Vec<String> = memory::backlinks(&f.db, &f.lead(), &ids["rust"]).unwrap().into_iter().map(|n| n.path).collect();
    assert!(back.contains(&"Chief/Notes".to_string()) && back.contains(&"Chief/Archive/Projects/HT".to_string()), "{back:?}");
    // the setting says it ran
    let s: serde_json::Value = settings::get(&f.db, "memory_chief_only").unwrap().expect("recorded");
    assert_eq!((s["moved"].as_u64(), s["renamed"].as_u64()), (Some(7), Some(1)), "{s}");
    // search and read still find what moved
    assert_eq!(memory::get(&f.db, &f.lead(), "Chief/Archive/Projects/HT").unwrap().id, ids["ht"]);
    let hits: Vec<String> = memory::search(&f.db, &f.lead(), "\"run vitest by file\"", 20).unwrap().into_iter().map(|h| h.note.path).collect();
    assert_eq!(hits, ["Chief/Archive/Agents/QA Agent/Notes"]);
}

#[test]
fn a_second_start_changes_nothing_and_makes_no_backup() {
    let f = setup();
    before_ht90(&f);
    f.move_all().unwrap().expect("the first start moves");
    let after = f.state();
    let called = Cell::new(false);
    assert!(memory::chief_only(&f.db, &f.you, || { called.set(true); Ok(()) }).unwrap().is_none(), "None: it ran before");
    assert!(!called.get(), "no backup");
    assert_eq!(f.state(), after);
    // a note written in Chief/ afterwards stays live
    f.write("Chief/New", "after the move");
    assert!(f.move_all().unwrap().is_none());
    assert_eq!(f.path(&memory::find(&f.db, "Chief/New").unwrap().unwrap().id), "Chief/New");
}

#[test]
fn a_backup_that_fails_moves_nothing_and_the_next_start_tries_again() {
    let f = setup();
    let ids = before_ht90(&f);
    let before = f.state();
    let e = err(memory::chief_only(&f.db, &f.you, || Err("the disk is full".into())));
    assert!(e.contains("couldn't be backed up") && e.contains("the disk is full"), "{e}");
    assert_eq!(f.state(), before, "nothing moved, not marked done");
    assert_eq!(f.path(&ids["ht"]), "Projects/HT");
    assert_eq!(f.move_all().unwrap().unwrap().moved, 7, "the next start does it");
    assert_eq!(f.path(&ids["ht"]), "Chief/Archive/Projects/HT");
}

#[test]
fn a_move_that_fails_halfway_leaves_every_note_link_and_version_as_it_was() {
    let f = setup();
    let ids = before_ht90(&f);
    // The last step fails (the setting, after the notes moved and the links were rewritten), like a full disk.
    f.db.write(None, |w| {
        w.conn().execute_batch("CREATE TRIGGER qa_full_disk BEFORE INSERT ON settings WHEN NEW.key = 'memory_chief_only' BEGIN SELECT RAISE(ABORT, 'disk full'); END;")?;
        Ok(())
    }).unwrap();
    let before = f.state();
    let links: Vec<Vec<String>> = ids.values().map(|id| f.links(id)).collect();
    let e = err(f.move_all());
    assert!(e.contains("disk full"), "{e}");
    assert_eq!(f.state(), before, "all as it was, and not marked done");
    assert_eq!(ids.values().map(|id| f.links(id)).collect::<Vec<_>>(), links);
    f.db.write(None, |w| { w.conn().execute_batch("DROP TRIGGER qa_full_disk;")?; Ok(()) }).unwrap();
    assert_eq!(f.move_all().unwrap().unwrap().moved, 7);
}

#[test]
fn a_fresh_install_needs_no_backup_and_records_the_move_with_nothing_moved() {
    let f = setup();
    memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    f.write("Chief/Preferences", "x");
    let called = Cell::new(false);
    let done = memory::chief_only(&f.db, &f.you, || { called.set(true); Ok(()) }).unwrap().expect("ran");
    assert_eq!((done.moved, done.renamed.len(), called.get()), (0, 0, false));
    assert!(settings::get::<serde_json::Value>(&f.db, "memory_chief_only").unwrap().is_some());
}

#[test]
fn while_a_note_is_still_in_team_lead_nothing_moves_to_the_archive() {
    let f = setup();
    let ht = f.legacy("Projects/HT", None, &["# HT"]);
    let old = f.write("Chief/Ideas", "An idea.");
    f.db.write(None, |w| { w.conn().execute("UPDATE docs SET path = 'Team Lead/Ideas' WHERE id = ?1", [&old.id])?; Ok(()) }).unwrap();
    let before = f.state();
    let called = Cell::new(false);
    assert!(memory::chief_only(&f.db, &f.you, || { called.set(true); Ok(()) }).is_err());
    assert_eq!((f.state(), called.get()), (before, false));
    // after GA-258's move, it runs
    memory::lead_folder_to_chief(&f.db, &f.you, || Ok(())).unwrap();
    f.move_all().unwrap().unwrap();
    assert_eq!((f.path(&old.id), f.path(&ht)), ("Chief/Ideas".to_string(), "Chief/Archive/Projects/HT".to_string()));
}

#[test]
fn the_move_is_written_by_you_and_an_agent_on_a_shares_memory_with_keeps_its_setting() {
    let f = setup();
    before_ht90(&f);
    let qa = team::add_agent(&f.db, &f.you, &f.team, AgentInput { name: "QA Agent 2".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    f.db.write(None, |w| { w.conn().execute("UPDATE agent_configs SET shares_memory_with = ?2 WHERE actor_id = ?1", [&qa, &f.be])?; Ok(()) }).unwrap();
    f.move_all().unwrap().unwrap();
    let by: Vec<(String, Option<String>)> = memory::list(&f.db, &f.you()).unwrap().into_iter()
        .filter(|n| memory::archived(&n.path) && n.path != "Chief/Archive/Lessons/Fish").map(|n| (n.path, n.updated_by)).collect();
    assert_eq!(by.len(), 7);
    assert!(by.iter().all(|(_, b)| b.as_deref() == Some("Jeffrey")), "every moved note was last written by you: {by:?}");
    assert_eq!(team::agent(&f.db, &qa).unwrap().shares_memory_with.as_deref(), Some(f.be.as_str()), "the column stays (A8)");
}

// ---- The Chief's line about Memory ----

#[test]
fn the_chiefs_template_has_the_new_memory_line_and_a_saved_chief_with_the_old_line_gets_it_once() {
    let lead = seed::role_template("lead");
    assert!(lead.contains(seed::CHIEF_MEMORY) && !lead.contains(seed::CHIEF_MEMORY_BEFORE));
    assert!(seed::CHIEF_MEMORY.contains("in Chief/ within its 10,000 characters") && seed::CHIEF_MEMORY.contains("record_decision, not in Decisions/"),
            "{}", seed::CHIEF_MEMORY);
    let f = setup();
    let old = lead.replacen(seed::CHIEF_MEMORY, seed::CHIEF_MEMORY_BEFORE, 1);
    let own = format!("My own words.\n{}", "- Keep Hersir's Memory my way.\n");
    let set = |id: &str, text: &str| f.db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET instructions_md = ?2 WHERE actor_id = ?1", [id, text])?; Ok(())
    }).unwrap();
    let instructions = |id: &str| team::agent(&f.db, id).unwrap().instructions_md;
    set(&f.lead, &old);
    // another agent whose text happens to hold the old line keeps it: the step is for the Chief
    let other_text = format!("Backend.\n{}", seed::CHIEF_MEMORY_BEFORE);
    set(&f.be, &other_text);
    let version = |id: &str| f.db.read(|c| Ok(c.query_row("SELECT version FROM agent_configs WHERE actor_id = ?1", [id], |r| r.get::<_, i64>(0))?)).unwrap();
    let v = version(&f.lead);
    assert_eq!(seed::chief_memory_in_instructions(&f.db, &f.you).unwrap(), 1);
    assert_eq!(instructions(&f.lead).as_deref(), Some(lead.as_str()), "the old line, word for word, became the new one");
    assert!(version(&f.lead) > v);
    assert_eq!(instructions(&f.be).as_deref(), Some(other_text.as_str()));
    // once per database
    set(&f.lead, &old);
    assert_eq!(seed::chief_memory_in_instructions(&f.db, &f.you).unwrap(), 0);
    assert_eq!(instructions(&f.lead).as_deref(), Some(old.as_str()));

    // a Chief whose line is in its own words keeps it
    let g = setup();
    g.db.write(None, |w| { w.conn().execute("UPDATE agent_configs SET instructions_md = ?2 WHERE actor_id = ?1", [&g.lead, &own])?; Ok(()) }).unwrap();
    assert_eq!(seed::chief_memory_in_instructions(&g.db, &g.you).unwrap(), 0);
    assert_eq!(team::agent(&g.db, &g.lead).unwrap().instructions_md.as_deref(), Some(own.as_str()));
}
