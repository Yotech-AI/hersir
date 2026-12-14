//! HT-47 QA, in core: an agent's question on a card goes to its project's Coordinator, not the Chief (the Chief only for a
//! project that has none); a paused Coordinator, or an archived project, sends it to you; the limits name the Coordinator. A
//! look at a question and a board check can be recorded in the Coordinator's thread, with the role coordinator. A finding
//! carries its card's project, and Hersir's requests in a Coordinator's thread are told apart from yours.
use gizai_core::board::{self, Context};
use gizai_core::workflow::GateResult;
use gizai_core::{comments, coordinator, db::Db, ids, model::*, projects, questions, runs, seed::ensure_seed, tasks, team, workflow};
use serde_json::json;

struct Q {
    db: Db,
    you: String,
    /// Project HT, with its Coordinator; project GA, without one.
    ht: String,
    ga: String,
    be: String,
    chief: String,
    coordinator: String,
}

/// Projects HT (with its Coordinator) and GA (none), a Backend Agent and the Chief (Chat on), as a new install has them.
fn setup() -> Q {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let ga = projects::create(&db, &s.you_id, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let be = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let coordinator = coordinator::ensure(&db, &s.you_id, &ht).unwrap().expect("HT's Coordinator was made");
    Q { db, you: s.you_id, ht, ga, be, chief, coordinator }
}

fn tick() {
    // holds, comments and runs are ordered by the millisecond
    std::thread::sleep(std::time::Duration::from_millis(3));
}

impl Q {
    /// A card of `project` in To do.
    fn card(&self, project: &str) -> String {
        let task = tasks::create(&self.db, &self.you, TaskInput { project_id: project.into(), title: "Export invoices".into(), ..Default::default() }).unwrap();
        let todo: String = self.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name='To do'", [], |r| r.get(0))?)).unwrap();
        tasks::move_to(&self.db, &self.you, &task, &todo, "a1").unwrap();
        task
    }
    /// The Backend Agent's run on `task` ends asking a question, as the app does it: finished, then the gates.
    fn ask(&self, task: &str) -> (String, GateResult) {
        tick();
        let outcome = Outcome { outcome: "needs_decision".into(), summary: "CSV or JSON for the export?".into(),
                                issues: vec!["Which format should the export use?".into()] };
        let r = runs::create(&self.db, &self.be, task, "backend", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
        workflow::move_on_start(&self.db, &self.be, task).unwrap();
        runs::finish(&self.db, &r, "succeeded", Some(&outcome), 80_000, 6000, 400, None).unwrap();
        let g = workflow::apply_outcome_with(&self.db, &r, Some(&outcome), &[]).unwrap();
        (r, g)
    }
    fn in_inbox(&self, task: &str) -> bool {
        tasks::needs_you(&self.db, &self.you).unwrap().iter().any(|t| t.id == task)
    }
    fn person_says(&self, task: &str, text: &str) {
        tick();
        comments::add(&self.db, &self.you, task, text, None).unwrap();
        tick();
    }
    fn name(&self) -> String {
        team::agent(&self.db, &self.coordinator).unwrap().name
    }
}

#[test]
fn a_question_on_an_ht_card_goes_to_hts_coordinator_and_one_on_a_project_without_a_coordinator_to_the_chief() {
    let q = setup();
    assert_eq!(q.name(), "HT Coordinator");
    let ht1 = q.card(&q.ht);
    let (r, g) = q.ask(&ht1);
    assert_eq!(g.lead.as_deref(), Some(q.coordinator.as_str()), "HT's Coordinator takes it, not the Chief");
    let l = runs::get(&q.db, &r).unwrap().lead.unwrap();
    assert_eq!((l.state.as_str(), l.lead_id.as_deref()), ("asking", Some(q.coordinator.as_str())));
    assert!(tasks::get(&q.db, &ht1).unwrap().with_lead && !q.in_inbox(&ht1), "it waits for HT's Coordinator, not for you");
    // GA has no Coordinator (Hersir makes one at start; here it failed): the Chief, as before
    let ga1 = q.card(&q.ga);
    let (_, g) = q.ask(&ga1);
    assert_eq!(g.lead.as_deref(), Some(q.chief.as_str()));
}

#[test]
fn a_paused_coordinator_or_an_archived_project_sends_the_question_to_you_never_to_the_chief() {
    let q = setup();
    let ht1 = q.card(&q.ht);
    team::set_agent_status(&q.db, &q.you, &q.coordinator, "paused").unwrap();
    let (_, g) = q.ask(&ht1);
    assert_eq!(g.lead, None, "HT's Coordinator is paused");
    assert!(q.in_inbox(&ht1));
    team::set_agent_status(&q.db, &q.you, &q.coordinator, "active").unwrap();
    // archived: its Coordinator takes no more work
    let ht2 = q.card(&q.ht);
    let p = projects::get(&q.db, &q.ht).unwrap();
    projects::update(&q.db, &q.you, &q.ht, ProjectInput { name: p.name.clone(), key: p.key.clone(), status: Some("archived".into()), ..Default::default() })
        .unwrap();
    assert_eq!(projects::get(&q.db, &q.ht).unwrap().status, "archived");
    let (_, g) = q.ask(&ht2);
    assert_eq!(g.lead, None, "an archived project's question goes to you");
    assert!(q.in_inbox(&ht2));
}

#[test]
fn the_limits_name_hts_coordinator() {
    let q = setup();
    let card = q.card(&q.ht);
    // two questions it escalated: the third goes to you
    for i in 0..2 {
        let (r, g) = q.ask(&card);
        assert!(g.lead.is_some(), "question {}", i + 1);
        assert!(questions::escalate(&q.db, &r, None, "it is about money", "Needs Jeffrey: money.").unwrap());
        q.person_says(&card, "Decided.");
    }
    let (r, g) = q.ask(&card);
    assert_eq!(g.lead, None);
    let l = runs::get(&q.db, &r).unwrap().lead.unwrap();
    assert_eq!((l.state.as_str(), l.reason.as_deref()), ("limit", Some("HT Coordinator already took two questions on this card")));
    // right after its answer, the next question goes to you
    let other = q.card(&q.ht);
    let (r1, _) = q.ask(&other);
    assert!(questions::answering(&q.db, &r1, "Use CSV.", None).unwrap());
    questions::answered(&q.db, &r1).unwrap();
    let (r2, g) = q.ask(&other);
    assert_eq!(g.lead, None);
    assert_eq!(runs::get(&q.db, &r2).unwrap().lead.unwrap().reason.as_deref(), Some("HT Coordinator answered this card's last question"));
}

#[test]
fn a_look_and_a_check_of_a_coordinator_are_runs_in_its_thread_with_the_role_coordinator_and_the_chiefs_stay_as_they_were() {
    let q = setup();
    let card = q.card(&q.ht);
    let (asked, _) = q.ask(&card);
    let thread = coordinator::thread(&q.db, &q.you, &q.ht).unwrap();
    let look = questions::create_run_in(&q.db, &q.coordinator, &asked, Some(&thread), "S1", "/tmp", "/tmp/l.jsonl").unwrap();
    let run = runs::get(&q.db, &look).unwrap();
    assert_eq!((run.trigger.as_str(), run.role_key.as_deref(), run.task_id.as_deref(), run.question_task_id.as_deref()),
               ("question", Some("coordinator"), None, Some(card.as_str())));
    assert_eq!(runs::thread_of(&q.db, &look).unwrap().as_deref(), Some(thread.as_str()));
    assert_eq!(runs::get(&q.db, &asked).unwrap().lead.unwrap().run_id.as_deref(), Some(look.as_str()), "the question remembers its look");
    let check = board::create_run_in(&q.db, &q.coordinator, Some(&thread), "S2", "/tmp", "/tmp/c.jsonl", &[]).unwrap();
    let run = runs::get(&q.db, &check).unwrap();
    assert_eq!((run.trigger.as_str(), run.role_key.as_deref(), run.task_id.as_deref()), ("board_check", Some("coordinator"), None));
    assert_eq!(runs::thread_of(&q.db, &check).unwrap().as_deref(), Some(thread.as_str()));
    // the Chief's, as before: in no chat, as lead
    let chiefs = [questions::create_run(&q.db, &q.chief, &asked, "S3", "/tmp", "/tmp/l2.jsonl").unwrap(),
                  board::create_run(&q.db, &q.chief, "S4", "/tmp", "/tmp/c2.jsonl", &[]).unwrap()];
    for r in chiefs {
        assert_eq!(runs::get(&q.db, &r).unwrap().role_key.as_deref(), Some("lead"));
        assert_eq!(runs::thread_of(&q.db, &r).unwrap(), None);
    }
    assert_eq!(runs::thread_of(&q.db, "gone").unwrap(), None);
}

#[test]
fn a_finding_carries_its_cards_project_and_a_coordinators_change_doesnt_make_it_new() {
    let q = setup();
    let ht1 = q.card(&q.ht);
    let ga1 = q.card(&q.ga);
    // held: a finding each
    for t in [&ht1, &ga1] {
        tasks::update(&q.db, &q.you, t, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("The API key is missing".into()), ..Default::default() })
            .unwrap();
    }
    tick();
    let cx = || Context { now: ids::now_ms(), max_concurrent: 3, lead_id: Some(q.coordinator.clone()), ..Default::default() };
    let all = board::check(&q.db, &cx()).unwrap();
    let of = |task: &str| all.iter().find(|f| f.task_id == task).unwrap_or_else(|| panic!("no finding for {task}: {all:?}")).clone();
    assert_eq!(of(&ht1).project_id.as_deref(), Some(q.ht.as_str()));
    assert_eq!(of(&ga1).project_id.as_deref(), Some(q.ga.as_str()));
    // HT's Coordinator saw them
    let r = board::create_run(&q.db, &q.coordinator, "S", "/tmp", "/tmp/c.jsonl", &board::seen_of(&all)).unwrap();
    board::finish_run(&q.db, &r, "succeeded", 0, 0, 0, None, None).unwrap();
    assert!(board::new_findings(&q.db, &q.coordinator, &board::check(&q.db, &cx()).unwrap()).unwrap().is_empty());
    // another project's Coordinator's comment doesn't make it new either; yours does
    let ga = coordinator::ensure(&q.db, &q.you, &q.ga).unwrap().expect("GA's Coordinator");
    tick();
    comments::add(&q.db, &ga, &ht1, "Looked at it from GA.", None).unwrap();
    assert!(board::new_findings(&q.db, &q.coordinator, &board::check(&q.db, &cx()).unwrap()).unwrap().is_empty());
    q.person_says(&ht1, "This is for the Backend Agent.");
    let new = board::new_findings(&q.db, &q.coordinator, &board::check(&q.db, &cx()).unwrap()).unwrap();
    assert_eq!(new.iter().map(|f| f.task_id.as_str()).collect::<Vec<_>>(), [ht1.as_str()]);
}

#[test]
fn hersirs_requests_in_a_coordinators_thread_are_told_apart_from_yours() {
    for (meta, is, run) in [
        (Some(json!({"kind": "board_check", "run": "R1"})), true, Some("R1")),
        (Some(json!({"kind": "question", "run": "R2", "asked": "A"})), true, Some("R2")),
        (Some(json!({"kind": "coordinator", "project": "HT", "run": "R3"})), false, None),
        (Some(json!({"answers": "item"})), false, None),
        (None, false, None),
    ] {
        assert_eq!(coordinator::is_hersirs_request(meta.as_ref()), is, "{meta:?}");
        assert_eq!(coordinator::hersirs_request_run(meta.as_ref()), run, "{meta:?}");
    }
    assert_eq!((coordinator::CHECK_KIND, coordinator::QUESTION_KIND), ("board_check", "question"));
}
