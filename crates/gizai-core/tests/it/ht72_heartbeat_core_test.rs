//! HT-72 QA: the Chief's heartbeat in code (`heartbeat`). Its limits are constants in one place; the interval is 5 to 1440
//! minutes, empty or 0 is off; the Chief's turn names at most 8 stuck items, then "and N more"; an item it was given comes again
//! only when it changes; and what is for you rather than for a Coordinator.
use gizai_core::board::Seen;
use gizai_core::heartbeat::{self, Stuck};

const MIN: i64 = 60_000;

fn card(task: &str, code: &str, stamp: i64) -> Stuck {
    Stuck {
        kind: "card".into(), code: code.into(), project_id: "p1".into(), project: "HT".into(), coordinator_id: "c1".into(),
        coordinator: "HT Coordinator".into(), task_id: Some(format!("id-{task}")), task: Some(task.into()), column: Some("In progress".into()),
        what: "Its run stopped at a limit: it stopped at the 45 min limit".into(), since: 0, why: None, todo: None, seen_at: 0, stamp,
    }
}

#[test]
fn the_limits_are_the_cards() {
    assert_eq!((heartbeat::MIN_MINUTES, heartbeat::MAX_MINUTES), (5, 1440));
    assert_eq!(heartbeat::UNTAKEN_MS, 30 * MIN, "a finding still new for its Coordinator after 30 minutes");
    assert_eq!(heartbeat::STANDS_STILL_MS, 60 * MIN, "a finding its Coordinator saw that is still there 60 minutes later");
    assert_eq!(heartbeat::STILL_STUCK_MS, 60 * MIN);
    assert_eq!(heartbeat::PROMPT_ITEMS, 8, "at most 8, then and N more");
}

#[test]
fn the_interval_is_5_to_1440_minutes_and_empty_or_0_is_off() {
    assert_eq!(heartbeat::every_ms(None), None);
    assert_eq!(heartbeat::every_ms(Some(0)), None);
    assert_eq!(heartbeat::every_ms(Some(5)), Some(5 * MIN));
    assert_eq!(heartbeat::every_ms(Some(1440)), Some(1440 * MIN));
    // a value that can't be saved counts as the nearest limit
    assert_eq!(heartbeat::every_ms(Some(1)), Some(5 * MIN));
    assert_eq!(heartbeat::every_ms(Some(5000)), Some(1440 * MIN));

    let t0 = 1_000_000_000_000;
    assert!(!heartbeat::due(None, None, t0), "off");
    assert!(!heartbeat::due(Some(0), Some(t0 - 60 * MIN), t0), "0 is off");
    assert!(heartbeat::due(Some(5), None, t0), "never looked: due at once");
    assert!(heartbeat::due(Some(5), Some(t0 - 5 * MIN), t0));
    assert!(heartbeat::due(Some(5), Some(t0 - 5 * MIN + 3_000), t0), "a beat a moment short of the interval is on time");
    assert!(!heartbeat::due(Some(5), Some(t0 - 4 * MIN), t0), "4 minutes after its last look");
    assert!(!heartbeat::due(Some(60), Some(t0 - 30 * MIN), t0));
}

#[test]
fn a_span_reads_in_minutes_hours_or_days() {
    assert_eq!(heartbeat::duration(45 * MIN), "45 min");
    assert_eq!(heartbeat::duration(120 * MIN), "2 h");
    assert_eq!(heartbeat::duration(80 * MIN), "1 h 20 min");
    assert_eq!(heartbeat::duration(3 * 24 * 60 * MIN), "3 days");
    assert_eq!(heartbeat::duration(-5), "0 min");
}

#[test]
fn the_chiefs_turn_names_at_most_8_items_then_and_n_more() {
    let items: Vec<Stuck> = (1..=11).map(|n| card(&format!("HT-{n}"), "stopped:limit", 1)).collect();
    let lines = heartbeat::lines(&items, 2 * 60 * MIN);
    assert_eq!(lines.len(), 9, "{lines:?}");
    assert!(lines[0].starts_with("HT-1 (In progress, HT): Its run stopped at a limit"), "{}", lines[0]);
    assert!(lines[7].starts_with("HT-8 "), "{}", lines[7]);
    assert_eq!(lines[8], "and 3 more");
    // 8 or fewer: no and N more
    assert_eq!(heartbeat::lines(&items[..8], 0).len(), 8);
    assert!(heartbeat::lines(&[], 0).is_empty());
}

#[test]
fn an_item_the_chief_was_given_comes_again_only_when_it_changes() {
    let a = card("HT-1", "stopped:limit", 100);
    let b = card("HT-2", "held:blocked", 200);
    // nothing given yet: both are new
    assert_eq!(heartbeat::new_items(&[a.clone(), b.clone()], &[]).len(), 2);
    // what its turn saw (`saw_of`): neither comes again
    let saw = heartbeat::saw_of(&[a.clone(), b.clone()]);
    assert!(heartbeat::new_items(&[a.clone(), b.clone()], &saw).is_empty());
    // HT-1's card changed since (a later stamp): it comes again, HT-2 doesn't
    let changed = Stuck { stamp: 150, ..a.clone() };
    let new = heartbeat::new_items(&[changed, b.clone()], &saw);
    assert_eq!(new.iter().map(|i| i.task.clone().unwrap()).collect::<Vec<_>>(), ["HT-1"]);
    // the same card stuck another way is another item
    let other = card("HT-1", "held:blocked", 100);
    assert_eq!(heartbeat::new_items(&[other], &saw).len(), 1);
}

#[test]
fn a_card_that_comes_again_is_kept_as_seen_under_both_its_keys_so_neither_comes_once_more() {
    let again = Stuck { kind: "again".into(), ..card("HT-1", "stopped:limit", 100) };
    let saw = heartbeat::saw_of(std::slice::from_ref(&again));
    let keys: Vec<&str> = saw.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["stuck:again:id-HT-1:stopped:limit", "stuck:card:id-HT-1:stopped:limit"]);
    assert!(heartbeat::new_items(&[again], &saw).is_empty());
    assert!(heartbeat::new_items(&[card("HT-1", "stopped:limit", 100)], &saw).is_empty());
}

#[test]
fn a_coordinator_that_does_not_take_its_findings_and_a_card_told_before_are_for_you_and_a_card_that_stands_still_is_for_its_coordinator() {
    let plain = card("HT-1", "stopped:limit", 1);
    assert!(!plain.for_you(), "a card that stands still goes to its Coordinator");
    assert!(Stuck { why: Some("HT Coordinator is paused".into()), ..plain.clone() }.for_you(), "its Coordinator can't run");
    assert!(Stuck { kind: "again".into(), ..plain.clone() }.for_you());
    let coord = Stuck { kind: "coordinator".into(), code: "paused".into(), task_id: None, task: None, column: None,
                        what: "hasn't taken 1 new finding (HT-1)".into(), since: 0, why: Some("HT Coordinator is paused".into()),
                        todo: Some("resume HT Coordinator on the Team page".into()), ..plain };
    assert!(coord.for_you());
    assert_eq!(coord.key(), "stuck:coordinator:p1:paused");
    assert_eq!(coord.line(31 * MIN), "HT Coordinator (HT) hasn't taken 1 new finding (HT-1) for 31 min. Why: HT Coordinator is paused. \
                                     What to do: resume HT Coordinator on the Team page.");
    let unknown = Stuck { why: None, todo: None, code: "unknown".into(), ..coord };
    assert!(unknown.line(31 * MIN).ends_with("for 31 min. Why: Hersir doesn't know."), "{}", unknown.line(31 * MIN));
}

#[test]
fn first_seen_counts_the_checks_in_a_row_that_saw_it_as_it_is_now() {
    let key = "held:x:blocked";
    let seen = |stamp| vec![Seen { key: key.into(), stamp }];
    // newest first: the latest three saw it at stamp 5, the one before at stamp 3
    let history = vec![(400, seen(5)), (300, seen(5)), (200, seen(6)), (100, seen(3))];
    assert_eq!(heartbeat::first_seen(&history, key, 5), Some(200));
    // a later change than any check saw: none saw it so
    assert_eq!(heartbeat::first_seen(&history, key, 7), None);
    // the latest check didn't see it: not seen now
    let gap = vec![(400, vec![]), (300, seen(5))];
    assert_eq!(heartbeat::first_seen(&gap, key, 5), None);
}
