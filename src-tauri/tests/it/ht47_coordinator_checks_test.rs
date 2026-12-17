// Linux and macOS only: the checks and the looks at a question run a Python or a shell script as a fake Claude Code.
#![cfg(unix)]
//! HT-47 QA: board checks and agents' questions go to the project's Coordinator. End to end with fake Claude Codes (never the
//! real one).
//! - One heartbeat with something new on HT's and on GA's board runs two checks, each in its Coordinator's own thread, as that
//!   Coordinator's board_check run there, with its own project's findings and rules. The Chief runs none.
//! - A project with nothing new on its board since its last check gets no check; its Coordinator's own comment doesn't make
//!   a card new, yours does.
//! - A check that only reads posts nothing in the main chat. One that holds a card, or asks you something, posts one answer
//!   there by the Coordinator, marked with its project; what it asks waits under Waiting for you with its project.
//! - A check waits while its Coordinator answers in its thread; your message sent there during a check goes after it; Stop
//!   in the thread stops a check.
//! - The Chief's own chat turns run no board check.
//! - HT-64: Hersir looks at the boards every minute; the Coordinators' checks don't wait for the Chief's interval (15 minutes
//!   here), only for two quiet minutes after the latest change (`board::QUIET_MS`).
//! - An agent's question on an HT card goes to HT's Coordinator, in its thread: a fact it can check is answered on the card
//!   and the agent goes on; one it can't goes to you, under Waiting for you. The Chief's CLI never runs.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::chat::ChatMessage;
use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, comments, coordinator, ids, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, ask_lead, board, chat as app_chat, mcp, tools, waiting};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const RUN_FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const MIN: i64 = 60_000;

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

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let t0 = Instant::now();
    while !ok() {
        assert!(t0.elapsed() < Duration::from_secs(20), "timed out waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn meta_kind(m: &ChatMessage) -> Option<&str> {
    m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str)
}

// ---- the heartbeat ----

struct T {
    st: AppState,
    /// The Chief's agent id; its board check runs every 15 minutes.
    chief: String,
    /// The main chat.
    main: String,
    /// Projects HT and GA, which the Chief made, so each has its Coordinator.
    ht: String,
    ga: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief (board check every 15 minutes), Hersir's MCP server, projects HT and GA and
/// the main chat.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(15), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let mut made = vec![];
    for (name, key) in [("Hersir trimmed", "HT"), ("Gizai", "GA")] {
        let v = tools::call(&st, &chief, "create_project", json!({"name": name, "key": key})).await.unwrap();
        made.push(v["project"]["id"].as_str().unwrap().to_string());
    }
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht: made[0].clone(), ga: made[1].clone(), _dir: dir, _server: server }
}

impl T {
    /// A card of `project` in To do with no agent on the column: a waiting finding at once.
    fn card(&self, project: &str, title: &str) -> String {
        let team = team::get(&self.st.db, &team::list(&self.st.db).unwrap()[0].id).unwrap();
        let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), state_id: Some(todo),
                                                                ..Default::default() }).unwrap()
    }
    /// One heartbeat at `now`: every check it started, to its end, sorted by project key.
    async fn beat(&self, now: i64) -> Vec<app_chat::CheckSummary> {
        let mut out = vec![];
        for h in board::tick_all(&self.st, now).await {
            out.push(tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap());
        }
        out.sort_by(|a, b| a.project.cmp(&b.project));
        out
    }
    fn coordinator(&self, project: &str) -> team::Member {
        coordinator::of(&self.st.db, project).unwrap().expect("its Coordinator")
    }
    fn thread(&self, project: &str) -> String {
        coordinator::thread_id(&self.st.db, project).unwrap().expect("its Coordinator's thread")
    }
    /// The board_check runs of `agent`, newest first.
    fn checks(&self, agent: &str) -> Vec<Run> {
        core_runs::list_for_agent(&self.st.db, agent, 100).unwrap().into_iter().filter(|r| r.trigger == "board_check").collect()
    }
    /// Every board_check run there is, of any agent.
    fn all_checks(&self) -> i64 {
        self.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM runs WHERE trigger='board_check'", [], |r| r.get(0))?)).unwrap()
    }
    /// Hersir's requests for a board check in a thread.
    fn requests(&self, thread: &str) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "user" && meta_kind(m) == Some("board_check")).collect()
    }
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
    fn main_msgs(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap()
    }
    /// The main chat's messages from the Coordinators (`meta.kind` coordinator), in order.
    fn from_coordinators(&self) -> Vec<ChatMessage> {
        self.main_msgs().into_iter().filter(|m| meta_kind(m) == Some("coordinator")).collect()
    }
    /// The tool rows of a thread: (tool without mcp__hersir__, is error).
    fn tool_rows(&self, thread: &str) -> Vec<(String, bool)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "tool").map(|m| {
            let x = m.tool.unwrap_or_default();
            (m.tool_name.unwrap_or_default().trim_start_matches("mcp__hersir__").to_string(), x["isError"].as_bool().unwrap_or(false))
        }).collect()
    }
    /// The fake that waits (FAKE_CHAT_WAIT) has started and waits.
    async fn waits(&self) {
        let f = self.chat_dir().join("fake-waiting");
        until("a run to start and wait", || f.exists()).await;
    }
    /// The fake that waits goes on.
    fn go(&self) {
        std::fs::write(self.chat_dir().join("fake-go"), "").unwrap();
    }
}

fn system_prompt(call: &Value) -> String {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv[argv.iter().position(|a| a == "--append-system-prompt").expect("its rules") + 1].clone()
}

// ---- criteria 1 and 3, card tests 1 and 3 ----

#[tokio::test(flavor = "multi_thread")]
async fn one_beat_with_something_new_on_ht_and_ga_runs_a_check_in_each_coordinators_thread_and_one_that_only_reads_posts_nothing() {
    let t = setup().await;
    let t0 = ids::now_ms();
    // empty boards: nothing starts
    assert!(t.beat(t0).await.is_empty());
    t.card(&t.ht, "Export invoices");
    t.card(&t.ga, "Import contacts");
    // HT-64: the cards just changed, so the checks wait for two quiet minutes; the Coordinators' checks don't wait for the
    // Chief's interval (15 minutes), which stays as it was
    let t1 = ids::now_ms();
    assert!(t.beat(t1).await.is_empty());
    assert!(t.beat(t1 + MIN).await.is_empty());
    assert_eq!(t.all_checks(), 0);

    let s = t.beat(t1 + 2 * MIN).await;
    assert_eq!(team::agent(&t.st.db, &t.chief).unwrap().board_check_minutes, Some(15), "the Chief's interval is kept");
    assert_eq!(s.iter().map(|s| (s.project.as_str(), s.status.as_str())).collect::<Vec<_>>(), [("GA", "succeeded"), ("HT", "succeeded")], "{s:?}");
    assert_eq!(t.calls().len(), 2, "two Claude Codes");
    for (project, key, card, other) in [(&t.ht, "HT", "HT-1", "GA-1"), (&t.ga, "GA", "GA-1", "HT-1")] {
        let s = s.iter().find(|s| s.project == key).unwrap();
        let agent = t.coordinator(project);
        let thread = t.thread(project);
        assert_eq!(s.thread_id, thread, "{key}: in its Coordinator's own thread");
        assert_eq!(s.posted, None, "{key}: it only read (get_overview), so nothing in the main chat");
        // the Coordinator's board_check run, in its thread, with no card
        let runs = t.checks(&agent.actor_id);
        assert_eq!(runs.len(), 1, "{key}");
        let run = &runs[0];
        assert_eq!((run.id.as_str(), run.task_id.as_deref(), run.role_key.as_deref(), run.status.as_str()),
                   (s.run_id.as_str(), None, Some("coordinator"), "succeeded"), "{key}");
        assert_eq!(gizai_core::runs::thread_of(&t.st.db, &run.id).unwrap().as_deref(), Some(thread.as_str()), "{key}");
        // Hersir's request in its thread names its own project's cards only
        let req = t.requests(&thread);
        assert_eq!(req.len(), 1, "{key}");
        let body = req[0].body_md.clone().unwrap_or_default();
        assert!(body.starts_with(&format!("Board check of {key}, ")) && body.ends_with(&format!(": 1 new finding: {card} (waiting)."))
                && !body.contains(other), "{key}: {body}");
        assert_eq!(req[0].meta, Some(json!({"kind": "board_check", "run": run.id})));
        assert_eq!(req[0].author_id, None, "Hersir's, not yours");
        // it shows in the thread as a turn does: its tool call and its last text, of its run
        assert_eq!(t.tool_rows(&thread), [("get_overview".to_string(), false)], "{key}");
        let said: Vec<ChatMessage> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "agent").collect();
        assert!(said.iter().all(|m| m.run_id.as_deref() == Some(run.id.as_str()) && m.author_id.as_deref() == Some(agent.actor_id.as_str())), "{key}");
        // what its Claude Code got: its own project's findings, the check's rules for its project, its own folder
        let call = t.calls().into_iter().find(|c| c["prompt"].as_str().unwrap_or_default().contains(card)).expect("its call");
        let prompt = call["prompt"].as_str().unwrap();
        assert!(prompt.contains("Board check") && !prompt.contains(other), "{key}: {prompt}");
        let sys = system_prompt(&call);
        assert!(sys.starts_with(&format!("You are {}, the Coordinator of {key} (", agent.name)), "{sys}");
        assert!(sys.contains(&format!("You are checking the board for {key} on the heartbeat")) && sys.contains(&format!("You coordinate {key} only")),
                "{sys}");
        assert!(!sys.contains("the Chief in Hersir"), "{sys}");
        assert!(call["cwd"].as_str().unwrap().ends_with(&format!("coordinators/{key}")), "{call}");
        let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
        assert!(argv.contains(&"--no-session-persistence".to_string()) && !argv.contains(&"--resume".to_string()), "a fresh session: {argv:?}");
        // the thread is free again
        assert!(!app_chat::checking_project(&t.st, project), "{key}");
    }
    // the Chief ran no check, and nothing came into the main chat
    assert!(t.checks(&t.chief).is_empty());
    assert!(t.main_msgs().is_empty(), "{:?}", t.main_msgs());
    assert!(!app_chat::checking(&t.st));
}

// ---- criterion 2, card test 2 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_nothing_new_since_its_last_check_gets_no_check_and_its_coordinators_own_changes_dont_count() {
    let t = setup().await;
    let t0 = ids::now_ms();
    let ht1 = t.card(&t.ht, "Export invoices");
    t.card(&t.ga, "Import contacts");
    // HT-64: two quiet minutes after the change
    assert!(t.beat(t0).await.is_empty());
    assert_eq!(t.beat(t0 + 2 * MIN).await.len(), 2);
    let n = t.calls().len();
    // nothing new anywhere: no check, nothing spent
    assert!(t.beat(t0 + 15 * MIN).await.is_empty());
    assert_eq!(t.calls().len(), n);
    // something new on HT's board only: HT's check, none for GA
    t.card(&t.ht, "Export contacts");
    let s = t.beat(t0 + 30 * MIN).await;
    assert_eq!(s.iter().map(|s| s.project.as_str()).collect::<Vec<_>>(), ["HT"], "{s:?}");
    assert_eq!((t.checks(&t.coordinator(&t.ht).actor_id).len(), t.checks(&t.coordinator(&t.ga).actor_id).len()), (2, 1));
    assert_eq!(t.calls().len(), n + 1);
    let req = t.requests(&t.thread(&t.ht));
    assert!(req[1].body_md.as_deref().unwrap_or_default().contains("HT-2 (waiting)"), "{:?}", req[1].body_md);
    // HT's Coordinator's own comment doesn't make its card new
    comments::add(&t.st.db, &t.coordinator(&t.ht).actor_id, &ht1, "I looked at this card", None).unwrap();
    assert!(t.beat(t0 + 45 * MIN).await.is_empty());
    // yours does, for HT only
    comments::add(&t.st.db, &t.st.you_id, &ht1, "This one is for the Backend Agent", None).unwrap();
    let s = t.beat(t0 + 60 * MIN).await;
    assert_eq!(s.iter().map(|s| s.project.as_str()).collect::<Vec<_>>(), ["HT"], "{s:?}");
    assert_eq!(t.checks(&t.coordinator(&t.ga).actor_id).len(), 1);
    assert!(t.checks(&t.chief).is_empty());
}

// ---- criterion 4, card test 4 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_holds_a_card_posts_its_answer_in_the_main_chat_marked_with_its_project() {
    let t = setup().await;
    let card = t.card(&t.ht, "Export invoices");
    t.will_call(json!([["update_task", {"task": "HT-1", "hold": "blocked", "hold_reason": "The API key is missing"}]]));
    let s = t.beat(ids::now_ms() + 2 * MIN).await;
    assert_eq!(s.len(), 1, "{s:?}");
    let s = &s[0];
    assert_eq!((s.project.as_str(), s.status.as_str()), ("HT", "succeeded"), "{s:?}");
    let held = tasks::get(&t.st.db, &card).unwrap();
    assert_eq!((held.hold.as_deref(), held.hold_reason.as_deref()), (Some("blocked"), Some("The API key is missing")), "the check held it");
    let thread = t.thread(&t.ht);
    assert_eq!(t.tool_rows(&thread), [("update_task".to_string(), false)]);
    // one answer in the main chat, by HT's Coordinator, of the check's run, marked with HT
    let posted = s.posted.clone().expect("it posted its answer");
    let answers: Vec<ChatMessage> = t.from_coordinators().into_iter().filter(|m| m.role == "agent").collect();
    assert_eq!(answers.len(), 1, "{:?}", t.main_msgs());
    let a = &answers[0];
    let agent = t.coordinator(&t.ht);
    assert_eq!((a.id.as_str(), a.author_id.as_deref(), a.run_id.as_deref()), (posted.as_str(), Some(agent.actor_id.as_str()), Some(s.run_id.as_str())));
    assert_eq!(a.meta, Some(json!({"kind": "coordinator", "project": "HT", "thread": thread, "check": true})));
    assert_eq!(a.body_md.as_deref(), s.summary.as_deref(), "its summary");
    assert_eq!(s.summary.as_deref(), Some("Done: HT-1."));
    assert_eq!(t.main_msgs().iter().filter(|m| m.role == "agent").count(), 1, "nothing else");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_whose_only_change_was_refused_posts_nothing() {
    let t = setup().await;
    t.card(&t.ht, "Export invoices");
    // a check never moves a card to Done: refused, so it did nothing
    t.will_call(json!([["move_task", {"task": "HT-1", "column": "Done"}]]));
    let s = t.beat(ids::now_ms() + 2 * MIN).await.remove(0);
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert_eq!(t.tool_rows(&t.thread(&t.ht)), [("move_task".to_string(), true)]);
    assert_eq!(s.posted, None);
    assert!(t.main_msgs().is_empty(), "{:?}", t.main_msgs());
}

// ---- what a check asks you ----

#[tokio::test(flavor = "multi_thread")]
async fn what_a_check_asks_waits_for_you_with_its_project_and_its_answer_comes_into_the_main_chat() {
    let t = setup().await;
    t.card(&t.ht, "Export invoices");
    t.will_call(json!([["ask_you", {"title": "Who builds HT-1?", "kind": "question", "tasks": ["HT-1"],
                                    "body_md": "Nobody is on HT-1. I recommend the Backend Agent.", "answers": ["Backend", "Wait"]}]]));
    let s = t.beat(ids::now_ms() + 2 * MIN).await.remove(0);
    assert_eq!(s.status, "succeeded", "{s:?}");
    let thread = t.thread(&t.ht);
    // asked in HT's Coordinator's thread, from the check's run, not in the main chat
    let items = chat::coordinator_items(&t.st.db).unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].thread_id, thread);
    assert_eq!(chat::message(&t.st.db, &items[0].id).unwrap().run_id.as_deref(), Some(s.run_id.as_str()));
    assert!(chat::waiting_items(&t.st.db).unwrap().is_empty(), "nothing the Chief asked");
    // under Waiting for you, with HT
    let w = waiting::entries(&t.st, true).unwrap();
    let e = w.iter().find(|e| e.id == items[0].id).expect("under Waiting for you");
    assert_eq!((e.kind.as_str(), e.project.as_ref().map(|p| p.id.as_str())), ("question", Some(t.ht.as_str())));
    // the check's answer comes into the main chat, marked with HT
    let posted = s.posted.clone().expect("it asked you something, so it posts");
    let a = chat::message(&t.st.db, &posted).unwrap();
    assert_eq!(a.meta, Some(json!({"kind": "coordinator", "project": "HT", "thread": thread, "check": true})));
}

// ---- the Coordinator's thread during a check ----

#[tokio::test(flavor = "multi_thread")]
async fn a_check_waits_while_its_coordinator_answers_in_its_thread_and_a_message_sent_during_a_check_goes_after_it() {
    let t = setup().await;
    let t0 = ids::now_ms();
    t.card(&t.ht, "Export invoices");
    t.card(&t.ga, "Import contacts");
    // HT's Coordinator answers in its thread
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "FAKE_CHAT_WAIT How is HT?", &t.st.you_id).await.unwrap();
    t.waits().await;
    // the beat (two quiet minutes on) checks GA only; HT's findings stay new
    let s = t.beat(t0 + 2 * MIN).await;
    assert_eq!(s.iter().map(|s| s.project.as_str()).collect::<Vec<_>>(), ["GA"], "{s:?}");
    t.go();
    let turn = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("its turn ended").unwrap();
    assert_eq!(turn.status, "succeeded", "{turn:?}");
    std::fs::remove_file(t.chat_dir().join("fake-go")).unwrap();
    std::fs::remove_file(t.chat_dir().join("fake-waiting")).unwrap();
    until("HT's thread is free", || gizai_lib::status_bar::status_bar(&t.st).unwrap().iter().all(|p| p.state != "working")).await;

    // the next beat checks HT; this check waits, and your message there meanwhile is queued
    t.card(&t.ht, "FAKE_CHAT_WAIT while HT is checked");
    let h = board::tick_all(&t.st, t0 + 15 * MIN).await;
    assert_eq!(h.len(), 1);
    t.waits().await;
    assert!(app_chat::checking_project(&t.st, &t.ht));
    let mine = gizai_lib::coordinator::send(&t.st, &t.ht, "And the invoices?", &t.st.you_id).await.unwrap();
    assert!(mine.queued, "it waits for the check");
    let n = t.calls().len();
    t.go();
    let s = tokio::time::timeout(Duration::from_secs(30), h.into_iter().next().unwrap()).await.unwrap().unwrap();
    assert_eq!((s.project.as_str(), s.status.as_str()), ("HT", "succeeded"), "{s:?}");
    // then your message goes, as a turn of HT's Coordinator in its own session
    until("your message went", || t.calls().len() == n + 1).await;
    let call = t.calls().last().unwrap().clone();
    assert!(call["prompt"].as_str().unwrap().ends_with("And the invoices?"), "{call}");
    assert!(!system_prompt(&call).contains("You are checking the board"), "a turn, not a check");
    until("its answer", || chat::messages(&t.st.db, &t.thread(&t.ht)).unwrap().last().is_some_and(|m| m.role == "agent"
        && m.run_id.as_deref() != Some(s.run_id.as_str()))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_in_the_coordinators_thread_stops_its_check() {
    let t = setup().await;
    t.card(&t.ht, "FAKE_CHAT_HANG Export invoices");
    let h = board::tick_all(&t.st, ids::now_ms() + 2 * MIN).await;
    assert_eq!(h.len(), 1);
    let thread = coordinator::thread_id(&t.st.db, &t.ht).unwrap().expect("its thread");
    until("the check runs", || t.checks(&t.coordinator(&t.ht).actor_id).iter().any(|r| r.status == "running")).await;
    app_chat::stop(&t.st, &thread);
    let s = tokio::time::timeout(Duration::from_secs(30), h.into_iter().next().unwrap()).await.unwrap().unwrap();
    assert_eq!((s.status.as_str(), s.error.as_deref(), s.posted.as_ref()), ("cancelled", Some("stopped"), None), "{s:?}");
    let last = chat::messages(&t.st.db, &thread).unwrap().into_iter().last().unwrap();
    assert_eq!((last.role.as_str(), last.body_md.as_deref()), ("system", Some("Stopped.")));
    assert!(!app_chat::checking(&t.st));
    assert!(t.main_msgs().is_empty());
}

// ---- criterion 7 ----

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_own_chat_turns_run_no_board_check() {
    let t = setup().await;
    t.card(&t.ht, "Export invoices");
    t.card(&t.ga, "Import contacts");
    for text in ["What is on the board?", "Check the board, please"] {
        let (thread, done) = app_chat::send(&t.st, Some(t.main.clone()), text.into(), None).await.unwrap();
        assert_eq!(thread, t.main);
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the Chief's turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
    }
    // no check ran: no board_check run of anyone, no request in a Coordinator's thread, and its turns got no check rules
    assert_eq!(t.all_checks(), 0);
    for p in [&t.ht, &t.ga] {
        if let Some(thread) = coordinator::thread_id(&t.st.db, p).unwrap() {
            assert!(t.requests(&thread).is_empty());
        }
    }
    assert!(!app_chat::checking(&t.st));
    for call in t.calls() {
        let sys = system_prompt(&call);
        assert!(!sys.contains("checking the board") && !call["prompt"].as_str().unwrap().contains("Board check"), "{call}");
    }
    assert_eq!(team::agent(&t.st.db, &t.chief).unwrap().board_checked_at, None, "the heartbeat didn't run either");
    // the heartbeat then checks both, by their Coordinators (HT-64: two quiet minutes on)
    let s = t.beat(ids::now_ms() + 2 * MIN).await;
    assert_eq!(s.iter().map(|s| s.project.as_str()).collect::<Vec<_>>(), ["GA", "HT"]);
    assert!(t.checks(&t.chief).is_empty());
}

// ---- an agent's question: criteria 5 and 6, card test 5 ----

/// The question fake-claude.sh asks with FAKE_ASKS (fixtures/run-asks.jsonl).
const QUESTION: &str = "CSV or JSON for the export?";

/// The Claude Code of a look at a question: keeps its arguments, prompt and folder in fake-lead.log next to itself, then
/// answers by a word in the prompt: LEAD_ANSWER answers, LEAD_ESCALATE leaves it to you.
const LEAD_FAKE: &str = r##"#!/usr/bin/env bash
here="$(cd "$(dirname "$0")" && pwd)"
case " $* " in
  *" --permission-prompt-tool stdio "*)
    IFS= read -r line
    prompt="$(printf '%s' "$line" | python3 -c 'import json, sys; m = json.load(sys.stdin); sys.stdout.write("\n".join(c["text"] for c in m["message"]["content"] if c.get("type") == "text"))')" ;;
  *) prompt="$(cat)" ;;
esac
{ printf 'argv>>'; printf '%s\n' "$@"; printf '<<argv\nprompt>>%s<<prompt\ncwd>>%s<<cwd\n' "$prompt" "$PWD"; } >> "$here/fake-lead.log"
init='{"type":"system","subtype":"init","session_id":"L1","model":"claude-opus-5-5","tools":["Read","Glob","Grep"]}'
say() {
  echo "$init"
  printf '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"%s"}]},"session_id":"L1"}\n' "$1"
  printf '{"type":"result","subtype":"success","is_error":false,"result":"%s","total_cost_usd":0.03,"num_turns":2,"session_id":"L1","usage":{"input_tokens":3000,"output_tokens":200}}\n' "$1"
}
case "$prompt" in
  *LEAD_ESCALATE*) say 'This is about money.\nHERSIR_RESULT: {\"outcome\":\"escalated\",\"reason\":\"the client pays per export, so it is about money\",\"options\":[\"CSV\",\"JSON\"],\"advice\":\"CSV\"}'; exit 0 ;;
  *LEAD_ANSWER*) say 'The repository exports CSV.\nHERSIR_RESULT: {\"outcome\":\"answered\",\"answer\":\"Use CSV with semicolons, as the export code does.\"}'; exit 0 ;;
esac
say 'No idea.'
"##;

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// Writes an executable script through a child `sh`, so this process never holds it open for writing ("Text file busy").
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// Adds a Claude Code CLI in Settings → Coding CLIs and returns its id.
fn add_cli(st: &AppState, name: &str, command: &str, env: &[&str]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: "claude_code".into(), command: command.into(), env: env.iter().map(|e| e.to_string()).collect(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

struct Q {
    st: AppState,
    /// Card HT-1.
    task: String,
    ht: String,
    /// The folders of the fakes: the Coordinators' CLI (Hersir's default one) and the Chief's own.
    coordinator_dir: PathBuf,
    chief_dir: PathBuf,
    _tmp: tempfile::TempDir,
}

/// Project HT (linked to a repository) with its Coordinator, which runs on Hersir's default Claude Code: the look fake. Card
/// HT-1 with `description`, the Backend Agent's, which runs on fake-claude.sh. The Chief (Chat on) on a CLI of its own, the
/// same fake in another folder: its log says whether it ran. Every column Manual.
fn question_setup(description: &str) -> Q {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    let (coordinator_dir, chief_dir) = (tmp.path().join("coordinator-cli"), tmp.path().join("chief-cli"));
    for d in [&coordinator_dir, &chief_dir] {
        std::fs::create_dir_all(d).unwrap();
        write_script(&d.join("claude"), LEAD_FAKE);
    }
    let fake = coordinator_dir.join("claude");
    // The fake ignores --mcp-config: any file will do as the helper.
    st.mcp_shim = Some(fake.clone());
    settings::set(&st.db, "claude_bin", &fake.to_string_lossy().to_string()).unwrap();
    let repo = tmp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"]);
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(repo.display().to_string()), ..Default::default() }).unwrap();
    gizai_lib::coordinator::after_save(&st, &st.you_id, &ht);
    assert!(coordinator::of(&st.db, &ht).unwrap().is_some(), "HT has its Coordinator");
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief_cli = add_cli(&st, "Chief CC", chief_dir.join("claude").to_str().unwrap(), &[]);
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), adapter: chief_cli,
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let be_cli = add_cli(&st, "Claude Code (prints its prompt)", RUN_FAKE, &["FAKE_TEMP=1"]);
    let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), adapter: be_cli,
        ..Default::default() }).unwrap();
    let team = team::get(&st.db, &team_id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let label = team.labels.iter().find(|l| l.name == "backend").unwrap().id.clone();
    let task = tasks::create(&st.db, &st.you_id, TaskInput { project_id: ht.clone(), title: "Export invoices as CSV".into(),
        description_md: description.into(), state_id: Some(todo), label_ids: vec![label], assignee_id: Some(be), ..Default::default() }).unwrap();
    for s in team.states {
        gizai_core::columns::set_column(&st.db, &st.you_id, &s.id, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
    }
    Q { st, task, ht, coordinator_dir, chief_dir, _tmp: tmp }
}

impl Q {
    /// The Backend Agent's run on the card, to its end: it asks.
    async fn asked(&self) -> Run {
        let s = gizai_lib::runs::run_once(&self.st, &self.task, None, None).await.unwrap();
        let run = core_runs::get(&self.st.db, &s.run_id).unwrap();
        assert_eq!(run.outcome.as_deref(), Some("needs_decision"), "{:?}", run.error);
        run
    }
    async fn settled(&self, asked: &str) -> ask_lead::Settled {
        let h = ask_lead::take(&self.st, asked).unwrap_or_else(|| panic!("nobody took the question of {asked}"));
        tokio::time::timeout(Duration::from_secs(60), h).await.expect("the look ended").unwrap()
    }
    fn coordinator(&self) -> team::Member {
        coordinator::of(&self.st.db, &self.ht).unwrap().unwrap()
    }
    fn thread(&self) -> String {
        coordinator::thread_id(&self.st.db, &self.ht).unwrap().expect("HT's Coordinator's thread")
    }
    fn comments_by(&self, actor: &str) -> Vec<String> {
        comments::list(&self.st.db, &self.task).unwrap().into_iter().filter(|c| c.author_id == actor).map(|c| c.body_md).collect()
    }
    /// The look's run: by HT's Coordinator, of trigger question, in its thread.
    fn look(&self, run_id: &str) -> Run {
        let look = core_runs::get(&self.st.db, run_id).unwrap();
        assert_eq!((look.agent_id.as_str(), look.trigger.as_str(), look.role_key.as_deref(), look.task_id.as_deref(), look.question_task_id.as_deref()),
                   (self.coordinator().actor_id.as_str(), "question", Some("coordinator"), None, Some(self.task.as_str())));
        assert_eq!(gizai_core::runs::thread_of(&self.st.db, &look.id).unwrap(), Some(self.thread()), "in HT's Coordinator's thread");
        look
    }
    /// Hersir's request for the look in HT's Coordinator's thread: the question, marked with the look's run and the run that asked.
    fn request(&self, look: &str, asked: &str) {
        let req: Vec<ChatMessage> = chat::messages(&self.st.db, &self.thread()).unwrap().into_iter().filter(|m| meta_kind(m) == Some("question")).collect();
        assert_eq!(req.len(), 1);
        assert_eq!((req[0].role.as_str(), req[0].meta.clone()), ("user", Some(json!({"kind": "question", "run": look, "asked": asked}))));
        assert!(req[0].body_md.as_deref().unwrap_or_default().contains(QUESTION), "{:?}", req[0].body_md);
    }
    fn coordinator_log(&self) -> String {
        std::fs::read_to_string(self.coordinator_dir.join("fake-lead.log")).unwrap_or_default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_question_on_an_ht_card_goes_to_hts_coordinator_which_answers_a_fact_it_can_check_on_the_card() {
    let q = question_setup("Export the invoices. FAKE_ASKS LEAD_ANSWER");
    let asked = q.asked().await;
    let s = q.settled(&asked.id).await;
    assert_eq!(s.state, "answered", "{:?}", s.reason);
    let look = q.look(s.run_id.as_deref().expect("its run"));
    assert_eq!((look.status.as_str(), look.summary_md.as_deref()), ("succeeded", Some("The repository exports CSV.")));
    q.request(&look.id, &asked.id);
    // the answer is HT's Coordinator's comment on the card, and the agent goes on with it
    let coordinator = q.coordinator();
    let answer = "Use CSV with semicolons, as the export code does.";
    let c = q.comments_by(&coordinator.actor_id);
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].contains(answer), "{}", c[0]);
    let (_, done) = s.continued.expect("the agent continued");
    let summary = done.await.unwrap();
    assert_eq!((summary.status.as_str(), summary.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", summary.error);
    let l = core_runs::get(&q.st.db, &asked.id).unwrap().lead.unwrap();
    assert_eq!((l.state.as_str(), l.run_id.as_deref(), l.answer.as_deref()), ("answered", Some(look.id.as_str()), Some(answer)));
    // the Coordinator's look: its rules for HT, only reading, in its own folder; the Chief's CLI never ran
    let log = q.coordinator_log();
    assert!(log.contains(&format!("You are {}, the Coordinator of HT (Hersir trimmed)", coordinator.name)), "{log}");
    assert!(log.contains("You only look things up") && log.contains("your read-only copy of HT's code"), "{log}");
    // the folder as the CLI's shell sees it: on macOS the temp folder /var/… is a link to /private/var/…
    let folder = q.st.data_dir.join("coordinators/HT").canonicalize().unwrap();
    assert!(log.contains(&format!("cwd>>{}<<cwd", folder.display())), "{log}");
    assert!(!q.chief_dir.join("fake-lead.log").exists(), "the Chief didn't look");
    // the thread shows it as a turn and is free again
    let said: Vec<ChatMessage> = chat::messages(&q.st.db, &q.thread()).unwrap().into_iter().filter(|m| m.role == "agent").collect();
    assert!(said.iter().any(|m| m.run_id.as_deref() == Some(look.id.as_str())), "{said:?}");
    until("HT's thread is free", || gizai_lib::status_bar::status_bar(&q.st).unwrap().iter().all(|p| p.state != "working")).await;
    // nothing in the main chat for it
    if let Some(main) = chat::main_thread_id(&q.st.db).unwrap() {
        assert!(chat::messages(&q.st.db, &main).unwrap().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_hts_coordinator_cant_settle_reaches_your_waiting_for_you() {
    let q = question_setup("Export the invoices. FAKE_ASKS LEAD_ESCALATE");
    let asked = q.asked().await;
    let s = q.settled(&asked.id).await;
    assert_eq!((s.state.as_str(), s.reason.as_deref()), ("escalated", Some("the client pays per export, so it is about money")));
    assert!(s.continued.is_none());
    let look = q.look(s.run_id.as_deref().expect("its run"));
    q.request(&look.id, &asked.id);
    // on hold for you, with HT's Coordinator's comment
    let card = tasks::get(&q.st.db, &q.task).unwrap();
    assert_eq!((card.hold.as_deref(), card.with_lead), (Some("needs_decision"), false));
    assert!(card.hold_reason.as_deref().unwrap_or_default().ends_with("escalated to you: the client pays per export, so it is about money"),
            "{:?}", card.hold_reason);
    let c = q.comments_by(&q.coordinator().actor_id);
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(c[0].contains("the client pays per export, so it is about money") && c[0].contains("My advice: CSV"), "{}", c[0]);
    // under Waiting for you, as HT-1
    let w = waiting::entries(&q.st, true).unwrap();
    let e = w.iter().find(|e| e.card.as_ref().is_some_and(|c| c.id == "HT-1")).unwrap_or_else(|| panic!("HT-1 under Waiting for you: {w:?}"));
    assert_eq!(e.project.as_ref().map(|p| p.id.as_str()), Some(q.ht.as_str()));
    assert!(tasks::needs_you(&q.st.db, &q.st.you_id).unwrap().iter().any(|t| t.id == q.task));
    assert!(!q.chief_dir.join("fake-lead.log").exists(), "the Chief didn't look");
}

// ---- HT-64: watching the boards off ----

#[tokio::test(flavor = "multi_thread")]
async fn with_watching_the_boards_off_an_agents_question_still_goes_to_hts_coordinator() {
    let q = question_setup("Export the invoices. FAKE_ASKS LEAD_ANSWER");
    let mut set = gizai_lib::runs::get_settings(&q.st);
    assert!(set.watch_boards, "on by default");
    set.watch_boards = false;
    gizai_lib::runs::save_settings(&q.st, &set).unwrap();
    assert!(!gizai_lib::runs::get_settings(&q.st).watch_boards);
    let asked = q.asked().await;
    let s = q.settled(&asked.id).await;
    assert_eq!(s.state, "answered", "{:?}", s.reason);
    let look = q.look(s.run_id.as_deref().expect("its run"));
    q.request(&look.id, &asked.id);
    assert_eq!(q.comments_by(&q.coordinator().actor_id).len(), 1, "HT's Coordinator answered on the card");
    let (_, done) = s.continued.expect("the agent continued");
    let summary = done.await.unwrap();
    assert_eq!(summary.status, "succeeded", "{:?}", summary.error);
    // and no board check meanwhile, also on a beat
    assert!(board::tick_all(&q.st, ids::now_ms() + 15 * MIN).await.is_empty());
    let checks: i64 = q.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM runs WHERE trigger='board_check'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(checks, 0);
}
