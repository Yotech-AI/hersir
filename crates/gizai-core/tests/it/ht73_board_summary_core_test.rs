//! HT-73 QA, in core: what a summary of the boards holds and when the main chat lets one come (`board_summary`). Real time
//! throughout: the `changes` table stamps each change with the clock, so a test's `since` is a moment between two writes.
//! - The card's limits: 30 quiet minutes, 5 more cards moved, 3 rows, 5 projects.
//! - The rows per project: running (with its agent), waiting for you, on hold and not waiting, finished (Deploy or Done since);
//!   each card once, in that order; archived cards, cards that finished before `since` and cards with nothing to show left out;
//!   the projects with the most rows first.
//! - When: your last message (or the chat's start) at least 30 minutes old; after a summary, the next waits for a message of
//!   yours or 5 more cards that changed column since it.
//! - What changed: a column move, a hold set or taken off, a card's run that started or ended; nothing else.
//! - The message: its text and its meta, word for word as the card's contract; "more" past 5 projects.
//! - A summary isn't a message of yours, nor part of the conversation the Chief's session gets (`has_conversation`).
use std::collections::BTreeSet;

use gizai_core::board_summary::{self as bs, Live, ProjectRows, Row, Summary};
use gizai_core::chat::{self, NewMessage};
use gizai_core::{db::Db, ids, model::*, projects, runs, seed::ensure_seed, tasks, team};
use serde_json::{Value, json};

const MIN: i64 = 60_000;

struct H {
    db: Db,
    you: String,
    ht: String,
    ga: String,
    be: String,
}

fn setup() -> H {
    let db = Db::open_in_memory().unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let ga = projects::create(&db, &s.you_id, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let be = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() })
        .unwrap();
    H { db, you: s.you_id, ht, ga, be }
}

/// Changes are told apart from `since` by the millisecond.
fn tick() {
    std::thread::sleep(std::time::Duration::from_millis(3));
}

/// A moment between the writes before it and those after it.
fn mark() -> i64 {
    tick();
    let at = ids::now_ms();
    tick();
    at
}

impl H {
    fn state(&self, name: &str) -> String {
        self.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name=?1", [name], |r| r.get(0))?)).unwrap()
    }
    fn card(&self, project: &str, column: &str, title: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: project.into(), title: title.into(), state_id: Some(self.state(column)),
            ..Default::default() }).unwrap()
    }
    fn ident(&self, id: &str) -> String {
        tasks::get(&self.db, id).unwrap().identifier
    }
    fn move_to(&self, task: &str, column: &str) {
        tick();
        tasks::move_to(&self.db, &self.you, task, &self.state(column), "a1").unwrap();
    }
    fn hold(&self, task: &str, kind: &str) {
        tick();
        tasks::update(&self.db, &self.you, task, TaskPatch { hold: Some(kind.into()), hold_reason: Some("no key".into()), ..Default::default() })
            .unwrap();
    }
    fn unhold(&self, task: &str) {
        tick();
        tasks::update(&self.db, &self.you, task, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    }
    fn retitle(&self, task: &str, title: &str) {
        tick();
        tasks::update(&self.db, &self.you, task, TaskPatch { title: Some(title.into()), ..Default::default() }).unwrap();
    }
    fn project(&self, rows: &[ProjectRows], id: &str) -> ProjectRows {
        rows.iter().find(|p| p.id == id).cloned().unwrap_or_else(|| panic!("no block for {id}: {rows:?}"))
    }
    /// A main chat for the Chief, as Hersir makes it.
    fn main_chat(&self) -> String {
        let s = ensure_seed(&self.db, "Jeffrey").unwrap();
        let chief = team::add_agent(&self.db, &self.you, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(),
            chat_enabled: Some(true), ..Default::default() }).unwrap();
        chat::create_thread(&self.db, &self.you, &chief, "Chat").unwrap()
    }
    fn say(&self, thread: &str, text: &str) -> chat::ChatMessage {
        tick();
        let m = chat::add_message(&self.db, NewMessage { thread_id: thread.into(), role: "user".into(), author_id: Some(self.you.clone()),
            body_md: Some(text.into()), ..Default::default() }).unwrap();
        tick();
        m
    }
    fn summary(&self, thread: &str, since: i64) -> chat::ChatMessage {
        tick();
        let m = chat::add_message(&self.db, NewMessage { thread_id: thread.into(), role: "agent".into(), body_md: Some(bs::text(since)),
            meta: Some(json!({"kind": bs::KIND, "since": since, "projects": []})), ..Default::default() }).unwrap();
        tick();
        m
    }
}

fn groups(p: &ProjectRows) -> Vec<&str> {
    p.rows.iter().map(|r| r.group.as_str()).collect()
}

fn in_group<'a>(p: &'a ProjectRows, group: &str) -> BTreeSet<&'a str> {
    p.rows.iter().filter(|r| r.group == group).map(|r| r.identifier.as_str()).collect()
}

#[test]
fn the_limits_are_the_cards() {
    assert_eq!(bs::KIND, "board_summary");
    assert_eq!(bs::QUIET_MS, 30 * MIN, "your last message at least 30 minutes old");
    assert_eq!(bs::MOVED_AGAIN, 5, "5 more cards finished or changed column since the last summary");
    assert_eq!(bs::MIN_ROWS, 3, "at least 3 rows over all projects");
    assert_eq!(bs::MAX_PROJECTS, 5, "at most 5 projects, then and N more projects");
    assert_eq!(bs::GROUPS, ["running", "waiting", "held", "finished"]);
}

/// HT's rows: what runs (with its agent), what waits for you, what is on hold and doesn't wait for you, what finished since;
/// each card once, in that order. Cards with nothing to show, archived ones and ones that finished before `since` are left out.
#[test]
fn a_projects_rows_are_running_waiting_held_and_finished_each_card_once() {
    let h = setup();
    let run_a = h.card(&h.ht, "In progress", "Export invoices");
    let run_b = h.card(&h.ht, "In progress", "Import clients");
    let review = h.card(&h.ht, "Review", "A card to review");
    let held = h.card(&h.ht, "To do", "A held card");
    h.hold(&held, "blocked");
    let held_running = h.card(&h.ht, "In progress", "Held, and its run works again");
    h.hold(&held_running, "stalled");
    let held_review = h.card(&h.ht, "Review", "Held, and waits for your review");
    h.hold(&held_review, "needs_decision");
    let done_before = h.card(&h.ht, "Testing", "Finished before the summary's time");
    h.move_to(&done_before, "Done");
    let archived = h.card(&h.ht, "Testing", "Finishes after the summary's time, then archived");
    let held_done = h.card(&h.ht, "Done", "Done, with a hold left on it");
    h.db.write(None, |w| { w.conn().execute("UPDATE tasks SET hold='blocked' WHERE id=?1", [&held_done])?; Ok(()) }).unwrap();
    let _idle = h.card(&h.ht, "To do", "Nothing to show");
    let to_deploy = h.card(&h.ht, "Review", "Reaches Deploy");
    let to_done = h.card(&h.ht, "Testing", "Reaches Done");
    let to_review = h.card(&h.ht, "Testing", "Reaches Review only");
    let ga_held = h.card(&h.ga, "Backlog", "GA's held card");
    h.hold(&ga_held, "blocked");

    let since = mark();
    h.move_to(&to_deploy, "Deploy");
    h.move_to(&to_done, "Done");
    h.move_to(&to_review, "Review");
    h.move_to(&archived, "Done");
    tasks::archive(&h.db, &h.you, &archived).unwrap();
    // a card that finished before `since` and changed after it doesn't finish again
    h.retitle(&done_before, "Finished before, renamed after");

    let running = [Live { task_id: run_a.clone(), agent: "Backend Agent".into() }, Live { task_id: run_b.clone(), agent: "Frontend Agent".into() },
                   Live { task_id: held_running.clone(), agent: "QA Agent".into() }];
    let waiting = vec![h.ident(&review), h.ident(&held_review)];
    let rows = bs::projects(&h.db, &running, &waiting, since).unwrap();

    assert_eq!(rows.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["HT", "GA"], "the most rows first");
    let ht = h.project(&rows, &h.ht);
    assert_eq!((ht.name.as_str(), ht.key.as_str()), ("Hersir trimmed", "HT"));
    assert_eq!(groups(&ht), ["running", "running", "running", "waiting", "waiting", "held", "finished", "finished"], "{:#?}", ht.rows);
    assert_eq!(in_group(&ht, "running"), [h.ident(&run_a), h.ident(&run_b), h.ident(&held_running)].iter().map(String::as_str).collect());
    assert_eq!(in_group(&ht, "waiting"), [h.ident(&review), h.ident(&held_review)].iter().map(String::as_str).collect(),
               "what waits for you comes before its hold");
    assert_eq!(in_group(&ht, "held"), [h.ident(&held)].iter().map(String::as_str).collect());
    assert_eq!(in_group(&ht, "finished"), [h.ident(&to_deploy), h.ident(&to_done)].iter().map(String::as_str).collect());
    // each row: its card's id, identifier, title, column then, and the agent only while it runs
    let row = |id: &str| ht.rows.iter().find(|r| r.task_id == id).unwrap_or_else(|| panic!("no row for {id}")).clone();
    assert_eq!(row(&run_a), Row { task_id: run_a.clone(), identifier: h.ident(&run_a), title: "Export invoices".into(), group: "running".into(),
                                  column: "In progress".into(), agent: Some("Backend Agent".into()) });
    assert_eq!(row(&held_running).agent.as_deref(), Some("QA Agent"), "a held card with a run working is running, once");
    assert_eq!((row(&review).column.as_str(), row(&review).agent.as_ref()), ("Review", None));
    assert_eq!((row(&held).column.as_str(), row(&held).agent.as_ref()), ("To do", None));
    assert_eq!(row(&to_deploy).column, "Deploy");
    assert_eq!(row(&to_done).column, "Done");
    for left_out in [&done_before, &archived, &held_done, &to_review, &_idle] {
        assert!(ht.rows.iter().all(|r| &r.task_id != left_out), "{left_out} has no row: {:#?}", ht.rows);
    }
    let ga = h.project(&rows, &h.ga);
    assert_eq!(ga.rows.iter().map(|r| (r.identifier.clone(), r.group.as_str(), r.column.as_str())).collect::<Vec<_>>(),
               [(h.ident(&ga_held), "held", "Backlog")]);
}

#[test]
fn projects_with_as_many_rows_keep_the_projects_order_and_one_with_nothing_has_no_block() {
    let h = setup();
    let third = projects::create(&h.db, &h.you, ProjectInput { name: "Website".into(), key: "WEB".into(), ..Default::default() }).unwrap();
    let a = h.card(&h.ga, "To do", "GA one");
    h.hold(&a, "blocked");
    let b = h.card(&h.ht, "To do", "HT one");
    h.hold(&b, "blocked");
    let c = h.card(&third, "To do", "WEB one");
    h.hold(&c, "blocked");
    let d = h.card(&third, "To do", "WEB two");
    h.hold(&d, "blocked");
    let since = mark();
    let rows = bs::projects(&h.db, &[], &[], since).unwrap();
    let order: Vec<String> = projects::list(&h.db).unwrap().into_iter().map(|p| p.key).filter(|k| k != "WEB").collect();
    let mut want = vec!["WEB".to_string()];
    want.extend(order);
    assert_eq!(rows.iter().map(|p| p.key.clone()).collect::<Vec<_>>(), want, "WEB has two rows; HT and GA one each, in the projects' order");

    // a project with nothing to show gets no block; nothing at all gives no projects
    let h = setup();
    let _ = h.card(&h.ht, "To do", "Nothing");
    assert!(bs::projects(&h.db, &[], &[], mark()).unwrap().is_empty());
}

#[test]
fn a_card_in_no_project_or_one_that_isnt_on_the_list_of_waiting_isnt_a_row() {
    let h = setup();
    let review = h.card(&h.ht, "Review", "In Review, but assigned to an agent");
    let since = mark();
    // not on Waiting for you's list: no row, although it sits in Review
    assert!(bs::projects(&h.db, &[], &[], since).unwrap().is_empty());
    // an identifier of a card that isn't there changes nothing
    assert!(bs::projects(&h.db, &[], &["NOPE-1".into()], since).unwrap().is_empty());
    let rows = bs::projects(&h.db, &[], &[h.ident(&review)], since).unwrap();
    assert_eq!(groups(&rows[0]), ["waiting"]);
}

/// The quiet rule: 30 minutes after your last message, or the chat's start without one; after a summary, the next waits for a
/// message of yours, or until 5 cards changed column (finishing is such a move) since it.
#[test]
fn a_summary_may_come_30_minutes_after_your_last_message_and_once_until_you_write_or_5_cards_move() {
    let h = setup();
    let main = h.main_chat();
    // no message yet: the chat's start counts
    let q = bs::quiet(&h.db, &main).unwrap();
    let start = chat::get_thread(&h.db, &main).unwrap().created_at;
    assert_eq!((q.last_yours, q.last_summary), (start, None));
    assert_eq!(bs::since(&h.db, &q, start + 29 * MIN).unwrap(), None, "29 minutes after the chat's start");
    assert_eq!(bs::since(&h.db, &q, start + 30 * MIN).unwrap(), Some(start), "30 minutes after it");

    let yours = h.say(&main, "Start HT-73");
    let q = bs::quiet(&h.db, &main).unwrap();
    assert_eq!(q.last_yours, yours.created_at);
    assert_eq!(bs::since(&h.db, &q, yours.created_at + 30 * MIN - 1).unwrap(), None, "a moment short of 30 minutes");
    assert_eq!(bs::since(&h.db, &q, yours.created_at + 30 * MIN).unwrap(), Some(yours.created_at));
    // the Chief's answers and notes don't count as yours
    chat::add_message(&h.db, NewMessage { thread_id: main.clone(), role: "agent".into(), body_md: Some("On it.".into()), ..Default::default() }).unwrap();
    chat::add_message(&h.db, NewMessage { thread_id: main.clone(), role: "system".into(), body_md: Some("A note".into()), ..Default::default() }).unwrap();
    assert_eq!(bs::quiet(&h.db, &main).unwrap().last_yours, yours.created_at);

    // a summary came: no second one while you don't write
    let s1 = h.summary(&main, yours.created_at);
    let q = bs::quiet(&h.db, &main).unwrap();
    assert_eq!((q.last_yours, q.last_summary), (yours.created_at, Some(s1.created_at)), "a summary isn't a message of yours");
    assert_eq!(bs::since(&h.db, &q, s1.created_at + 120 * MIN).unwrap(), None, "two hours on, nothing moved: none");

    // 4 cards change column since: still none; the same card moving twice counts once
    let cards: Vec<String> = (1..=5).map(|n| h.card(&h.ht, "To do", &format!("Card {n}"))).collect();
    for c in &cards[..4] {
        h.move_to(c, "In progress");
    }
    h.move_to(&cards[0], "Testing");
    assert_eq!(bs::moved_since(&h.db, s1.created_at).unwrap(), 4);
    assert_eq!(bs::since(&h.db, &q, s1.created_at + 120 * MIN).unwrap(), None, "4 cards moved");
    // a hold or a new title isn't a move
    h.hold(&cards[4], "blocked");
    h.retitle(&cards[4], "Renamed");
    assert_eq!(bs::moved_since(&h.db, s1.created_at).unwrap(), 4);
    // the 5th: finishing (Done) is a move too; the next summary tells since the last one
    h.move_to(&cards[4], "Done");
    assert_eq!(bs::moved_since(&h.db, s1.created_at).unwrap(), 5);
    assert_eq!(bs::since(&h.db, &q, yours.created_at + 31 * MIN).unwrap(), Some(s1.created_at), "5 cards moved since the summary");
    assert_eq!(bs::since(&h.db, &q, yours.created_at + 29 * MIN).unwrap(), None, "and you still wrote less than 30 minutes ago");

    // a second summary: the count starts again from it
    let s2 = h.summary(&main, s1.created_at);
    let q = bs::quiet(&h.db, &main).unwrap();
    assert_eq!(q.last_summary, Some(s2.created_at));
    assert_eq!(bs::since(&h.db, &q, s2.created_at + 60 * MIN).unwrap(), None);

    // you write and go quiet again: a new one can come, since your message
    let again = h.say(&main, "Thanks");
    let q = bs::quiet(&h.db, &main).unwrap();
    assert_eq!(bs::since(&h.db, &q, again.created_at + 10 * MIN).unwrap(), None, "you wrote 10 minutes ago");
    assert_eq!(bs::since(&h.db, &q, again.created_at + 31 * MIN).unwrap(), Some(again.created_at));
}

/// What changed on the boards: a card changed column, a hold was set or taken off, or a card's run started or ended. A new
/// title, a new card, or a run of the Chief's (no card) isn't.
#[test]
fn changed_means_a_move_a_hold_set_or_taken_off_or_a_cards_run_that_started_or_ended() {
    let h = setup();
    let card = h.card(&h.ht, "To do", "Export invoices");
    let since = mark();
    assert!(!bs::changed_since(&h.db, since).unwrap(), "nothing yet");
    h.retitle(&card, "Export invoices as CSV");
    let _new = h.card(&h.ht, "To do", "A new card");
    assert!(!bs::changed_since(&h.db, since).unwrap(), "a new title or a new card isn't a change on the board");

    // a move
    h.move_to(&card, "In progress");
    assert!(bs::changed_since(&h.db, since).unwrap());
    assert!(!bs::changed_since(&h.db, mark()).unwrap(), "and only after it was made");

    // a hold set, and one taken off by you
    let t = mark();
    h.hold(&card, "blocked");
    assert!(bs::changed_since(&h.db, t).unwrap(), "a hold set");
    let t = mark();
    h.unhold(&card);
    assert!(bs::changed_since(&h.db, t).unwrap(), "a hold taken off");

    // a card's run that starts, then ends
    let t = mark();
    let run = runs::create(&h.db, &h.be, &card, "backend", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
    assert!(bs::changed_since(&h.db, t).unwrap(), "a run started");
    let t = mark();
    assert!(!bs::changed_since(&h.db, t).unwrap(), "a run that only works on");
    runs::finish(&h.db, &run, "succeeded", None, 0, 0, 0, None).unwrap();
    assert!(bs::changed_since(&h.db, t).unwrap(), "a run ended");

    // a run of no card (the Chief's chat or board check) isn't a change on the boards
    let t = mark();
    let s = ensure_seed(&h.db, "Jeffrey").unwrap();
    let chief = team::add_agent(&h.db, &h.you, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let check = gizai_core::board::create_run_in(&h.db, &chief, None, "S", "/tmp", "/tmp/c.jsonl", &[]).unwrap();
    gizai_core::board::finish_run(&h.db, &check, "succeeded", 0, 0, 0, None, Some("Looked.")).unwrap();
    assert!(!bs::changed_since(&h.db, t).unwrap(), "the Chief's own run");
}

/// The message, word for word as the card's contract: its text, and a meta of kind, since and projects with id, key, name,
/// color and rows of taskId, identifier, title, group, column and agent (null unless it runs). At most 5 projects; with more,
/// "more" names the others' keys.
#[test]
fn the_message_is_the_cards_contract_word_for_word() {
    let row = |n: usize, group: &str, agent: Option<&str>| Row { task_id: format!("t{n}"), identifier: format!("HT-{n}"), title: format!("Card {n}"),
        group: group.into(), column: "In progress".into(), agent: agent.map(String::from) };
    let project = |key: &str, rows: Vec<Row>| ProjectRows { id: format!("id-{key}"), key: key.into(), name: format!("Project {key}"),
        color: Some("#4f8cff".into()), rows };
    let since = 1_765_800_000_000;
    let s = Summary { since, projects: vec![project("HT", vec![row(1, "running", Some("Backend Agent")), row(2, "waiting", None)]),
                                            project("GA", vec![row(3, "held", None)])] };
    assert_eq!(s.rows(), 3);
    assert!(s.enough());
    assert_eq!(s.text(), format!("What moved on the boards since {}.", bs::clock(since)));
    assert_eq!(s.meta(), json!({"kind": "board_summary", "since": since, "projects": [
        {"id": "id-HT", "key": "HT", "name": "Project HT", "color": "#4f8cff", "rows": [
            {"taskId": "t1", "identifier": "HT-1", "title": "Card 1", "group": "running", "column": "In progress", "agent": "Backend Agent"},
            {"taskId": "t2", "identifier": "HT-2", "title": "Card 2", "group": "waiting", "column": "In progress", "agent": null}]},
        {"id": "id-GA", "key": "GA", "name": "Project GA", "color": "#4f8cff", "rows": [
            {"taskId": "t3", "identifier": "HT-3", "title": "Card 3", "group": "held", "column": "In progress", "agent": null}]}]}),
        "no more with 5 projects or fewer");
    assert!(bs::is_summary(Some(&s.meta())));
    assert!(!bs::is_summary(Some(&json!({"kind": "coordinator"}))));
    assert!(!bs::is_summary(None));

    // two rows aren't enough
    let two = Summary { since, projects: vec![project("HT", vec![row(1, "running", Some("A")), row(2, "finished", None)])] };
    assert!(!two.enough());

    // 7 projects: the first 5 in the meta, "more" with the other two keys; their rows still count
    let keys = ["AA", "BB", "CC", "DD", "EE", "FF", "GG"];
    let many = Summary { since, projects: keys.iter().enumerate().map(|(i, k)| project(k, vec![row(i, "held", None)])).collect() };
    assert_eq!(many.rows(), 7);
    let meta = many.meta();
    assert_eq!(meta["projects"].as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect::<Vec<_>>(), ["AA", "BB", "CC", "DD", "EE"]);
    assert_eq!(meta["more"], json!(["FF", "GG"]));
    let mut fields: Vec<&str> = meta.as_object().unwrap().keys().map(String::as_str).collect();
    fields.sort();
    assert_eq!(fields, ["kind", "more", "projects", "since"]);
    // a project without a colour gives null
    let plain = Summary { since, projects: vec![ProjectRows { color: None, ..project("HT", vec![row(1, "held", None)]) }] };
    assert_eq!(plain.meta()["projects"][0]["color"], Value::Null);
}

/// "HH:MM" on this computer's clock, as `date` says it (and the chat, in en-GB, shows a message's time).
#[cfg(target_os = "linux")]
#[test]
fn the_texts_time_is_local_hours_and_minutes() {
    for ms in [1_765_800_000_000_i64, 1_751_328_000_000, 1_765_843_140_000] {
        let out = std::process::Command::new("date").args(["-d", &format!("@{}", ms / 1000), "+%H:%M"]).output().unwrap();
        let want = String::from_utf8(out.stdout).unwrap().trim().to_string();
        assert_eq!(bs::clock(ms), want, "{ms}");
        assert_eq!(bs::text(ms), format!("What moved on the boards since {want}."));
    }
}

/// HT-11's hand-over looks whether the chat has a conversation: a summary alone isn't one.
#[test]
fn a_summary_alone_isnt_a_conversation() {
    let h = setup();
    let main = h.main_chat();
    assert!(!chat::has_conversation(&h.db, &main, None).unwrap());
    let s = h.summary(&main, ids::now_ms());
    assert!(!chat::has_conversation(&h.db, &main, None).unwrap(), "only a summary");
    let yours = h.say(&main, "Hi");
    assert!(chat::has_conversation(&h.db, &main, None).unwrap());
    assert!(!chat::has_conversation(&h.db, &main, Some(&yours.id)).unwrap(), "before your message: the summary only");
    let _ = s;
}
