//! HT-81 QA, in core: asks the user can act on.
//! - An ask may be about no card: it waits, takes no other's place, and none takes its place. An ask with cards still takes
//!   the place of an earlier run's ask on the same cards.
//! - `recommended` (1 for the first ready answer) is kept in the message's meta and given back by `item`; a number that names
//!   none of the ready answers (0, past the last, or with none) is refused with why, and nothing is asked.
//! - `close_item`: the one who asked closes its waiting ask, with why: it no longer waits (`dismissed_at`) and has `closed`
//!   `{by: its name, reason}`. Another's ask, one answered, dismissed or closed already, an unknown id or no reason: refused,
//!   and nothing changes.
//! - `waiting_items_of`: the asker's own asks that still wait, also a Coordinator's in its own thread, with their ids.
//! - `item` gives one ask, waiting or not: `answer` (the first line of your answer, at most 80 characters) once answered, sent
//!   or queued; `closed` after a close; both None while it waits; a dismissed one has `dismissed_at` and `closed` None.
//! - The instructions: a new Chief and a new Coordinator get the card's lines word for word; saved instructions that are the
//!   old template word for word get the new one once per database; edited ones stay.
use gizai_core::chat::{self, ChatItem, NewItem, NewMessage};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{coordinator, projects, seed, settings, tasks, team};
use serde_json::{Value, json};

/// The card's new Coordinator lines, word for word.
const COORDINATOR_END: &str = "- End every answer with a few lines for the user: what you did, with card identifiers. The cards, pull requests and your \
                               asks show beside it as blocks, so don't repeat their details.";
const COORDINATOR_ASK: &str = "- Ask what you need from the user with ask_you: one ask per decision, with a few ready answers and your recommendation marked \
                               (recommended). Don't write questions, or lists of what waits for the user, in your text. When an ask of yours no longer \
                               matters, close it with close_ask and say why.";
/// The Coordinator's line the two take the place of, word for word as the card has it.
const COORDINATOR_BEFORE: &str = "- End every answer with a few lines for the user: what you did, with card identifiers, and what waits for them. The cards \
                                  and pull requests show beside it as blocks, so don't repeat their details.";
/// The Chief's line, before and now, word for word as the card has them.
const CHIEF_BEFORE: &str = "- When you need a decision, ask the user with ask_you, with your recommendation. Releases and deploys stay the user's.";
const CHIEF_NOW: &str = "- When you need a decision, ask the user with ask_you: one ask per decision, with a few ready answers and your recommendation \
                         marked (recommended), not as a question in your text. When an ask of yours no longer matters, close it with close_ask and say \
                         why. Releases and deploys stay the user's.";

struct T {
    db: Db,
    you: String,
    /// The Chief (role lead, Chat on).
    chief: String,
    /// HT's Coordinator.
    coord: String,
    /// The main chat.
    main: String,
    /// HT's Coordinator's own thread.
    own: String,
    /// HT-1 and HT-2.
    cards: Vec<String>,
}

fn setup() -> T {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let coord = coordinator::ensure(&db, &s.you_id, &ht).unwrap().expect("HT's Coordinator");
    let own = coordinator::thread(&db, &s.you_id, &ht).unwrap();
    let cards = ["Export", "Import"].map(|title| tasks::create(&db, &s.you_id, TaskInput { project_id: ht.clone(), title: title.into(),
        ..Default::default() }).unwrap()).to_vec();
    let (main, _) = chat::main_thread(&db, &s.you_id, &chief).unwrap();
    T { db, you: s.you_id, chief, coord, main, own, cards }
}

fn tick() {
    // what waits is ordered by the millisecond
    std::thread::sleep(std::time::Duration::from_millis(3));
}

/// A question with `answers`, about `cards`, by `run`, with `recommended`.
fn ask(title: &str, cards: &[String], answers: &[&str], recommended: Option<i64>, run: Option<&str>) -> NewItem {
    NewItem { title: title.into(), kind: "question".into(), task_ids: cards.to_vec(), body_md: format!("{title}? I recommend the first."),
              answers: answers.iter().map(|a| a.to_string()).collect(), run_id: run.map(str::to_string), recommended, questions: vec![] }
}

impl T {
    fn chief_asks(&self, new: NewItem) -> ChatItem {
        tick();
        chat::add_item(&self.db, &self.chief, &self.main, &new).unwrap().item
    }
    fn coordinator_asks(&self, new: NewItem) -> ChatItem {
        tick();
        chat::add_item(&self.db, &self.coord, &self.own, &new).unwrap().item
    }
    /// The titles of the Chief's asks that wait, the newest first.
    fn waits(&self) -> Vec<String> {
        chat::waiting_items(&self.db).unwrap().into_iter().map(|i| i.ask.title).collect()
    }
    /// Your message in `thread` that answers `item`.
    fn answer(&self, thread: &str, item: &str, text: &str) {
        chat::add_message(&self.db, NewMessage { thread_id: thread.into(), role: "user".into(), author_id: Some(self.you.clone()),
            body_md: Some(text.into()), meta: Some(chat::answer_meta(item)), ..Default::default() }).unwrap();
    }
    /// The ask's row as it is in the database: (dismissed_at, answered_at, meta_json), to see that nothing changed.
    fn row(&self, id: &str) -> (Option<i64>, Option<i64>, Option<String>) {
        self.db.read(|c| Ok(c.query_row("SELECT dismissed_at, answered_at, meta_json FROM chat_messages WHERE id=?1", [id],
                                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)).unwrap()
    }
    /// A run of `agent`'s, as a board check makes one.
    fn run(&self, agent: &str) -> String {
        gizai_core::board::create_run(&self.db, agent, "S", "/tmp", "/tmp/c.jsonl", &[]).unwrap()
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
}

fn err(r: gizai_core::Result<impl std::fmt::Debug>) -> String {
    r.expect_err("refused").to_string()
}

// ---- an ask about no card ----

#[test]
fn an_ask_about_no_card_waits_and_takes_no_others_place_and_none_takes_its_place() {
    let t = setup();
    let [r1, r2, r3, r4] = [(); 4].map(|_| t.run(&t.chief));
    let first = t.chief_asks(ask("Release on Friday", &[], &[], None, Some(&r1)));
    assert!(first.ask.waiting && first.ask.task_ids.is_empty() && first.ask.tasks.is_empty(), "{first:?}");
    assert_eq!(first.thread_id, t.main);
    // a second about no card, from another run: both wait
    let second = t.chief_asks(ask("Which logo", &[], &[], None, Some(&r2)));
    assert_eq!(t.waits(), vec!["Which logo", "Release on Friday"]);
    // an ask about HT-1 takes no place of theirs, and they take none of its
    let card = t.chief_asks(ask("HT-1 format", &t.cards[..1], &[], None, Some(&r3)));
    assert_eq!(t.waits(), vec!["HT-1 format", "Which logo", "Release on Friday"]);
    // one about no card from a later run takes HT-1's ask's place neither
    let added = chat::add_item(&t.db, &t.chief, &t.main, &ask("Anything else", &[], &[], None, Some(&r4))).unwrap();
    assert!(added.replaced.is_empty(), "{:?}", added.replaced);
    for id in [&first.id, &second.id, &card.id] {
        assert!(chat::item(&t.db, id).unwrap().ask.waiting, "{id} still waits");
    }
}

#[test]
fn an_ask_with_cards_still_takes_the_place_of_an_earlier_runs_ask_on_the_same_cards() {
    let t = setup();
    let [r1, r2] = [(); 2].map(|_| t.run(&t.chief));
    let none = t.chief_asks(ask("No card", &[], &[], None, Some(&r1)));
    let before = t.chief_asks(ask("HT-1 format", &t.cards[..1], &[], None, Some(&r1)));
    let added = chat::add_item(&t.db, &t.chief, &t.main, &ask("HT-1 and HT-2", &t.cards, &[], None, Some(&r2))).unwrap();
    assert_eq!(added.replaced.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec![before.id.as_str()]);
    assert_eq!(t.waits(), vec!["HT-1 and HT-2", "No card"]);
    let gone = chat::item(&t.db, &before.id).unwrap();
    assert!(!gone.ask.waiting && gone.ask.dismissed_at.is_some() && gone.ask.closed.is_none(), "{gone:?}");
    assert!(chat::item(&t.db, &none.id).unwrap().ask.waiting);
}

// ---- recommended ----

#[test]
fn recommended_is_kept_in_the_meta_beside_the_title_and_given_back() {
    let t = setup();
    let asked = t.chief_asks(ask("Format", &t.cards[..1], &["CSV", "JSON", "XML"], Some(2), None));
    assert_eq!(asked.ask.recommended, Some(2));
    assert_eq!(chat::item(&t.db, &asked.id).unwrap().ask.recommended, Some(2));
    assert_eq!(chat::waiting_items(&t.db).unwrap()[0].ask.recommended, Some(2));
    // in the ask message's meta, beside its title
    let meta: Value = serde_json::from_str(&t.row(&asked.id).2.unwrap()).unwrap();
    assert_eq!(meta["title"], "Format");
    assert_eq!(meta["recommended"], 2);
    // and in its JSON, as the app reads it
    let v = serde_json::to_value(chat::item(&t.db, &asked.id).unwrap()).unwrap();
    assert_eq!((v["recommended"].clone(), v["closed"].clone(), v["answer"].clone()), (json!(2), Value::Null, Value::Null), "{v}");
    // without it: None, and null in the JSON
    let plain = t.chief_asks(ask("Plain", &[], &["Yes", "No"], None, None));
    assert_eq!(plain.ask.recommended, None);
    assert_eq!(serde_json::to_value(chat::item(&t.db, &plain.id).unwrap()).unwrap()["recommended"], Value::Null);
}

#[test]
fn recommended_counts_the_ready_answers_as_given_and_names_the_one_kept() {
    let t = setup();
    // the third given is the second kept: an empty one goes
    let asked = t.chief_asks(ask("Format", &[], &["CSV", " ", "JSON"], Some(3), None));
    assert_eq!(asked.ask.answers, vec!["CSV", "JSON"]);
    assert_eq!(asked.ask.recommended, Some(2), "JSON, the second ready answer kept");
}

#[test]
fn a_recommended_that_names_none_of_the_ready_answers_is_refused_with_why_and_nothing_is_asked() {
    let t = setup();
    let said = chat::messages(&t.db, &t.main).unwrap().len();
    for (n, answers) in [(0, vec!["CSV", "JSON", "XML"]), (4, vec!["CSV", "JSON", "XML"]), (-1, vec!["CSV"]), (1, vec![])] {
        let why = err(chat::add_item(&t.db, &t.chief, &t.main, &ask("Format", &t.cards[..1], &answers, Some(n), None)));
        assert!(why.contains(&format!("recommended is {n}, but")) && why.contains("Nothing was asked."), "{n}: {why}");
    }
    let why = err(chat::add_item(&t.db, &t.chief, &t.main, &ask("Format", &[], &["CSV", "JSON", "XML"], Some(4), None)));
    assert!(why.contains("names none of the 3 ready answers"), "{why}");
    assert_eq!(chat::messages(&t.db, &t.main).unwrap().len(), said, "nothing was asked");
    assert!(t.waits().is_empty());
}

#[test]
fn a_refused_recommended_takes_no_others_place() {
    let t = setup();
    let [r1, r2] = [(); 2].map(|_| t.run(&t.chief));
    let before = t.chief_asks(ask("HT-1 format", &t.cards[..1], &[], None, Some(&r1)));
    err(chat::add_item(&t.db, &t.chief, &t.main, &ask("HT-1 again", &t.cards[..1], &["CSV"], Some(2), Some(&r2))));
    assert!(chat::item(&t.db, &before.id).unwrap().ask.waiting, "the earlier ask still waits");
}

// ---- close_item ----

#[test]
fn the_one_who_asked_closes_its_waiting_ask_with_why() {
    let t = setup();
    let asked = t.coordinator_asks(ask("Merge HT-76", &[], &["Merge", "Wait"], Some(1), None));
    assert_eq!(chat::waiting_items_of(&t.db, &t.coord).unwrap().len(), 1);
    let closed = chat::close_item(&t.db, &t.coord, &asked.id, "  You merged HT-76,\n so this no longer matters ").unwrap();
    assert_eq!(closed.id, asked.id);
    assert!(!closed.ask.waiting && closed.ask.dismissed_at.is_some() && closed.ask.answered_at.is_none(), "{closed:?}");
    assert_eq!(closed.ask.closed, Some(chat::Closed { by: "HT Coordinator".into(), reason: "You merged HT-76, so this no longer matters".into() }));
    assert_eq!(closed.ask.recommended, Some(1), "it keeps its recommendation");
    // chat_item gives the same
    let again = chat::item(&t.db, &asked.id).unwrap();
    assert_eq!(again.ask.closed, closed.ask.closed);
    let v = serde_json::to_value(&again).unwrap();
    assert_eq!(v["closed"], json!({"by": "HT Coordinator", "reason": "You merged HT-76, so this no longer matters"}), "{v}");
    assert!(v["dismissedAt"].is_i64() && v["answer"].is_null(), "{v}");
    // in the meta, beside its title, with no migration
    let meta: Value = serde_json::from_str(&t.row(&asked.id).2.unwrap()).unwrap();
    assert_eq!(meta["title"], "Merge HT-76");
    assert_eq!(meta["closed"]["reason"], "You merged HT-76, so this no longer matters");
    // it waits no longer
    assert!(chat::waiting_items_of(&t.db, &t.coord).unwrap().is_empty());
    assert!(chat::coordinator_items(&t.db).unwrap().is_empty());
}

#[test]
fn the_chief_closes_its_own_ask_in_the_main_chat() {
    let t = setup();
    let asked = t.chief_asks(ask("Release", &[], &[], None, None));
    let closed = chat::close_item(&t.db, &t.chief, &asked.id, "The release went out").unwrap();
    assert_eq!(closed.ask.closed.as_ref().map(|c| c.by.as_str()), Some("Chief"));
    assert!(t.waits().is_empty());
}

#[test]
fn anothers_ask_is_refused_with_why_and_nothing_changes() {
    let t = setup();
    let chiefs = t.chief_asks(ask("Release", &[], &[], None, None));
    let coords = t.coordinator_asks(ask("Format", &[], &[], None, None));
    let (a, b) = (t.row(&chiefs.id), t.row(&coords.id));
    let why = err(chat::close_item(&t.db, &t.coord, &chiefs.id, "Not needed"));
    assert!(why.contains("That ask is Chief's: only the one who asked closes it. Nothing changed."), "{why}");
    let why = err(chat::close_item(&t.db, &t.chief, &coords.id, "Not needed"));
    assert!(why.contains("That ask is HT Coordinator's: only the one who asked closes it. Nothing changed."), "{why}");
    // you, too, dismiss it rather than close it
    let why = err(chat::close_item(&t.db, &t.you, &coords.id, "Not needed"));
    assert!(why.contains("only the one who asked closes it"), "{why}");
    assert_eq!((t.row(&chiefs.id), t.row(&coords.id)), (a, b), "nothing changed");
    assert!(chat::item(&t.db, &chiefs.id).unwrap().ask.waiting && chat::item(&t.db, &coords.id).unwrap().ask.waiting);
}

#[test]
fn an_ask_that_no_longer_waits_is_refused_with_why_and_nothing_changes() {
    let t = setup();
    // answered
    let answered = t.coordinator_asks(ask("Answered", &[], &["CSV"], None, None));
    t.answer(&t.own, &answered.id, "CSV");
    // dismissed by you
    let dismissed = t.coordinator_asks(ask("Dismissed", &[], &[], None, None));
    chat::dismiss_item(&t.db, &t.you, &dismissed.id).unwrap();
    // closed already
    let closed = t.coordinator_asks(ask("Closed", &[], &[], None, None));
    chat::close_item(&t.db, &t.coord, &closed.id, "First reason").unwrap();
    // replaced by a newer ask on its card
    let [r1, r2] = [(); 2].map(|_| t.run(&t.coord));
    let replaced = t.coordinator_asks(ask("Replaced", &t.cards[..1], &[], None, Some(&r1)));
    t.coordinator_asks(ask("Newer", &t.cards[..1], &[], None, Some(&r2)));
    for (id, why) in [(&answered.id, "the user answered it"), (&dismissed.id, "the user dismissed it"), (&closed.id, "you closed it already"),
                      (&replaced.id, "a newer ask about its cards took its place")] {
        let before = t.row(id);
        let said = err(chat::close_item(&t.db, &t.coord, id, "Second reason"));
        assert!(said.contains("That ask no longer waits") && said.contains(why) && said.contains("Nothing changed."), "{said}");
        assert_eq!(t.row(id), before, "nothing changed");
    }
    assert_eq!(chat::item(&t.db, &closed.id).unwrap().ask.closed.unwrap().reason, "First reason");
    assert!(chat::item(&t.db, &dismissed.id).unwrap().ask.closed.is_none());
}

#[test]
fn an_unknown_ask_or_no_reason_is_refused_and_nothing_changes() {
    let t = setup();
    let asked = t.chief_asks(ask("Release", &[], &[], None, None));
    let before = t.row(&asked.id);
    let why = err(chat::close_item(&t.db, &t.chief, "no-such-ask", "Gone"));
    assert!(why.contains("There is no ask no-such-ask") && why.contains("Nothing changed."), "{why}");
    let why = err(chat::close_item(&t.db, &t.chief, &asked.id, "  \n "));
    assert!(why.contains("reason") && why.contains("Nothing changed."), "{why}");
    assert_eq!(t.row(&asked.id), before);
    // a message that asks nothing is no ask
    let plain = chat::add_message(&t.db, NewMessage { thread_id: t.main.clone(), role: "agent".into(), author_id: Some(t.chief.clone()),
        body_md: Some("Hello".into()), ..Default::default() }).unwrap();
    let why = err(chat::close_item(&t.db, &t.chief, &plain.id, "Gone"));
    assert!(why.contains(&format!("There is no ask {}", plain.id)), "{why}");
}

// ---- waiting_items_of ----

#[test]
fn the_askers_own_waiting_asks_are_listed_with_their_ids_wherever_it_asked() {
    let t = setup();
    let a = t.coordinator_asks(ask("First", &[], &[], None, None));
    let b = t.coordinator_asks(ask("Second", &t.cards[..1], &[], None, None));
    let gone = t.coordinator_asks(ask("Answered", &[], &[], None, None));
    t.answer(&t.own, &gone.id, "Yes");
    let chiefs = t.chief_asks(ask("The Chief's", &[], &[], None, None));
    let mine: Vec<(String, String)> = chat::waiting_items_of(&t.db, &t.coord).unwrap().into_iter().map(|i| (i.id, i.thread_id)).collect();
    assert_eq!(mine, vec![(b.id.clone(), t.own.clone()), (a.id.clone(), t.own.clone())], "the newest first, in its own thread");
    let chief: Vec<String> = chat::waiting_items_of(&t.db, &t.chief).unwrap().into_iter().map(|i| i.id).collect();
    assert_eq!(chief, vec![chiefs.id]);
    // the main chat's list still leaves the Coordinator's out
    assert_eq!(t.waits(), vec!["The Chief's"]);
}

// ---- item: answer, closed ----

#[test]
fn item_gives_the_first_line_of_your_answer_once_answered_and_none_while_it_waits() {
    let t = setup();
    let ready = t.chief_asks(ask("Format", &[], &["Use CSV", "Use JSON"], Some(1), None));
    let waiting = chat::item(&t.db, &ready.id).unwrap();
    assert_eq!((waiting.answer.clone(), waiting.ask.closed.clone()), (None, None), "both None while it waits");
    // a ready answer, sent as written
    t.answer(&t.main, &ready.id, "Use JSON");
    let it = chat::item(&t.db, &ready.id).unwrap();
    assert!(!it.ask.waiting && it.ask.answered_at.is_some());
    assert_eq!(it.answer.as_deref(), Some("Use JSON"));
    assert!(it.ask.closed.is_none());
    // a typed answer: its first line with words in it, trimmed
    let typed = t.chief_asks(ask("Release", &[], &[], None, None));
    t.answer(&t.main, &typed.id, "\n\n   Not this week:  \nthe docs aren't ready.\n");
    assert_eq!(chat::item(&t.db, &typed.id).unwrap().answer.as_deref(), Some("Not this week:"));
    // a long first line: at most 80 characters, ending in …
    let long = t.chief_asks(ask("Long", &[], &[], None, None));
    let line = "word ".repeat(40);
    t.answer(&t.main, &long.id, &line);
    let got = chat::item(&t.db, &long.id).unwrap().answer.unwrap();
    assert!(got.chars().count() <= 80 && got.ends_with('…'), "{got}");
    assert!(line.starts_with(got.trim_end_matches('…')), "{got}");
    // the list of what waits has none
    assert!(chat::waiting_items(&t.db).unwrap().iter().all(|i| i.answer.is_none()));
}

#[test]
fn a_ready_answer_of_80_characters_is_given_back_whole() {
    let t = setup();
    let answer = "a".repeat(80);
    let asked = t.chief_asks(ask("Format", &[], &[&answer], Some(1), None));
    assert_eq!(asked.ask.answers, vec![answer.clone()], "80 characters is a ready answer");
    t.answer(&t.main, &asked.id, &answer);
    assert_eq!(chat::item(&t.db, &asked.id).unwrap().answer, Some(answer), "it fits in 80 characters");
}

#[test]
fn a_typed_answer_of_81_characters_is_cut_to_80_ending_in_an_ellipsis() {
    let t = setup();
    let asked = t.chief_asks(ask("Release", &[], &[], None, None));
    let line = format!("{}b", "a".repeat(80));
    t.answer(&t.main, &asked.id, &line);
    let got = chat::item(&t.db, &asked.id).unwrap().answer.unwrap();
    assert_eq!(got, format!("{}…", "a".repeat(79)), "one character over 80 is cut");
    assert_eq!(got.chars().count(), 80);
}

#[test]
fn item_gives_your_answer_that_waits_in_the_queue_and_one_to_a_coordinators_ask() {
    let t = setup();
    // queued in the main chat
    let asked = t.chief_asks(ask("Format", &[], &["CSV", "JSON"], None, None));
    chat::enqueue_with_meta(&t.db, &t.you, &t.main, "CSV", &[], Some(&chat::answer_meta(&asked.id))).unwrap();
    assert_eq!(chat::item(&t.db, &asked.id).unwrap().answer.as_deref(), Some("CSV"));
    // a Coordinator's, answered in its own thread
    let coords = t.coordinator_asks(ask("Wait for Monday", &[], &["Yes", "No"], Some(2), None));
    t.answer(&t.own, &coords.id, "No");
    let it = chat::item(&t.db, &coords.id).unwrap();
    assert_eq!((it.answer.as_deref(), it.ask.recommended), (Some("No"), Some(2)));
}

#[test]
fn a_dismissed_ask_has_dismissed_at_and_no_closed_and_a_closed_one_both() {
    let t = setup();
    let dismissed = t.chief_asks(ask("Dismissed", &[], &[], None, None));
    let it = chat::dismiss_item(&t.db, &t.you, &dismissed.id).unwrap();
    assert!(it.ask.dismissed_at.is_some() && it.ask.closed.is_none() && it.answer.is_none(), "{it:?}");
    let closed = t.chief_asks(ask("Closed", &[], &[], None, None));
    let it = chat::close_item(&t.db, &t.chief, &closed.id, "No longer needed").unwrap();
    assert!(it.ask.dismissed_at.is_some() && it.ask.closed.is_some() && it.answer.is_none(), "{it:?}");
    // you dismissing a closed one changes nothing
    let again = chat::dismiss_item(&t.db, &t.you, &closed.id).unwrap();
    assert_eq!(again.ask.closed, it.ask.closed);
}

// ---- the instructions ----

#[test]
fn a_new_chief_and_a_new_coordinator_get_the_cards_lines_word_for_word() {
    let t = setup();
    let coord = t.instructions(&t.coord).expect("a new Coordinator's instructions are saved");
    let lines: Vec<&str> = coord.lines().collect();
    let end = lines.iter().position(|l| *l == COORDINATOR_END).unwrap_or_else(|| panic!("{coord}"));
    assert_eq!(lines[end + 1], COORDINATOR_ASK, "the two lines, one after the other");
    assert!(!coord.contains(COORDINATOR_BEFORE) && !coord.contains("what waits for them"), "{coord}");
    assert_eq!(coord, seed::role_template("coordinator"));
    let chief = t.instructions(&t.chief).expect("a new Chief's instructions are saved");
    assert!(chief.lines().any(|l| l == CHIEF_NOW), "{chief}");
    assert!(!chief.contains(CHIEF_BEFORE), "{chief}");
    assert_eq!(chief, seed::role_template("lead"));
}

/// The role's template from before HT-81, word for word: the template now with the card's old lines back. HT-89: a
/// Coordinator's had its line about notes in Memory then too. HT-90: and a Chief's its line about Memory from before.
fn before(role: &str) -> String {
    let now = seed::role_template(role);
    let old = match role {
        "lead" => now.replacen(&format!("{CHIEF_NOW}\n"), &format!("{CHIEF_BEFORE}\n"), 1)
            .replacen(seed::CHIEF_MEMORY, seed::CHIEF_MEMORY_BEFORE, 1),
        _ => now.replacen(&format!("{COORDINATOR_END}\n{COORDINATOR_ASK}\n"), &format!("{COORDINATOR_BEFORE}\n"), 1)
            .replacen(seed::COORDINATOR_DECISIONS, seed::COORDINATOR_NOTES_BEFORE, 1),
    };
    assert_ne!(old, now, "{role}'s template has the card's lines");
    old
}

#[test]
fn the_old_template_word_for_word_gets_the_new_one_once_and_an_edited_text_stays() {
    let t = setup();
    let s_team = team::list(&t.db).unwrap()[0].id.clone();
    let ga = projects::create(&t.db, &t.you, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let ga_coord = coordinator::ensure(&t.db, &t.you, &ga).unwrap().unwrap();
    let edited_chief = team::add_agent(&t.db, &t.you, &s_team, AgentInput { name: "Other Chief".into(), role_key: "lead".into(), ..Default::default() }).unwrap();
    let builder = team::add_agent(&t.db, &t.you, &s_team, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    // the Chief and HT's Coordinator have the old template word for word (with a blank line at the end, which doesn't count);
    // GA's Coordinator and the other Chief an edited one; a builder the Chief's old text, which isn't its role's
    t.save_instructions(&t.chief, &format!("{}\n\n", before("lead")));
    t.save_instructions(&t.coord, &before("coordinator"));
    let edited = before("coordinator").replace("Read the project's code", "Read the project's code carefully");
    t.save_instructions(&ga_coord, &edited);
    let edited_lead = format!("{}\nAlso: be brief.\n", before("lead"));
    t.save_instructions(&edited_chief, &edited_lead);
    t.save_instructions(&builder, &before("lead"));

    assert_eq!(seed::asks_in_instructions(&t.db, &t.you).unwrap(), 2);
    assert_eq!(t.instructions(&t.chief), Some(seed::role_template("lead")));
    assert_eq!(t.instructions(&t.coord), Some(seed::role_template("coordinator")));
    assert_eq!(t.instructions(&ga_coord), Some(edited.clone()), "an edited text stays");
    assert_eq!(t.instructions(&edited_chief), Some(edited_lead.clone()));
    assert_eq!(t.instructions(&builder), Some(before("lead")), "not its role's template");
    let mark: Option<Value> = settings::get(&t.db, "asks_in_instructions").unwrap();
    assert!(mark.is_some_and(|m| m["changed"] == 2), "kept once per database");

    // once: the old template saved again later stays
    t.save_instructions(&t.chief, &before("lead"));
    assert_eq!(seed::asks_in_instructions(&t.db, &t.you).unwrap(), 0);
    assert_eq!(t.instructions(&t.chief), Some(before("lead")));
}

#[test]
fn a_database_with_nothing_to_change_is_marked_done_too() {
    let t = setup();
    assert_eq!(seed::asks_in_instructions(&t.db, &t.you).unwrap(), 0, "a new Chief and Coordinator have the new lines already");
    assert!(settings::get::<Value>(&t.db, "asks_in_instructions").unwrap().is_some());
    t.save_instructions(&t.coord, &before("coordinator"));
    assert_eq!(seed::asks_in_instructions(&t.db, &t.you).unwrap(), 0);
    assert_eq!(t.instructions(&t.coord), Some(before("coordinator")));
}
