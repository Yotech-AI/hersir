//! GA-96 QA: agents that share one memory folder, in core. Migration 0016 on a v0.7.0 (schema 15) database and a setting
//! that survives a restart. HT-90: Memory is the Chief's, so the setting stays (A8) and does nothing: joining, leaving, the
//! owner renamed or removed change only the setting, no note moves, and the group's old folder is in `Chief/Archive/`.
use gizai_core::db::{self, Db};
use gizai_core::memory::{self, Context, Who};
use gizai_core::model::*;
use gizai_core::{seed, team};
use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

const DAY: &str = "2026-10-11";

struct F {
    db: Db,
    you: String,
    team: String,
    lead: String,
    be: String,
    be2: String,
}

/// A Team Lead (Chat on), a Backend Agent, a Backend Agent 2 and a QA Agent, each on its own folder.
fn setup() -> F {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let add = |name: &str, role: &str, chat: bool| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: name.into(), role_key: role.into(), chat_enabled: chat.then_some(true), ..Default::default() }).unwrap();
    let lead = add("Team Lead", "lead", true);
    let be = add("Backend Agent", "backend", false);
    let be2 = add("Backend Agent 2", "backend", false);
    add("QA Agent", "qa", false);
    F { you: s.you_id, team: s.team_id, lead, be, be2, db }
}

impl F {
    fn lead(&self) -> Who { Who::Lead(self.lead.clone()) }
    fn you(&self) -> Who { Who::Person(self.you.clone()) }
    fn who(&self, id: &str) -> Who { Who::of(&self.db, id).unwrap() }
    /// A new agent, sharing `with`'s folder when given.
    fn add(&self, name: &str, with: Option<&str>) -> gizai_core::Result<String> {
        team::add_agent(&self.db, &self.you, &self.team, AgentInput { name: name.into(), role_key: "backend".into(),
            shares_memory_with: with.map(str::to_string), ..Default::default() })
    }
    /// Saves agent `id`'s form as you: a new name when given, and Shares memory with `with` (None: unchanged, "": its own
    /// folder).
    fn save(&self, id: &str, name: Option<&str>, with: Option<&str>) -> gizai_core::Result<()> {
        let m = team::agent(&self.db, id).unwrap();
        team::update_agent(&self.db, &self.you, id, AgentInput { name: name.map(str::to_string).unwrap_or(m.name), role_key: m.role_key,
            wakeup: m.wakeup.unwrap_or_default(), shares_memory_with: with.map(str::to_string), ..Default::default() })
    }
    fn shares(&self, id: &str) -> Option<String> { team::agent(&self.db, id).unwrap().shares_memory_with }
    fn path_of(&self, id: &str) -> String { memory::get(&self.db, &self.lead(), id).unwrap().path }
    fn write(&self, who: &Who, path: &str, body: &str) -> String { memory::write(&self.db, who, path, body, None, None).unwrap().id }
    /// Every note in an agent's folder, by path (the Team Lead's view).
    fn agent_paths(&self) -> Vec<String> {
        let mut p: Vec<String> = memory::list(&self.db, &self.lead()).unwrap().into_iter().map(|n| n.path).filter(|p| p.starts_with("Agents/")).collect();
        p.sort();
        p
    }
    fn paths(&self, who: &Who) -> Vec<String> {
        let mut p: Vec<String> = memory::list(&self.db, who).unwrap().into_iter().map(|n| n.path).collect();
        p.sort();
        p
    }
    fn block(&self, who: &Who, cx: &Context) -> memory::Block { memory::prompt_block(&self.db, who, cx).unwrap() }
    fn exec(&self, sql: &str, id: &str) {
        self.db.write(None, |w| { w.conn().execute(sql, [id])?; Ok(()) }).unwrap();
    }
}


fn kade() -> Context {
    Context { role: "backend".into(), project: Some(("KADE".into(), "Kade".into())), client: None }
}

// ---- Migration 0016 ----

/// A genuine schema 15 database file (migrations 0001..0015, as v0.7.0 left it) with a person, a Team Lead, a Backend
/// Agent and a Backend Agent 2, each agent with its own Notes.
fn v15_db(dir: &std::path::Path) -> std::path::PathBuf {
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
        include_str!("../../migrations/0014_memory.sql"), include_str!("../../migrations/0015_lead_merges.sql"),
    ];
    assert_eq!(all.len(), 15, "schema 15");
    Migrations::new(all.iter().map(|sql| M::up(sql)).collect()).to_latest(&mut c).unwrap();
    c.pragma_update(None, "foreign_keys", "ON").unwrap();
    c.execute_batch("
        INSERT INTO orgs (id, created_at, updated_at, name, key) VALUES ('org', 1, 1, 'Yotech', 'YT');
        INSERT INTO actors (id, created_at, updated_at, org_id, kind, name, handle, status) VALUES
          ('you', 1, 1, 'org', 'person', 'Jeffrey', 'jeffrey', 'active'),
          ('lead', 1, 1, 'org', 'agent', 'Team Lead', 'lead', 'active'),
          ('be', 2, 2, 'org', 'agent', 'Backend Agent', 'backend', 'active'),
          ('be2', 3, 3, 'org', 'agent', 'Backend Agent 2', 'backend-2', 'active');
        INSERT INTO agent_configs (actor_id, created_at, updated_at, adapter, wakeup, chat_enabled) VALUES
          ('lead', 1, 1, 'claude_code', 'manual', 1), ('be', 2, 2, 'claude_code', 'on_assign', 0), ('be2', 3, 3, 'claude_code', 'on_assign', 0);
        INSERT INTO teams (id, created_at, updated_at, org_id, name, lead_actor_id) VALUES ('team', 1, 1, 'org', 'Software', 'lead');
        INSERT INTO team_members (team_id, actor_id, role_key, is_lead, created_at) VALUES
          ('team', 'you', 'reviewer', 0, 1), ('team', 'lead', 'lead', 1, 2), ('team', 'be', 'backend', 0, 3), ('team', 'be2', 'backend', 0, 4);
        INSERT INTO docs (id, created_at, updated_at, created_by, updated_by, org_id, title, body_md, current_version, kind, path, scope, owner_actor_id) VALUES
          ('n-be', 2, 2, 'be', 'be', 'org', 'Notes', '# Notes\n\n## Learned\n\n- 2026-10-09 (GA-1): One.\n', 1, 'memory', 'Agents/Backend Agent/Notes', 'agent', 'be'),
          ('n-be2', 3, 3, 'be2', 'be2', 'org', 'Notes', '# Notes\n\n## Learned\n\n- 2026-10-10 (GA-2): Two.\n', 1, 'memory', 'Agents/Backend Agent 2/Notes', 'agent', 'be2');
        INSERT INTO doc_versions (id, created_at, doc_id, version, body_md, author_actor_id) VALUES
          ('v-be', 2, 'n-be', 1, '# Notes\n\n## Learned\n\n- 2026-10-09 (GA-1): One.\n', 'be'),
          ('v-be2', 3, 'n-be2', 1, '# Notes\n\n## Learned\n\n- 2026-10-10 (GA-2): Two.\n', 'be2');
        INSERT INTO devices (id, created_at, name, is_self) VALUES ('dev', 1, 'test', 1);").unwrap();
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 15, "the fixture is schema 15");
    path
}

#[test]
fn migration_0016_on_a_v070_database_keeps_every_agent_on_its_own_folder_after_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = v15_db(dir.path());
    let db = Db::open(&path).unwrap();
    // 0016, and GA-102's 0017 (pending actions), GA-180's 0018 (indexes), GA-182's 0019 (screenshots) and GA-212's 0020
    // (Test runs at once) and GA-228's 0021 (Builds on) after it in the same step
    assert_eq!(db::SCHEMA_VERSION, 32, "and GA-261's 0022, and GA-351's 0023, and Docs' 0024 and 0025, and GA-325's 0026, and GA-434's 0027, and HT-7's 0028, and HT-11's 0029, and HT-27's 0030");
    let (v, broken): (i64, i64) = db.read(|c| Ok((c.query_row("PRAGMA user_version", [], |r| r.get(0))?,
        c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?))).unwrap();
    assert_eq!((v, broken), (32, 0), "schema 32, foreign keys intact");
    let snaps: Vec<String> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(snaps.len() == 1 && snaps[0].starts_with("hersir-before-v32-"), "{snaps:?}");
    // the column: optional, empty for every agent
    let (notnull, default, set): (i64, Option<String>, i64) = db.read(|c| Ok((
        c.query_row("SELECT \"notnull\" FROM pragma_table_info('agent_configs') WHERE name = 'shares_memory_with'", [], |r| r.get(0))?,
        c.query_row("SELECT dflt_value FROM pragma_table_info('agent_configs') WHERE name = 'shares_memory_with'", [], |r| r.get(0))?,
        c.query_row("SELECT count(*) FROM agent_configs WHERE shares_memory_with IS NOT NULL", [], |r| r.get(0))?))).unwrap();
    assert_eq!((notnull, default, set), (0, None, 0));
    for id in ["be", "be2"] {
        assert_eq!(team::agent(&db, id).unwrap().shares_memory_with, None, "{id}: its own folder");
        assert_eq!(Who::of(&db, id).unwrap(), Who::Agent(id.into()));
        assert_eq!(memory::folder_owner(&db, id).unwrap(), id);
    }
    // start-up has nothing to hand over and no folder to make; the notes are as they were
    assert_eq!(memory::ensure_groups(&db, "you").unwrap(), 0);
    let n = memory::find(&db, "Agents/Backend Agent 2/Notes").unwrap().unwrap();
    assert_eq!((n.owner_id.as_deref(), n.current_version, n.body_md.as_str()), (Some("be2"), 1, "# Notes\n\n## Learned\n\n- 2026-10-10 (GA-2): Two.\n"));
    // an agent alone keeps writing as before: no name on its lines
    memory::learned(&db, "be2", "GA-3", &["Three.".into()], None, DAY).unwrap();
    assert_eq!(memory::find(&db, "Agents/Backend Agent 2/Notes").unwrap().unwrap().body_md,
               "# Notes\n\n## Learned\n\n- 2026-10-10 (GA-2): Two.\n- 2026-10-11 (GA-3): Three.\n");
    // the backup is the schema 15 database, without the column
    let old = Connection::open(dir.path().join("backups").join(&snaps[0])).unwrap();
    let (old_v, has): (i64, i64) = (old.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap(),
        old.query_row("SELECT count(*) FROM pragma_table_info('agent_configs') WHERE name = 'shares_memory_with'", [], |r| r.get(0)).unwrap());
    assert_eq!((old_v, has), (15, 0));
    // a second open changes nothing and makes no new backup
    drop(db);
    let db = Db::open(&path).unwrap();
    assert_eq!(team::agent(&db, "be2").unwrap().shares_memory_with, None);
    assert_eq!(std::fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);
}

// ---- The access rule ----

// ---- Joining ----

// ---- Learned lines and the Memory block ----

// ---- Leaving ----

// ---- Picking ----

// ---- The owner renamed or removed ----

// ---- Client isolation ----

// ---- A restart ----

#[test]
fn the_setting_is_still_there_after_a_restart_and_start_up_changes_nothing_for_a_working_group() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let (you, be, be2) = {
        let db = Db::open(&path).unwrap();
        let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
        let add = |name: &str, with: Option<String>| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
            name: name.into(), role_key: "backend".into(), shares_memory_with: with, ..Default::default() }).unwrap();
        let be = add("Backend Agent", None);
        let be2 = add("Backend Agent 2", None);
        let m = team::agent(&db, &be2).unwrap();
        team::update_agent(&db, &s.you_id, &be2, AgentInput { name: m.name, role_key: m.role_key, wakeup: m.wakeup.unwrap_or_default(),
            shares_memory_with: Some(be.clone()), ..Default::default() }).unwrap();
        (s.you_id, be, be2)
    };
    let db = Db::open(&path).unwrap();
    assert_eq!(team::agent(&db, &be2).unwrap().shares_memory_with, Some(be.clone()));
    assert_eq!(team::agent(&db, &be).unwrap().shares_memory_with, None);
    assert_eq!(Who::of(&db, &be2).unwrap(), Who::Shares(be2.clone(), be.clone()));
    assert_eq!(memory::ensure_groups(&db, &you).unwrap(), 0);
    assert!(memory::find(&db, "Agents/Backend Agent 2/Notes").unwrap().is_none());
    assert_eq!(team::agent(&db, &be2).unwrap().shares_memory_with, Some(be));
    // a save that leaves Shares memory with out keeps it
    let m = team::agent(&db, &be2).unwrap();
    team::update_agent(&db, &you, &be2, AgentInput { name: m.name, role_key: m.role_key, wakeup: m.wakeup.unwrap_or_default(),
        title: Some("Second account".into()), ..Default::default() }).unwrap();
    assert!(team::agent(&db, &be2).unwrap().shares_memory_with.is_some());
}

// ---- HT-90: Memory is the Chief's; the setting stays and does nothing ----

/// HT-90: *Shares memory with* stays in the database (A8) and its rules stay (no chains, never the Chief, not itself, no
/// unknown agent), but agents have no folders any more: joining, leaving, renaming the owner and handing a group on change
/// only the setting. No note moves, no folder or Notes is made, and an agent reads and writes no note.
#[test]
fn ht90_joining_leaving_renaming_and_handing_on_a_group_change_only_the_setting_and_no_note() {
    let f = setup();
    assert!(f.agent_paths().is_empty(), "no agent has a folder: {:?}", f.agent_paths());
    let chief = f.write(&f.you(), "Chief/Setup", "# Setup\n\nTwo Backend Agents share one setting.");
    let before = memory::list(&f.db, &f.you()).unwrap().into_iter().map(|n| (n.id, n.path, n.current_version)).collect::<Vec<_>>();
    let notes = || memory::list(&f.db, &f.you()).unwrap().into_iter().map(|n| (n.id, n.path, n.current_version)).collect::<Vec<_>>();

    // joining
    f.save(&f.be2, None, Some(&f.be)).unwrap();
    assert_eq!(f.shares(&f.be2), Some(f.be.clone()));
    assert_eq!(f.who(&f.be2), Who::Shares(f.be2.clone(), f.be.clone()));
    assert_eq!(memory::folder_owner(&f.db, &f.be2).unwrap(), f.be);
    let be3 = f.add("Backend Agent 3", Some(&f.be2)).unwrap();
    assert_eq!(f.shares(&be3), Some(f.be.clone()), "no chains: it stands for the group's owner");
    assert_eq!(notes(), before, "no note moved or was made");
    // an agent in a group reads and writes no note: Memory is the Chief's
    assert!(f.paths(&f.who(&f.be2)).is_empty() && f.paths(&f.who(&f.be)).is_empty());
    let e = memory::write(&f.db, &f.who(&f.be2), "Agents/Backend Agent/Gotchas", "x", None, None).unwrap_err().to_string();
    assert!(e.contains("Memory is the Chief's") || e.contains("not a memory folder"), "{e}");
    assert!(memory::get(&f.db, &f.who(&f.be2), &chief).is_err());
    assert!(f.block(&f.who(&f.be2), &kade()).text.is_empty());

    // the rules stay: never the Chief, not itself, no unknown agent, and a refused save changes nothing
    let e = f.save(&f.be2, Some("Renamed"), Some(&f.lead)).unwrap_err().to_string();
    assert!(e.contains("Team Lead") || e.contains("Chief"), "{e}");
    assert_eq!(team::agent(&f.db, &f.be2).unwrap().name, "Backend Agent 2");
    assert!(f.save(&f.be, None, Some(&f.be)).unwrap_err().to_string().contains("itself"));
    assert!(f.save(&f.be2, None, Some("no-such-agent")).is_err());
    assert!(f.save(&f.lead, None, Some(&f.be)).is_err());
    assert_eq!(f.shares(&f.lead), None);

    // renaming the owner moves nothing
    f.save(&f.be, Some("Builder"), None).unwrap();
    assert_eq!(team::agent(&f.db, &f.be).unwrap().name, "Builder");
    assert_eq!(f.shares(&f.be2), Some(f.be.clone()));
    assert_eq!(notes(), before);

    // leaving makes no fresh Notes
    f.save(&be3, None, Some("")).unwrap();
    assert_eq!(f.shares(&be3), None);
    assert!(f.agent_paths().is_empty(), "{:?}", f.agent_paths());

    // the owner removed: at start-up the group goes on with its next agent, the setting only
    f.exec("UPDATE actors SET deleted_at = 5 WHERE id = ?1", &f.be);
    assert_eq!(memory::ensure_groups(&f.db, &f.you).unwrap(), 1);
    assert_eq!(f.shares(&f.be2), None);
    assert_eq!(notes(), before);
    assert_eq!(memory::ensure_groups(&f.db, &f.you).unwrap(), 0, "only once");
}

/// HT-90: what a group kept before (`Agents/<owner>/`) moves to `Chief/Archive/Agents/<owner>/` with everything else, once,
/// and the group's agents can't read it there.
#[test]
fn ht90_a_groups_old_folder_moves_to_the_archive_and_its_agents_no_longer_read_it() {
    let f = setup();
    f.save(&f.be2, None, Some(&f.be)).unwrap();
    // as an install from before HT-90 holds it
    let id = f.write(&f.you(), "Chief/QA tmp", "# Notes\n\n## Learned\n\n- 2026-10-11 (GA-12, Backend Agent 2): From the group.\n");
    f.db.write(None, |w| {
        w.conn().execute("UPDATE docs SET path = 'Agents/Backend Agent/Notes', title = 'Notes', owner_actor_id = ?2 WHERE id = ?1", [&id, &f.be])?;
        Ok(())
    }).unwrap();
    assert!(memory::get(&f.db, &f.who(&f.be2), &id).is_ok(), "before HT-90's move the group read it");
    memory::chief_only(&f.db, &f.you, || Ok(())).unwrap().expect("it ran");
    assert_eq!(f.path_of(&id), "Chief/Archive/Agents/Backend Agent/Notes");
    assert!(memory::get(&f.db, &f.who(&f.be2), &id).is_err() && memory::get(&f.db, &f.who(&f.be), &id).is_err());
    assert_eq!(f.shares(&f.be2), Some(f.be.clone()), "the setting stays");
}
