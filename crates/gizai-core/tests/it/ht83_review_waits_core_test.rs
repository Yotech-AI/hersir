//! HT-83 QA: every card in Review waits for you, whoever made it (`tasks::needs_you`, `tasks::waits_for_you`).
//! - A card in Review counts as yours when it is assigned to you, to no one or to an agent; another person's stays theirs.
//! - HT-93 changed Deploy on purpose: no card waits there, also one assigned to you (ht93_deploy_and_merged_core_test.rs).
//! - A card the HT Coordinator made reaches Review through QA's pass assigned to that Coordinator (`workflow::reviewer`
//!   doesn't change) and waits for you.
//! - `waits_for_you` says the same of each card as `needs_you` picks.
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{projects, runs, seed, tasks, team, users, workflow};

struct W { db: Db, you: String, project: String, team: String }

fn work() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let project = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    W { db, you: s.you_id, project, team: s.team_id }
}

impl W {
    fn column(&self, category: &str) -> String {
        team::get(&self.db, &self.team).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
    }
    /// HT's own Coordinator ("HT Coordinator"), as Hersir makes it for the project.
    fn coordinator(&self) -> String {
        gizai_core::coordinator::ensure(&self.db, &self.you, &self.project).unwrap();
        let c = gizai_core::coordinator::of(&self.db, &self.project).unwrap().expect("HT's Coordinator");
        assert_eq!(c.name, "HT Coordinator");
        c.actor_id
    }
    fn agent(&self, name: &str, role: &str) -> String {
        team::add_agent(&self.db, &self.you, &self.team, AgentInput { name: name.into(), role_key: role.into(), ..Default::default() }).unwrap()
    }
    /// A card made by `by`, in the column of `category`, assigned to `to` (None: no one).
    fn card(&self, by: &str, title: &str, category: &str, to: Option<&str>) -> String {
        let id = tasks::create(&self.db, by, TaskInput { project_id: self.project.clone(), title: title.into(), state_id: Some(self.column(category)),
            ..Default::default() }).unwrap();
        if let Some(to) = to {
            tasks::update(&self.db, &self.you, &id, TaskPatch { assignee_id: Some(to.into()), ..Default::default() }).unwrap();
        }
        assert_eq!(tasks::get(&self.db, &id).unwrap().assignee_id.as_deref(), to, "{title}");
        id
    }
    fn waiting(&self) -> Vec<String> {
        let mut ids: Vec<String> = tasks::needs_you(&self.db, &self.you).unwrap().into_iter().map(|t| t.title).collect();
        ids.sort();
        ids
    }
}

#[test]
fn a_card_in_review_is_yours_when_it_is_assigned_to_you_to_no_one_or_to_an_agent_and_another_persons_stays_theirs() {
    let w = work();
    let coordinator = w.coordinator();
    let backend = w.agent("Backend Agent", "backend");
    let anna = users::create(&w.db, &w.you, "Anna", Some("anna@example.com")).unwrap();

    w.card(&w.you, "Review: yours", "review", Some(&w.you));
    w.card(&w.you, "Review: no one", "review", None);
    w.card(&coordinator, "Review: the Coordinator", "review", Some(&coordinator));
    w.card(&w.you, "Review: a builder", "review", Some(&backend));
    w.card(&w.you, "Review: Anna", "review", Some(&anna));
    // HT-93: Deploy waits for no one, yours included
    w.card(&w.you, "Deploy: yours", "deploy", Some(&w.you));
    w.card(&w.you, "Deploy: no one", "deploy", None);
    w.card(&coordinator, "Deploy: the Coordinator", "deploy", Some(&coordinator));
    w.card(&w.you, "Deploy: Anna", "deploy", Some(&anna));
    // other columns: not for review, whoever has them
    w.card(&w.you, "To do: yours", "ready", Some(&w.you));
    w.card(&coordinator, "Testing: the Coordinator", "testing", Some(&coordinator));
    w.card(&w.you, "Done: no one", "done", None);

    assert_eq!(w.waiting(), ["Review: a builder", "Review: no one", "Review: the Coordinator", "Review: yours"]);

    // waits_for_you says the same of each card
    for t in tasks::list(&w.db, &TaskFilter::default()).unwrap() {
        let picked = w.waiting().contains(&t.title);
        assert_eq!(tasks::waits_for_you(&t, &w.you), picked, "{}", t.title);
    }

    // Anna's are hers: they wait for her in Review (HT-93: not in Deploy)
    let mut hers: Vec<String> = tasks::needs_you(&w.db, &anna).unwrap().into_iter().map(|t| t.title).collect();
    hers.sort();
    assert_eq!(hers, ["Review: Anna", "Review: a builder", "Review: no one", "Review: the Coordinator"],
               "for Anna, your card in Review is another person's");
}

#[test]
fn a_card_on_hold_waits_for_you_in_any_column_whoever_has_it() {
    let w = work();
    let anna = users::create(&w.db, &w.you, "Anna", None).unwrap();
    let held = w.card(&w.you, "Held: Anna's in Review", "review", Some(&anna));
    tasks::update(&w.db, &w.you, &held, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("Which bank?".into()), ..Default::default() }).unwrap();
    assert_eq!(w.waiting(), ["Held: Anna's in Review"], "a hold is yours, as before");
    let t = tasks::get(&w.db, &held).unwrap();
    assert!(!tasks::waits_for_you(&t, &w.you), "though its review is Anna's");
}

#[test]
fn a_card_the_ht_coordinator_made_reaches_review_through_qas_pass_assigned_to_the_coordinator_and_waits_for_you() {
    let w = work();
    let coordinator = w.coordinator();
    let qa = w.agent("QA Agent", "qa");
    let card = w.card(&coordinator, "Pull request rows get conflicts", "testing", None);
    let made_by: Option<String> = w.db.read(|c| Ok(c.query_row("SELECT created_by FROM tasks WHERE id=?1", [&card], |r| r.get(0))?)).unwrap();
    assert_eq!(made_by.as_deref(), Some(coordinator.as_str()), "the Coordinator made it");
    assert!(w.waiting().is_empty(), "in Testing it waits for no one");

    let r = runs::create(&w.db, &qa, &card, "qa", "S1", "/tmp", "/tmp", "hersir/ht-1", "/tmp/l1").unwrap();
    workflow::apply_outcome(&w.db, &r, Some(&Outcome { outcome: "qa_pass".into(), summary: "All good".into(), issues: vec![] })).unwrap();

    let t = tasks::get(&w.db, &card).unwrap();
    assert_eq!((t.state_category.as_str(), t.assignee_id.as_deref(), t.assignee_kind.as_deref()), ("review", Some(coordinator.as_str()), Some("agent")),
               "workflow::reviewer doesn't change: its creator, the Coordinator, reviews it");
    assert_eq!(w.waiting(), ["Pull request rows get conflicts"], "and it waits for you");
    assert!(tasks::waits_for_you(&t, &w.you));
}
