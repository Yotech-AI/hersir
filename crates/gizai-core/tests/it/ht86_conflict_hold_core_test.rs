//! HT-86 QA, in core: the PR check's hold for a pull request that conflicts with main.
//! - `tasks::hold_conflicting_pull` puts a card in Review on hold `merge_conflict` with the PR check's words, of the kind
//!   `HOLD_MERGE_REFUSED` and as Hersir, once: a held finding new for its project's Coordinator. A card already on hold keeps
//!   its hold, and a card in another column (Testing, To do) gets none.
//! - `tasks::release_conflict` takes off only a `merge_conflict` hold of that kind (from the PR check or a refused merge); every
//!   other hold stays, a `merge_conflict` hold a person or agent put on by hand too.
//! - `Task::held_for_conflict` is true only for a card in Review on that hold.
use gizai_core::board::{self, Context, Finding};
use gizai_core::{coordinator, db::Db, ids, model::*, projects, seed::ensure_seed, tasks};
use serde_json::Value;

const REASON: &str = "Pull request #463 conflicts with main: its Coordinator sends it back to QA.";

struct H {
    db: Db,
    you: String,
    ht: String,
    coordinator: String,
}

fn setup() -> H {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let coordinator = coordinator::ensure(&db, &s.you_id, &ht).unwrap().expect("HT's Coordinator");
    H { db, you: s.you_id, ht, coordinator }
}

fn tick() {
    std::thread::sleep(std::time::Duration::from_millis(3));
}

impl H {
    fn state(&self, name: &str) -> String {
        self.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name=?1", [name], |r| r.get(0))?)).unwrap()
    }
    fn card(&self, column: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: self.ht.clone(), title: format!("A card in {column}"),
            state_id: Some(self.state(column)), ..Default::default() }).unwrap()
    }
    fn task(&self, id: &str) -> Task {
        tasks::get(&self.db, id).unwrap()
    }
    fn hold(&self, id: &str) -> (Option<String>, Option<String>, Option<String>) {
        let t = self.task(id);
        (t.hold, t.hold_reason, t.hold_kind)
    }
    fn of(&self, task: &str) -> Vec<Finding> {
        let cx = Context { now: ids::now_ms(), max_concurrent: 3, ..Default::default() };
        board::check(&self.db, &cx).unwrap().into_iter().filter(|f| f.task_id == task).collect()
    }
    /// The card's latest change: (who, its diff).
    fn last_change(&self, task: &str) -> (Option<String>, Value) {
        self.db.read(|c| Ok(c.query_row("SELECT actor_id, diff_json FROM changes WHERE table_name='tasks' AND row_id=?1 ORDER BY hlc DESC LIMIT 1",
            [task], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?)))?))
            .map(|(a, d)| (a, serde_json::from_str(&d).unwrap())).unwrap()
    }
    fn hold_by_hand(&self, id: &str, hold: &str, reason: &str) {
        tasks::update(&self.db, &self.you, id, TaskPatch { hold: Some(hold.into()), hold_reason: Some(reason.into()), ..Default::default() }).unwrap();
    }
    /// The card's row version: it goes up with every write.
    fn version(&self, id: &str) -> i64 {
        self.db.read(|c| Ok(c.query_row("SELECT version FROM tasks WHERE id=?1", [id], |r| r.get(0))?)).unwrap()
    }
}

#[test]
fn a_review_card_whose_pull_request_conflicts_goes_on_hold_once_with_the_reason_and_its_coordinator_gets_the_finding() {
    let h = setup();
    let card = h.card("Review");
    assert!(h.of(&card).is_empty(), "a free card in Review is no finding");
    tick();
    assert!(tasks::hold_conflicting_pull(&h.db, &card, REASON).unwrap(), "it put the hold on");
    assert_eq!(h.hold(&card), (Some("merge_conflict".into()), Some(REASON.into()), Some(HOLD_MERGE_REFUSED.into())));
    let t = h.task(&card);
    assert_eq!(t.state_name, "Review", "Hersir doesn't move it: its Coordinator does");
    assert!(t.held_for_conflict());
    // as Hersir (no person or agent), with the hold's kind in the activity
    let (actor, diff) = h.last_change(&card);
    assert_eq!(actor, None, "Hersir put it on");
    assert_eq!((diff["hold"].as_str(), diff["holdReason"].as_str(), diff["holdKind"].as_str()),
               (Some("merge_conflict"), Some(REASON), Some(HOLD_MERGE_REFUSED)));

    // the board check counts it in Review, new for HT's Coordinator
    let f = h.of(&card);
    assert_eq!(f.iter().map(|f| (f.kind.as_str(), f.code.as_str(), f.column.as_str(), f.project_id.as_deref())).collect::<Vec<_>>(),
               [("held", "merge_conflict", "Review", Some(h.ht.as_str()))], "{f:?}");
    assert_eq!(f[0].hold_reason.as_deref(), Some(REASON));
    assert_eq!(board::new_findings(&h.db, &h.coordinator, &f).unwrap(), f);

    // once: a second round's call keeps the first hold, and the card doesn't change
    let version = h.version(&card);
    assert!(!tasks::hold_conflicting_pull(&h.db, &card, "Pull request #463 conflicts with develop: its Coordinator sends it back to QA.").unwrap());
    assert_eq!(h.hold(&card).1.as_deref(), Some(REASON));
    assert_eq!(h.version(&card), version, "no write");
    assert!(tasks::hold_conflicting_pull(&h.db, "no-such-card", REASON).is_err());
}

#[test]
fn a_card_already_on_hold_keeps_its_hold() {
    let h = setup();
    for (hold, reason) in [("needs_decision", "Which date format?"), ("blocked", "No key"), ("merge_conflict", "Agent: I can't rebase")] {
        let card = h.card("Review");
        h.hold_by_hand(&card, hold, reason);
        let before = h.hold(&card);
        assert!(!tasks::hold_conflicting_pull(&h.db, &card, REASON).unwrap(), "{hold}: it was on hold");
        assert_eq!(h.hold(&card), before, "{hold} stays, with its own reason and kind");
        assert_eq!(before.2, None, "a hold by hand has no kind");
        assert!(!h.task(&card).held_for_conflict(), "{hold} by hand isn't the conflict's hold");
    }
    // a refused merge's hold stays too
    let card = h.card("Review");
    assert!(tasks::hold_refused_merge(&h.db, &card, "blocked", "GitHub blocks merging pull request #7").unwrap());
    assert!(!tasks::hold_conflicting_pull(&h.db, &card, REASON).unwrap());
    assert_eq!(h.hold(&card), (Some("blocked".into()), Some("GitHub blocks merging pull request #7".into()), Some(HOLD_MERGE_REFUSED.into())));
}

#[test]
fn a_card_in_testing_to_do_or_another_column_gets_no_hold() {
    let h = setup();
    for column in ["Testing", "To do", "In progress", "Deploy", "Backlog"] {
        let card = h.card(column);
        assert!(!tasks::hold_conflicting_pull(&h.db, &card, REASON).unwrap(), "{column}");
        assert_eq!(h.hold(&card), (None, None, None), "{column}");
    }
}

#[test]
fn can_merge_again_takes_the_conflicts_hold_off_and_keeps_every_other_hold() {
    let h = setup();
    // the PR check's hold
    let card = h.card("Review");
    assert!(tasks::hold_conflicting_pull(&h.db, &card, REASON).unwrap());
    tick();
    assert!(tasks::release_conflict(&h.db, &card).unwrap(), "it took the hold off");
    assert_eq!(h.hold(&card), (None, None, None));
    assert_eq!(h.task(&card).hold_at, None);
    let (actor, diff) = h.last_change(&card);
    assert_eq!((actor, diff), (None, serde_json::json!({"hold": null, "released": "can merge"})), "as Hersir, with why");
    assert!(h.of(&card).is_empty(), "no finding any more");
    assert!(!tasks::release_conflict(&h.db, &card).unwrap(), "nothing to take off");

    // a refused merge's merge_conflict hold comes off too, also once the card left Review
    let refused = h.card("Review");
    assert!(tasks::hold_refused_merge(&h.db, &refused, "merge_conflict", "GitHub refused the merge: conflicts").unwrap());
    tasks::move_to_held(&h.db, &h.coordinator, &refused, &h.state("Testing"), "a1", None).unwrap();
    assert_eq!(h.task(&refused).state_name, "Testing");
    assert!(tasks::release_conflict(&h.db, &refused).unwrap());
    assert_eq!(h.hold(&refused), (None, None, None));

    // a refused merge's blocked hold, and holds put on by hand (merge_conflict included), stay
    let blocked = h.card("Review");
    assert!(tasks::hold_refused_merge(&h.db, &blocked, "blocked", "GitHub blocks merging").unwrap());
    assert!(!tasks::release_conflict(&h.db, &blocked).unwrap());
    assert_eq!(h.hold(&blocked).0.as_deref(), Some("blocked"));
    for hold in ["merge_conflict", "needs_decision", "blocked"] {
        let card = h.card("Review");
        h.hold_by_hand(&card, hold, "by hand");
        let before = h.hold(&card);
        assert!(!tasks::release_conflict(&h.db, &card).unwrap(), "{hold}");
        assert_eq!(h.hold(&card), before, "{hold} by hand stays");
    }
    // a waiting_for_ok hold (another kind) stays
    let ok = h.card("Review");
    h.db.write(None, |w| { w.conn().execute("UPDATE tasks SET hold='merge_conflict', hold_reason='x', hold_kind=?2 WHERE id=?1",
        [ok.as_str(), HOLD_WAITING_FOR_OK])?; Ok(()) }).unwrap();
    assert!(!tasks::release_conflict(&h.db, &ok).unwrap());
    assert_eq!(h.hold(&ok).0.as_deref(), Some("merge_conflict"));
}

#[test]
fn held_for_conflict_is_only_a_card_in_review_on_the_conflicts_hold() {
    let h = setup();
    let card = h.card("Review");
    assert!(!h.task(&card).held_for_conflict(), "free");
    assert!(tasks::hold_conflicting_pull(&h.db, &card, REASON).unwrap());
    assert!(h.task(&card).held_for_conflict());
    // the same hold in Testing (the Coordinator moved it with its hold): not any more
    tasks::move_to_held(&h.db, &h.coordinator, &card, &h.state("Testing"), "a1", None).unwrap();
    let t = h.task(&card);
    assert_eq!((t.state_name.as_str(), t.hold.as_deref()), ("Testing", Some("merge_conflict")));
    assert!(!t.held_for_conflict());
    // a refused merge's merge_conflict in Review counts, its blocked doesn't
    let refused = h.card("Review");
    assert!(tasks::hold_refused_merge(&h.db, &refused, "merge_conflict", "GitHub refused the merge").unwrap());
    assert!(h.task(&refused).held_for_conflict());
    let blocked = h.card("Review");
    assert!(tasks::hold_refused_merge(&h.db, &blocked, "blocked", "GitHub blocks merging").unwrap());
    assert!(!h.task(&blocked).held_for_conflict());
}
