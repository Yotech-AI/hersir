//! Chief questions (Remi, 2026-12-21; tickets/chief-questions.md): an ask's ready answers may have a line under them and a
//! preview, it may take more than one pick, and one ask may hold two to four questions. They are kept in the message's meta
//! beside `recommended`, with no migration: `answers_json` keeps the first question's labels, so an older Hersir shows plain
//! answers. A plain ask is kept and read as before, with no `questions`. What doesn't fit is refused with why, and nothing is
//! asked.
use gizai_core::chat::{self, Answer, NewItem, Question};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{seed, team};
use serde_json::{Value, json};

struct T {
    db: Db,
    chief: String,
    main: String,
}

fn setup() -> T {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let (main, _) = chat::main_thread(&db, &s.you_id, &chief).unwrap();
    T { db, chief, main }
}

fn a(label: &str, description: Option<&str>, preview: Option<&str>) -> Answer {
    Answer { label: label.into(), description: description.map(str::to_string), preview: preview.map(str::to_string) }
}

fn q(question: &str, answers: Vec<Answer>, recommended: Option<i64>, multiple: bool) -> Question {
    Question { question: question.into(), answers, recommended, multiple }
}

fn asking(questions: Vec<Question>) -> NewItem {
    NewItem { title: "Pick the database".into(), kind: "question".into(), body_md: "Which one?".into(), questions, ..Default::default() }
}

impl T {
    fn messages(&self) -> i64 {
        self.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_messages", [], |r| r.get::<_, i64>(0))?)).unwrap()
    }
    /// The message's meta and answers_json as kept.
    fn kept(&self, id: &str) -> (Value, Value) {
        let (meta, answers): (String, String) = self.db.read(|c| Ok(c.query_row("SELECT meta_json, answers_json FROM chat_messages WHERE id=?1", [id],
            |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
        (serde_json::from_str(&meta).unwrap(), serde_json::from_str(&answers).unwrap())
    }
}

#[test]
fn lines_under_answers_previews_and_several_picks_are_kept_and_read_back() {
    let t = setup();
    let sql = "```sql\nselect 1;\n```";
    let new = asking(vec![q("", vec![a("Postgres", Some("Runs beside the app,   one server"), Some(sql)), a(" SQLite ", Some("One file"), Some("  "))],
                            Some(1), true)]);
    let item = chat::add_item(&t.db, &t.chief, &t.main, &new).unwrap().item;
    let want = vec![q("", vec![a("Postgres", Some("Runs beside the app, one server"), Some(sql)), a("SQLite", Some("One file"), None)], Some(1), true)];
    assert_eq!(item.ask.questions, want);
    assert_eq!(item.ask.answers, ["Postgres", "SQLite"]);
    assert_eq!(item.ask.recommended, Some(1));
    // read back, by its id and among what waits
    assert_eq!(chat::item(&t.db, &item.id).unwrap().ask.questions, want);
    assert_eq!(chat::waiting_items(&t.db).unwrap()[0].ask.questions, want);
    // its JSON: an answer without a preview has no preview
    let v = serde_json::to_value(&item).unwrap();
    assert_eq!(v["questions"], json!([{"question": "", "recommended": 1, "multiple": true, "answers": [
        {"label": "Postgres", "description": "Runs beside the app, one server", "preview": sql},
        {"label": "SQLite", "description": "One file"}]}]));
    // kept in the meta beside recommended; answers_json has the labels, as an older Hersir reads them
    let (meta, answers) = t.kept(&item.id);
    assert_eq!(meta["recommended"], 1);
    assert_eq!(meta["questions"], v["questions"]);
    assert_eq!(answers, json!(["Postgres", "SQLite"]));
}

#[test]
fn two_to_four_questions_are_kept_and_the_first_ones_labels_are_its_answers() {
    let t = setup();
    let new = asking(vec![
        q("Which database?", vec![a("Postgres", None, None), a("SQLite", None, None)], None, false),
        q("Where does it run?", vec![a("Fly", None, None), a("Hetzner", None, None), a("Your own server", None, None)], Some(2), false),
    ]);
    let item = chat::add_item(&t.db, &t.chief, &t.main, &new).unwrap().item;
    assert_eq!(item.ask.questions.len(), 2);
    assert_eq!(item.ask.questions[1].question, "Where does it run?");
    assert_eq!(item.ask.questions[1].recommended, Some(2));
    assert_eq!(item.ask.answers, ["Postgres", "SQLite"]);
    assert_eq!(item.ask.recommended, None);
    assert_eq!(chat::item(&t.db, &item.id).unwrap().ask.questions, item.ask.questions);
}

#[test]
fn a_plain_ask_has_no_questions_and_is_kept_as_before() {
    let t = setup();
    let new = NewItem { answers: vec!["Yes".into(), "No".into()], recommended: Some(1), ..asking(vec![]) };
    let item = chat::add_item(&t.db, &t.chief, &t.main, &new).unwrap().item;
    assert!(item.ask.questions.is_empty());
    assert!(serde_json::to_value(&item).unwrap().get("questions").is_none());
    let (meta, answers) = t.kept(&item.id);
    assert!(meta.get("questions").is_none(), "{meta}");
    assert_eq!(answers, json!(["Yes", "No"]));
}

#[test]
fn what_doesnt_fit_is_refused_with_why_and_nothing_is_asked() {
    let t = setup();
    let two = || vec![a("Yes", None, None), a("No", None, None)];
    let long = |n: usize| "x".repeat(n);
    let cases: Vec<(NewItem, &str)> = vec![
        (asking(vec![q("", vec![a("Yes", Some(&long(161)), None), a("No", None, None)], None, false)]), "a description is at most 160 characters"),
        (asking(vec![q("", vec![a("Yes", None, Some(&long(2_001))), a("No", None, None)], None, false)]), "a preview is at most 2000 characters"),
        (asking((0..5).map(|i| q(&format!("Q{i}?"), two(), None, false)).collect()), "ask at most 4 questions at once, not 5"),
        (asking(vec![q("First?", two(), None, false), q(" ", two(), None, false)]), "question 2 needs its question"),
        (asking(vec![q("First?", two(), None, false), q("Second?", vec![a("Yes", None, None)], None, false)]), "question 2 needs two or three ready answers"),
        (asking(vec![q("", vec![a("Yes", None, None)], None, true)]), "needs at least two ready answers"),
        (asking(vec![q(&long(201), two(), None, false)]), "the question is at most 200 characters"),
        (asking(vec![q("", vec![a("A", None, None), a("B", None, None), a("C", None, None), a("D", None, None)], None, false)]), "give at most 3 ready answers, not 4"),
        (asking(vec![q("", two(), Some(3), false)]), "recommended is 3, but that names none of the 2 ready answers"),
        (NewItem { answers: vec!["Yes".into()], ..asking(vec![q("", two(), None, false)]) }, "not both"),
    ];
    let before = t.messages();
    for (new, why) in cases {
        let e = chat::add_item(&t.db, &t.chief, &t.main, &new).unwrap_err().to_string();
        assert!(e.contains(why), "{why:?} not in {e:?}");
    }
    assert_eq!(t.messages(), before);
}
