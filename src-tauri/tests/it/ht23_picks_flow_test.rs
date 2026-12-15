// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-23 QA: another model for one request, in the app, end to end with the fake Claude Code (never the real one), in a data
//! folder of the test's own.
//! - A message to the Chief with a pick for SITE (`send_chat` with `picks`, `chat::send_picked`) keeps it in its meta. The
//!   Chief hands SITE's work and WEB's to their Coordinators in that answer: the hand-over to SITE carries the pick (its
//!   result and its message's meta), the one to WEB doesn't; SITE's card runs on the pick, WEB's card has none. The rows
//!   copied into the main chat say so (`task.runs_on`), for the line under the answer.
//! - The Chief's turn is told about the pick, with the hand-over; SITE's Coordinator's turn is told without the Chief's words
//!   about a hand-over; WEB's isn't told.
//! - The next message to the Chief has no pick, and neither have the cards of SITE's Coordinator's next turn, nor those of a
//!   turn on your own message in its conversation.
//! - A message in a Coordinator's own conversation with a pick (`message_coordinator`, `coordinator::send_yours_picked`)
//!   makes its cards with it; a pick for another project leaves its cards without one.
//! - A pick that isn't right (an unknown project, an effort its CLI doesn't take) is refused, naming the project, before
//!   anything is saved or started; also from another device.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::runs_on::{self, Pick, RunsOn};
use gizai_core::{chat, coordinator, settings, tasks, team};
use gizai_lib::coordinator::{send_yours, send_yours_picked};
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

fn opus_high() -> RunsOn {
    line("claude_code", Some("opus"), Some("high"))
}

fn pick(project: &str, l: RunsOn) -> Pick {
    Pick { project: project.into(), runs_on: l }
}

/// What the Chief's turn is told, word for word, for a pick of SITE on Opus, High.
const CHIEF_TOLD: &str = "[Hersir: for this request the user picked what the cards of a project run on: SITE on claude_code · opus · high. \
                          Cards made for it in this answer, also by its Coordinator from your hand-over, run on that by themselves; you \
                          don't set it.]";
/// What SITE's Coordinator's turn is told, word for word.
const COORDINATOR_TOLD: &str = "[Hersir: for this request the user picked what the cards of a project run on: SITE on claude_code · opus · \
                                high. Cards made for it in this answer run on that by themselves; you don't set it.]";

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
    chief: String,
    /// The main chat.
    main: String,
    /// Projects SITE ("website") and WEB ("shop"), which the Chief made, so each has its Coordinator.
    site: String,
    web: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let mut ids = vec![];
    for (name, key) in [("website", "SITE"), ("shop", "WEB")] {
        let v = tools::call(&st, &chief, "create_project", json!({"name": name, "key": key})).await.unwrap();
        let id = v["project"]["id"].as_str().unwrap().to_string();
        assert!(coordinator::of(&st.db, &id).unwrap().is_some(), "{key} has its Coordinator");
        ids.push(id);
    }
    let main = app_chat::main_chat(&st).unwrap().id;
    let web = ids.pop().unwrap();
    let site = ids.pop().unwrap();
    T { st, chief, main, site, web, _dir: dir, _server: server }
}

impl T {
    fn chat_dir(&self) -> PathBuf {
        self.st.data_dir.join("chat")
    }
    /// The tools the next start of the fake calls, one after the other.
    fn will_call(&self, calls: Value) {
        std::fs::create_dir_all(self.chat_dir()).unwrap();
        std::fs::write(self.chat_dir().join("fake-tool-calls.json"), calls.to_string()).unwrap();
    }
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.chat_dir().join("fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// The prompts of the starts in `key`'s Coordinator's folder, oldest first.
    fn coordinator_prompts(&self, key: &str) -> Vec<String> {
        let end = PathBuf::from("coordinators").join(key);
        self.calls().into_iter().filter(|c| PathBuf::from(c["cwd"].as_str().unwrap_or_default()).ends_with(&end))
            .map(|c| c["prompt"].as_str().unwrap_or_default().to_string()).collect()
    }
    /// The prompt of the start that got `text`.
    fn prompt_with(&self, text: &str) -> String {
        self.calls().into_iter().map(|c| c["prompt"].as_str().unwrap_or_default().to_string()).find(|p| p.contains(text))
            .unwrap_or_else(|| panic!("no start got {text:?}"))
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    fn thread(&self, project: &str) -> Option<String> {
        coordinator::thread_id(&self.st.db, project).unwrap()
    }
    /// Until `project`'s Coordinator has a thread, no turn runs there and nothing waits in its queue.
    async fn idle(&self, project: &str) {
        self.until("the Coordinator to be done", || self.thread(project).is_some_and(|th| {
            !app_chat::live(&self.st).iter().any(|l| l.thread_id == th) && chat::queue(&self.st.db, &th).unwrap().is_empty()
        })).await;
    }
    /// `project`'s cards: their titles and their own picks, in the order made.
    fn cards(&self, project: &str) -> Vec<(String, Option<RunsOn>)> {
        let mut all = tasks::list(&self.st.db, &TaskFilter { project_id: Some(project.into()), ..Default::default() }).unwrap();
        all.sort_by_key(|t| t.identifier.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().unwrap_or(0));
        all.into_iter().map(|t| (t.title.clone(), runs_on::card(&self.st.db, &t.id).unwrap())).collect()
    }
    /// The card titled `title` of `project`, with its pick, once it is there.
    async fn card(&self, project: &str, title: &str) -> Option<RunsOn> {
        self.until(&format!("the card {title}"), || self.cards(project).iter().any(|(t, _)| t == title)).await;
        self.cards(project).into_iter().find(|(t, _)| t == title).unwrap().1
    }
    /// Your message to the Chief with `picks`, and its turn, which succeeded.
    async fn tell_chief(&self, text: &str, picks: Vec<Pick>) {
        let sent = app_chat::send_picked(&self.st, Some(self.main.clone()), text.into(), None, vec![], None, picks, None).await.unwrap();
        assert_eq!(sent.thread_id, self.main);
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("the Chief's turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
    }
    fn main_msgs(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap()
    }
    /// The results of the main chat's rows of `tool` (without mcp__hersir__), in order.
    fn results(&self, tool: &str) -> Vec<Value> {
        let name = format!("mcp__hersir__{tool}");
        self.main_msgs().into_iter().filter(|m| m.role == "tool" && m.tool_name.as_deref() == Some(name.as_str())).map(|m| {
            let x = m.tool.unwrap();
            assert_eq!(x["isError"].as_bool(), Some(false), "{x}");
            serde_json::from_str(x["result"].as_str().unwrap()).unwrap()
        }).collect()
    }
    /// The messages the Chief handed to `project`'s Coordinator, by their text.
    fn handed(&self, project: &str, text: &str) -> ChatMessage {
        let th = self.thread(project).expect("its thread");
        chat::messages(&self.st.db, &th).unwrap().into_iter().find(|m| m.role == "user" && m.body_md.as_deref().is_some_and(|b| b.contains(text)))
            .unwrap_or_else(|| panic!("no hand-over with {text:?}"))
    }
}

/// The picks in a message's meta (`runs_on_picks`), as stored.
fn meta_picks(m: &ChatMessage) -> Option<Value> {
    m.meta.as_ref().and_then(|x| x.get("runs_on_picks")).cloned()
}

// ---- a pick for one project goes with the hand-over, and only its cards carry it ----

#[tokio::test(flavor = "multi_thread")]
async fn a_pick_for_site_goes_with_the_hand_over_to_its_coordinator_and_only_sites_card_carries_it_not_webs() {
    let t = setup().await;
    t.will_call(json!([
        ["hand_to_coordinator", {"project": "SITE", "request_md": "create task Pricing page with three plans in SITE"}],
        ["hand_to_coordinator", {"project": "WEB", "request_md": "create task Checkout in WEB"}],
    ]));
    let text = "Make the pricing page in [website](hersir:project/SITE) and the checkout in [shop](hersir:project/WEB)";
    t.tell_chief(text, vec![pick("SITE", opus_high())]).await;

    // your message keeps the pick, by project id
    let yours = t.main_msgs().into_iter().find(|m| m.role == "user").expect("your message");
    assert_eq!(yours.body_md.as_deref(), Some(text));
    assert_eq!(meta_picks(&yours), Some(json!({(t.site.clone()): {"cli": "claude_code", "model": "opus", "effort": "high"}})));

    // SITE's card runs on the pick; WEB's card, made in the same answer, has none
    assert_eq!(t.card(&t.site, "Pricing page with three plans").await, Some(opus_high()));
    assert_eq!(t.card(&t.web, "Checkout").await, None);
    t.idle(&t.site).await;
    t.idle(&t.web).await;
    assert_eq!(t.cards(&t.site).len(), 1);
    assert_eq!(t.cards(&t.web).len(), 1);

    // the hand-over to SITE carries it (its result, and its message in SITE's thread); the one to WEB doesn't
    let handed = t.results("hand_to_coordinator");
    assert_eq!(handed.len(), 2, "{handed:?}");
    let site_hand = handed.iter().find(|r| r["handed"] == "SITE").unwrap();
    let web_hand = handed.iter().find(|r| r["handed"] == "WEB").unwrap();
    assert_eq!(site_hand["runs_on"], json!({"cli": "claude_code", "model": "opus", "effort": "high"}), "{site_hand}");
    assert!(web_hand.get("runs_on").is_none(), "{web_hand}");
    assert_eq!(meta_picks(&t.handed(&t.site, "Pricing page")), Some(json!({(t.site.clone()): {"cli": "claude_code", "model": "opus", "effort": "high"}})));
    assert_eq!(meta_picks(&t.handed(&t.web, "Checkout")), None);

    // the create_task rows copied into the main chat say the pick for SITE's card only (the line under the answer)
    let made = t.results("create_task");
    assert_eq!(made.len(), 2, "{made:?}");
    let site_made = made.iter().find(|r| r["task"]["identifier"] == "SITE-1").expect("SITE-1's row");
    let web_made = made.iter().find(|r| r["task"]["identifier"] == "WEB-1").expect("WEB-1's row");
    assert_eq!(site_made["task"]["runs_on"], json!({"cli": "claude_code", "model": "opus", "effort": "high"}), "{site_made}");
    assert!(web_made["task"].get("runs_on").is_none(), "{web_made}");

    // the Chief's turn is told, with the hand-over; SITE's Coordinator without the Chief's words; WEB's not at all
    let chief = t.prompt_with("Make the pricing page");
    assert!(chief.contains(CHIEF_TOLD), "{chief}");
    let site = t.coordinator_prompts("SITE");
    assert_eq!(site.len(), 1);
    assert!(site[0].contains(COORDINATOR_TOLD), "{}", site[0]);
    assert!(!site[0].contains("also by its Coordinator"), "{}", site[0]);
    let web = t.coordinator_prompts("WEB");
    assert_eq!(web.len(), 1);
    assert!(!web[0].contains("[Hersir: for this request"), "{}", web[0]);
}

// ---- the next message, and the Coordinator's next turn, have none ----

#[tokio::test(flavor = "multi_thread")]
async fn the_next_message_and_the_coordinators_next_turns_make_cards_without_the_pick() {
    let t = setup().await;
    t.will_call(json!([["hand_to_coordinator", {"project": "SITE", "request_md": "create task Pricing page in SITE"}]]));
    t.tell_chief("Make the pricing page in [website](hersir:project/SITE)", vec![pick("SITE", opus_high())]).await;
    assert_eq!(t.card(&t.site, "Pricing page").await, Some(opus_high()));
    t.idle(&t.site).await;

    // the next message to the Chief has no pick: the hand-over it makes carries none, nor does the card from it
    t.will_call(json!([["hand_to_coordinator", {"project": "SITE", "request_md": "create task Pricing FAQ in SITE"}]]));
    t.tell_chief("And a FAQ under it in [website](hersir:project/SITE)", vec![]).await;
    assert_eq!(t.card(&t.site, "Pricing FAQ").await, None);
    t.idle(&t.site).await;
    let yours: Vec<ChatMessage> = t.main_msgs().into_iter().filter(|m| m.role == "user").collect();
    assert_eq!(yours.len(), 2);
    assert_eq!(meta_picks(&yours[1]), None);
    assert_eq!(meta_picks(&t.handed(&t.site, "Pricing FAQ")), None);
    let handed = t.results("hand_to_coordinator");
    assert_eq!(handed.len(), 2);
    assert!(handed[1].get("runs_on").is_none(), "{}", handed[1]);
    assert!(!t.prompt_with("And a FAQ under it").contains("[Hersir: for this request"));
    let site = t.coordinator_prompts("SITE");
    assert_eq!(site.len(), 2);
    assert!(site[0].contains(COORDINATOR_TOLD) && !site[1].contains("[Hersir: for this request"), "{site:?}");

    // a turn on your own message in SITE's Coordinator's conversation: none either
    let th = send_yours(&t.st, &t.site, "create task Plans table in SITE").await.unwrap();
    assert_eq!(Some(th), t.thread(&t.site));
    assert_eq!(t.card(&t.site, "Plans table").await, None);
    t.idle(&t.site).await;
    // the first card keeps its pick all along
    assert_eq!(t.cards(&t.site), vec![("Pricing page".to_string(), Some(opus_high())), ("Pricing FAQ".to_string(), None),
                                      ("Plans table".to_string(), None)]);
}

// ---- a pick in a Coordinator's own conversation ----

#[tokio::test(flavor = "multi_thread")]
async fn a_message_in_a_coordinators_own_conversation_with_a_pick_makes_its_cards_with_it_and_one_for_another_project_doesnt() {
    let t = setup().await;
    let sonnet_low = line("claude_code", Some("sonnet"), Some("low"));
    let th = send_yours_picked(&t.st, &t.site, "create task Plans table in SITE", vec![], vec![pick("site", sonnet_low.clone())]).await.unwrap();
    assert_eq!(t.card(&t.site, "Plans table").await, Some(sonnet_low.clone()));
    t.idle(&t.site).await;
    let mine = chat::messages(&t.st.db, &th).unwrap().into_iter().find(|m| m.role == "user").unwrap();
    assert_eq!(meta_picks(&mine), Some(json!({(t.site.clone()): {"cli": "claude_code", "model": "sonnet", "effort": "low"}})));
    let told = t.coordinator_prompts("SITE");
    assert!(told[0].contains("[Hersir: for this request the user picked what the cards of a project run on: SITE on claude_code · sonnet · low. \
                              Cards made for it in this answer run on that by themselves; you don't set it.]"), "{}", told[0]);

    // a pick for WEB in SITE's conversation leaves SITE's card without one
    send_yours_picked(&t.st, &t.site, "create task Footer in SITE", vec![], vec![pick("WEB", sonnet_low.clone())]).await.unwrap();
    assert_eq!(t.card(&t.site, "Footer").await, None);
    t.idle(&t.site).await;
    // and the next message without one: none
    send_yours(&t.st, &t.site, "create task Header in SITE").await.unwrap();
    assert_eq!(t.card(&t.site, "Header").await, None);
    t.idle(&t.site).await;
    assert_eq!(t.cards(&t.site), vec![("Plans table".to_string(), Some(sonnet_low)), ("Footer".to_string(), None), ("Header".to_string(), None)]);
}

// ---- a pick that isn't right ----

#[tokio::test(flavor = "multi_thread")]
async fn a_pick_that_isnt_right_is_refused_naming_the_project_before_anything_is_saved_or_started() {
    let t = setup().await;
    let before = (t.main_msgs().len(), t.calls().len());
    let e = app_chat::send_picked(&t.st, Some(t.main.clone()), "Make it".into(), None, vec![], None, vec![pick("NOPE", opus_high())], None)
        .await.map(|s| s.thread_id).unwrap_err();
    assert_eq!(e, "not found: project NOPE");
    let e = app_chat::send_picked(&t.st, Some(t.main.clone()), "Make it".into(), None, vec![], None,
                                  vec![pick("SITE", line("claude_code", Some("opus"), Some("banana")))], None)
        .await.map(|s| s.thread_id).unwrap_err();
    assert!(e.starts_with("SITE: effort is ") && e.ends_with("not banana"), "{e}");
    let e = send_yours_picked(&t.st, &t.site, "create task X in SITE", vec![], vec![pick("SITE", line("gone-cli", None, None))]).await.unwrap_err();
    assert!(e.starts_with("SITE: there is no coding CLI with id gone-cli"), "{e}");
    // nothing saved, nothing started, no card
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((t.main_msgs().len(), t.calls().len()), before);
    assert!(t.thread(&t.site).is_none_or(|th| chat::messages(&t.st.db, &th).unwrap().is_empty()));
    assert!(app_chat::live(&t.st).is_empty());
    assert!(t.cards(&t.site).is_empty());
    let _ = &t.chief;
}

/// A device's calls run the real Tauri commands (`tauri_runner` over Tauri's mock app, as `remote_dispatch_test` does): both
/// commands take `picks` and refuse a wrong one as the host's own box does, before anything is saved.
#[test]
fn from_another_device_send_chat_and_message_coordinator_take_picks_and_refuse_a_wrong_one() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    // never the real Claude Code, should anything start
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    st.db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'PC' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    let p = gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "website".into(), key: "SITE".into(), ..Default::default() }).unwrap();
    coordinator::ensure(&st.db, &st.you_id, &p).unwrap().expect("its Coordinator");
    assert!(dispatch::ALLOWED.contains(&"send_chat") && dispatch::ALLOWED.contains(&"message_coordinator"));
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let mac = Caller { device_id: "0198c0de-0000-7000-8000-00000000a11c".into(), name: "MacBook".into(), scope: "full".into() };
    let call = |cmd: &str, args: Value| handler(&st, &mac, cmd, &args);

    let bad = json!([{"project": "SITE", "runsOn": {"cli": "claude_code", "model": "opus", "effort": "banana"}}]);
    let r = call("send_chat", json!({"threadId": null, "text": "Make it", "cli": null, "files": [], "picks": bad}));
    let e = r.expect_err("refused").0;
    assert!(e.starts_with("SITE: effort is ") && e.ends_with("not banana"), "{e}");
    let r = call("message_coordinator", json!({"projectId": p, "text": "Make it", "files": [],
                                               "picks": [{"project": "NOPE", "runsOn": {"cli": "claude_code"}}]}));
    assert_eq!(r.expect_err("refused").0, "not found: project NOPE");
    // nothing reached a chat
    assert!(coordinator::thread_id(&st.db, &p).unwrap().is_none_or(|th| chat::messages(&st.db, &th).unwrap().is_empty()));
    let n: i64 = st.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_messages", [], |r| r.get(0))?)).unwrap();
    assert_eq!(n, 0, "no message saved anywhere");
}
