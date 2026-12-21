//! Chief questions (Remi, 2026-12-21; tickets/chief-questions.md) through ask_you, as the Chief calls it: an answer may be an
//! object with its label, a line under it (description) and a preview; `multiple` lets the user pick more than one; `questions`
//! holds two to four questions in one ask. The result's item, chat_item and waiting() carry them as `questions`. A plain ask,
//! with answers as strings, comes back as before, without `questions`. Both `questions` and `answers`: refused, nothing asked.
use gizai_core::model::*;
use gizai_core::{chat, team};
use gizai_lib::{AppState, chat as app_chat, tools, waiting};
use serde_json::{Value, json};

struct T {
    st: AppState,
    chief: String,
    _dir: tempfile::TempDir,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    app_chat::main_chat(&st).unwrap();
    T { st, chief, _dir: dir }
}

impl T {
    async fn ask(&self, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.chief, "ask_you", args).await
    }
    fn entry(&self, id: &str) -> Value {
        let all = waiting::entries(&self.st, true).unwrap();
        serde_json::to_value(all.into_iter().find(|w| w.id == id).expect("its entry under Waiting for you")).unwrap()
    }
    fn messages(&self) -> i64 {
        self.st.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_messages", [], |r| r.get::<_, i64>(0))?)).unwrap()
    }
}

fn base(extra: Value) -> Value {
    let mut v = json!({"title": "Pick the database", "kind": "question", "body_md": "Which one? I recommend Postgres."});
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    v
}

#[test]
fn its_schema_takes_answers_as_objects_multiple_and_questions() {
    let catalog = tools::catalog();
    let ask = catalog.iter().find(|t| t.name == "ask_you").unwrap();
    let p = &ask.input_schema["properties"];
    let answer = &p["answers"]["items"];
    assert_eq!(answer["type"], "object");
    assert_eq!(answer["required"], json!(["label"]));
    for k in ["label", "description", "preview"] {
        assert_eq!(answer["properties"][k]["type"], "string", "{k}");
    }
    assert_eq!(p["multiple"]["type"], "boolean");
    let question = &p["questions"]["items"];
    assert_eq!(question["required"], json!(["question", "answers"]));
    assert_eq!(question["properties"]["answers"]["items"], *answer);
    assert_eq!(question["properties"]["recommended"]["type"], "integer");
    assert_eq!(question["properties"]["multiple"]["type"], "boolean");
    let words = p["answers"]["description"].as_str().unwrap();
    assert!(words.contains("a few words (at most 80 characters)") && words.contains("description") && words.contains("preview"), "{words}");
    assert!(p["questions"]["description"].as_str().unwrap().contains("two to four questions"));
    assert_eq!(ask.input_schema["required"], json!(["title", "kind", "body_md"]));
}

#[tokio::test]
async fn answers_with_a_line_under_them_a_preview_and_several_picks_come_back_everywhere() {
    let t = setup();
    let v = t.ask(base(json!({"multiple": true, "recommended": 1, "answers": [
        {"label": "Postgres", "description": "Runs beside the app", "preview": "```sql\nselect 1;\n```"},
        {"label": "SQLite", "description": "One file"}, "MySQL"]}))).await.unwrap();
    let want = json!([{"question": "", "recommended": 1, "multiple": true, "answers": [
        {"label": "Postgres", "description": "Runs beside the app", "preview": "```sql\nselect 1;\n```"},
        {"label": "SQLite", "description": "One file"}, {"label": "MySQL"}]}]);
    assert_eq!(v["item"]["questions"], want);
    assert_eq!(v["item"]["answers"], json!(["Postgres", "SQLite", "MySQL"]));
    assert_eq!(v["item"]["recommended"], 1);
    let id = v["item"]["id"].as_str().unwrap();
    assert_eq!(serde_json::to_value(chat::item(&t.st.db, id).unwrap()).unwrap()["questions"], want);
    let entry = t.entry(id);
    assert_eq!(entry["questions"], want);
    assert_eq!(entry["answers"], json!(["Postgres", "SQLite", "MySQL"]));
}

#[tokio::test]
async fn a_plain_ask_comes_back_as_before_also_with_its_answers_written_in_a_string() {
    let t = setup();
    let v = t.ask(base(json!({"answers": ["Postgres", "SQLite"], "recommended": 2}))).await.unwrap();
    assert!(v["item"].get("questions").is_none(), "{v}");
    let id = v["item"]["id"].as_str().unwrap();
    assert!(t.entry(id).get("questions").is_none());
    // a CLI that writes the array in a string: objects too
    let v = t.ask(base(json!({"answers": "[{\"label\": \"Postgres\", \"description\": \"Runs beside the app\"}, \"SQLite\"]"}))).await.unwrap();
    assert_eq!(v["item"]["questions"][0]["answers"], json!([{"label": "Postgres", "description": "Runs beside the app"}, {"label": "SQLite"}]));
}

#[tokio::test]
async fn several_picks_of_plain_answers_are_kept_as_a_question() {
    let t = setup();
    let v = t.ask(base(json!({"answers": ["Import", "Export"], "multiple": true}))).await.unwrap();
    assert_eq!(v["item"]["questions"], json!([{"question": "", "recommended": null, "multiple": true, "answers": [{"label": "Import"}, {"label": "Export"}]}]));
    assert_eq!(v["item"]["answers"], json!(["Import", "Export"]));
}

#[tokio::test]
async fn two_questions_in_one_ask() {
    let t = setup();
    let v = t.ask(base(json!({"questions": [
        {"question": "Which database?", "answers": ["Postgres", {"label": "SQLite", "description": "One file"}], "recommended": 1},
        {"question": "Which jobs run first?", "answers": ["Import", "Export", "Mail"], "multiple": true}]}))).await.unwrap();
    let qs = &v["item"]["questions"];
    assert_eq!(qs.as_array().unwrap().len(), 2);
    assert_eq!(qs[0]["question"], "Which database?");
    assert_eq!(qs[1]["multiple"], true);
    assert_eq!(qs[1]["recommended"], Value::Null);
    assert_eq!(v["item"]["answers"], json!(["Postgres", "SQLite"]));
    assert_eq!(v["item"]["recommended"], 1);
    assert_eq!(t.entry(v["item"]["id"].as_str().unwrap())["questions"], *qs);
}

#[tokio::test]
async fn questions_beside_answers_recommended_or_multiple_is_refused_and_nothing_is_asked() {
    let t = setup();
    let before = t.messages();
    let qs = json!([{"question": "Which database?", "answers": ["Postgres", "SQLite"]}, {"question": "Where?", "answers": ["Fly", "Hetzner"]}]);
    for extra in [json!({"answers": ["Yes", "No"]}), json!({"recommended": 1}), json!({"multiple": true})] {
        let mut args = base(json!({"questions": qs}));
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let e = t.ask(args).await.unwrap_err();
        assert!(e.contains("not both"), "{e}");
    }
    let e = t.ask(base(json!({"answers": [{"description": "No label"}]}))).await.unwrap_err();
    assert!(e.contains("label"), "{e}");
    assert_eq!(t.messages(), before);
}
