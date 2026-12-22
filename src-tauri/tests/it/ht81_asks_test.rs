// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-81 QA: asks the user can act on, through Hersir's tools and the commands as a device calls them (never the real Claude
//! Code: the Coordinator's turn is the fake one).
//! - ask_you without cards (tasks left out or empty), from the Chief and from a Coordinator: the ask waits; a second takes
//!   no place of the first's. Its description and schema say so, word for word as the card has them.
//! - recommended: in ask_you's result, `chat_item` and `waiting()`; null without it; a number that names none of the ready
//!   answers is refused with why and nothing is asked.
//! - close_ask, offered wherever ask_you is (not Claude Desktop): the asker closes its waiting ask, with `{ok, done: closed,
//!   link}` (ask_you's link); chat_item has `closed`, and it no longer waits. Another's ask, or one answered or dismissed:
//!   refused with why, and nothing changes.
//! - read_waiting from a Coordinator lists its own waiting asks with their ids; the Chief's lists its own with ids too.
//! - A Coordinator's turn handed by the Chief with ask_you: the main chat gets its answer with the ask_you row under it, whose
//!   result names the ask (item.id), which chat_item reads.
//! - chat_item: one ask by its id, waiting or not, with answer, closed and recommended; an unknown id is refused.
#[path = "../support/data_lock.rs"]
mod data_lock;

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::{chat, coordinator, settings, team};
use gizai_lib::remote::{Caller, Handler, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The card's words, word for word.
const ASK_YOU_ADDS: &str = "Put everything you need from the user here, not in your answer's text. An ask may be about no card (tasks empty): it \
                            takes no other's place.";
const RECOMMENDED: &str = "Optional: which ready answer is your recommendation, 1 for the first. The user sees it marked as recommended.";
const CLOSE_ASK: &str = "Closes an ask of yours that still waits for the user and no longer matters, with why: the chat shows it closed, with your \
                         reason. Only the one who asked closes it.";
const CLOSE_ITEM: &str = "The ask's id, as ask_you returned it (item.id) or read_waiting lists it";
const CLOSE_REASON: &str = "One short sentence for the user, like \"You merged HT-76, so this no longer matters\"";

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

struct T {
    st: AppState,
    /// The Chief's agent id.
    chief: String,
    /// The main chat.
    main: String,
    /// Project HT, which the Chief made, so it has its Coordinator.
    ht: String,
    device: Handler,
    _app: tauri::App<tauri::test::MockRuntime>,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief, Hersir's MCP server, project HT (with HT-1) and the main chat, and the commands
/// as a device runs them.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let v = tools::call(&st, &chief, "create_project", json!({"name": "Hersir trimmed", "key": "HT"})).await.unwrap();
    let ht = v["project"]["id"].as_str().unwrap().to_string();
    tools::call(&st, &chief, "create_task", json!({"project": "HT", "title": "Export"})).await.unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let device = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    T { st, chief, main, ht, device, _app: app, _dir: dir, _server: server }
}

fn meta_kind(m: &ChatMessage) -> Option<&str> {
    m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str)
}

impl T {
    /// The command as a device with full access runs it: its answer, or the sentence it is refused with.
    async fn device(&self, cmd: &str, args: Value) -> Result<Value, String> {
        let (handler, st, cmd) = (self.device.clone(), self.st.clone(), cmd.to_string());
        let caller = Caller { device_id: "11111111-1111-4111-8111-111111111111".into(), name: "MacBook".into(), scope: "full".into() };
        tokio::task::spawn_blocking(move || handler(&st, &caller, &cmd, &args)).await.unwrap().map_err(|(why, _)| why)
    }
    async fn chat_item(&self, id: &str) -> Value {
        self.device("chat_item", json!({"id": id})).await.unwrap()
    }
    /// The entry of `waiting()` for `id`, as the window gets it.
    async fn waiting_entry(&self, id: &str) -> Option<Value> {
        self.device("waiting", json!({})).await.unwrap().as_array().unwrap().iter().find(|e| e["id"] == id).cloned()
    }
    fn coordinator(&self) -> String {
        coordinator::of(&self.st.db, &self.ht).unwrap().expect("HT's Coordinator").actor_id
    }
    fn own_thread(&self) -> String {
        coordinator::thread(&self.st.db, &self.st.you_id, &self.ht).unwrap()
    }
    /// A tool as the Chief (Hersir's own call: the main chat).
    async fn chief(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.chief, name, args).await
    }
    /// A tool as HT's Coordinator, in its own thread.
    async fn coord(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call_in(&self.st, &self.coordinator(), Some(&self.own_thread()), name, args).await
    }
    fn messages(&self) -> usize {
        self.st.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_messages", [], |r| r.get::<_, i64>(0))?)).unwrap() as usize
    }
    fn main_msgs(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap()
    }
    fn from_coordinators(&self) -> Vec<ChatMessage> {
        self.main_msgs().into_iter().filter(|m| meta_kind(m) == Some("coordinator")).collect()
    }
    fn chat_dir(&self) -> PathBuf {
        self.st.data_dir.join("chat")
    }
    /// The tools the next start of the fake calls, one after the other.
    fn will_call(&self, calls: Value) {
        std::fs::create_dir_all(self.chat_dir()).unwrap();
        std::fs::write(self.chat_dir().join("fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    async fn idle(&self) {
        let th = self.own_thread();
        self.until("HT's Coordinator to be done", || !app_chat::live(&self.st).iter().any(|l| l.thread_id == th)
            && chat::queue(&self.st.db, &th).unwrap().is_empty()).await;
    }
}

fn question(title: &str) -> Value {
    json!({"title": title, "kind": "question", "body_md": format!("{title}? I recommend the first.")})
}

// ---- the tools as offered ----

#[test]
fn ask_you_takes_no_cards_and_a_recommended_answer_and_close_ask_is_offered_wherever_ask_you_is() {
    let catalog = tools::catalog();
    let ask = catalog.iter().find(|t| t.name == "ask_you").unwrap();
    assert!(ask.description.ends_with(&format!(" {ASK_YOU_ADDS}")), "{}", ask.description);
    assert!(ask.description.contains("the ask's id (item.id)"), "{}", ask.description);
    assert_eq!(ask.input_schema["required"], json!(["title", "kind", "body_md"]), "tasks is optional");
    assert_eq!(ask.input_schema["properties"]["recommended"], json!({"type": "integer", "description": RECOMMENDED}));
    assert!(ask.input_schema["properties"]["tasks"]["description"].as_str().unwrap().starts_with("Optional:"));
    let close = catalog.iter().find(|t| t.name == "close_ask").expect("close_ask in the catalog");
    assert_eq!(close.description, CLOSE_ASK);
    assert!(!close.read_only);
    assert_eq!(close.input_schema["required"], json!(["item", "reason"]));
    assert_eq!(close.input_schema["properties"]["item"], json!({"type": "string", "description": CLOSE_ITEM}));
    assert_eq!(close.input_schema["properties"]["reason"], json!({"type": "string", "description": CLOSE_REASON}));
    // the Chief's chat turns get it beside ask_you; Claude Desktop, which has no ask_you, gets neither
    assert!(tools::CHIEF_TOOLS.contains(&"close_ask") && tools::CHIEF_TOOLS.contains(&"ask_you"));
    let desktop: Vec<String> = tools::desktop_catalog().into_iter().map(|t| t.name).collect();
    assert!(!desktop.contains(&"close_ask".to_string()) && !desktop.contains(&"ask_you".to_string()), "{desktop:?}");
}

// ---- ask_you without cards ----

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_ask_about_no_card_waits_and_a_second_takes_no_place_of_the_first() {
    let t = setup().await;
    let first = t.chief("ask_you", question("Release on Friday")).await.unwrap();
    assert_eq!((first["ok"].clone(), first["item"]["tasks"].clone(), first["item"]["recommended"].clone()), (json!(true), json!([]), Value::Null), "{first}");
    let mut empty = question("Which logo");
    empty["tasks"] = json!([]);
    let second = t.chief("ask_you", empty).await.unwrap();
    assert!(second.get("took_the_place_of").is_none(), "{second}");
    let waits = t.device("waiting_items", json!({})).await.unwrap();
    let titles: Vec<&str> = waits.as_array().unwrap().iter().map(|w| w["title"].as_str().unwrap()).collect();
    assert_eq!(titles, vec!["Which logo", "Release on Friday"]);
    for v in [&first, &second] {
        let id = v["item"]["id"].as_str().unwrap();
        assert_eq!(v["link"]["item"], id);
        let it = t.chat_item(id).await;
        assert_eq!((it["waiting"].clone(), it["threadId"].clone(), it["taskIds"].clone()), (json!(true), json!(t.main), json!([])), "{it}");
        // under Waiting for you, without a card
        let e = t.waiting_entry(id).await.expect("under Waiting for you");
        assert!(e.get("card").is_none() && e["kind"] == "question", "{e}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_with_cards_still_takes_the_place_of_one_on_the_same_cards_and_not_of_one_about_no_card() {
    let t = setup().await;
    let none = t.chief("ask_you", question("No card")).await.unwrap();
    let mut on = question("HT-1 format");
    on["tasks"] = json!(["HT-1"]);
    let before = t.chief("ask_you", on.clone()).await.unwrap();
    let after = t.chief("ask_you", on).await.unwrap();
    // Hersir's own calls have no run, so each takes the place of the one before on its cards
    assert_eq!(after["took_the_place_of"], json!([{"title": "HT-1 format", "kind": "question", "tasks": ["HT-1"]}]), "{after}");
    assert_eq!(t.chat_item(before["item"]["id"].as_str().unwrap()).await["waiting"], false);
    assert_eq!(t.chat_item(none["item"]["id"].as_str().unwrap()).await["waiting"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_ask_about_no_card_waits_in_its_own_thread() {
    let t = setup().await;
    let v = t.coord("ask_you", question("Pick the logo")).await.unwrap();
    let id = v["item"]["id"].as_str().unwrap();
    let it = t.chat_item(id).await;
    assert_eq!((it["threadId"].clone(), it["waiting"].clone()), (json!(t.own_thread()), json!(true)), "{it}");
    let e = t.waiting_entry(id).await.expect("under Waiting for you");
    assert_eq!((e["title"].as_str(), e["project"]["id"].as_str()), (Some("HT's Coordinator asks"), Some(t.ht.as_str())), "{e}");
    assert!(t.main_msgs().iter().all(|m| m.item.is_none()), "not in the main chat");
}

// ---- recommended ----

#[tokio::test(flavor = "multi_thread")]
async fn recommended_comes_back_from_ask_you_chat_item_and_waiting() {
    let t = setup().await;
    let mut args = question("Format");
    args["tasks"] = json!(["HT-1"]);
    args["answers"] = json!(["CSV", "JSON", "XML"]);
    args["recommended"] = json!(2);
    let v = t.chief("ask_you", args).await.unwrap();
    assert_eq!(v["item"]["recommended"], 2, "{v}");
    let id = v["item"]["id"].as_str().unwrap();
    let it = t.chat_item(id).await;
    assert_eq!((it["recommended"].clone(), it["answer"].clone(), it["closed"].clone()), (json!(2), Value::Null, Value::Null), "{it}");
    assert_eq!(it["answers"], json!(["CSV", "JSON", "XML"]));
    let e = t.waiting_entry(id).await.unwrap();
    assert_eq!(e["recommended"], 2, "{e}");
    // a Coordinator's too
    let mut args = question("Wait for Monday");
    args["answers"] = json!(["Yes", "No"]);
    args["recommended"] = json!(1);
    let c = t.coord("ask_you", args).await.unwrap();
    let cid = c["item"]["id"].as_str().unwrap();
    assert_eq!(t.chat_item(cid).await["recommended"], 1);
    assert_eq!(t.waiting_entry(cid).await.unwrap()["recommended"], 1);
    // without it: null, in the ask's entry; a card's entry has none
    let plain = t.chief("ask_you", question("Plain")).await.unwrap();
    let pid = plain["item"]["id"].as_str().unwrap();
    assert_eq!(t.chat_item(pid).await["recommended"], Value::Null);
    let e = t.waiting_entry(pid).await.unwrap();
    assert!(e.as_object().unwrap().contains_key("recommended") && e["recommended"].is_null(), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recommended_past_the_answers_is_refused_with_why_and_nothing_is_asked() {
    let t = setup().await;
    let before = t.messages();
    for (n, answers) in [(json!(4), json!(["CSV", "JSON", "XML"])), (json!(0), json!(["CSV"])), (json!(1), json!([]))] {
        for name in ["ask_you", "start_chat"] {
            let mut args = question("Format");
            args["answers"] = answers.clone();
            args["recommended"] = n.clone();
            let e = t.chief(name, args.clone()).await.unwrap_err();
            assert!(e.contains(&format!("recommended is {n}, but")) && e.contains("Nothing was asked."), "{name} {args}: {e}");
            let e = t.coord(name, args.clone()).await.unwrap_err();
            assert!(e.contains(&format!("recommended is {n}, but")), "{name} {args}: {e}");
        }
    }
    let mut args = question("Format");
    args["answers"] = json!(["CSV"]);
    args["recommended"] = json!("first");
    assert!(t.chief("ask_you", args).await.unwrap_err().contains("must be a whole number"));
    assert_eq!(t.messages(), before, "nothing was asked");
    assert!(t.device("waiting_items", json!({})).await.unwrap().as_array().unwrap().is_empty());
}

// ---- close_ask ----

#[tokio::test(flavor = "multi_thread")]
async fn the_asker_closes_its_waiting_ask_with_why_and_the_link_is_ask_yous() {
    let t = setup().await;
    let mut args = question("Merge HT-76");
    args["answers"] = json!(["Merge", "Wait"]);
    args["recommended"] = json!(1);
    let asked = t.coord("ask_you", args).await.unwrap();
    let id = asked["item"]["id"].as_str().unwrap().to_string();
    let v = t.coord("close_ask", json!({"item": id, "reason": "You merged HT-76, so this no longer matters"})).await.unwrap();
    assert_eq!(v, json!({"ok": true, "done": "closed", "link": asked["link"]}));
    let it = t.chat_item(&id).await;
    assert_eq!(it["closed"], json!({"by": "HT Coordinator", "reason": "You merged HT-76, so this no longer matters"}), "{it}");
    assert!(it["dismissedAt"].is_i64() && it["waiting"] == false && it["answer"].is_null() && it["recommended"] == 1, "{it}");
    assert!(t.waiting_entry(&id).await.is_none(), "it no longer waits for you");
    // the Chief closes its own in the main chat
    let chiefs = t.chief("ask_you", question("Release")).await.unwrap();
    let cid = chiefs["item"]["id"].as_str().unwrap();
    let v = t.chief("close_ask", json!({"item": cid, "reason": "The release went out"})).await.unwrap();
    assert_eq!(v["link"], chiefs["link"]);
    assert_eq!(t.chat_item(cid).await["closed"]["by"], "Chief");
    assert!(t.device("waiting_items", json!({})).await.unwrap().as_array().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn close_ask_on_anothers_ask_or_one_that_no_longer_waits_is_refused_with_why_and_nothing_changes() {
    let t = setup().await;
    let chiefs = t.chief("ask_you", question("Release")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    let coords = t.coord("ask_you", question("Logo")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    let answered = t.chief("ask_you", question("Answered")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    app_chat::send_answer(&t.st, Some(t.main.clone()), "Yes, go".into(), None, vec![], Some(answered.clone()), None).await.unwrap();
    let dismissed = t.chief("ask_you", question("Dismissed")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    t.device("dismiss_item", json!({"id": dismissed})).await.unwrap();
    let snapshot = |t: &T| -> Vec<Value> { [&chiefs, &coords, &answered, &dismissed].iter().map(|id| {
        serde_json::to_value(chat::item(&t.st.db, id).unwrap()).unwrap() }).collect() };
    let before = snapshot(&t);
    let e = t.coord("close_ask", json!({"item": chiefs, "reason": "Not needed"})).await.unwrap_err();
    assert!(e.contains("That ask is Chief's: only the one who asked closes it. Nothing changed."), "{e}");
    let e = t.chief("close_ask", json!({"item": coords, "reason": "Not needed"})).await.unwrap_err();
    assert!(e.contains("That ask is HT Coordinator's: only the one who asked closes it."), "{e}");
    let e = t.chief("close_ask", json!({"item": answered, "reason": "Not needed"})).await.unwrap_err();
    assert!(e.contains("That ask no longer waits: the user answered it. Nothing changed."), "{e}");
    let e = t.chief("close_ask", json!({"item": dismissed, "reason": "Not needed"})).await.unwrap_err();
    assert!(e.contains("That ask no longer waits") && e.contains("Nothing changed."), "{e}");
    let e = t.chief("close_ask", json!({"item": "nope", "reason": "Not needed"})).await.unwrap_err();
    assert!(e.contains("There is no ask nope"), "{e}");
    assert!(t.chief("close_ask", json!({"item": chiefs})).await.is_err(), "a reason is needed");
    assert_eq!(snapshot(&t), before, "nothing changed");
    // and the answered one has your answer's first line
    assert_eq!(before[2]["answer"], "Yes, go");
}

// ---- read_waiting ----

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_read_waiting_lists_its_own_waiting_asks_with_their_ids() {
    let t = setup().await;
    let mut on = question("HT-1 format");
    on["tasks"] = json!(["HT-1"]);
    let a = t.coord("ask_you", on).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    let b = t.coord("ask_you", question("Logo")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    let closed = t.coord("ask_you", question("Gone")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    t.coord("close_ask", json!({"item": closed, "reason": "No longer matters"})).await.unwrap();
    let chiefs = t.chief("ask_you", question("Release")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    let v = t.coord("read_waiting", json!({})).await.unwrap();
    let items = v["waiting_items"].as_array().unwrap();
    let ids: Vec<&str> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
    for id in [&a, &b] {
        assert!(ids.contains(&id.as_str()), "its own ask {id} with its id: {v}");
    }
    assert!(!ids.contains(&closed.as_str()), "a closed one no longer waits: {v}");
    let mine = items.iter().find(|i| i["id"] == a).unwrap();
    let keys: Vec<&String> = mine.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["id", "kind", "since", "tasks", "title"], "{mine}");
    assert_eq!((mine["title"].as_str(), mine["kind"].as_str(), mine["tasks"].clone()), (Some("HT-1 format"), Some("question"), json!(["HT-1"])));
    assert!(mine["since"].is_string());
    // the Chief's lists its own with ids, and not the Coordinator's
    let v = t.chief("read_waiting", json!({})).await.unwrap();
    let ids: Vec<&str> = v["waiting_items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec![chiefs.as_str()], "{v}");
    // what read_waiting lists is what close_ask takes
    t.coord("close_ask", json!({"item": b, "reason": "Settled"})).await.unwrap();
}

// ---- a Coordinator's answer in the main chat, with its asks under it ----

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_answer_to_a_handed_request_has_that_turns_asks_as_blocks_under_it() {
    let t = setup().await;
    t.will_call(json!([
        ["create_task", {"project": "HT", "title": "Export: the button"}],
        ["ask_you", {"title": "Release on Friday?", "kind": "approval", "body_md": "Shall I plan the release for Friday?",
                     "answers": ["Yes", "Next week"], "recommended": 2}],
        ["list_tasks", {"project": "HT"}],
        ["start_chat", {"title": "HT-1 format", "kind": "question", "tasks": ["HT-1"], "body_md": "CSV or JSON?"}],
    ]));
    let v = t.chief("hand_to_coordinator", json!({"project": "HT", "request_md": "Plan the export and ask what you need"})).await.unwrap();
    assert_eq!(v["handed"], "HT");
    t.until("HT's Coordinator's answer", || t.from_coordinators().iter().any(|m| m.role == "agent")).await;
    t.idle().await;
    let came = t.from_coordinators();
    let shape: Vec<(&str, Option<&str>)> = came.iter().map(|m| (m.role.as_str(), m.tool_name.as_deref())).collect();
    assert_eq!(shape, vec![("agent", None), ("tool", Some("mcp__hersir__create_task")), ("tool", Some("mcp__hersir__ask_you")),
                           ("tool", Some("mcp__hersir__start_chat"))], "its answer, then its blocks in the order made, and no list_tasks");
    // each copied ask row's result names its ask, which chat_item reads
    let own = t.own_thread();
    let mut asked = vec![];
    for m in &came[2..] {
        let x = m.tool.as_ref().unwrap();
        assert!(!x["isError"].as_bool().unwrap_or(false), "{x}");
        let r: Value = serde_json::from_str(x["result"].as_str().unwrap()).unwrap();
        let id = r["item"]["id"].as_str().expect("the ask's id").to_string();
        let it = t.chat_item(&id).await;
        assert_eq!((it["threadId"].clone(), it["waiting"].clone()), (json!(own), json!(true)), "{it}");
        assert_eq!(m.run_id, came[0].run_id);
        asked.push(it);
    }
    assert_eq!((asked[0]["title"].clone(), asked[0]["recommended"].clone(), asked[0]["taskIds"].clone()),
               (json!("Release on Friday?"), json!(2), json!([])));
    assert_eq!((asked[1]["title"].clone(), asked[1]["tasks"].clone()), (json!("HT-1 format"), json!(["HT-1"])));
    // the asks themselves stay in its thread, where they wait
    assert!(t.main_msgs().iter().all(|m| m.item.is_none()), "no ask message is copied");
    let all = t.main_msgs();
    let tail: Vec<&str> = all[all.len() - 4..].iter().map(|m| m.id.as_str()).collect();
    assert_eq!(tail, came.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), "nothing comes between them");
}

// ---- chat_item ----

#[tokio::test(flavor = "multi_thread")]
async fn chat_item_gives_one_ask_waiting_or_not_with_answer_closed_and_recommended() {
    let t = setup().await;
    let mut args = question("Format");
    args["answers"] = json!(["Use CSV", "Use JSON"]);
    args["recommended"] = json!(1);
    let ready = t.chief("ask_you", args).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    let typed = t.chief("ask_you", question("Release")).await.unwrap()["item"]["id"].as_str().unwrap().to_string();
    // both null while it waits
    let it = t.chat_item(&ready).await;
    assert_eq!((it["answer"].clone(), it["closed"].clone(), it["waiting"].clone()), (Value::Null, Value::Null, json!(true)), "{it}");
    for key in ["id", "threadId", "bodyMd", "createdAt", "kind", "title", "taskIds", "tasks", "answers", "answeredAt", "dismissedAt", "waiting",
                "recommended", "closed", "answer"] {
        assert!(it.as_object().unwrap().contains_key(key), "{key}: {it}");
    }
    // a ready answer, sent as written; a typed one, its first line
    app_chat::send_answer(&t.st, Some(t.main.clone()), "Use JSON".into(), None, vec![], Some(ready.clone()), None).await.unwrap();
    app_chat::send_answer(&t.st, Some(t.main.clone()), "Not this week.\nThe docs aren't ready.".into(), None, vec![], Some(typed.clone()), None)
        .await.unwrap();
    let it = t.chat_item(&ready).await;
    assert_eq!((it["answer"].clone(), it["closed"].clone(), it["waiting"].clone(), it["recommended"].clone()),
               (json!("Use JSON"), Value::Null, json!(false), json!(1)), "{it}");
    assert!(it["answeredAt"].is_i64());
    assert_eq!(t.chat_item(&typed).await["answer"], "Not this week.");
    // an unknown id is refused
    assert!(t.device("chat_item", json!({"id": "nope"})).await.is_err());
}

// ---- the instructions, at the start ----

/// The card's lines about asks, now and before, word for word.
const COORDINATOR_NOW: &str = "- End every answer with a few lines for the user: what you did, with card identifiers. The cards, pull requests and your \
                               asks show beside it as blocks, so don't repeat their details.\n- Ask what you need from the user with ask_you: one ask \
                               per decision, with a few ready answers and your recommendation marked (recommended). Don't write questions, or lists \
                               of what waits for the user, in your text. When an ask of yours no longer matters, close it with close_ask and say why.\n";
const COORDINATOR_BEFORE: &str = "- End every answer with a few lines for the user: what you did, with card identifiers, and what waits for them. The cards \
                                  and pull requests show beside it as blocks, so don't repeat their details.\n";
const CHIEF_NOW: &str = "- When you need a decision, ask the user with ask_you: one ask per decision, with a few ready answers and your recommendation \
                         marked (recommended), not as a question in your text. When an ask of yours no longer matters, close it with close_ask and say \
                         why. Releases and deploys stay the user's.\n";
const CHIEF_BEFORE: &str = "- When you need a decision, ask the user with ask_you, with your recommendation. Releases and deploys stay the user's.\n";

fn instructions(st: &AppState, agent: &str) -> Option<String> {
    team::agent(&st.db, agent).unwrap().instructions_md
}

fn save(st: &AppState, agent: &str, text: &str) {
    st.db.write(Some(&st.you_id), |w| {
        w.conn().execute("UPDATE agent_configs SET instructions_md=?2 WHERE actor_id=?1", rusqlite::params![agent, text])?;
        Ok(())
    }).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn at_the_start_the_old_template_word_for_word_gets_the_new_lines_once_and_an_edited_text_stays() {
    let dir = tempfile::tempdir().unwrap();
    let lead = gizai_core::seed::role_template("lead");
    let coord = gizai_core::seed::role_template("coordinator");
    assert!(lead.contains(CHIEF_NOW) && coord.contains(COORDINATOR_NOW), "the templates have the card's lines");
    // HT-89: a Coordinator's template from before HT-81 had its line about notes in Memory too
    // HT-90: and the Chief's had its line about Memory from before HT-90
    let (old_lead, old_coord) = (lead.replacen(CHIEF_NOW, CHIEF_BEFORE, 1)
        .replacen(gizai_core::seed::CHIEF_MEMORY, gizai_core::seed::CHIEF_MEMORY_BEFORE, 1), coord.replacen(COORDINATOR_NOW, COORDINATOR_BEFORE, 1)
        .replacen(gizai_core::seed::COORDINATOR_DECISIONS, gizai_core::seed::COORDINATOR_NOTES_BEFORE, 1));
    assert!(old_coord.contains("Keep your project's notes in Memory under Projects/"), "{old_coord}");
    assert!(old_lead.contains(gizai_core::seed::CHIEF_MEMORY_BEFORE) && !old_lead.contains(gizai_core::seed::CHIEF_MEMORY), "{old_lead}");
    let edited = old_coord.replace("Read the project's code", "Read all of the project's code");
    // a Hersir from before HT-81: its Chief, HT's Coordinator and GA's, with the old texts; the step hasn't run on it
    let (chief, ht, ga) = {
        let st = gizai_lib::test_state(dir.path());
        let team_id = team::list(&st.db).unwrap()[0].id.clone();
        let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(),
            chat_enabled: Some(true), ..Default::default() }).unwrap();
        let mk = |name: &str, key: &str| {
            let p = gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: name.into(), key: key.into(), ..Default::default() }).unwrap();
            coordinator::ensure(&st.db, &st.you_id, &p).unwrap();
            coordinator::of(&st.db, &p).unwrap().unwrap().actor_id
        };
        let (ht, ga) = (mk("Hersir trimmed", "HT"), mk("Gizai", "GA"));
        save(&st, &chief, &old_lead);
        save(&st, &ht, &old_coord);
        save(&st, &ga, &edited);
        // HT-89: a Hersir from before HT-81 is from before HT-89 too, so neither step has run on it
        st.db.write(None, |w| {
            // HT-90: nor HT-90's
            w.conn().execute("DELETE FROM settings WHERE key IN ('asks_in_instructions', 'agents_md_in_instructions', 'chief_memory_in_instructions')", [])?;
            Ok(())
        }).unwrap();
        (chief, ht, ga)
    };
    // the update starts
    data_lock::released(&dir.path().join("data")).await;
    let st = gizai_lib::test_state(dir.path());
    assert_eq!(instructions(&st, &chief), Some(lead.clone()));
    assert_eq!(instructions(&st, &ht), Some(coord.clone()));
    // an edited text keeps its old lines about asks; HT-89's step, after HT-81's, gives it the line about decisions
    let edited_now = edited.replacen(gizai_core::seed::COORDINATOR_NOTES_BEFORE, gizai_core::seed::COORDINATOR_DECISIONS, 1);
    assert_ne!(edited_now, edited);
    assert_eq!(instructions(&st, &ga), Some(edited_now), "an edited text stays, but for HT-89's line");
    // once: the old text saved again stays at the next start
    save(&st, &chief, &old_lead);
    drop(st);
    data_lock::released(&dir.path().join("data")).await;
    let st = gizai_lib::test_state(dir.path());
    assert_eq!(instructions(&st, &chief), Some(old_lead));
}
