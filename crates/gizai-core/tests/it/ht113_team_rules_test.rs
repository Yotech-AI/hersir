//! HT-113 QA: team rules in core (`gizai_core::team_rules`). One text per team, kept as a setting (no migration), at most
//! 3,000 characters and refused over that with the reason; the block a Coordinator and the Chief get under "## Team rules";
//! the first text at the first start (`first_text`): a Coordinator's "## Team rules…" section word for word without its
//! heading, else the Standards notes, else nothing; a second start changes nothing, and no agent's instructions change. And
//! the team rules' fingerprint a chat session was told, kept in `told_memory`'s column next to HT-88's.
use gizai_core::chat::{self, SessionState};
use gizai_core::db::Db;
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{coordinator, projects, seed, settings, team, team_rules};

/// The section the HT, SDH, UNIV and DSO Coordinators have now, word for word (the card's fixture).
const FIXTURE: &str = "1. New cards go to To do. Only when one request makes 5 or more cards, ask the user first and propose Backlog for part of them.
2. An open pull request that conflicts with the main branch goes straight back to QA for a merge round (merge main in, resolve, test the touched part, push), without asking. Only a conflict that needs a product choice goes to the user.
3. A card may skip QA (testing off) only when it changes UI or copy alone; touches no logic, data, migrations, sign-in, payments, permissions, settings, jobs or APIs; its builder runs the tests of the files it changed and the build before pushing; and CI still runs. Say why on the card; when in doubt, keep testing on. Never skip QA for payments, sign-in, migrations, security, deploy work, or a fix for a bug QA found.
4. Paused agents (the \"2\" twins) take no cards: assign only active agents.
5. While CI is still running, a refused merge needs no answer to the user; report only what changed.";

/// A Coordinator's instructions with the section in the middle, as the Chief put it in.
fn instructions_with_section() -> String {
    format!("You are the HT Coordinator. You run the board of Hersir trimmed.\n\n## How you work\n\n- Keep cards small.\n\n\
             ## Team rules (Jefsev, 15 Dec 2026)\n\n{FIXTURE}\n\n## Hand-over\n\n- Say what changed.\n")
}

struct F {
    db: Db,
    you: String,
    team: String,
    lead: String,
}

fn setup() -> F {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    F { db, you: s.you_id, team: s.team_id, lead }
}

impl F {
    /// A project with its Coordinator, whose instructions are `instructions`: (project id, Coordinator id).
    fn coordinator(&self, key: &str, instructions: Option<&str>) -> (String, String) {
        let p = projects::create(&self.db, &self.you, ProjectInput { name: format!("Project {key}"), key: key.into(), ..Default::default() }).unwrap();
        coordinator::ensure(&self.db, &self.you, &p).unwrap();
        let c = coordinator::of(&self.db, &p).unwrap().expect("its Coordinator").actor_id;
        self.db.write(None, |w| {
            w.conn().execute("UPDATE agent_configs SET instructions_md = ?2 WHERE actor_id = ?1", rusqlite::params![c, instructions])?;
            Ok(())
        }).unwrap();
        (p, c)
    }
    fn instructions(&self, agent: &str) -> Option<String> {
        self.db.read(|c| Ok(c.query_row("SELECT instructions_md FROM agent_configs WHERE actor_id = ?1", [agent], |r| r.get(0))?)).unwrap()
    }
    fn all_instructions(&self) -> Vec<(String, Option<String>)> {
        self.db.read(|c| {
            let mut st = c.prepare("SELECT actor_id, instructions_md FROM agent_configs ORDER BY actor_id")?;
            Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
        }).unwrap()
    }
    fn text(&self) -> String {
        team_rules::get(&self.db, &self.team).unwrap().text
    }
    /// A note at `path` (in `Standards/` or `Chief/Archive/Standards/`, which can't be written any more): written in `Chief/`,
    /// then moved there by SQL, as HT-90's move left it.
    fn note(&self, path: &str, body: &str) {
        let tmp = format!("Chief/QA {}", path.replace('/', " "));
        let id = memory::write(&self.db, &Who::Lead(self.lead.clone()), &tmp, body, None, None).unwrap().id;
        let title = memory::title_of(path).to_string();
        self.db.write(None, |w| {
            w.conn().execute("UPDATE docs SET path = ?2, title = ?3 WHERE id = ?1", rusqlite::params![id, path, title])?;
            Ok(())
        }).unwrap();
    }
}

#[test]
fn team_rules_are_kept_per_team_as_a_setting_and_over_3000_characters_are_refused_with_the_reason() {
    let f = setup();
    // empty at first, with its count and limit
    let r = team_rules::get(&f.db, &f.team).unwrap();
    assert_eq!((r.text.as_str(), r.chars, r.max), ("", 0, 3_000));
    assert_eq!(team_rules::list(&f.db).unwrap().len(), 1);

    // saved tidy (CRLF as LF, no blank lines around), counted in characters, kept under team_rules:<team id>
    let saved = team_rules::set(&f.db, &f.you, &f.team, "\r\n\r\n1. Één regel.\r\n2. Two.\r\n\r\n").unwrap();
    assert_eq!(saved.text, "1. Één regel.\n2. Two.");
    assert_eq!(saved.chars, 21);
    assert_eq!(settings::get::<String>(&f.db, &format!("team_rules:{}", f.team)).unwrap().as_deref(), Some("1. Één regel.\n2. Two."));

    // exactly 3,000 characters (multi-byte ones too) fits
    let full = "é".repeat(3_000);
    assert_eq!(team_rules::set(&f.db, &f.you, &f.team, &full).unwrap().chars, 3_000);
    // one more is refused, with the reason, and nothing changes
    let over = "é".repeat(3_214);
    let e = team_rules::set(&f.db, &f.you, &f.team, &over).unwrap_err().to_string();
    assert!(e.contains("Team rules are at most 3,000 characters, and this text has 3,214: make it shorter."), "{e}");
    assert_eq!(f.text(), full);
    assert_eq!(team_rules::too_long(&"x".repeat(3_001)).as_deref(),
               Some("Team rules are at most 3,000 characters, and this text has 3,001: make it shorter."));
    assert_eq!(team_rules::too_long(&"x".repeat(3_000)), None);
    // spaces around don't count
    assert!(team_rules::set(&f.db, &f.you, &f.team, &format!("\n\n{}\n\n   ", "x".repeat(3_000))).is_ok());

    // empty takes them away
    assert_eq!(team_rules::set(&f.db, &f.you, &f.team, "  \n ").unwrap().text, "");
    assert_eq!(f.text(), "");
    // a team that isn't there
    assert!(team_rules::set(&f.db, &f.you, "no-such-team", "x").is_err());
}

#[test]
fn a_coordinator_gets_its_teams_rules_under_the_heading_and_the_chief_every_teams() {
    let f = setup();
    let (ht, _) = f.coordinator("HT", None);
    // none: nothing at all
    assert_eq!(team_rules::for_project(&f.db, &ht).unwrap(), "");
    assert_eq!(team_rules::for_chief(&f.db).unwrap(), "");

    team_rules::set(&f.db, &f.you, &f.team, FIXTURE).unwrap();
    assert_eq!(team_rules::block(FIXTURE), format!("## Team rules\n\n{FIXTURE}"));
    assert_eq!(team_rules::for_project(&f.db, &ht).unwrap(), format!("## Team rules\n\n{FIXTURE}"));
    // the Chief, with one team that has rules: the same block
    assert_eq!(team_rules::for_chief(&f.db).unwrap(), format!("## Team rules\n\n{FIXTURE}"));
}

#[test]
fn the_first_start_fills_empty_rules_with_the_coordinators_section_word_for_word_once_and_changes_no_instructions() {
    let f = setup();
    // the first Coordinator has no section, the second and third have one: the second's is taken
    let (_, a) = f.coordinator("AAA", Some("You are the AAA Coordinator.\n\n## How you work\n\n- Small cards.\n"));
    let with = instructions_with_section();
    let (_, b) = f.coordinator("HT", Some(&with));
    let (_, c) = f.coordinator("SDH", Some(&format!("## Team rules (old)\n\nSomething else.\n")));
    let before = f.all_instructions();

    let filled = team_rules::first_text(&f.db, &f.you).unwrap().expect("it ran");
    assert_eq!(filled.len(), 1, "{filled:?}");
    assert_eq!(filled[0].from, "HT Coordinator", "{filled:?}");
    assert_eq!(f.text(), FIXTURE, "word for word, without the heading line");
    assert_eq!(f.all_instructions(), before, "no agent's instructions change");
    assert_eq!(f.instructions(&b).as_deref(), Some(with.as_str()));
    let _ = (a, c);

    // the second start changes nothing, also when the rules were emptied since
    team_rules::set(&f.db, &f.you, &f.team, "").unwrap();
    assert!(team_rules::first_text(&f.db, &f.you).unwrap().is_none());
    assert_eq!(f.text(), "");
    assert_eq!(f.all_instructions(), before);
}

#[test]
fn the_first_start_keeps_rules_that_are_there_already() {
    let f = setup();
    f.coordinator("HT", Some(&instructions_with_section()));
    team_rules::set(&f.db, &f.you, &f.team, "1. Our own rule.").unwrap();
    assert_eq!(team_rules::first_text(&f.db, &f.you).unwrap().unwrap(), vec![]);
    assert_eq!(f.text(), "1. Our own rule.");
}

#[test]
fn the_section_runs_to_the_next_heading_and_a_crlf_section_reads_the_same() {
    assert_eq!(team_rules::section(&instructions_with_section()).as_deref(), Some(FIXTURE));
    assert_eq!(team_rules::section(&instructions_with_section().replace('\n', "\r\n")).as_deref(), Some(FIXTURE));
    // at the end of the instructions
    assert_eq!(team_rules::section(&format!("Intro\n\n## Team rules\n\n{FIXTURE}\n")).as_deref(), Some(FIXTURE));
    // a level-three heading inside it stays part of it
    assert_eq!(team_rules::section("## Team rules\n\n### Cards\n\n1. One.\n# Next").as_deref(), Some("### Cards\n\n1. One."));
    // none, or an empty one
    assert_eq!(team_rules::section("You are a Coordinator.\n\n## How you work\n"), None);
    assert_eq!(team_rules::section("## Team rules (Jefsev)\n\n## Next\n"), None);
    assert_eq!(team_rules::section("### Team rules\n\n1. One."), None);
}

#[test]
fn without_a_section_the_standards_notes_are_used_each_under_its_title_and_without_either_it_stays_empty() {
    // without either: empty, and it ran
    let f = setup();
    f.coordinator("HT", Some("You are the HT Coordinator.\n"));
    assert_eq!(team_rules::first_text(&f.db, &f.you).unwrap().unwrap(), vec![]);
    assert_eq!(f.text(), "");
    assert!(team_rules::first_text(&f.db, &f.you).unwrap().is_none(), "once");

    // with Standards notes: each under its title, live ones first, without properties or a # Title line
    let f = setup();
    f.coordinator("HT", Some("You are the HT Coordinator.\n"));
    f.note("Standards/New cards go to To do", "---\ntype: standard\n---\n# New cards go to To do\n\nNew cards go to To do.\n");
    f.note("Chief/Archive/Standards/Test runs", "Run only the tests of the touched part.");
    // the same title in the archive comes once, the live one
    f.note("Chief/Archive/Standards/New cards go to To do", "An older text.");
    // a note in a folder under Standards/ isn't one
    f.note("Standards/Old/Something", "Not this.");
    let before = f.all_instructions();
    let filled = team_rules::first_text(&f.db, &f.you).unwrap().unwrap();
    assert_eq!(filled.len(), 1);
    assert_eq!(filled[0].from, "Standards");
    assert_eq!(f.text(), "### New cards go to To do\n\nNew cards go to To do.\n\n### Test runs\n\nRun only the tests of the touched part.");
    assert_eq!(f.all_instructions(), before);

    // notes that together go over the limit: as many as fit
    let f = setup();
    f.note("Standards/A", &"a".repeat(1_900));
    f.note("Standards/B", &"b".repeat(1_900));
    f.note("Standards/C", &"c".repeat(500));
    team_rules::first_text(&f.db, &f.you).unwrap().unwrap();
    let t = f.text();
    assert!(team_rules::chars(&t) <= 3_000, "{}", team_rules::chars(&t));
    assert!(t.starts_with("### A\n\n") && !t.contains("### B") && t.contains("### C"), "{t}");

    // a Coordinator's section wins over the notes
    let f = setup();
    f.note("Standards/New cards go to To do", "New cards go to To do.");
    f.coordinator("HT", Some(&instructions_with_section()));
    team_rules::first_text(&f.db, &f.you).unwrap().unwrap();
    assert_eq!(f.text(), FIXTURE);
}

fn state(told_agents_md: Option<&str>, told_team_rules: Option<&str>) -> SessionState {
    SessionState { at: Some(1), context_tokens: Some(2), window: Some(3), told_day: Some("2026-12-15".into()), told_memory: Some("ab12".into()),
                   told_agents_md: told_agents_md.map(String::from), told_team_rules: told_team_rules.map(String::from) }
}

#[test]
fn what_a_session_was_told_of_the_team_rules_comes_back_as_it_was_recorded() {
    let f = setup();
    let th = chat::create_thread(&f.db, &f.you, &f.lead, "Hi").unwrap();
    let rules = "e5f6".repeat(16);
    let md = "c3d4".repeat(16);
    for (md, rules) in [(Some(md.as_str()), Some(rules.as_str())), (None, Some(rules.as_str())), (Some(md.as_str()), Some("")), (None, Some("")),
                        (Some(md.as_str()), None), (None, None), (Some(""), Some(rules.as_str()))] {
        chat::record_session_state(&f.db, &th, &state(md, rules)).unwrap();
        let back = chat::session_state(&f.db, &th).unwrap();
        assert_eq!((back.told_memory.as_deref(), back.told_agents_md.as_deref(), back.told_team_rules.as_deref()), (Some("ab12"), md, rules),
                   "{md:?} {rules:?}");
    }
    // a session recorded before HT-113 (Memory and AGENTS.md only) reads as not told of team rules
    f.db.write(None, |w| {
        w.conn().execute("UPDATE chat_threads SET told_memory = ?2 WHERE id = ?1", rusqlite::params![th, format!("ab12\n{md}")])?;
        Ok(())
    }).unwrap();
    let back = chat::session_state(&f.db, &th).unwrap();
    assert_eq!((back.told_agents_md.as_deref(), back.told_team_rules), (Some(md.as_str()), None));
}
