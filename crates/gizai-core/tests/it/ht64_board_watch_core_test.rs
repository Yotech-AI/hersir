//! HT-64 QA, in core: Hersir watches the boards every minute and wakes a project's Coordinator once its new findings have
//! settled (`board::Burst`): two quiet minutes after the latest change, or ten minutes after the first new one at the latest,
//! so a burst of changes goes in one check. A merge the forge refuses puts a card on hold with the forge's words
//! (`tasks::hold_refused_merge`): a held finding also in Review, new for its project's Coordinator; a merge after all takes
//! that hold off. A check's message says which cards reached Review, Deploy or Done since the Coordinator's last check
//! (`board::reached`, `Reached::line`, `board::last_check_at`).
use gizai_core::board::{self, Burst, Context, Finding, Reached};
use gizai_core::{comments, coordinator, db::Db, ids, model::*, projects, pulls, runs, seed::ensure_seed, tasks, team};
use serde_json::json;

const MIN: i64 = 60_000;
/// A beat's time, any fixed point (Unix ms).
const T: i64 = 1_800_000_000_000;

/// A new finding of card `task`, whose card last changed at `changed_at` (that change is `stamp`).
fn finding(task: &str, stamp: i64, changed_at: i64) -> Finding {
    serde_json::from_value(json!({"kind": "held", "code": "blocked", "taskId": task, "task": task, "title": "Export invoices",
        "column": "To do", "since": changed_at, "reason": "On hold (blocked): no key", "stamp": stamp, "changedAt": changed_at})).unwrap()
}

// ---- the burst: when a project's check starts ----

#[test]
fn a_change_waits_two_quiet_minutes_and_two_changes_a_minute_apart_go_in_one_check() {
    let mut b = Burst::default();
    let held = finding("HT-1", 1, T);
    // QA holds HT-1; the beat sees it at once: not yet
    assert!(!b.note(T, std::slice::from_ref(&held)));
    // a minute later QA holds HT-2: the board isn't quiet
    let also = finding("HT-2", 2, T + MIN);
    let both = [held.clone(), also.clone()];
    assert!(!b.note(T + MIN, &both));
    // two minutes after HT-1, one after HT-2: not yet
    assert!(!b.note(T + 2 * MIN, &both));
    // two quiet minutes after the latest change: one check, with both
    assert!(b.note(T + 3 * MIN, &both));
    assert_eq!(b.first(), T, "the burst started with the first");
}

#[test]
fn a_beat_a_few_seconds_short_of_two_quiet_minutes_counts() {
    // the timer beats once a minute, give or take: a beat 3 s early doesn't make the check wait a whole minute more
    let mut b = Burst::default();
    assert!(!b.note(T, &[finding("HT-1", 1, T)]));
    assert!(!b.note(T + 2 * MIN - 30_000, &[finding("HT-1", 1, T)]));
    assert!(b.note(T + 2 * MIN - 3_000, &[finding("HT-1", 1, T)]));
}

#[test]
fn changes_that_keep_coming_start_the_check_ten_minutes_after_the_first() {
    let mut b = Burst::default();
    let mut new = vec![];
    for i in 0..10 {
        new.push(finding(&format!("HT-{}", i + 1), i + 1, T + i * MIN));
        assert!(!b.note(T + i * MIN, &new), "minute {i}: a new change every minute");
    }
    new.push(finding("HT-11", 11, T + 10 * MIN));
    assert!(b.note(T + 10 * MIN, &new), "ten minutes after the first, also while changes keep coming");
}

#[test]
fn a_card_that_changes_again_makes_the_burst_wait_and_one_seen_before_does_not() {
    let mut b = Burst::default();
    assert!(!b.note(T, &[finding("HT-1", 1, T)]));
    // the same card changes again (a later stamp) 90 s on: two quiet minutes from then
    assert!(!b.note(T + MIN + 30_000, &[finding("HT-1", 2, T + MIN + 30_000)]));
    assert!(!b.note(T + 3 * MIN, &[finding("HT-1", 2, T + MIN + 30_000)]));
    assert!(b.note(T + 3 * MIN + 30_000, &[finding("HT-1", 2, T + MIN + 30_000)]));
    // unchanged findings don't reset it
    let mut b = Burst::default();
    let seen = finding("HT-1", 1, T);
    assert!(!b.note(T, std::slice::from_ref(&seen)));
    assert!(!b.note(T + MIN, std::slice::from_ref(&seen)));
    assert!(b.note(T + 2 * MIN, std::slice::from_ref(&seen)));
}

#[test]
fn a_finding_whose_card_changed_long_ago_is_due_at_once() {
    // a free slot nobody took (after its grace) or the first beat after a restart: nothing to wait for
    assert!(Burst::default().note(T, &[finding("HT-1", 1, T - 30 * MIN)]));
    // unless one that just changed makes the burst wait
    assert!(!Burst::default().note(T, &[finding("HT-1", 1, T - 30 * MIN), finding("HT-2", 2, T)]));
}

// ---- the board: a refused merge, the cards that reached Review, Deploy or Done ----

struct H {
    db: Db,
    you: String,
    /// Project HT with its Coordinator, and project GA.
    ht: String,
    ga: String,
    coordinator: String,
    qa: String,
}

fn setup() -> H {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let ga = projects::create(&db, &s.you_id, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let qa = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let coordinator = coordinator::ensure(&db, &s.you_id, &ht).unwrap().expect("HT's Coordinator");
    H { db, you: s.you_id, ht, ga, coordinator, qa }
}

fn tick() {
    // moves and holds are told apart by the millisecond
    std::thread::sleep(std::time::Duration::from_millis(3));
}

impl H {
    fn state(&self, name: &str) -> String {
        self.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name=?1", [name], |r| r.get(0))?)).unwrap()
    }
    fn card(&self, project: &str, column: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: project.into(), title: format!("A card in {column}"),
            state_id: Some(self.state(column)), ..Default::default() }).unwrap()
    }
    fn move_to(&self, task: &str, column: &str) {
        tick();
        tasks::move_to(&self.db, &self.you, task, &self.state(column), "a1").unwrap();
    }
    fn task(&self, id: &str) -> Task {
        tasks::get(&self.db, id).unwrap()
    }
    /// The card's findings on the board now.
    fn of(&self, task: &str) -> Vec<Finding> {
        let cx = Context { now: ids::now_ms(), max_concurrent: 3, ..Default::default() };
        board::check(&self.db, &cx).unwrap().into_iter().filter(|f| f.task_id == task).collect()
    }
    fn qa_pass(&self, task: &str) {
        let r = runs::create(&self.db, &self.qa, task, "qa", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
        runs::finish(&self.db, &r, "succeeded", Some(&Outcome { outcome: "qa_pass".into(), summary: "Passed".into(), issues: vec![] }),
                     1, 0, 0, None).unwrap();
    }
    /// A finished board check of HT's Coordinator that saw `saw`, in `status`.
    fn check_run(&self, saw: &[Finding], status: &str) -> String {
        let r = board::create_run_in(&self.db, &self.coordinator, None, "S", "/tmp", "/tmp/c.jsonl", &board::seen_of(saw)).unwrap();
        board::finish_run(&self.db, &r, status, 1, 0, 0, None, None).unwrap();
        r
    }
}

const WORDS: &str = "GitHub refused the merge: pull request #7 has merge conflicts with main (GitHub: mergeable CONFLICTING, merge state DIRTY)";

#[test]
fn a_refused_merge_holds_a_review_card_with_the_forges_words_and_makes_a_new_held_finding_for_its_coordinator() {
    let h = setup();
    let card = h.card(&h.ht, "Review");
    // the Coordinator's own comment doesn't count, the hold does
    comments::add(&h.db, &h.coordinator, &card, "Merging HT-1", None).unwrap();
    assert!(h.of(&card).is_empty(), "a free card in Review is no finding");
    tick();
    let before = ids::now_ms();
    assert!(tasks::hold_refused_merge(&h.db, &card, "merge_conflict", WORDS).unwrap());
    let after = ids::now_ms();
    let t = h.task(&card);
    assert_eq!((t.state_name.as_str(), t.hold.as_deref(), t.hold_reason.as_deref(), t.hold_kind.as_deref()),
               ("Review", Some("merge_conflict"), Some(WORDS), Some(HOLD_MERGE_REFUSED)));
    let f = h.of(&card);
    assert_eq!(f.iter().map(|f| (f.kind.as_str(), f.code.as_str(), f.column.as_str(), f.project_id.as_deref())).collect::<Vec<_>>(),
               [("held", "merge_conflict", "Review", Some(h.ht.as_str()))], "{f:?}");
    assert_eq!(f[0].reason, format!("On hold (merge_conflict): {WORDS}"));
    assert_eq!(f[0].hold_reason.as_deref(), Some(WORDS));
    assert!((before..=after).contains(&f[0].changed_at), "the hold is its change: {} not in {before}..={after}", f[0].changed_at);
    // new for HT's Coordinator; once a check saw it, not any more
    assert_eq!(board::new_findings(&h.db, &h.coordinator, &f).unwrap(), f);
    h.check_run(&f, "succeeded");
    assert!(board::new_findings(&h.db, &h.coordinator, &f).unwrap().is_empty());
    // released, then refused again: new again
    tasks::update(&h.db, &h.you, &card, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    assert!(h.of(&card).is_empty());
    tick();
    assert!(tasks::hold_refused_merge(&h.db, &card, "blocked", "GitHub blocks merging pull request #7 (GitHub: merge state BLOCKED)").unwrap());
    let f = h.of(&card);
    assert_eq!((f[0].code.as_str(), board::new_findings(&h.db, &h.coordinator, &f).unwrap().len()), ("blocked", 1));
}

#[test]
fn a_card_already_on_hold_keeps_its_hold_and_only_merge_conflict_or_blocked_are_put_on() {
    let h = setup();
    let held = h.card(&h.ht, "Review");
    tasks::update(&h.db, &h.you, &held, TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Which date format?".into()),
        ..Default::default() }).unwrap();
    assert!(!tasks::hold_refused_merge(&h.db, &held, "merge_conflict", WORDS).unwrap(), "it was on hold");
    let t = h.task(&held);
    assert_eq!((t.hold.as_deref(), t.hold_reason.as_deref(), t.hold_kind.as_deref()), (Some("needs_decision"), Some("Which date format?"), None));
    assert!(h.of(&held).is_empty(), "a card in Review on a hold of its own is no finding, as before");
    // the forge's first hold stays too
    let card = h.card(&h.ht, "Review");
    assert!(tasks::hold_refused_merge(&h.db, &card, "merge_conflict", WORDS).unwrap());
    assert!(!tasks::hold_refused_merge(&h.db, &card, "blocked", "GitHub: something else").unwrap());
    assert_eq!((h.task(&card).hold.as_deref(), h.task(&card).hold_reason.as_deref()), (Some("merge_conflict"), Some(WORDS)));
    // only merge_conflict and blocked, and only a card that is there
    let free = h.card(&h.ht, "Review");
    let e = tasks::hold_refused_merge(&h.db, &free, "needs_decision", "x").unwrap_err().to_string();
    assert!(e.contains("merge_conflict or blocked"), "{e}");
    assert_eq!(h.task(&free).hold, None);
    assert!(tasks::hold_refused_merge(&h.db, "no-such-card", "blocked", "x").is_err());
}

#[test]
fn a_merge_after_all_takes_the_refused_merges_hold_off_and_keeps_any_other() {
    let h = setup();
    let card = h.card(&h.ht, "Review");
    assert!(tasks::hold_refused_merge(&h.db, &card, "merge_conflict", WORDS).unwrap());
    // you resolved the conflict and merged it on GitHub: Hersir's PR check sees the merge
    let to = pulls::merged(&h.db, &h.you, &card, "https://github.com/acme/shop/pull/7").unwrap();
    assert_eq!(to.as_deref(), Some("Deploy"));
    let t = h.task(&card);
    assert_eq!((t.state_name.as_str(), t.pr_state.as_deref(), t.hold.as_deref(), t.hold_reason.as_deref(), t.hold_kind.as_deref()),
               ("Deploy", Some("merged"), None, None, None));
    // a hold of another kind stays
    let other = h.card(&h.ht, "Review");
    tasks::update(&h.db, &h.you, &other, TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Ship it?".into()),
        ..Default::default() }).unwrap();
    pulls::merged(&h.db, &h.you, &other, "https://github.com/acme/shop/pull/8").unwrap();
    assert_eq!(h.task(&other).hold.as_deref(), Some("needs_decision"));
}

#[test]
fn reached_lists_the_projects_cards_that_moved_to_review_deploy_or_done_since_then_in_words() {
    let h = setup();
    let early = h.card(&h.ht, "Testing"); // HT-1
    h.move_to(&early, "Review");
    tick();
    let since = ids::now_ms();
    let passed = h.card(&h.ht, "Testing"); // HT-2
    let plain = h.card(&h.ht, "In progress"); // HT-3
    let to_deploy = h.card(&h.ht, "Review"); // HT-4
    let merged_done = h.card(&h.ht, "Review"); // HT-5
    let by_hand = h.card(&h.ht, "In progress"); // HT-6
    let back = h.card(&h.ht, "Testing"); // HT-7
    let other = h.card(&h.ga, "Testing"); // GA-1
    h.qa_pass(&passed);
    h.move_to(&passed, "Review");
    h.move_to(&plain, "Review");
    tick();
    pulls::merged(&h.db, &h.you, &to_deploy, "https://github.com/acme/shop/pull/4").unwrap();
    tick();
    pulls::merged(&h.db, &h.you, &merged_done, "https://github.com/acme/shop/pull/5").unwrap();
    h.move_to(&merged_done, "Done");
    h.move_to(&by_hand, "Done");
    h.move_to(&back, "Review");
    h.move_to(&back, "In progress");
    h.move_to(&other, "Review");
    let r = board::reached(&h.db, &h.ht, since).unwrap();
    assert_eq!(r.iter().map(Reached::line).collect::<Vec<_>>(), [
        "HT-2 passed QA: waits for your review",
        "HT-3 is in Review: waits for your review",
        "HT-4 merged: waits in Deploy",
        "HT-5 merged",
        "HT-6 is done",
    ], "the earliest move first; HT-1 moved before, HT-7 isn't there any more, GA-1 is another project's: {r:?}");
    assert!(r.windows(2).all(|w| w[0].at <= w[1].at) && r.iter().all(|c| c.at > since), "{r:?}");
    assert_eq!((r[0].qa_passed, r[2].merged, r[3].merged, r[4].merged), (true, true, true, false));
    // GA's own
    assert_eq!(board::reached(&h.db, &h.ga, since).unwrap().iter().map(Reached::line).collect::<Vec<_>>(), ["GA-1 is in Review: waits for your review"]);
    // nothing since now
    assert!(board::reached(&h.db, &h.ht, ids::now_ms()).unwrap().is_empty());
}

#[test]
fn last_check_at_is_when_the_coordinators_last_finished_check_started() {
    let h = setup();
    assert_eq!(board::last_check_at(&h.db, &h.coordinator).unwrap(), None, "before its first check");
    let first = h.check_run(&[], "succeeded");
    let at = runs::get(&h.db, &first).unwrap().created_at;
    assert_eq!(board::last_check_at(&h.db, &h.coordinator).unwrap(), Some(at));
    tick();
    h.check_run(&[], "failed");
    assert_eq!(board::last_check_at(&h.db, &h.coordinator).unwrap(), Some(at), "a failed check doesn't count");
    tick();
    let second = h.check_run(&[], "succeeded");
    assert_eq!(board::last_check_at(&h.db, &h.coordinator).unwrap(), Some(runs::get(&h.db, &second).unwrap().created_at));
    // another agent's checks are its own
    let qa = board::create_run(&h.db, &h.qa, "S", "/tmp", "/tmp/c.jsonl", &[]).unwrap();
    board::finish_run(&h.db, &qa, "succeeded", 1, 0, 0, None, None).unwrap();
    assert_eq!(board::last_check_at(&h.db, &h.coordinator).unwrap(), Some(runs::get(&h.db, &second).unwrap().created_at));
}
