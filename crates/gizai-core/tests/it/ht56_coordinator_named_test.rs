//! HT-56 QA, in core: where a project's Coordinator has an agent's question, Hersir names it, not the Chief.
//! - A question HT's Coordinator escalates holds the card with "HT Coordinator escalated to you: <reason>"; one the Chief
//!   escalates (a project without a Coordinator) still says "Chief escalated to you: <reason>". A hold saved before keeps
//!   its text.
//! - While HT's Coordinator has the question (asking, answering), the card carries its name (`with_coordinator`), and so does
//!   the run's lead (`LeadAnswer::coordinator`), also after it escalated, for the Runs tab. The Chief's: None.
//! - HT-90: Memory is the Chief's. A Coordinator has no memory folder, and its conversation (`conversation_block`), its look
//!   at an agent's question (`look_block`) and a run on a card (`prompt_block`) get no Memory block.
use gizai_core::memory::{self, Context, Who};
use gizai_core::{coordinator, db::Db, model::*, projects, questions, runs, seed::ensure_seed, tasks, team, workflow};

struct Q {
    db: Db,
    you: String,
    /// Project HT, with its Coordinator; project GA, without one.
    ht: String,
    ga: String,
    be: String,
    coordinator: String,
}

/// Projects HT (with its Coordinator) and GA (none), a Backend Agent and the Chief (Chat on), as in HT-47's core test.
fn setup() -> Q {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let ga = projects::create(&db, &s.you_id, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let be = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let coordinator = coordinator::ensure(&db, &s.you_id, &ht).unwrap().expect("HT's Coordinator was made");
    Q { db, you: s.you_id, ht, ga, be, coordinator }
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
    /// The Backend Agent's run on `task` ends asking a question, as the app does it: finished, then the gates. Its run id.
    fn ask(&self, task: &str) -> String {
        tick();
        let outcome = Outcome { outcome: "needs_decision".into(), summary: "CSV or JSON for the export?".into(),
                                issues: vec!["Which format should the export use?".into()] };
        let r = runs::create(&self.db, &self.be, task, "backend", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
        workflow::move_on_start(&self.db, &self.be, task).unwrap();
        runs::finish(&self.db, &r, "succeeded", Some(&outcome), 80_000, 6000, 400, None).unwrap();
        workflow::apply_outcome_with(&self.db, &r, Some(&outcome), &[]).unwrap();
        r
    }
    /// (hold, hold reason, with_lead, with_coordinator) of `task`.
    fn held(&self, task: &str) -> (Option<String>, Option<String>, bool, Option<String>) {
        let t = tasks::get(&self.db, task).unwrap();
        (t.hold, t.hold_reason, t.with_lead, t.with_coordinator)
    }
    fn lead(&self, run: &str) -> questions::LeadAnswer {
        runs::get(&self.db, run).unwrap().lead.expect("the run's question went to a lead")
    }
}

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

#[test]
fn a_question_hts_coordinator_escalates_holds_the_card_with_its_name_and_the_chiefs_still_says_chief() {
    let q = setup();
    assert_eq!(team::agent(&q.db, &q.coordinator).unwrap().name, "HT Coordinator");
    // HT: HT's Coordinator takes it, and the card and the run name it while it looks
    let ht1 = q.card(&q.ht);
    let r = q.ask(&ht1);
    let (hold, _, with_lead, with_coordinator) = q.held(&ht1);
    assert_eq!((hold.as_deref(), with_lead, with_coordinator.as_deref()), (Some("needs_decision"), true, Some("HT Coordinator")));
    let l = q.lead(&r);
    assert_eq!((l.state.as_str(), l.lead_id.as_deref(), l.coordinator.as_deref()), ("asking", Some(q.coordinator.as_str()), Some("HT Coordinator")));
    // it escalates: the hold names HT Coordinator, word for word, and the card is yours now (no "With HT Coordinator")
    assert!(questions::escalate(&q.db, &r, None, "the client pays per export, so it is about money", "Needs Jeffrey: money.").unwrap());
    assert_eq!(q.held(&ht1), (some("needs_decision"), some("HT Coordinator escalated to you: the client pays per export, so it is about money"), false, None));
    // the Runs tab still names who looked: HT Coordinator
    let l = q.lead(&r);
    assert_eq!((l.state.as_str(), l.coordinator.as_deref()), ("escalated", Some("HT Coordinator")));

    // GA has no Coordinator: the Chief takes it, and nothing names a Coordinator
    let ga1 = q.card(&q.ga);
    let r = q.ask(&ga1);
    let (_, _, with_lead, with_coordinator) = q.held(&ga1);
    assert_eq!((with_lead, with_coordinator), (true, None), "with the Chief");
    assert_eq!(q.lead(&r).coordinator, None);
    assert!(questions::escalate(&q.db, &r, None, "the client pays per export, so it is about money", "Needs Jeffrey: money.").unwrap());
    assert_eq!(q.held(&ga1), (some("needs_decision"), some("Chief escalated to you: the client pays per export, so it is about money"), false, None));
    assert_eq!(q.lead(&r).coordinator, None);
}

#[test]
fn while_hts_coordinator_answers_the_card_still_names_it_and_once_answered_it_no_longer_does() {
    let q = setup();
    let ht1 = q.card(&q.ht);
    let r = q.ask(&ht1);
    assert!(questions::answering(&q.db, &r, "Use CSV.", None).unwrap());
    let (_, _, with_lead, with_coordinator) = q.held(&ht1);
    assert_eq!((with_lead, with_coordinator.as_deref()), (true, Some("HT Coordinator")), "answering: still with HT Coordinator");
    assert_eq!(q.lead(&r).state, "answering");
    questions::answered(&q.db, &r).unwrap();
    let (_, _, with_lead, with_coordinator) = q.held(&ht1);
    assert_eq!((with_lead, with_coordinator), (false, None));
    let l = q.lead(&r);
    assert_eq!((l.state.as_str(), l.coordinator.as_deref()), ("answered", Some("HT Coordinator")), "the Runs tab: HT Coordinator answered");
}

#[test]
fn a_hold_saved_before_keeps_its_text() {
    let q = setup();
    let ht1 = q.card(&q.ht);
    let r = q.ask(&ht1);
    assert!(questions::escalate(&q.db, &r, None, "money", "Needs Jeffrey: money.").unwrap());
    // as an older Hersir saved it, on a card of a project that has a Coordinator now
    q.db.write(None, |w| {
        w.conn().execute("UPDATE tasks SET hold_reason = 'Chief escalated to you: money' WHERE id = ?1", [&ht1])?;
        Ok(())
    }).unwrap();
    assert_eq!(q.held(&ht1).1.as_deref(), Some("Chief escalated to you: money"));
    // reading the card or its run, and the Coordinators made at start, change nothing
    coordinator::ensure_all(&q.db, &q.you).unwrap();
    assert_eq!(tasks::get(&q.db, &ht1).unwrap().hold_reason.as_deref(), Some("Chief escalated to you: money"));
}

/// HT-90: Memory is the Chief's. A Coordinator has no folder of its own any more (a write in `Agents/HT Coordinator/` is
/// refused), and its conversation, its look at an agent's question and a run on a card get an empty Memory block, also with
/// the Chief's notes and the archive full of what the agents kept before.
#[test]
fn ht90_a_coordinator_has_no_folder_and_its_conversation_look_and_run_get_no_memory_block() {
    let q = setup();
    let cx = Context { role: coordinator::ROLE.into(), project: Some(("HT".into(), "Hersir trimmed".into())), client: None };
    let me = Who::Agent(q.coordinator.clone());
    let e = memory::write(&q.db, &me, "Agents/HT Coordinator/Releases", "# Releases\n\nHT ships on Fridays.\n", None, None).unwrap_err().to_string();
    assert!(e.contains("Agents/ is not a memory folder") || e.contains("Memory is the Chief's"), "{e}");
    let lead = Who::Person(q.you.clone());
    memory::write(&q.db, &lead, "Chief/Preferences", "# Preferences\n\nThe Chief's own.\n", None, None).unwrap();
    let old = memory::write(&q.db, &lead, "Chief/Releases", "---\nproject: HT\n---\n# Releases\n\nHT ships on Fridays.\n", None, None).unwrap();
    memory::move_note(&q.db, &lead, &old.id, "Chief/Archive/Agents/HT Coordinator/Releases", false).unwrap();
    for b in [memory::conversation_block(&q.db, &me, &cx).unwrap(), memory::look_block(&q.db, &me, &cx).unwrap(),
              memory::prompt_block(&q.db, &me, &cx).unwrap()] {
        assert!(b.text.is_empty() && b.given.is_empty(), "{}", b.text);
    }
}
