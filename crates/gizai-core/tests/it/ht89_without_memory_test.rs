//! HT-89 QA, in core: agents and Coordinators work without Memory.
//! - The roles' templates from before HT-89 (`tests/fixtures/ht89-roles-before`, the files as they were on main before the
//!   card) become today's templates word for word through `seed::without_memory`: Backend, Frontend and QA their `## AGENTS.md`
//!   paragraph, DevOps that and its deploy doc. So does Design (the Frontend text) and any other role (the Backend text).
//! - The Coordinator's line about notes in Memory becomes its line about record_decision, word for word as the card has both.
//! - Once, at start (`seed::agents_md_in_instructions`): saved instructions with the old paragraph or line word for word get the
//!   new one, the rest of the text as it was; ones that talk about Memory in words of their own stay, and their agents are named
//!   in an open thread in `Chief/Notes`; the Chief's are never touched. A second start changes nothing.
use gizai_core::db::Db;
use gizai_core::memory::{self, Who};
use gizai_core::model::*;
use gizai_core::{coordinator, projects, seed, settings, team};
use serde_json::Value;

const BEFORE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ht89-roles-before");

/// The Coordinator's line before HT-89 and after, word for word as the card has them.
const NOTES_LINE: &str = "- Keep your project's notes in Memory under Projects/, with your project's key: decisions with their reasons, preferences and gotchas.\n";
const DECISIONS_LINE: &str = "- Record a decision and its reasons with record_decision, on the project's Docs → Decisions. What the agents need to know about the code goes in the repository's AGENTS.md, through a card.\n";

/// The role's template as it was before HT-89 (its file on main before the card).
fn before(role: &str) -> String {
    std::fs::read_to_string(format!("{BEFORE}/{role}.md")).unwrap()
}

/// The old `## Memory` paragraph, as the Backend, Frontend and QA templates had it.
fn old_paragraph() -> String {
    let b = before("backend");
    let start = b.find("## Memory\n").unwrap();
    let end = start + b[start..].find("\n\n").unwrap() + 1;
    b[start..end].to_string()
}

#[test]
fn the_templates_from_before_become_todays_word_for_word_and_the_coordinators_line_is_the_cards() {
    for role in ["backend", "frontend", "qa", "devops"] {
        let old = before(role);
        assert!(old.contains("## Memory") && old.contains("learned"), "{role}: the fixture is the old template");
        assert_eq!(seed::without_memory(&old), seed::role_template(role), "{role}");
        assert!(!seed::still_on_memory(&seed::role_template(role)), "{role}'s template no longer talks about Memory");
    }
    // the Gizai-era paragraph too (before GA-232)
    let gizai = before("backend").replace(&old_paragraph(), &old_paragraph().replacen("Hersir gives you notes", "Gizai gives you notes", 1));
    assert_ne!(gizai, before("backend"));
    assert_eq!(seed::without_memory(&gizai), seed::role_template("backend"));
    // Design (the Frontend text) and any other role (the Backend text) have the same paragraph
    for role in ["design", "data"] {
        let now = seed::role_template(role);
        let old = now.replacen(seed::AGENTS_MD_PARAGRAPH, &old_paragraph(), 1);
        assert_ne!(old, now, "{role}");
        assert_eq!(seed::without_memory(&old), now, "{role}");
    }
    // the Coordinator's: the card's lines, word for word
    assert_eq!((seed::COORDINATOR_NOTES_BEFORE, seed::COORDINATOR_DECISIONS), (NOTES_LINE, DECISIONS_LINE));
    let coord = seed::role_template("coordinator");
    assert_eq!(coord.matches(DECISIONS_LINE).count(), 1, "{coord}");
    assert!(!coord.contains("Memory") && !coord.contains("Projects/"), "{coord}");
    assert_eq!(seed::without_memory(&coord.replacen(DECISIONS_LINE, NOTES_LINE, 1)), coord);
    // a text in words of its own stays as it is, and is one to look at
    let own = "You build things. Keep notes in Memory when you learn something.\n";
    assert_eq!(seed::without_memory(own), own);
    assert!(seed::still_on_memory(own) && !seed::still_on_memory("You build things.\n"));
}

struct T {
    db: Db,
    you: String,
    team: String,
    chief: String,
    coord: String,
}

fn setup() -> T {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let coord = coordinator::ensure(&db, &s.you_id, &ht).unwrap().expect("HT's Coordinator");
    T { db, you: s.you_id, team: s.team_id, chief, coord }
}

impl T {
    fn agent(&self, name: &str, role: &str) -> String {
        team::add_agent(&self.db, &self.you, &self.team, AgentInput { name: name.into(), role_key: role.into(), ..Default::default() }).unwrap()
    }
    fn instructions(&self, agent: &str) -> Option<String> {
        team::agent(&self.db, agent).unwrap().instructions_md
    }
    fn save_instructions(&self, agent: &str, text: &str) {
        self.db.write(Some(&self.you), |w| {
            w.conn().execute("UPDATE agent_configs SET instructions_md=?2 WHERE actor_id=?1", rusqlite::params![agent, text])?;
            Ok(())
        }).unwrap();
    }
    fn chief_notes(&self) -> Option<memory::Note> {
        memory::find(&self.db, "Chief/Notes").unwrap().map(|n| memory::get(&self.db, &Who::Person(self.you.clone()), &n.id).unwrap())
    }
}

#[test]
fn once_at_start_saved_instructions_with_the_old_paragraph_or_line_get_the_new_one_and_the_others_are_listed_in_chief_notes() {
    let t = setup();
    let be = t.agent("Backend Agent", "backend");
    let ops = t.agent("DevOps Agent", "devops");
    let qa = t.agent("QA Agent", "qa");
    let own_words = t.agent("Data Agent", "data");
    let plain = t.agent("Design Agent", "design");
    // the Backend Agent: the old template with a line of the user's own after it, which stays
    let be_text = format!("{}\nAlways answer in Dutch.\n", before("backend"));
    t.save_instructions(&be, &be_text);
    t.save_instructions(&ops, &before("devops"));
    // QA: the old paragraph, and a line about Memory in its own words, so it is changed and still listed
    let qa_text = format!("{}Look in Memory for the test accounts.\n", before("qa"));
    t.save_instructions(&qa, &qa_text);
    let own = "You are the Data Agent. Keep what you learn in Hersir's Memory, under Agents/.\n";
    t.save_instructions(&own_words, own);
    // a Coordinator saved between HT-81 and HT-89: today's template with the old line
    let coord_now = seed::role_template("coordinator");
    t.save_instructions(&t.coord, &coord_now.replacen(DECISIONS_LINE, NOTES_LINE, 1));
    // the Chief keeps its Memory: its text is never touched, even with an old paragraph in it
    let chief_text = format!("{}\n{}", seed::role_template("lead"), old_paragraph());
    t.save_instructions(&t.chief, &chief_text);
    // the Design Agent has nothing to change
    let design = t.instructions(&plain).expect("a new agent's instructions are saved");
    assert!(t.chief_notes().is_none(), "no Chief/Notes yet");

    let done = seed::agents_md_in_instructions(&t.db, &t.you, "Jeffrey", "2026-12-15").unwrap().expect("its first run");
    assert_eq!(done.changed, 4, "the Backend, DevOps and QA Agents and the Coordinator: {done:?}");
    assert_eq!(done.listed, ["Data Agent", "QA Agent"], "by name");
    assert_eq!(t.instructions(&be), Some(format!("{}\nAlways answer in Dutch.\n", seed::role_template("backend"))));
    assert_eq!(t.instructions(&ops), Some(seed::role_template("devops")));
    assert_eq!(t.instructions(&qa), Some(format!("{}Look in Memory for the test accounts.\n", seed::role_template("qa"))));
    assert_eq!(t.instructions(&own_words).as_deref(), Some(own), "words of its own stay");
    assert_eq!(t.instructions(&t.coord), Some(coord_now.clone()));
    assert_eq!(t.instructions(&t.chief), Some(chief_text.clone()), "the Chief's stay");
    assert_eq!(t.instructions(&plain), Some(design));
    // the others are in an open thread in Chief/Notes, made from its template
    let n = t.chief_notes().expect("Chief/Notes made");
    let open = &n.body_md[n.body_md.find("## Open threads").expect("its Open threads")..];
    let line = open.lines().find(|l| l.starts_with("- 2026-12-15: ")).unwrap_or_else(|| panic!("{}", n.body_md));
    assert!(line.contains("Agents and Coordinators work without Memory now (HT-89)") && line.contains("Data Agent and QA Agent")
            && line.contains("update them with Jeffrey") && line.contains("record_decision"), "{line}");
    assert!(!line.contains("Chief,") && !line.contains("Backend Agent") && !line.contains("Design Agent"), "{line}");
    let mark: Option<Value> = settings::get(&t.db, "agents_md_in_instructions").unwrap();
    assert!(mark.is_some_and(|m| m["changed"] == 4), "kept once per database");

    // once: an old text saved again later stays, and Chief/Notes gets no second line
    t.save_instructions(&ops, &before("devops"));
    assert_eq!(seed::agents_md_in_instructions(&t.db, &t.you, "Jeffrey", "2026-12-16").unwrap(), None);
    assert_eq!(t.instructions(&ops), Some(before("devops")));
    assert_eq!(t.chief_notes().unwrap().current_version, n.current_version);
}

#[test]
fn a_database_with_nothing_to_change_is_marked_done_and_lists_nobody() {
    let t = setup();
    t.agent("Backend Agent", "backend");
    let done = seed::agents_md_in_instructions(&t.db, &t.you, "Jeffrey", "2026-12-15").unwrap().expect("its first run");
    assert_eq!((done.changed, done.listed.len()), (0, 0), "new agents have today's templates");
    assert!(t.chief_notes().is_none(), "nothing to list, so no Chief/Notes made");
    assert!(settings::get::<Value>(&t.db, "agents_md_in_instructions").unwrap().is_some());
    t.save_instructions(&t.coord, &seed::role_template("coordinator").replacen(DECISIONS_LINE, NOTES_LINE, 1));
    assert_eq!(seed::agents_md_in_instructions(&t.db, &t.you, "Jeffrey", "2026-12-15").unwrap(), None);
}
