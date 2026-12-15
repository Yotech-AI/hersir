//! HT-93 QA: cards in Deploy, and cards in Review whose pull request is merged or closed, no longer wait for you
//! (`tasks::needs_you`, `tasks::waits_for_you`).
//! - A card in Deploy waits for no one: assigned to you, to no one, to an agent or to another person. A card on hold still
//!   waits, in Deploy too (the hold is what waits, not the column).
//! - A card in Review waits while the pull request the PR check saved (`tasks.pr_state`) is open or draft, or it has none;
//!   merged or closed, it doesn't, also while the card is still in Review. Another person's stays theirs, whatever its state.
//! - `waits_for_you` says the same of each card as `needs_you` picks.
//! - A card that leaves Review (merged on GitHub, so the PR check moves it to Deploy; or moved by hand) leaves the list at
//!   the next read; a pull request closed and then opened again brings it back.
//! The states are saved as the PR check saves them: `pulls::record` (actor None) and `pulls::merged`.
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{projects, pulls, seed, tasks, team, users};

struct W { db: Db, you: String, project: String, team: String }

fn work() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let project = projects::create(&db, &s.you_id, ProjectInput { name: "Beyonder".into(), key: "BEYO".into(), ..Default::default() }).unwrap();
    W { db, you: s.you_id, project, team: s.team_id }
}

const PR: &str = "https://github.com/acme/beyonder/pull/77";

impl W {
    fn column(&self, category: &str) -> String {
        team::get(&self.db, &self.team).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
    }
    fn agent(&self, name: &str, role: &str) -> String {
        team::add_agent(&self.db, &self.you, &self.team, AgentInput { name: name.into(), role_key: role.into(), ..Default::default() }).unwrap()
    }
    /// A card in the column of `category`, assigned to `to` (None: no one).
    fn card(&self, title: &str, category: &str, to: Option<&str>) -> String {
        let id = tasks::create(&self.db, &self.you, TaskInput { project_id: self.project.clone(), title: title.into(), state_id: Some(self.column(category)),
            ..Default::default() }).unwrap();
        if let Some(to) = to {
            tasks::update(&self.db, &self.you, &id, TaskPatch { assignee_id: Some(to.into()), ..Default::default() }).unwrap();
        }
        id
    }
    /// The PR check saw the card's pull request in `state` (it saves it as Gizai: no actor).
    fn pr(&self, card: &str, state: &str) {
        pulls::record(&self.db, None, card, PR, state, false).unwrap();
        assert_eq!(tasks::get(&self.db, card).unwrap().pr_state.as_deref(), Some(state));
    }
    fn hold(&self, card: &str) {
        tasks::update(&self.db, &self.you, card, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("Which host?".into()), ..Default::default() }).unwrap();
    }
    fn titles_for(&self, who: &str) -> Vec<String> {
        let mut t: Vec<String> = tasks::needs_you(&self.db, who).unwrap().into_iter().map(|t| t.title).collect();
        t.sort();
        t
    }
    fn waiting(&self) -> Vec<String> { self.titles_for(&self.you) }
    /// `waits_for_you` agrees with `needs_you` on every card that isn't on hold (a hold waits by itself).
    fn agrees(&self) {
        let picked = self.waiting();
        for t in tasks::list(&self.db, &TaskFilter::default()).unwrap() {
            if t.hold.is_some() {
                continue;
            }
            assert_eq!(tasks::waits_for_you(&t, &self.you), picked.contains(&t.title), "{} ({}, {:?})", t.title, t.state_category, t.pr_state);
        }
    }
}

#[test]
fn a_card_in_deploy_waits_for_no_one_whoever_has_it_and_a_hold_there_still_waits() {
    let w = work();
    let ops = w.agent("DevOps Agent", "devops");
    let anna = users::create(&w.db, &w.you, "Anna", Some("anna@example.com")).unwrap();
    let yours = w.card("Deploy: yours", "deploy", Some(&w.you));
    w.card("Deploy: no one", "deploy", None);
    w.card("Deploy: an agent's", "deploy", Some(&ops));
    w.card("Deploy: Anna's", "deploy", Some(&anna));
    // BEYO-31: merged on GitHub, so its saved state is merged as well
    w.pr(&yours, "merged");

    assert!(w.waiting().is_empty(), "nothing in Deploy waits for you: {:?}", w.waiting());
    assert!(w.titles_for(&anna).is_empty(), "nor for Anna, hers included");
    w.agrees();
    for t in tasks::list(&w.db, &TaskFilter::default()).unwrap() {
        assert!(!tasks::waits_for_you(&t, &w.you) && !tasks::waits_for_you(&t, &anna), "{}", t.title);
    }

    // on hold in Deploy: the hold waits for you, as before
    let held = w.card("Deploy: held", "deploy", Some(&ops));
    w.hold(&held);
    assert_eq!(w.waiting(), ["Deploy: held"]);
    assert!(!tasks::waits_for_you(&tasks::get(&w.db, &held).unwrap(), &w.you), "not as a card to review");
}

#[test]
fn a_card_in_review_waits_while_its_pull_request_is_open_draft_or_none_not_once_it_is_merged_or_closed() {
    let w = work();
    let be = w.agent("Backend Agent", "backend");
    let anna = users::create(&w.db, &w.you, "Anna", None).unwrap();
    for (who, to) in [("yours", Some(w.you.as_str())), ("no one", None), ("an agent's", Some(be.as_str()))] {
        w.card(&format!("Review {who}: no pull request"), "review", to);
        for state in pulls::STATES {
            let c = w.card(&format!("Review {who}: {state}"), "review", to);
            w.pr(&c, state);
        }
    }
    // another person's: hers to review, whatever its state
    for state in ["open", "merged"] {
        let c = w.card(&format!("Review Anna's: {state}"), "review", Some(&anna));
        w.pr(&c, state);
    }

    assert_eq!(w.waiting(), [
        "Review an agent's: draft", "Review an agent's: no pull request", "Review an agent's: open",
        "Review no one: draft", "Review no one: no pull request", "Review no one: open",
        "Review yours: draft", "Review yours: no pull request", "Review yours: open",
    ], "merged and closed don't wait, also while the card is still in Review; Anna's are hers");
    w.agrees();
    let hers = w.titles_for(&anna);
    assert!(hers.contains(&"Review Anna's: open".to_string()) && !hers.contains(&"Review Anna's: merged".to_string()), "{hers:?}");

    // on hold, a card waits as a hold, its pull request merged or not
    let held = w.card("Review held: merged", "review", Some(&w.you));
    w.pr(&held, "merged");
    w.hold(&held);
    assert!(w.waiting().contains(&"Review held: merged".to_string()));
}

#[test]
fn a_card_that_leaves_review_for_deploy_leaves_the_list_at_the_next_read() {
    let w = work();
    // merged on GitHub: the PR check saves it merged and moves the card on to Deploy (BEYO-31)
    let merged = w.card("Floating contact button", "review", Some(&w.you));
    w.pr(&merged, "open");
    // moved to Deploy by hand, without a pull request
    let by_hand = w.card("Release notes", "review", None);
    assert_eq!(w.waiting(), ["Floating contact button", "Release notes"]);

    assert_eq!(pulls::merged(&w.db, &w.you, &merged, PR).unwrap().as_deref(), Some("Deploy"));
    assert_eq!(w.waiting(), ["Release notes"], "the next read: gone");
    tasks::move_to(&w.db, &w.you, &by_hand, &w.column("deploy"), "z9").unwrap();
    assert!(w.waiting().is_empty());
    w.agrees();

    // back in Review (a person moved it back), its pull request merged: still no review to do
    tasks::move_to(&w.db, &w.you, &merged, &w.column("review"), "z8").unwrap();
    assert!(w.waiting().is_empty(), "{:?}", w.waiting());
    // the one without a pull request waits again in Review
    tasks::move_to(&w.db, &w.you, &by_hand, &w.column("review"), "z7").unwrap();
    assert_eq!(w.waiting(), ["Release notes"]);
}

#[test]
fn a_pull_request_closed_without_a_merge_leaves_the_list_while_the_card_stays_in_review_and_opened_again_it_is_back() {
    let w = work();
    let c = w.card("Contact form", "review", Some(&w.you));
    w.pr(&c, "open");
    assert_eq!(w.waiting(), ["Contact form"]);
    w.pr(&c, "closed");
    let t = tasks::get(&w.db, &c).unwrap();
    assert_eq!(t.state_category, "review", "the card stays in Review, on the board");
    assert!(w.waiting().is_empty());
    assert!(!tasks::waits_for_you(&t, &w.you));
    w.pr(&c, "open");
    assert_eq!(w.waiting(), ["Contact form"], "opened again: it waits again");
    w.agrees();
}
