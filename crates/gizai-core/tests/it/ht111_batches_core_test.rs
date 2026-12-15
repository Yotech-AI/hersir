//! HT-111 QA: feature batches in the core (`gizai_core::batches` and what it changes in `workflow`, `builds_on`, `pulls` and
//! `board`).
//! - A Coordinator makes a batch of 3 cards: its feature branch is hersir/batch-<slug>, its cards keep their order, and each
//!   card after the first builds on the one before it, so only the first card is in an agent's queue.
//! - A batch's card's pull request goes into the feature branch (`pulls::card`); a card in no batch's into main, as before.
//! - A builder's ready_for_testing on a batch card skips Testing (it waits in Review, assigned to no one); a card in no batch
//!   goes to Testing as before. Once it is merged into the feature branch, the next card is in the queue.
//! - Once every card is merged, one QA card "Batch: <name>" is in Testing, on the feature branch, with every card's acceptance
//!   criteria, building on every card, and only once.
//! - QA's fail names a card: that card goes back to its builder in In progress (no longer merged), with QA's words as a
//!   comment; the QA card stays in Testing and waits for it; the board check has a batch_qa_failed finding for the QA card.
//! - The batch's pull request into main merged (the QA card's): the QA card and every card move to Deploy together.
//! - Refused for a batch, with the reason and nothing changed: a card labelled devops (any case), a card whose title or
//!   description names a migration, too few cards, a card of another project or one in Testing, and a project without a
//!   GitHub link.
//! - add_to_batch and remove_from_batch keep the batch's chain of builds_on.
use gizai_core::batches::{self, Role};
use gizai_core::board::{self, Context};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{builds_on, comments, labels, projects, pulls, runs, seed, tasks, team, workflow};

struct W { db: Db, you: String, team: String, project: String, be: String, qa: String }

const REPO: &str = "https://github.com/acme/kade";

fn work() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let project = projects::create(&db, &s.you_id, ProjectInput {
        name: "Kade".into(), key: "KADE".into(), repo_url: Some(REPO.into()), repo_path: Some("/var/tmp/kade".into()),
        default_branch: Some("main".into()), ..Default::default()
    }).unwrap();
    let be = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let qa = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    W { db, you: s.you_id, team: s.team_id, project, be, qa }
}

impl W {
    fn column(&self, category: &str) -> String {
        team::get(&self.db, &self.team).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
    }
    fn card_in(&self, project: &str, title: &str, description: &str, category: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput {
            project_id: project.into(), title: title.into(), description_md: description.into(),
            acceptance_md: Some(format!("- [ ] {title} works")), state_id: Some(self.column(category)), ..Default::default()
        }).unwrap()
    }
    fn card(&self, title: &str) -> String { self.card_in(&self.project, title, "", "ready") }
    fn task(&self, id: &str) -> Task { tasks::get(&self.db, id).unwrap() }
    fn ident(&self, id: &str) -> String { self.task(id).identifier }
    fn category(&self, id: &str) -> String { self.task(id).state_category }
    fn batch_count(&self) -> i64 {
        self.db.read(|c| Ok(c.query_row("SELECT (SELECT count(*) FROM batches) + (SELECT count(*) FROM batch_cards)", [], |r| r.get(0))?)).unwrap()
    }
    fn make(&self, name: &str, cards: &[String]) -> String {
        let plan = batches::plan(&self.db, &self.project, name, cards).unwrap();
        batches::create(&self.db, &self.you, &plan).unwrap()
    }
    fn refusal(&self, name: &str, cards: &[String]) -> String {
        let before = self.batch_count();
        let e = batches::plan(&self.db, &self.project, name, cards).unwrap_err().to_string();
        assert_eq!(self.batch_count(), before, "nothing changed");
        e
    }
    /// `agent` runs on `card` (in `role`) and ends with `outcome`, and `issues`; the run is finished. Returns the run.
    fn run(&self, agent: &str, card: &str, role: &str, outcome: &str, issues: &[&str]) -> String {
        let r = runs::create(&self.db, agent, card, role, "S", "/tmp", "/tmp", &format!("hersir/{}", self.ident(card).to_lowercase()),
                             "/tmp/r.jsonl").unwrap();
        let o = Outcome { outcome: outcome.into(), summary: format!("summary for {outcome}"), issues: issues.iter().map(|s| s.to_string()).collect() };
        workflow::apply_outcome(&self.db, &r, Some(&o)).unwrap();
        runs::finish(&self.db, &r, "succeeded", Some(&o), 0, 0, 0, None).unwrap();
        r
    }
    /// The backend agent builds `card`: it starts in In progress and ends with ready_for_testing.
    fn build(&self, card: &str) {
        tasks::move_to(&self.db, &self.you, card, &self.column("in_progress"), "").unwrap();
        self.run(&self.be, card, "backend", "ready_for_testing", &[]);
    }
    fn queue(&self, agent: &str) -> Vec<String> {
        workflow::waiting_for(&self.db, agent).unwrap().iter().map(|id| self.ident(id)).collect()
    }
    fn findings(&self) -> Vec<board::Finding> {
        board::check(&self.db, &Context { now: gizai_core::ids::now_ms() + 3_600_000, max_concurrent: 3, ..Default::default() }).unwrap()
    }
}

// ---- making a batch ----

#[test]
fn a_batch_of_3_cards_gets_its_feature_branch_from_its_name_and_only_its_first_card_is_in_the_queue() {
    let w = work();
    let cards: Vec<String> = ["Header", "Footer", "Pricing page"].iter().map(|t| w.card(t)).collect();
    let id = w.make("Website redesign!", &cards);
    let b = batches::get(&w.db, &id).unwrap();
    assert_eq!((b.name.as_str(), b.branch.as_str()), ("Website redesign!", "hersir/batch-website-redesign"));
    assert_eq!(b.identifiers(), cards.iter().map(|c| w.ident(c)).collect::<Vec<_>>(), "in the order given");
    assert_eq!(b.cards.iter().map(|c| c.pos).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(b.qa_task_id.is_none() && b.merged_at.is_none() && !b.all_merged());
    // each card after the first builds on the one before it
    assert!(builds_on::of(&w.db, &cards[0]).unwrap().builds_on.is_empty());
    assert_eq!(builds_on::of(&w.db, &cards[1]).unwrap().builds_on.iter().map(|l| l.id.clone()).collect::<Vec<_>>(), [cards[0].clone()]);
    assert_eq!(builds_on::of(&w.db, &cards[2]).unwrap().builds_on.iter().map(|l| l.id.clone()).collect::<Vec<_>>(), [cards[1].clone()]);
    assert_eq!(w.queue(&w.be), [w.ident(&cards[0])], "only the first card starts");
    // what the card is to its batch, and the card says which batch it is in
    for c in &cards {
        let (of, role) = batches::of_task(&w.db, c).unwrap().unwrap();
        assert_eq!((of.id.as_str(), role), (id.as_str(), Role::Card));
        assert_eq!(w.task(c).batch_id.as_deref(), Some(id.as_str()));
    }
    // the batch's other cards wait for their turn: no board finding for them
    let f = w.findings();
    assert!(!f.iter().any(|f| f.task_id == cards[1] || f.task_id == cards[2]), "{f:?}");
    // found by its name, any case, and by its branch
    assert_eq!(batches::find(&w.db, Some(&w.project), "website REDESIGN!").unwrap().id, id);
    assert_eq!(batches::find(&w.db, None, "hersir/batch-website-redesign").unwrap().id, id);
    assert_eq!(batches::list(&w.db, Some(&w.project)).unwrap().len(), 1);
}

#[test]
fn a_card_labelled_devops_or_naming_a_migration_is_refused_with_the_reason_and_nothing_changes() {
    let w = work();
    let (a, b) = (w.card("Header"), w.card("Footer"));
    // devops, in any case and with spaces
    let ops = w.card("Release script");
    let label = labels::save(&w.db, &w.you, None, " DevOps ", None).unwrap();
    tasks::set_labels(&w.db, &w.you, &ops, vec![label]).unwrap();
    let e = w.refusal("Website", &[a.clone(), ops.clone(), b.clone()]);
    assert!(e.contains(&format!("{} has the label devops", w.ident(&ops))), "{e}");
    // a migration in the title, or in the description
    let m1 = w.card("Add the migration for prices");
    let e = w.refusal("Website", &[a.clone(), m1.clone()]);
    assert!(e.contains(&format!("{} names a migration", w.ident(&m1))), "{e}");
    let m2 = w.card_in(&w.project, "Prices table", "Then we migrate the old rows.", "ready");
    let e = w.refusal("Website", &[a.clone(), m2.clone()]);
    assert!(e.contains(&format!("{} names a migration", w.ident(&m2))), "{e}");
    // every refusal at once
    let e = w.refusal("Website", &[ops.clone(), m1.clone(), a.clone()]);
    assert!(e.contains(&w.ident(&ops)) && e.contains(&w.ident(&m1)) && e.ends_with("Nothing changed."), "{e}");
    // "immigration" doesn't name a migration
    assert!(!batches::names_migration("Immigration rules page") && batches::names_migration("MIGRATIONS") && batches::names_migration("de migratie"));
    // create checks again in its own write
    let plan = batches::Plan { project_id: w.project.clone(), name: "Website".into(), branch: "hersir/batch-website".into(), cards: vec![a.clone(), m1.clone()] };
    assert!(batches::create(&w.db, &w.you, &plan).unwrap_err().to_string().contains("names a migration"));
    assert_eq!(w.batch_count(), 0);
    // the cards a batch takes are fine
    w.make("Website", &[a, b]);
}

#[test]
fn too_few_cards_another_projects_card_a_tested_card_and_a_project_without_github_are_refused() {
    let w = work();
    let (a, b) = (w.card("Header"), w.card("Footer"));
    assert!(w.refusal("Website", std::slice::from_ref(&a)).contains("A batch has 2 to 20 cards; this one has 1"));
    assert!(w.refusal("Website", &[a.clone(), a.clone()]).contains("is named twice"));
    assert!(w.refusal("", &[a.clone(), b.clone()]).contains("A batch needs a name"));
    let other = projects::create(&w.db, &w.you, ProjectInput { name: "Other".into(), key: "OTH".into(), ..Default::default() }).unwrap();
    let theirs = w.card_in(&other, "Theirs", "", "ready");
    assert!(w.refusal("Website", &[a.clone(), theirs.clone()]).contains("is in another project"));
    let tested = w.card_in(&w.project, "Tested", "", "testing");
    assert!(w.refusal("Website", &[a.clone(), tested]).contains("only a card that isn't built yet"));
    // a project without a GitHub link
    let other_cards = [w.card_in(&other, "One", "", "ready"), theirs];
    let e = batches::plan(&w.db, &other, "Website", &other_cards).unwrap_err().to_string();
    assert!(e.contains("isn't linked to a GitHub repository"), "{e}");
    // a card in a batch already, and a second batch on the same branch
    w.make("Website", &[a.clone(), b.clone()]);
    let c = w.card("Pricing");
    assert!(w.refusal("Other name", &[c.clone(), a.clone()]).contains("is in the batch Website already"));
    let d = w.card("Blog");
    assert!(w.refusal("website", &[c, d]).contains("has a batch on hersir/batch-website already"));
}

// ---- the flow ----

#[test]
fn a_card_in_no_batch_goes_to_testing_and_its_pull_request_into_main_as_before() {
    let w = work();
    let lone = w.card("Lone card");
    w.build(&lone);
    assert_eq!(w.category(&lone), "testing", "QA tests it");
    assert!(w.queue(&w.qa).contains(&w.ident(&lone)));
    let pr = pulls::card(&w.db, &lone).unwrap();
    assert_eq!((pr.default_branch.as_str(), pr.batch.as_deref()), ("main", None));
    assert_eq!(w.task(&lone).batch_id, None);
    assert!(batches::of_task(&w.db, &lone).unwrap().is_none());
}

#[test]
fn the_whole_batch_flow_from_its_first_card_to_deploy_with_one_qa_round() {
    let w = work();
    let cards: Vec<String> = ["Header", "Footer", "Pricing page"].iter().map(|t| w.card(t)).collect();
    let ids: Vec<String> = cards.iter().map(|c| w.ident(c)).collect();
    let id = w.make("Website redesign", &cards);

    // each card: its pull request goes into the feature branch, it skips Testing, and once merged there the next one starts
    for (i, c) in cards.iter().enumerate() {
        assert_eq!(w.queue(&w.be), [ids[i].clone()], "card {} has its turn", i + 1);
        w.build(c);
        assert_eq!(w.category(c), "review", "it skips Testing");
        assert_eq!(w.task(c).assignee_id, None, "it waits for Hersir's merge, not for a person");
        assert!(!w.queue(&w.qa).contains(&ids[i]), "no QA round of its own");
        let pr = pulls::card(&w.db, c).unwrap();
        assert_eq!((pr.default_branch.as_str(), pr.batch.as_deref()), ("hersir/batch-website-redesign", Some("hersir/batch-website-redesign")));
        assert!(i + 1 == cards.len() || w.queue(&w.be).is_empty(), "the next card waits until this one is merged");
        assert!(batches::make_qa_card(&w.db, &id, &w.you, Some(&w.you)).unwrap().is_none(), "no QA card before every card is merged");
        assert!(batches::mark_merged(&w.db, c).unwrap());
        assert!(!batches::mark_merged(&w.db, c).unwrap(), "once");
        assert_eq!(w.category(c), "review", "it moves on only with the batch");
    }

    // the merged cards wait in Review for the batch: no finding, and they wait for no one, also once the PR check saw their
    // pull requests into the feature branch merged
    let f = w.findings();
    assert!(!f.iter().any(|f| cards.contains(&f.task_id)), "{f:?}");
    for (i, c) in cards.iter().enumerate() {
        pulls::record(&w.db, None, c, &format!("https://github.com/acme/kade/pull/{}", i + 1), "merged", false).unwrap();
    }
    assert!(tasks::needs_you(&w.db, &w.you).unwrap().iter().all(|t| !cards.contains(&t.id)), "nothing waits for you");
    let f = w.findings();
    assert!(!f.iter().any(|f| cards.contains(&f.task_id)), "{f:?}");

    // the QA card: once, in Testing, on the feature branch, with every card's acceptance criteria
    let qa = batches::make_qa_card(&w.db, &id, &w.you, Some(&w.you)).unwrap().expect("a QA card");
    assert!(batches::make_qa_card(&w.db, &id, &w.you, Some(&w.you)).unwrap().is_none(), "only one");
    let t = w.task(&qa);
    assert_eq!((t.title.as_str(), t.state_category.as_str(), t.branch.as_deref()), ("Batch: Website redesign", "testing", Some("hersir/batch-website-redesign")));
    let acceptance = t.acceptance_md.clone().unwrap();
    for (c, title) in cards.iter().zip(["Header", "Footer", "Pricing page"]) {
        assert!(acceptance.contains(&format!("### {}: {title}", w.ident(c))) && acceptance.contains(&format!("- [ ] {title} works")), "{acceptance}");
    }
    assert_eq!(builds_on::of(&w.db, &qa).unwrap().builds_on.len(), 3, "it builds on every card");
    assert!(t.waits_for.is_empty(), "every card is merged into the feature branch: {:?}", t.waits_for);
    assert_eq!(w.queue(&w.qa), [t.identifier.clone()], "QA takes it");
    assert_eq!(batches::of_task(&w.db, &qa).unwrap().unwrap().1, Role::Qa);
    let pr = pulls::card(&w.db, &qa).unwrap();
    assert_eq!((pr.default_branch.as_str(), pr.batch.as_deref(), pr.branch.as_str()), ("main", None, "hersir/batch-website-redesign"),
               "the batch's one pull request goes from the feature branch into main");

    // QA fails, naming the footer: it goes back to its builder, the QA card stays in Testing and waits for it
    let run = w.run(&w.qa, &qa, "qa", "qa_fail", &[&format!("{}: the footer's links are dead", ids[1])]);
    assert_eq!(w.category(&qa), "testing", "the QA card stays");
    let done = batches::qa_failed(&w.db, &w.qa, &qa, Some(&run), &[format!("{}: the footer's links are dead", ids[1])], "Footer broken").unwrap().unwrap();
    assert_eq!(done.sent_back, [ids[1].clone()]);
    let footer = w.task(&cards[1]);
    assert_eq!((footer.state_category.as_str(), footer.assignee_id.as_deref()), ("in_progress", Some(w.be.as_str())), "back to its builder");
    assert!(!batches::is_merged(&w.db, &cards[1]).unwrap());
    assert!(batches::is_merged(&w.db, &cards[0]).unwrap() && batches::is_merged(&w.db, &cards[2]).unwrap(), "the others stay merged");
    assert_eq!(w.category(&cards[0]), "review");
    let said = comments::list(&w.db, &cards[1]).unwrap();
    assert!(said.iter().any(|c| c.body_md.contains("the footer's links are dead") && c.body_md.contains("hersir/batch-website-redesign")), "{said:?}");
    assert!(!w.queue(&w.qa).contains(&w.task(&qa).identifier), "the QA card waits for the footer");
    assert_eq!(w.task(&qa).waits_for, [ids[1].clone()]);
    let f = w.findings();
    let mine: Vec<_> = f.iter().filter(|f| f.task_id == qa).collect();
    assert!(mine.len() == 1 && mine[0].code == "batch_qa_failed" && mine[0].reason.contains(&ids[1]), "{f:?}");

    // the footer's builder fixes it, Hersir merges it again, and QA passes
    assert!(w.queue(&w.be).contains(&ids[1]));
    w.run(&w.be, &cards[1], "backend", "ready_for_testing", &[]);
    assert_eq!(w.category(&cards[1]), "review", "it skips Testing again");
    assert!(batches::mark_merged(&w.db, &cards[1]).unwrap());
    assert_eq!(w.queue(&w.qa), [w.task(&qa).identifier], "QA runs again");
    w.run(&w.qa, &qa, "qa", "qa_pass", &[]);
    assert_eq!(w.category(&qa), "review");

    // a batch card's own merge (on GitHub, by a person) keeps it in Review
    assert_eq!(pulls::merged(&w.db, &w.you, &cards[0], "https://github.com/acme/kade/pull/1").unwrap(), None);
    assert_eq!(w.category(&cards[0]), "review");
    // the batch's pull request into main is merged: every card moves to Deploy with the QA card
    let to = pulls::merged(&w.db, &w.you, &qa, "https://github.com/acme/kade/pull/9").unwrap();
    assert_eq!(to.as_deref(), Some("Deploy"));
    for c in cards.iter().chain([&qa]) {
        assert_eq!(w.category(c), "deploy", "{}", w.ident(c));
    }
    assert!(batches::get(&w.db, &id).unwrap().merged_at.is_some());
    // a batch merged into main takes no card
    let late = w.card("Late");
    assert!(batches::add(&w.db, &w.you, &id, &late).unwrap_err().to_string().contains("merged into main already"));
}

#[test]
fn qa_failing_a_batch_without_naming_its_cards_holds_the_qa_card_for_a_decision() {
    let w = work();
    let cards: Vec<String> = ["Header", "Footer"].iter().map(|t| w.card(t)).collect();
    let id = w.make("Website", &cards);
    for c in &cards {
        w.build(c);
        batches::mark_merged(&w.db, c).unwrap();
    }
    let qa = batches::make_qa_card(&w.db, &id, &w.you, None).unwrap().unwrap();
    let run = w.run(&w.qa, &qa, "qa", "qa_fail", &["the build fails"]);
    let done = batches::qa_failed(&w.db, &w.qa, &qa, Some(&run), &["the build fails".into()], "It fails").unwrap().unwrap();
    assert!(done.sent_back.is_empty());
    let t = w.task(&qa);
    assert_eq!((t.hold.as_deref(), t.state_category.as_str()), (Some("needs_decision"), "testing"));
    assert!(cards.iter().all(|c| batches::is_merged(&w.db, c).unwrap() && w.category(c) == "review"));
    // a card in no batch: nothing
    let lone = w.card("Lone");
    assert!(batches::qa_failed(&w.db, &w.qa, &lone, None, &[], "x").unwrap().is_none());
}

// ---- add and remove ----

#[test]
fn a_card_added_builds_on_the_last_one_and_a_card_taken_out_leaves_the_chain_whole() {
    let w = work();
    let cards: Vec<String> = ["One", "Two", "Three"].iter().map(|t| w.card(t)).collect();
    let id = w.make("Website", &cards);
    let on = |c: &str| builds_on::of(&w.db, c).unwrap().builds_on.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
    // add at its end
    let four = w.card("Four");
    batches::add(&w.db, &w.you, &id, &four).unwrap();
    assert_eq!(on(&four), [cards[2].clone()]);
    assert_eq!(batches::get(&w.db, &id).unwrap().cards.last().unwrap().pos, 4);
    // a devops card isn't added
    let ops = w.card("Deploy script");
    let label = labels::save(&w.db, &w.you, None, "devops", None).unwrap();
    tasks::set_labels(&w.db, &w.you, &ops, vec![label]).unwrap();
    assert!(batches::add(&w.db, &w.you, &id, &ops).unwrap_err().to_string().contains("has the label devops"));
    assert!(batches::of_task(&w.db, &ops).unwrap().is_none());
    // take out the second: the third builds on the first
    batches::remove(&w.db, &w.you, &cards[1]).unwrap();
    assert!(on(&cards[1]).is_empty() && batches::of_task(&w.db, &cards[1]).unwrap().is_none());
    assert_eq!(on(&cards[2]), [cards[0].clone()]);
    assert_eq!(w.task(&cards[1]).batch_id, None, "back to the usual flow");
    // a card merged into the feature branch stays
    w.build(&cards[0]);
    batches::mark_merged(&w.db, &cards[0]).unwrap();
    assert!(batches::remove(&w.db, &w.you, &cards[0]).unwrap_err().to_string().contains("is merged into hersir/batch-website already"));
    // a card in no batch
    assert!(batches::remove(&w.db, &w.you, &cards[1]).unwrap_err().to_string().contains("is in no batch"));
}
