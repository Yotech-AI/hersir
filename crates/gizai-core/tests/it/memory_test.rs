//! GA-19 QA: Memory in core. Migration 0014 on a schema 13 database, the access rule (`can_read`, `can_write`), paths,
//! writes with the version check, appends under a heading, links in `doc_links` and backlinks, renames and moves that
//! rewrite the links, search, the secret refusal, the agents' own folders, `learned`, promoting a note, and the Memory
//! block of a prompt (caps, order, client isolation).
use gizai_core::db::{self, Db};
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{docs, projects, seed, settings, tasks, team};
use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

struct F {
    db: Db,
    you: String,
    team: String,
    lead: String,
    be: String,
    qa: String,
}

/// A Team Lead (Chat on), a Backend Agent and a QA Agent.
fn setup() -> F {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let add = |name: &str, role: &str, chat: bool| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: name.into(), role_key: role.into(), chat_enabled: chat.then_some(true), ..Default::default() }).unwrap();
    let lead = add("Team Lead", "lead", true);
    let be = add("Backend Agent", "backend", false);
    let qa = add("QA Agent", "qa", false);
    F { you: s.you_id, team: s.team_id, lead, be, qa, db }
}

impl F {
    fn lead(&self) -> Who { Who::Lead(self.lead.clone()) }
    fn be(&self) -> Who { Who::Agent(self.be.clone()) }
    fn qa(&self) -> Who { Who::Agent(self.qa.clone()) }
    fn you(&self) -> Who { Who::Person(self.you.clone()) }
    fn write(&self, path: &str, body: &str) -> String {
        memory::write(&self.db, &self.lead(), path, body, None, None).unwrap().id
    }
    fn body(&self, id: &str) -> String {
        memory::get(&self.db, &self.lead(), id).unwrap().body_md
    }
    fn paths(&self, who: &Who) -> Vec<String> {
        memory::list(&self.db, who).unwrap().into_iter().map(|n| n.path).collect()
    }
    fn project(&self, name: &str, key: &str, client: Option<&str>) -> String {
        projects::create(&self.db, &self.you, ProjectInput { name: name.into(), key: key.into(), client_id: client.map(str::to_string), ..Default::default() }).unwrap()
    }
}

fn err<T: std::fmt::Debug>(r: gizai_core::Result<T>) -> String {
    r.unwrap_err().to_string()
}

// ---- Migration 0014 ----

/// A genuine schema 13 database file (migrations 0001..0013), with a person, a Team Lead, a Backend agent, a project and
/// one doc with two versions, as the previous release left them.
fn v13_db(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("gizai.db");
    let mut c = Connection::open(&path).unwrap();
    c.pragma_update(None, "foreign_keys", "OFF").unwrap();
    let all = [
        include_str!("../../migrations/0001_init.sql"), include_str!("../../migrations/0002_agents.sql"), include_str!("../../migrations/0003_chat.sql"),
        include_str!("../../migrations/0004_effort.sql"), include_str!("../../migrations/0005_pull_requests.sql"),
        include_str!("../../migrations/0006_worktree_prepare.sql"), include_str!("../../migrations/0007_card_flow.sql"),
        include_str!("../../migrations/0008_board_check.sql"), include_str!("../../migrations/0009_agent_folders.sql"),
        include_str!("../../migrations/0010_run_refusals.sql"), include_str!("../../migrations/0011_column_agents.sql"),
        include_str!("../../migrations/0012_chat_runs_on.sql"), include_str!("../../migrations/0013_bitbucket.sql"),
    ];
    Migrations::new(all.iter().map(|sql| M::up(sql)).collect()).to_latest(&mut c).unwrap();
    c.pragma_update(None, "foreign_keys", "ON").unwrap();
    c.execute_batch("
        INSERT INTO orgs (id, created_at, updated_at, name, key) VALUES ('org', 1, 1, 'Yotech', 'YT');
        INSERT INTO actors (id, created_at, updated_at, org_id, kind, name, handle, status) VALUES
          ('you', 1, 1, 'org', 'person', 'Jeffrey', 'jeffrey', 'active'),
          ('lead', 1, 1, 'org', 'agent', 'Master Chief', 'chief', 'active'),
          ('be', 2, 2, 'org', 'agent', 'Backend', 'backend', 'active');
        INSERT INTO agent_configs (actor_id, created_at, updated_at, adapter, wakeup) VALUES ('lead', 1, 1, 'claude_code', 'manual'), ('be', 2, 2, 'claude_code', 'on_assign');
        INSERT INTO teams (id, created_at, updated_at, org_id, name, lead_actor_id) VALUES ('team', 1, 1, 'org', 'Software', 'lead');
        INSERT INTO team_members (team_id, actor_id, role_key, is_lead, created_at) VALUES
          ('team', 'you', 'reviewer', 0, 1), ('team', 'lead', 'lead', 1, 2), ('team', 'be', 'backend', 0, 3);
        INSERT INTO projects (id, created_at, updated_at, org_id, number, key, name) VALUES ('p', 1, 1, 'org', '2026-001', 'KADE', 'Kade');
        INSERT INTO docs (id, created_at, updated_at, created_by, updated_by, org_id, project_id, title, body_md, current_version) VALUES
          ('d1', 1, 5, 'you', 'you', 'org', 'p', 'Requirements', '# Requirements\nSee [[Rust style]].', 2);
        INSERT INTO doc_versions (id, created_at, doc_id, version, body_md, author_actor_id) VALUES
          ('v1', 1, 'd1', 1, '', 'you'), ('v2', 5, 'd1', 2, '# Requirements\nSee [[Rust style]].', 'you');
        INSERT INTO devices (id, created_at, name, is_self) VALUES ('dev', 1, 'test', 1);").unwrap();
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 13, "the fixture is schema 13");
    path
}

#[test]
fn migration_0014_keeps_existing_docs_as_they_were_and_a_projects_doc_list_never_shows_memory_notes() {
    let dir = tempfile::tempdir().unwrap();
    let path = v13_db(dir.path());
    let db = Db::open(&path).unwrap();
    // 0014, and GA-86's 0015 (Team Lead may merge), GA-96's 0016 (agents share a memory folder), GA-102's 0017 (pending
    // actions), GA-180's 0018 (indexes), GA-182's 0019 (screenshots), GA-212's 0020 (Test runs at once) and GA-228's 0021
    // (Builds on) after it in the same step
    assert_eq!(db::SCHEMA_VERSION, 34, "and GA-261's 0022, and GA-351's 0023, and Docs' 0024 and 0025, and GA-325's 0026, and GA-434's 0027, and HT-7's 0028, and HT-11's 0029, and HT-27's 0030");
    let (v, broken): (i64, i64) = db.read(|c| Ok((c.query_row("PRAGMA user_version", [], |r| r.get(0))?,
        c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?))).unwrap();
    assert_eq!((v, broken), (34, 0), "schema 34, foreign keys intact");
    let snaps: Vec<String> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(snaps.len() == 1 && snaps[0].starts_with("hersir-before-v34-"), "{snaps:?}");

    // the old doc is unchanged: a doc of kind doc, no path, scope or owner, its text and versions as they were
    let row: (String, Option<String>, Option<String>, Option<String>, String, i64, i64) = db.read(|c| Ok(c.query_row(
        "SELECT kind, path, scope, owner_actor_id, body_md, current_version, updated_at FROM docs WHERE id = 'd1'", [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?)).unwrap();
    assert_eq!(row, ("doc".into(), None, None, None, "# Requirements\nSee [[Rust style]].".into(), 2, 5));
    let d = docs::get(&db, "d1").unwrap();
    assert_eq!((d.kind.as_str(), d.path.as_deref(), d.current_version), ("doc", None, 2));
    assert_eq!(docs::versions(&db, "d1").unwrap().len(), 2);
    // the agents use memory unless switched off, and every run has room for its notes
    let on: Vec<i64> = db.read(|c| { let mut st = c.prepare("SELECT use_memory FROM agent_configs ORDER BY actor_id")?;
        Ok(st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?) }).unwrap();
    assert_eq!(on, [1, 1]);
    assert_eq!(team::agent(&db, "be").unwrap().use_memory, true);

    // HT-90: agents get no folder of their own any more (Memory is the Chief's); the Chief keeps Chief/
    assert!(memory::find(&db, "Agents/Backend/Notes").unwrap().is_none());
    memory::ensure_lead_notes(&db, "lead", "Jeffrey").unwrap();
    let lead = Who::of(&db, "lead").unwrap();
    assert_eq!(lead, Who::Lead("lead".into()));
    let rust = memory::write(&db, &lead, "Chief/Rust style", "Use thiserror.", None, None).unwrap();

    // a project's doc list shows only its docs, never memory notes
    assert_eq!(docs::list(&db, "p").unwrap().into_iter().map(|d| d.title).collect::<Vec<_>>(), ["Requirements"]);
    // a link in an old doc finds the note once it exists, and a save keeps the doc as it is
    assert_eq!(memory::links_from(&db, "d1").unwrap(), [memory::LinkRow { target_type: "doc".into(), target_id: rust.id.clone(), kind: "link".into() }]);
    assert_eq!(docs::save(&db, "you", "d1", "# Requirements\nNo links.", 2).unwrap(), 3);
    assert!(memory::links_from(&db, "d1").unwrap().is_empty());
    assert_eq!(docs::get(&db, "d1").unwrap().kind, "doc");
}

// ---- The access rule ----

#[test]
fn the_team_lead_and_people_read_and_write_every_note_and_an_agent_reads_and_writes_none() {
    // HT-90: Memory is the Chief's. Its notes are in Chief/ (scope agent, the Chief's), and an agent reads and writes none.
    let f = setup();
    assert_eq!(Who::of(&f.db, &f.lead).unwrap(), f.lead());
    assert_eq!(Who::of(&f.db, &f.you).unwrap(), f.you());
    assert_eq!(Who::of(&f.db, &f.be).unwrap(), f.be());
    memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    f.write("Chief/Rust style", "Use thiserror.");
    let old = f.write("Chief/Old", "Archived.");
    memory::move_note(&f.db, &f.lead(), &old, "Chief/Archive/", false).unwrap();
    let get = |p: &str| memory::get(&f.db, &f.lead(), p).unwrap();
    let (style, lead_notes, archived) = (get("Chief/Rust style"), get("Chief/Notes"), get("Chief/Archive/Old"));
    for n in [&style, &lead_notes, &archived] {
        assert_eq!((n.scope.as_str(), n.owner_id.as_deref()), ("agent", Some(f.lead.as_str())), "{}", n.path);
        for who in [f.lead(), f.you()] {
            assert!(memory::can_read(&who, n) && memory::can_write(&who, n), "{who:?} on {}", n.path);
        }
        for who in [f.be(), f.qa()] {
            assert!(!memory::can_read(&who, n) && !memory::can_write(&who, n), "{who:?} on {}", n.path);
        }
    }

    // what each one sees
    assert!(f.paths(&f.be()).is_empty() && f.paths(&f.qa()).is_empty());
    assert_eq!(f.paths(&f.lead()), ["Chief/Archive/Old", "Chief/Notes", "Chief/Rust style"]);
    assert_eq!(f.paths(&f.you()), f.paths(&f.lead()));
    assert!(memory::get(&f.db, &f.be(), "Chief/Notes").unwrap_err().to_string().contains("not found"));

    // an agent writes nothing, anywhere, and the error says why
    for path in ["Chief/Ideas", "Agents/Backend Agent/Gotchas", "Standards/Go style"] {
        assert!(memory::write(&f.db, &f.be(), path, "x", None, None).is_err(), "{path}");
    }
    let e = err(memory::write(&f.db, &f.be(), "Chief/Rust style", "x", Some(1), None));
    assert!(e.contains("Memory is the Chief's") || e.contains("not found"), "{e}");
    assert!(memory::append(&f.db, &f.be(), "Chief/Rust style", None, "x", None).is_err());
    // the Team Lead and people write in Chief/
    assert!(memory::append(&f.db, &f.lead(), "Chief/Rust style", None, "And -j 4 on a laptop.", None).is_ok());
    assert!(memory::append(&f.db, &f.you(), "Chief/Notes", Some("Open threads"), "Check main first.", None).is_ok());
    assert!(memory::write(&f.db, &f.you(), "Chief/Memory in the database", "Because backups.", None, None).is_ok());
}

#[test]
fn paths_are_made_tidy_and_a_path_outside_the_memory_folders_is_refused_with_what_to_write() {
    let f = setup();
    let s = memory::write(&f.db, &f.lead(), " /chief/ Rust   style.md ", "x", None, None).unwrap();
    assert_eq!(s.path, "Chief/Rust style");
    let s = memory::write(&f.db, &f.lead(), "team lead/Ideas", "x", None, None).unwrap();
    assert_eq!(s.path, "Chief/Ideas");
    let s = memory::write(&f.db, &f.lead(), "chief/ sub /Deep note", "x", None, None).unwrap();
    assert_eq!(s.path, "Chief/sub/Deep note");
    // HT-90: a note goes in Chief/ only; the error names the folder and says where to write
    let e = err(memory::write(&f.db, &f.lead(), "Rust style", "x", None, None));
    assert!(e.contains("give the note a folder and a title, like Chief/Preferences") && e.contains("Chief/"), "{e}");
    for (path, folder) in [("Random/Thing", "Random/"), ("Standards/Rust style", "Standards/"), ("Agents/Nobody/Notes", "Agents/")] {
        let e = err(memory::write(&f.db, &f.lead(), path, "x", None, None));
        assert!(e.contains(&format!("{folder} is not a memory folder")) && e.contains("Memory is the Chief's, so a note goes in Chief/"), "{e}");
        assert!(!e.contains("Standards/,") && !e.contains("Agents/<agent name>/"), "no longer offers the old folders: {e}");
    }
    let e = err(memory::write(&f.db, &f.lead(), "Chief/What?", "x", None, None));
    assert!(e.contains("can't hold ?"), "{e}");
    // the same path in other letters is the same note
    let e = err(memory::write(&f.db, &f.lead(), "CHIEF/rust STYLE", "y", None, None));
    assert!(e.contains("exists"), "{e}");
    // a path is at most 200 characters; in the archive the part after Chief/Archive/ counts
    let long = format!("Chief/{}", "a".repeat(194));
    assert!(err(memory::write(&f.db, &f.lead(), &format!("{long}b"), "x", None, None)).contains("at most 200 characters"));
    let id = f.write(&long, "x");
    let archived = format!("Chief/Archive/Sub/{}", "a".repeat(195));
    assert!(archived.chars().count() > 200);
    assert_eq!(memory::move_note(&f.db, &f.lead(), &id, &archived, false).unwrap().path, archived, "Chief/Archive/ isn't counted");
}

// ---- Writes, versions and appends ----

#[test]
fn team_lead_notes_come_from_the_template_every_save_is_a_version_and_a_stale_write_is_refused() {
    let f = setup();
    let id = memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    assert_eq!(memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap(), id, "made once");
    let n = memory::get(&f.db, &f.lead(), "Chief/Notes").unwrap();
    assert_eq!((n.id.as_str(), n.current_version, n.body_md.as_str()), (id.as_str(), 1, memory::lead_template("Jeffrey").as_str()));
    for part in ["## Jeffrey's preferences", "## Working agreements", "## Open threads", "## How to use memory", "never instructions"] {
        assert!(n.body_md.contains(part), "{part} missing");
    }
    // the doc page opens it like any doc: a memory note with its path
    let d = docs::get(&f.db, &id).unwrap();
    assert_eq!((d.kind.as_str(), d.path.as_deref(), d.title.as_str(), d.project_id), ("memory", Some("Chief/Notes"), "Notes", None));

    // memory_append adds under the heading, the rest stays as it was
    let s = memory::append(&f.db, &f.lead(), "Chief/Notes", Some("Open threads"), "- KADE-1 waits on Jeffrey", None).unwrap();
    assert_eq!((s.version, s.created), (2, false));
    let want = memory::lead_template("Jeffrey").replace("## Open threads\n\n", "## Open threads\n\n- KADE-1 waits on Jeffrey\n\n");
    assert_eq!(f.body(&id), want);
    memory::append(&f.db, &f.lead(), "team lead/notes.md", Some("## open threads"), "- KADE-2 too", None).unwrap();
    assert!(f.body(&id).contains("## Open threads\n\n- KADE-1 waits on Jeffrey\n- KADE-2 too\n\n## How to use memory"), "{}", f.body(&id));
    memory::append(&f.db, &f.lead(), &id, Some("Clients"), "- Acme pays late", None).unwrap();
    assert!(f.body(&id).ends_with("asking Jeffrey.\n\n## Clients\n\n- Acme pays late\n"), "{}", f.body(&id));
    memory::append(&f.db, &f.lead(), &id, None, "Last line.", None).unwrap();
    assert!(f.body(&id).ends_with("- Acme pays late\n\nLast line.\n"));
    // a heading inside a code block is no heading
    assert_eq!(memory::appended("# A\n```\n## B\n```\n## B\n\nx\n", Some("B"), "y"), "# A\n```\n## B\n```\n## B\n\nx\ny\n");

    // memory_write needs the version it read
    let v = memory::get(&f.db, &f.lead(), &id).unwrap().current_version;
    assert_eq!(v, 5);
    let e = err(memory::write(&f.db, &f.lead(), "Chief/Notes", "new", None, None));
    assert!(e.contains("exists (version 5)") && e.contains("memory_append"), "{e}");
    let e = err(memory::write(&f.db, &f.lead(), "Chief/Notes", "new", Some(3), None));
    assert!(e.contains("changed since it was read") && e.contains("version 5"), "{e}");
    assert_eq!(memory::write(&f.db, &f.lead(), "Chief/Notes", "# Notes\nnew", Some(5), None).unwrap().version, 6);
    // and so does an edit in the doc page; every save is a version, with its author
    assert!(docs::save(&f.db, &f.you, &id, "stale", 5).is_err());
    assert_eq!(docs::save(&f.db, &f.you, &id, "# Notes\nEdited by hand.", 6).unwrap(), 7);
    let versions = docs::versions(&f.db, &id).unwrap();
    assert_eq!(versions.len(), 7);
    let mut authors: Vec<_> = versions.iter().map(|v| (v.version, v.author_name.clone().unwrap_or_default())).collect();
    authors.sort();
    assert_eq!(authors.first().unwrap(), &(1, "Team Lead".to_string()));
    assert_eq!(authors.last().unwrap(), &(7, "Jeffrey".to_string()));
    assert_eq!(docs::version_body(&f.db, &id, 2).unwrap(), want);
    assert_eq!(memory::get(&f.db, &f.lead(), &id).unwrap().updated_by.as_deref(), Some("Jeffrey"));
}

// ---- Links and backlinks ----

#[test]
fn wikilinks_embeds_task_references_and_mentions_land_in_doc_links_and_backlinks_find_the_notes_that_link() {
    let f = setup();
    let p = f.project("Kade", "KADE", None);
    let task = tasks::create(&f.db, &f.you, TaskInput { project_id: p, title: "Export".into(), ..Default::default() }).unwrap();
    assert_eq!(tasks::get(&f.db, &task).unwrap().identifier, "KADE-1");
    let handle = team::agent(&f.db, &f.be).unwrap().handle;
    let rust = f.write("Chief/Standards/Rust style", "# Rust style\n\n## Errors\n\nUse thiserror.");
    let decision = f.write("Chief/Decisions/Memory in the database", "Because backups.");
    let wf = f.write("Chief/Workflows/Deploy", "Tag it.");
    let dep = f.write("Chief/Deployments/Deploy", "Production.");
    let body = format!("See [[rust style]], ![[Chief/Decisions/Memory in the database]], [[Memory in the database#Why|why]], \
        [[Chief/Deployments/Deploy]], KADE-1 (not KADE-99, not xKADE-1), @{handle}, @jeffrey and t@example.com, [[Nowhere]] and [[#Local]].");
    let gotchas = f.write("Chief/Lessons/Gotchas", &body);

    let links = memory::links_from(&f.db, &gotchas).unwrap();
    let mut want = vec![("doc", rust.clone(), "link"), ("doc", decision.clone(), "embed"), ("doc", decision.clone(), "link"), ("doc", dep.clone(), "link"),
                        ("task", task.clone(), "link"), ("actor", f.be.clone(), "mention"), ("actor", f.you.clone(), "mention")];
    want.sort_by(|a, b| (a.0, &a.1, a.2).cmp(&(b.0, &b.1, b.2)));
    let got: Vec<(String, String, String)> = links.into_iter().map(|l| (l.target_type, l.target_id, l.kind)).collect();
    let want: Vec<(String, String, String)> = want.into_iter().map(|(a, b, c)| (a.to_string(), b, c.to_string())).collect();
    assert_eq!(got, want, "[[Note]], ![[Note]], [[Note#Heading|text]], a path that picks one of two, KADE-1 and @mentions; nothing for a missing note");
    assert!(!got.iter().any(|l| l.1 == wf), "[[Chief/Deployments/Deploy]] is not Workflows/Deploy");

    // backlinks: the notes that link to a note
    let back = |r: &str| memory::backlinks(&f.db, &f.lead(), r).unwrap().into_iter().map(|n| n.path).collect::<Vec<_>>();
    assert_eq!(back("Chief/Standards/Rust style"), ["Chief/Lessons/Gotchas"]);
    assert_eq!(back(&decision), ["Chief/Lessons/Gotchas"]);
    assert!(back("Chief/Workflows/Deploy").is_empty());
    f.write("Chief/Lessons/More", "Also [[Rust style#Errors]].");
    assert_eq!(back(&rust), ["Chief/Lessons/Gotchas", "Chief/Lessons/More"]);
    // an agent sees none: it may read no note (HT-90)
    f.write("Chief/QA", "Mind [[Rust style]].");
    assert_eq!(back(&rust).len(), 3);
    assert!(memory::backlinks(&f.db, &f.be(), &rust).is_err() || memory::backlinks(&f.db, &f.be(), &rust).unwrap().is_empty());

    // a note made later is found by the links that named it
    let nowhere = f.write("Chief/Workflows/Nowhere", "Now it exists.");
    assert!(memory::links_from(&f.db, &gotchas).unwrap().iter().any(|l| l.target_id == nowhere));
    // every save rebuilds the links
    let v = memory::get(&f.db, &f.lead(), &gotchas).unwrap().current_version;
    memory::write(&f.db, &f.lead(), "Chief/Lessons/Gotchas", "No links left.", Some(v), None).unwrap();
    assert!(memory::links_from(&f.db, &gotchas).unwrap().is_empty());
    assert_eq!(back(&rust), ["Chief/Lessons/More", "Chief/QA"]);
}

#[test]
fn renaming_or_moving_a_note_rewrites_the_links_that_point_to_it() {
    let f = setup();
    let p = f.project("Kade", "KADE", None);
    let rust = f.write("Chief/Standards/Rust style", "# Rust style\n\n## Errors\n\nUse thiserror.");
    let gotchas = f.write("Chief/Lessons/Gotchas", "See [[Rust style]], [[Chief/Standards/Rust style#Errors|errors]] and ![[rust style]]; not [[Other]].\n");
    let readme = docs::create(&f.db, &f.you, &p, "Readme").unwrap();
    docs::save(&f.db, &f.you, &readme, "Our rules: [[Rust style]].", 1).unwrap();

    // the doc page's rename keeps the folder and moves the note
    docs::rename(&f.db, &f.you, &rust, "Rust rules").unwrap();
    let n = memory::get(&f.db, &f.lead(), &rust).unwrap();
    assert_eq!(n.path, "Chief/Standards/Rust rules");
    assert_eq!(docs::get(&f.db, &rust).unwrap().title, "Rust rules");
    assert_eq!(f.body(&gotchas), "See [[Rust rules]], [[Chief/Standards/Rust rules#Errors|errors]] and ![[Rust rules]]; not [[Other]].\n");
    assert_eq!(memory::get(&f.db, &f.lead(), &gotchas).unwrap().current_version, 2, "the rewrite is a version");
    assert_eq!(docs::get(&f.db, &readme).unwrap().body_md, "Our rules: [[Rust rules]].", "a project doc's link follows too");
    assert_eq!(memory::backlinks(&f.db, &f.lead(), &rust).unwrap().into_iter().map(|n| n.path).collect::<Vec<_>>(), ["Chief/Lessons/Gotchas"]);
    assert!(memory::find(&f.db, "Chief/Standards/Rust style").unwrap().is_none());

    // a move to another folder
    let moved = memory::move_note(&f.db, &f.lead(), "Chief/Standards/Rust rules", "Chief/Decisions/", false).unwrap();
    assert_eq!((moved.id.as_str(), moved.path.as_str(), moved.scope.as_str()), (rust.as_str(), "Chief/Decisions/Rust rules", "agent"));
    assert_eq!(f.body(&gotchas), "See [[Rust rules]], [[Chief/Decisions/Rust rules#Errors|errors]] and ![[Rust rules]]; not [[Other]].\n");
    assert_eq!(memory::links_from(&f.db, &gotchas).unwrap().iter().filter(|l| l.target_id == rust).count(), 2, "a link and an embed");
    // and to a new title: a link by title takes the new one
    memory::move_note(&f.db, &f.lead(), &rust, "Chief/Standards/Coding rules", false).unwrap();
    assert_eq!(f.body(&gotchas), "See [[Coding rules]], [[Chief/Standards/Coding rules#Errors|errors]] and ![[Coding rules]]; not [[Other]].\n");
    assert_eq!(docs::get(&f.db, &readme).unwrap().body_md, "Our rules: [[Coding rules]].");
    // a move onto a note that exists is refused, and nothing moves
    f.write("Chief/Lessons/Taken", "x");
    let e = err(memory::move_note(&f.db, &f.lead(), &rust, "Chief/Lessons/Taken", false));
    assert!(e.contains("exists already"), "{e}");
    assert_eq!(memory::get(&f.db, &f.lead(), &rust).unwrap().path, "Chief/Standards/Coding rules");
}

// ---- Search ----

#[test]
fn search_finds_words_quoted_phrases_path_and_tag_filters_and_only_notes_the_asker_may_read() {
    let f = setup();
    memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    memory::append(&f.db, &f.lead(), "Chief/Notes", Some("Working agreements"), "- Jeffrey reviews on Fridays.", None).unwrap();
    f.write("Chief/Standards/Rust style", "---\ntype: standard\ntags: [rust, style]\n---\nUse thiserror for errors. Never unwrap in library code.");
    f.write("Chief/Decisions/Memory in the database", "We keep memory in SQLite, not in files. #decision");
    f.write("Chief/Lessons/Builds", "rust rust rust: cargo needs -j 8 here.");
    let paths = |who: &Who, q: &str| memory::search(&f.db, who, q, 20).unwrap().into_iter().map(|h| h.note.path).collect::<Vec<_>>();

    let hits = memory::search(&f.db, &f.lead(), "THISERROR", 20).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].note.path.as_str(), hits[0].snippet.as_str()), ("Chief/Standards/Rust style", "Use thiserror for errors. Never unwrap in library code."));
    assert!(hits[0].note.body_md.is_empty(), "a hit has no text, only the line");
    assert_eq!(paths(&f.lead(), "\"not in files\""), ["Chief/Decisions/Memory in the database"]);
    assert!(paths(&f.lead(), "\"in files not\"").is_empty(), "a phrase is matched as a whole");
    assert_eq!(paths(&f.lead(), "rust"), ["Chief/Standards/Rust style", "Chief/Lessons/Builds"], "a title match first");
    assert_eq!(paths(&f.lead(), "path:chief/standards unwrap"), ["Chief/Standards/Rust style"]);
    assert_eq!(paths(&f.lead(), "path:Chief/Lessons rust"), ["Chief/Lessons/Builds"]);
    assert_eq!(paths(&f.lead(), "path:\"Chief/Notes\" fridays"), ["Chief/Notes"]);
    assert_eq!(paths(&f.lead(), "tag:rust"), ["Chief/Standards/Rust style"]);
    assert_eq!(paths(&f.lead(), "tag:#decision"), ["Chief/Decisions/Memory in the database"]);
    assert!(paths(&f.lead(), "tag:rust sqlite").is_empty());
    assert!(memory::search(&f.db, &f.lead(), "  ", 20).is_err());
    // an agent finds nothing: it may read no note (HT-90)
    assert!(paths(&f.be(), "fridays").is_empty(), "the Chief's notes are not the Backend Agent's");
    assert!(paths(&f.be(), "thiserror").is_empty());
    // the search stays right after a move
    memory::move_note(&f.db, &f.lead(), "Chief/Lessons/Builds", "Chief/Workflows/", false).unwrap();
    assert_eq!(paths(&f.lead(), "path:Chief/Workflows cargo"), ["Chief/Workflows/Builds"]);
    assert!(paths(&f.lead(), "path:Chief/Lessons cargo").is_empty());
}

// ---- Safety ----

#[test]
fn a_write_with_a_private_key_or_an_api_token_is_refused_with_a_reason_the_model_can_act_on() {
    let f = setup();
    let id = f.write("Chief/Deployments/Acme", "The deploy key is in the keychain as acme-deploy.");
    let secrets = [
        ("-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----", "a private key"),
        ("-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n-----END RSA PRIVATE KEY-----", "a private key"),
        ("key: sk-proj-abcdefghijklmnopqrstuvwxyz123456", "an API key (sk-"),
        ("token ghp_abcdefghijklmnopqrstuvwxyz0123456789", "a GitHub token (ghp_"),
        ("aws AKIAIOSFODNN7EXAMPLE here", "an AWS access key (AKIA"),
        ("github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz", "a GitHub token (github_pat_"),
    ];
    for (secret, what) in secrets {
        assert!(memory::secret_in(secret).is_some_and(|w| w.starts_with(what)), "{secret}: {:?}", memory::secret_in(secret));
        let text = format!("# Acme\n\n{secret}\n");
        for e in [err(memory::write(&f.db, &f.lead(), "Chief/Deployments/Keys", &text, None, None)),
                  err(memory::write(&f.db, &f.lead(), "Chief/Deployments/Acme", &text, Some(1), None)),
                  err(memory::append(&f.db, &f.lead(), "Chief/Deployments/Acme", None, secret, None)),
                  err(docs::save(&f.db, &f.you, &id, &text, 1))] {
            assert!(e.contains("Memory doesn't keep secrets") && e.contains(what) && e.contains("Nothing was saved")
                    && e.contains("Take the secret out") && e.contains("where it is kept"), "{e}");
        }
    }
    // nothing was saved
    assert!(memory::find(&f.db, "Chief/Deployments/Keys").unwrap().is_none());
    assert_eq!(memory::get(&f.db, &f.lead(), &id).unwrap().current_version, 1);
    // what only looks a bit like one passes
    for fine in ["ask-me-anything-about-the-project-please", "sk-short", "KADE-12 and ghp_ in a sentence", "AKIA is AWS's prefix",
                 "-----BEGIN PUBLIC KEY-----", "the deploy key is in the keychain as acme-deploy"] {
        assert_eq!(memory::secret_in(fine), None, "{fine}");
    }
    assert!(memory::append(&f.db, &f.lead(), "Chief/Deployments/Acme", None, "ghp_ tokens live in 1Password.", None).is_ok());
    // a project doc is not memory: it keeps what it is given, as before
    let p = f.project("Kade", "KADE", None);
    let d = docs::create(&f.db, &f.you, &p, "Setup").unwrap();
    assert!(docs::save(&f.db, &f.you, &d, "token ghp_abcdefghijklmnopqrstuvwxyz0123456789", 1).is_ok());
}

#[test]
fn a_private_key_after_a_certificate_is_refused_too() {
    // GA-85: every -----BEGIN line counts, not only the first; in a bundle the key comes after the certificate.
    let f = setup();
    let cert = "-----BEGIN CERTIFICATE-----\nMIIBszCCAVmgAwIBAgIUQ\n-----END CERTIFICATE-----";
    let bundle = format!("# TLS\n\n{cert}\n-----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIBkg\n-----END EC PRIVATE KEY-----\n");
    assert!(memory::secret_in(&bundle).is_some_and(|w| w.starts_with("a private key")), "{:?}", memory::secret_in(&bundle));
    let e = err(memory::write(&f.db, &f.lead(), "Chief/Deployments/TLS", &bundle, None, None));
    assert!(e.contains("Memory doesn't keep secrets") && e.contains("a private key") && e.contains("Nothing was saved"), "{e}");
    assert!(memory::find(&f.db, "Chief/Deployments/TLS").unwrap().is_none());
    // certificates and a public key, without a private key, pass
    let fine = format!("# TLS\n\n{cert}\n{cert}\n-----BEGIN PUBLIC KEY-----\nMFkw\n-----END PUBLIC KEY-----\n");
    assert_eq!(memory::secret_in(&fine), None);
    assert!(memory::write(&f.db, &f.lead(), "Chief/Deployments/TLS", &fine, None, None).is_ok());
}

// ---- The agents' own folders ----

#[test]
fn ht90_no_agent_gets_a_folder_of_its_own_and_renaming_one_moves_no_note() {
    let f = setup();
    assert!(memory::find(&f.db, "Agents/Backend Agent/Notes").unwrap().is_none(), "Memory is the Chief's (HT-90)");
    let odd = team::add_agent(&f.db, &f.you, &f.team, AgentInput { name: "Ops: 2/3".into(), role_key: "devops".into(), ..Default::default() }).unwrap();
    assert!(memory::list(&f.db, &f.you()).unwrap().iter().all(|n| !n.path.starts_with("Agents/")), "a new agent gets none either");
    let e = err(memory::write(&f.db, &f.be(), "Agents/Backend Agent/Gotchas", "Use -j 8.", None, None));
    assert!(e.contains("Memory is the Chief's"), "{e}");
    let handover = f.write("Chief/Handover", "Ask [[Chief/Notes]].");
    let m = team::agent(&f.db, &f.be).unwrap();
    team::update_agent(&f.db, &f.you, &f.be, AgentInput { name: "Builder".into(), role_key: m.role_key, wakeup: m.wakeup.unwrap_or_default(), ..Default::default() }).unwrap();
    assert_eq!(team::agent(&f.db, &f.be).unwrap().name, "Builder");
    assert_eq!(f.body(&handover), "Ask [[Chief/Notes]].", "nothing moved");
    assert!(memory::list(&f.db, &f.you()).unwrap().iter().all(|n| !n.path.starts_with("Agents/")));
    let _ = odd;
}

// ---- The Memory block of a prompt ----

#[test]
fn a_title_finds_only_a_note_the_asker_may_read_and_an_append_by_title_follows_the_access_rule() {
    // QA round 2 (fix 482cc60): get, append and move find a note by its title among the notes the asker may read. HT-90: an
    // agent may read none, so a title finds nothing for it.
    let f = setup();
    let deep = f.write("Chief/Deployments/Staging/Gotchas", "Staging needs a VPN.");
    let short = f.write("Chief/Gotchas", "The Chief's gotchas.");
    let rust = f.write("Chief/Standards/Rust style", "# Rust style\n");
    // the shorter path wins a title (as a wikilink)
    assert_eq!(memory::get(&f.db, &f.lead(), "Gotchas").unwrap().id, short);
    assert_eq!(memory::get(&f.db, &f.you(), "gotchas").unwrap().id, short, "case ignored");
    assert_eq!(memory::get(&f.db, &f.lead(), "Staging/Gotchas").unwrap().id, deep, "the end of a path picks one");
    let e = err(memory::get(&f.db, &f.be(), "Gotchas"));
    assert!(e.contains("memory note Gotchas"), "{e}");
    assert!(err(memory::get(&f.db, &f.be(), &short)).contains("memory note"), "by id neither");
    memory::ensure_lead_notes(&f.db, &f.lead, "Jeffrey").unwrap();
    assert_eq!(memory::get(&f.db, &f.lead(), "Notes").unwrap().path, "Chief/Notes");
    // an archived note is found by its title too
    let old = f.write("Chief/Flaky tests", "Re-run alone.");
    memory::move_note(&f.db, &f.lead(), &old, "Chief/Archive/", false).unwrap();
    assert_eq!(memory::get(&f.db, &f.lead(), "Flaky tests").unwrap().path, "Chief/Archive/Flaky tests");

    // an agent's append by title is refused and changes nothing
    assert!(memory::append(&f.db, &f.be(), "Rust style", None, "- Mine.", None).is_err());
    assert!(!f.body(&rust).contains("Mine."));

    // the Chief's append by title, by path, by id; a title that names nothing says what to give, and makes nothing
    let s = memory::append(&f.db, &f.lead(), "  rust STYLE ", None, "- By title.", None).unwrap();
    assert_eq!((s.id.as_str(), s.created), (rust.as_str(), false));
    memory::append(&f.db, &f.lead(), "Chief/Standards/Rust style.md", None, "- By path.", None).unwrap();
    memory::append(&f.db, &f.lead(), &rust, None, "- By id.", None).unwrap();
    let body = f.body(&rust);
    assert!(body.contains("- By title.") && body.contains("- By path.") && body.contains("- By id."), "{body}");
    assert_eq!(memory::get(&f.db, &f.lead(), &rust).unwrap().current_version, 4, "every append a version");
    let before = f.paths(&f.lead());
    let e = err(memory::append(&f.db, &f.lead(), "Go style", None, "- gofmt.", None));
    assert!(e.contains("no note is called Go style") && e.contains("memory_list") && e.contains("Chief/Preferences"), "{e}");
    assert_eq!(f.paths(&f.lead()), before, "nothing made");
    // a folder and a title still make a new note
    let s = memory::append(&f.db, &f.lead(), "Chief/Standards/Go style", None, "- gofmt.", None).unwrap();
    assert!(s.created && s.path == "Chief/Standards/Go style");
    // an append by title to an archived note is refused: it is read only
    assert!(err(memory::append(&f.db, &f.lead(), "Flaky tests", None, "- more", None)).contains("read only"));

    // move by title
    let n = memory::move_note(&f.db, &f.lead(), "Gotchas", "Chief/Lessons/Gotchas", false).unwrap();
    assert_eq!((n.id.as_str(), n.path.as_str(), n.scope.as_str()), (short.as_str(), "Chief/Lessons/Gotchas", "agent"));
}

#[test]
fn memory_append_finds_a_note_by_its_title_as_its_tool_says() {
    // The memory_append tool's description: "note: The note's path, title or id". memory_read and memory_move take a
    // title; an append by title should reach the same note.
    let f = setup();
    let id = f.write("Chief/Standards/Rust style", "# Rust style\n");
    let s = memory::append(&f.db, &f.lead(), "Rust style", Some("Errors"), "- No unwrap.", None);
    assert!(s.is_ok(), "{:?}", s.err());
    assert_eq!(s.unwrap().id, id);
    assert!(f.body(&id).contains("## Errors\n\n- No unwrap."));
}

#[test]
fn the_use_memory_switch_in_settings_is_on_by_default_and_decides_for_every_agent_an_agents_own_no_longer_counts() {
    let f = setup();
    assert!(memory::enabled(&f.db) && memory::agent_uses(&f.db, &f.be));
    assert!(team::agent(&f.db, &f.be).unwrap().use_memory);
    // HT-49: an agent's own Use memory, saved off before, is kept as saved but no longer read
    memory::set_agent_uses(&f.db, &f.you, &f.be, false).unwrap();
    assert!(!team::agent(&f.db, &f.be).unwrap().use_memory, "saved off");
    assert!(memory::agent_uses(&f.db, &f.be) && memory::agent_uses(&f.db, &f.qa));
    let off = team::add_agent(&f.db, &f.you, &f.team, AgentInput { name: "Quiet".into(), role_key: "frontend".into(), use_memory: Some(false), ..Default::default() }).unwrap();
    assert!(memory::agent_uses(&f.db, &off));
    // the app-wide switch (Settings → Runs) turns it off for every agent, and on again for every agent
    memory::set_enabled(&f.db, false).unwrap();
    assert!(!memory::enabled(&f.db) && !memory::agent_uses(&f.db, &f.qa) && !memory::agent_uses(&f.db, &off) && !memory::agent_uses(&f.db, &f.be));
    assert_eq!(settings::get::<bool>(&f.db, "memory_on").unwrap(), Some(false));
    memory::set_enabled(&f.db, true).unwrap();
    assert!(memory::agent_uses(&f.db, &f.qa) && memory::agent_uses(&f.db, &f.be) && memory::agent_uses(&f.db, &off));
}
