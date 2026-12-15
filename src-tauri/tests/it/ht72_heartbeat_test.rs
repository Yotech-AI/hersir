// Linux and macOS only: the turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-72 QA: the Chief's heartbeat. Every N minutes (the Chief's `board_check_minutes`) Hersir looks across the boards in code
//! for what is stuck, and the Chief gets a short turn only for what is new. End to end with the fake Claude Code (never the
//! real one). The Coordinators' own checks (HT-64) aren't run here: what a Coordinator saw, and when, is written as its finished
//! board check (`saw`), so the heartbeat's limits (30 and 60 minutes) can be reached without waiting.
//! - The heartbeat at 5 minutes with nothing stuck: no turn, nothing spent, and it still looks every 5 minutes.
//! - A card whose run stopped part way, that nobody continued for 60 minutes: one turn of the Chief, which hands it to HT
//!   Coordinator; later beats start no turn for it until it changes.
//! - A card the Chief handed on that is still stuck 60 minutes later: one more turn, which tells you, once.
//! - A finding a paused HT Coordinator hasn't taken for 30 minutes: one turn whose line names HT Coordinator and what to do;
//!   its answer comes into the main chat once, and no work goes to HT Coordinator.
//! - A question for you, a card in Review and a card waiting for its builds_on are never stuck.
//! - A turn with nothing to do posts nothing in the main chat.
//! - An empty interval, watching the boards off or agents paused: no look and no turn.
//! - Three failed turns in a row pause the heartbeat; changing the interval starts it again.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::{board as core_board, chat, coordinator, ids, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, board, chat as app_chat, heartbeat, mcp, runs, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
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

struct T {
    st: AppState,
    chief: String,
    main: String,
    /// Projects HT and GA, which the Chief made, so each has its Coordinator.
    ht: String,
    ga: String,
    /// An agent for the card runs.
    be: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief with its heartbeat at 5 minutes, Hersir's MCP server, the main chat, projects HT
/// and GA with their Coordinators, and a Backend Agent.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(5), ..Default::default() }).unwrap();
    let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() })
        .unwrap();
    let server = mcp::start(&st).unwrap();
    let mut made = vec![];
    for (name, key) in [("Hersir trimmed", "HT"), ("Gizai", "GA")] {
        let v = tools::call(&st, &chief, "create_project", json!({"name": name, "key": key})).await.unwrap();
        let id = v["project"]["id"].as_str().unwrap().to_string();
        if coordinator::of(&st.db, &id).unwrap().is_none() {
            gizai_lib::coordinator::after_save(&st, &st.you_id, &id);
        }
        made.push(id);
    }
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht: made[0].clone(), ga: made[1].clone(), be, _dir: dir, _server: server }
}

fn meta_kind(m: &ChatMessage) -> Option<&str> {
    m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str)
}

impl T {
    fn state(&self, category: &str) -> String {
        let team = team::get(&self.st.db, &team::list(&self.st.db).unwrap()[0].id).unwrap();
        team.states.iter().find(|s| s.category == category).unwrap().id.clone()
    }
    /// A card of `project` in the first column of `category` (To do, In progress and Testing are Auto on a new team).
    fn card(&self, project: &str, category: &str, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(),
            state_id: Some(self.state(category)), ..Default::default() }).unwrap()
    }
    fn hold(&self, task: &str, kind: &str, why: &str) {
        tasks::update(&self.st.db, &self.st.you_id, task, TaskPatch { hold: Some(kind.into()), hold_reason: Some(why.into()),
            ..Default::default() }).unwrap();
    }
    /// The card's run by the Backend Agent stopped at a limit, part way.
    fn stopped_run(&self, task: &str) {
        let r = core_runs::create(&self.st.db, &self.be, task, "backend", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
        core_runs::finish(&self.st.db, &r, "timed_out", None, 0, 0, 0, Some("it stopped at the 45 min limit")).unwrap();
    }
    fn coordinator(&self, project: &str) -> team::Member {
        coordinator::of(&self.st.db, project).unwrap().expect("its Coordinator")
    }
    /// The project's Coordinator saw every finding of the project as it is now, `ago` ms ago: its finished board check.
    fn coordinator_saw(&self, project: &str, ago: i64) {
        let agent = self.coordinator(project);
        let mine: Vec<core_board::Finding> = board::findings(&self.st, ids::now_ms()).unwrap().into_iter()
            .filter(|f| f.project_id.as_deref() == Some(project)).collect();
        assert!(!mine.is_empty(), "the project has findings");
        let thread = coordinator::thread_id(&self.st.db, project).unwrap();
        let run = core_board::create_run_in(&self.st.db, &agent.actor_id, thread.as_deref(), "S", "/tmp", "/tmp/c.jsonl",
                                            &core_board::seen_of(&mine)).unwrap();
        core_board::finish_run(&self.st.db, &run, "succeeded", 0, 0, 0, None, Some("Looked.")).unwrap();
        self.st.db.write(None, |w| {
            w.conn().execute("UPDATE runs SET created_at = created_at - ?2, started_at = created_at - ?2 WHERE id=?1",
                             rusqlite::params![run, ago])?;
            Ok(())
        }).unwrap();
    }
    fn chief(&self) -> team::Member {
        team::agent(&self.st.db, &self.chief).unwrap()
    }
    /// One beat of the heartbeat at `now`: the turn it started, to its end.
    async fn beat(&self, now: i64) -> Option<app_chat::HeartbeatSummary> {
        let h = heartbeat::tick(&self.st, now).await?;
        Some(tokio::time::timeout(Duration::from_secs(30), h).await.expect("the heartbeat's turn finished").unwrap())
    }
    /// The Chief's board_check runs (its heartbeat's turns), newest first.
    fn turns(&self) -> Vec<Run> {
        core_runs::list_for_agent(&self.st.db, &self.chief, 100).unwrap().into_iter().filter(|r| r.trigger == "board_check").collect()
    }
    /// The chat a run is in (`runs.chat_thread_id`).
    fn thread_of(&self, run: &str) -> Option<String> {
        self.st.db.read(|c| Ok(c.query_row("SELECT chat_thread_id FROM runs WHERE id=?1", [run], |r| r.get(0))?)).unwrap()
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
    /// The starts of Claude Code for the heartbeat's turns (a hand-over also starts the Coordinator's own turn), oldest first.
    fn heartbeat_calls(&self) -> Vec<Value> {
        self.calls().into_iter().filter(|c| c["prompt"].as_str().is_some_and(|p| p.starts_with("Heartbeat, "))).collect()
    }
    /// The message of the latest turn of the heartbeat.
    fn prompt(&self) -> String {
        self.heartbeat_calls().last().expect("a turn of the heartbeat")["prompt"].as_str().unwrap().to_string()
    }
    fn argv(&self) -> Vec<String> {
        serde_json::from_value(self.heartbeat_calls().last().expect("a turn of the heartbeat")["argv"].clone()).unwrap()
    }
    fn system_prompt(&self) -> String {
        let argv = self.argv();
        argv[argv.iter().position(|a| a == "--append-system-prompt").expect("its rules") + 1].clone()
    }
    fn main_msgs(&self) -> Vec<ChatMessage> {
        chat::messages(&self.st.db, &self.main).unwrap()
    }
    /// The heartbeat's answers in the main chat (`meta.kind` heartbeat).
    fn posts(&self) -> Vec<ChatMessage> {
        self.main_msgs().into_iter().filter(|m| meta_kind(m) == Some("heartbeat")).collect()
    }
    fn thread(&self, project: &str) -> String {
        coordinator::thread_id(&self.st.db, project).unwrap().expect("its Coordinator's thread")
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    /// The project's Coordinator's turns are done: nothing runs or waits in its thread.
    async fn idle(&self, project: &str) {
        let th = self.thread(project);
        self.until("the Coordinator to be done", || !app_chat::live(&self.st).iter().any(|l| l.thread_id == th)
            && chat::queue(&self.st.db, &th).unwrap().is_empty()).await;
    }
}

// ---- criterion 1 ----

#[tokio::test(flavor = "multi_thread")]
async fn with_the_heartbeat_at_5_minutes_and_nothing_stuck_no_turn_of_the_chief_runs_and_nothing_is_spent() {
    let t = setup().await;
    // a card that waits in To do with no agent on the column, and one on hold its Coordinator saw 10 minutes ago
    t.card(&t.ht, "ready", "Export invoices");
    let held = t.card(&t.ht, "ready", "Export contacts");
    t.hold(&held, "blocked", "The API key is missing");
    t.coordinator_saw(&t.ht, 10 * MIN);
    assert!(t.chief().board_checked_at.is_none());
    let now = ids::now_ms();
    for m in [0, 5, 10, 15, 20, 25] {
        assert!(t.beat(now + m * MIN).await.is_none(), "{m}: nothing stuck");
        assert_eq!(t.chief().board_checked_at, Some(now + m * MIN), "{m}: it looked, every 5 minutes");
    }
    // not due 3 minutes after its last look
    assert!(t.beat(now + 28 * MIN).await.is_none());
    assert_eq!(t.chief().board_checked_at, Some(now + 25 * MIN), "no look before the interval passed");
    assert!(t.turns().is_empty(), "no turn of the Chief");
    assert!(t.calls().is_empty(), "no Claude Code started: nothing spent");
    assert!(t.posts().is_empty());
}

// ---- criterion 2 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_card_whose_run_stopped_part_way_and_nobody_continued_for_60_minutes_gets_one_turn_that_hands_it_to_ht_coordinator() {
    let t = setup().await;
    let card = t.card(&t.ht, "in_progress", "Export invoices"); // HT-1
    t.stopped_run(&card);
    let coord = t.coordinator(&t.ht).name;
    assert_eq!(coord, "HT Coordinator");
    // its Coordinator saw it 59 minutes ago: not stuck yet
    t.coordinator_saw(&t.ht, 59 * MIN);
    let now = ids::now_ms();
    assert!(t.beat(now).await.is_none(), "59 minutes is not 60");
    assert!(t.calls().is_empty());

    // 61 minutes after its Coordinator saw it, at the next beat
    t.will_call(json!([["hand_to_coordinator", {"project": "HT",
        "request_md": "HT-1's run stopped at a limit about an hour ago and nobody continued it. Please get it moving."}]]));
    let s = t.beat(now + 5 * MIN).await.expect("a turn of the Chief");
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(s.acted, "it handed the card on: {s:?}");
    assert_eq!(t.heartbeat_calls().len(), 1, "one turn of the Chief");

    // its message: one line for the card, with what is stuck, for how long and who saw it
    let prompt = t.prompt();
    assert!(prompt.starts_with("Heartbeat, ") && prompt.contains("What Hersir found stuck on the boards that you weren't told of yet:"), "{prompt}");
    let line = format!("- HT-1 (In progress, HT): Its run stopped at a limit: it stopped at the 45 min limit. Stuck for 1 h 4 min; \
                        {coord} saw it 1 h 4 min ago and it hasn't moved since.");
    assert!(prompt.contains(&line), "{prompt}");
    assert!(prompt.contains("Nothing to do."), "{prompt}");
    // its rules: a check's, the heartbeat's own
    let sys = t.system_prompt();
    assert!(sys.contains("This is your heartbeat") && sys.contains("hand it to its project's Coordinator with hand_to_coordinator, once")
            && sys.contains("Nothing else: no planning, no code reading, no research"), "{sys}");
    // a fresh session that is never resumed
    let argv = t.argv();
    assert!(argv.contains(&"--no-session-persistence".to_string()) && !argv.contains(&"--resume".to_string()), "{argv:?}");

    // the Chief's board_check run, in no chat
    let turns = t.turns();
    assert_eq!(turns.len(), 1);
    assert_eq!((turns[0].id.as_str(), turns[0].status.as_str(), t.thread_of(&turns[0].id), turns[0].role_key.as_deref()),
               (s.run_id.as_str(), "succeeded", None, Some("lead")));
    // the hand-over went to HT Coordinator's thread, as the Chief's
    let handed: Vec<ChatMessage> = chat::messages(&t.st.db, &t.thread(&t.ht)).unwrap().into_iter()
        .filter(|m| m.role == "user" && m.body_md.as_deref().unwrap_or_default().contains("HT-1's run stopped at a limit")).collect();
    assert_eq!(handed.len(), 1, "one hand-over to HT Coordinator");
    // its answer in the main chat, as the Chief's
    let posts = t.posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!((posts[0].role.as_str(), posts[0].author_id.as_deref(), posts[0].run_id.as_deref()), ("agent", Some(t.chief.as_str()), Some(s.run_id.as_str())));
    assert_eq!(posts[0].meta, Some(json!({"kind": "heartbeat", "run": s.run_id})));
    assert_eq!(s.posted.as_deref(), Some(posts[0].id.as_str()));
    t.idle(&t.ht).await;
    let n = t.calls().len();

    // later beats start no turn for that card
    for m in [10, 15, 20, 35, 50, 55] {
        assert!(t.beat(now + m * MIN).await.is_none(), "{m}: nothing new");
    }
    assert_eq!(t.turns().len(), 1);
    assert_eq!(t.calls().len(), n, "nothing spent");
    assert_eq!(t.posts().len(), 1);

    // until it changes: it goes on hold, its Coordinator sees it so, and an hour later it still stands: one more turn, for the
    // card as it is now
    t.hold(&card, "blocked", "The test database is gone");
    t.coordinator_saw(&t.ht, 0);
    let s = t.beat(now + 65 * MIN).await.expect("a turn for the card as it is now");
    assert_eq!(s.status, "succeeded", "{s:?}");
    let prompt = t.prompt();
    assert!(prompt.contains("- HT-1 (In progress, HT): On hold (blocked): The test database is gone. Stuck for "), "{prompt}");
    assert!(!prompt.contains("stopped at a limit"), "only what changed: {prompt}");
    assert_eq!(t.turns().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_handed_on_that_is_still_stuck_60_minutes_later_gets_one_more_turn_that_tells_you_once() {
    let t = setup().await;
    let card = t.card(&t.ht, "in_progress", "Export invoices"); // HT-1
    t.stopped_run(&card);
    t.coordinator_saw(&t.ht, 61 * MIN);
    let now = ids::now_ms();
    t.will_call(json!([["hand_to_coordinator", {"project": "HT", "request_md": "HT-1 stands still: please look."}]]));
    let first = t.beat(now).await.expect("the first turn");
    assert!(first.acted, "{first:?}");
    t.idle(&t.ht).await;
    assert!(t.beat(now + 55 * MIN).await.is_none(), "55 minutes after: nothing new");

    // an hour after the Chief handed it on, it is still stuck: one turn, for you
    let s = t.beat(now + 62 * MIN).await.expect("a turn for the card still stuck");
    assert_eq!(s.status, "succeeded", "{s:?}");
    let prompt = t.prompt();
    assert!(prompt.contains("- HT-1 (In progress, HT): still stuck 1 h ") && prompt.contains(" after you were told of it: Its run stopped at a limit"),
            "{prompt}");
    assert!(prompt.contains("HT Coordinator hasn't moved it."), "{prompt}");
    assert!(!prompt.contains("handed"), "the line doesn't say it was handed on: {prompt}");
    // it is for you: its answer comes into the main chat although it handed nothing on
    assert!(!s.acted, "{s:?}");
    assert!(s.posted.is_some(), "{s:?}");
    assert_eq!(t.posts().len(), 2, "the first turn's and this one's");

    // once: later beats start no turn for it
    for m in [67, 90, 125, 200] {
        assert!(t.beat(now + m * MIN).await.is_none(), "{m}");
    }
    assert_eq!(t.turns().len(), 2);
}

// ---- criterion 3 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_finding_a_paused_ht_coordinator_has_not_taken_for_30_minutes_tells_you_once_naming_it_and_what_to_do_and_hands_it_no_work() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices"); // HT-1
    t.hold(&card, "blocked", "The API key is missing");
    let coord = t.coordinator(&t.ht);
    team::set_agent_status(&t.st.db, &t.st.you_id, &coord.actor_id, "paused").unwrap();
    let t0 = ids::now_ms();
    // HT-64's beat sees it new every minute, but HT Coordinator can't take it
    let beat = async |m: i64| {
        assert!(board::tick_all(&t.st, t0 + m * MIN).await.is_empty(), "{m}: HT Coordinator is paused");
        t.beat(t0 + m * MIN).await
    };
    for m in [0, 5, 10, 25] {
        assert!(beat(m).await.is_none(), "{m}: not 30 minutes yet");
    }
    assert!(t.calls().is_empty(), "nothing spent");

    let s = beat(31).await.expect("a turn of the Chief");
    assert_eq!(s.status, "succeeded", "{s:?}");
    let prompt = t.prompt();
    let line = "- HT Coordinator (HT) hasn't taken 1 new finding (HT-1) for 31 min. Why: HT Coordinator is paused. \
                What to do: resume HT Coordinator on the Team page.";
    assert!(prompt.contains(line), "{prompt}");
    let sys = t.system_prompt();
    assert!(sys.contains("A Coordinator that can't run") && sys.contains("don't hand it work"), "{sys}");
    // it hands HT Coordinator no work
    assert!(!s.acted, "{s:?}");
    let handed = coordinator::thread_id(&t.st.db, &t.ht).unwrap()
        .map(|th| chat::messages(&t.st.db, &th).unwrap().into_iter().filter(|m| m.role == "user").count()).unwrap_or(0);
    assert_eq!(handed, 0, "no message to HT Coordinator");
    // it tells you in the main chat, once
    let posts = t.posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!((posts[0].role.as_str(), posts[0].author_id.as_deref()), ("agent", Some(t.chief.as_str())));
    for m in [36, 41, 60, 120] {
        assert!(beat(m).await.is_none(), "{m}: told once");
    }
    assert_eq!(t.turns().len(), 1);
    assert_eq!(t.posts().len(), 1);
}

// ---- criterion 4 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_question_for_you_a_card_in_review_and_a_card_waiting_for_its_builds_on_are_never_stuck() {
    let t = setup().await;
    // per project: one card that is stuck (on hold in To do), a question for you, a card in Review held after a refused merge,
    // and a card in To do that builds on a card on hold
    let make = |project: &str| {
        let stuck = t.card(project, "ready", "Export invoices");
        t.hold(&stuck, "blocked", "The API key is missing");
        let question = t.card(project, "ready", "Date format");
        t.hold(&question, "needs_decision", "Which date format do you want?");
        let review = t.card(project, "review", "Invoice PDF");
        assert!(tasks::hold_refused_merge(&t.st.db, &review, "merge_conflict", "GitHub refused the merge: pull request #7 has merge conflicts").unwrap());
        let base = t.card(project, "backlog", "Base");
        t.hold(&base, "blocked", "Waits for a key");
        let after = tasks::create_with(&t.st.db, &t.st.you_id, TaskInput { project_id: project.into(), title: "After".into(),
            state_id: Some(t.state("ready")), ..Default::default() }, None, &[base]).unwrap();
        (stuck, question, review, after)
    };
    let ht = make(&t.ht);
    let ga = make(&t.ga);
    // each is a finding on the board
    let all = board::findings(&t.st, ids::now_ms()).unwrap();
    let of = |task: &str| all.iter().filter(|f| f.task_id == task).map(|f| format!("{}:{}", f.kind, f.code)).collect::<Vec<_>>();
    for (stuck, question, review, after) in [&ht, &ga] {
        assert_eq!(of(stuck), ["held:blocked"]);
        assert_eq!(of(question), ["held:needs_decision"]);
        assert_eq!(of(review), ["held:merge_conflict"]);
        assert_eq!(of(after), ["waiting:builds_on_blocked"]);
    }
    // HT: its Coordinator saw them two hours ago. GA: its Coordinator is paused and hasn't taken them for 31 minutes.
    t.coordinator_saw(&t.ht, 120 * MIN);
    team::set_agent_status(&t.st.db, &t.st.you_id, &t.coordinator(&t.ga).actor_id, "paused").unwrap();
    let t0 = ids::now_ms();
    // HT-110: nothing new, but HT's Coordinator has had no check for 2 hours: one quiet safety check, and no more after it
    let safety = board::tick_all(&t.st, t0).await;
    assert_eq!(safety.len(), 1, "HT's safety check");
    for h in safety {
        let s = tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap();
        assert_eq!(s.project, "HT", "{s:?}");
    }
    assert!(board::tick_all(&t.st, t0 + 31 * MIN).await.is_empty());

    let items = heartbeat::look(&t.st, t0 + 31 * MIN).unwrap();
    let got: Vec<(String, String, Option<String>)> = items.iter().map(|i| (i.kind.clone(), i.project.clone(), i.task.clone())).collect();
    assert_eq!(got, [("coordinator".to_string(), "GA".to_string(), None), ("card".to_string(), "HT".to_string(), Some("HT-1".to_string()))],
               "{items:?}");
    assert_eq!(items[0].what, "hasn't taken 1 new finding (GA-1)", "only the stuck card: {items:?}");
    assert_eq!(items[1].code, "held:blocked");
}

// ---- criterion 5 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_with_nothing_to_do_posts_nothing_in_the_main_chat() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices");
    t.hold(&card, "blocked", "The API key is missing");
    t.coordinator_saw(&t.ht, 61 * MIN);
    let before = t.main_msgs().len();
    // the turn only reads (get_overview): it hands nothing on, and a card for a Coordinator is nothing for you
    let s = t.beat(ids::now_ms()).await.expect("a turn of the Chief");
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(!s.acted && s.posted.is_none(), "{s:?}");
    assert_eq!(t.main_msgs().len(), before, "nothing in the main chat");
    assert!(t.posts().is_empty());
    // the turn is recorded all the same, as the Chief's board check, with its summary
    let turns = t.turns();
    assert_eq!(turns.len(), 1);
    assert_eq!((turns[0].status.as_str(), t.thread_of(&turns[0].id)), ("succeeded", None));
}

// ---- criterion 6 ----

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_interval_watching_the_boards_off_or_agents_paused_gives_no_look_and_no_turn() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices");
    t.hold(&card, "blocked", "The API key is missing");
    t.coordinator_saw(&t.ht, 61 * MIN);
    let now = ids::now_ms();
    let quiet = async |what: &str| {
        for m in [0, 5, 60, 1440] {
            assert!(t.beat(now + m * MIN).await.is_none(), "{what}, {m}: no turn");
        }
        assert_eq!(t.chief().board_checked_at, None, "{what}: no look");
        assert!(t.calls().is_empty(), "{what}: nothing spent");
    };

    // an empty interval: 0 through update_agent
    tools::call(&t.st, &t.st.you_id, "update_agent", json!({"agent": "Chief", "board_check_minutes": 0})).await.unwrap();
    assert_eq!(t.chief().board_check_minutes, None, "0 is off");
    quiet("off").await;
    tools::call(&t.st, &t.st.you_id, "update_agent", json!({"agent": "Chief", "board_check_minutes": 5})).await.unwrap();
    assert_eq!(t.chief().board_check_minutes, Some(5));

    // watching the boards off
    let mut set = runs::get_settings(&t.st);
    set.watch_boards = false;
    runs::save_settings(&t.st, &set).unwrap();
    quiet("watching the boards off").await;
    set.watch_boards = true;
    runs::save_settings(&t.st, &set).unwrap();

    // agents paused in Settings
    settings::set(&t.st.db, "agents_paused", &true).unwrap();
    quiet("agents paused").await;
    settings::set(&t.st.db, "agents_paused", &false).unwrap();

    // all on again: the card is stuck, so there was something to look at
    let s = t.beat(now).await.expect("a turn once the heartbeat may beat");
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert_eq!(t.chief().board_checked_at, Some(now));
}

// ---- criterion 7 ----

#[tokio::test(flavor = "multi_thread")]
async fn three_failed_turns_in_a_row_pause_the_heartbeat_and_changing_the_interval_starts_it_again() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices");
    // the fake fails each turn whose message names this card
    t.hold(&card, "blocked", "FAKE_CHAT_FAIL");
    t.coordinator_saw(&t.ht, 61 * MIN);
    let now = ids::now_ms();
    for (i, m) in [0, 5, 10].into_iter().enumerate() {
        let s = t.beat(now + m * MIN).await.expect("a turn");
        assert_eq!(s.status, "failed", "{s:?}");
        assert_eq!(s.paused.is_some(), i == 2, "the third pauses it: {s:?}");
        assert!(s.posted.is_none(), "{s:?}");
    }
    let paused = t.chief().board_check_paused.expect("the heartbeat paused");
    assert!(paused.starts_with("3 board checks in a row failed."), "{paused}");
    let notes: Vec<String> = t.main_msgs().into_iter().filter_map(|m| m.body_md).filter(|b| b.starts_with("The Chief's heartbeat paused: ")).collect();
    assert_eq!(notes.len(), 1, "a note in the main chat says so: {notes:?}");
    assert!(notes[0].ends_with("Change its interval to start it again."), "{notes:?}");
    assert_eq!(t.turns().iter().filter(|r| r.status == "failed").count(), 3);

    // paused: no look and no turn
    let n = t.calls().len();
    for m in [15, 20, 60] {
        assert!(t.beat(now + m * MIN).await.is_none(), "{m}");
    }
    assert_eq!(t.calls().len(), n, "nothing spent");
    assert_eq!(t.chief().board_checked_at, Some(now + 10 * MIN), "no look while paused");

    // changing the interval starts it again
    tools::call(&t.st, &t.st.you_id, "update_agent", json!({"agent": "Chief", "board_check_minutes": 10})).await.unwrap();
    let chief = t.chief();
    assert_eq!((chief.board_check_minutes, chief.board_check_paused.as_deref()), (Some(10), None));
    let s = t.beat(now + 70 * MIN).await.expect("a turn once more");
    assert_eq!(s.status, "failed", "{s:?}");
    assert!(s.paused.is_none(), "it counts from 0 again: {s:?}");
    assert_eq!(t.chief().board_check_paused, None);
    assert_eq!(t.turns().len(), 4);
}

// ---- what the hand-over lists besides the criteria ----

#[tokio::test(flavor = "multi_thread")]
async fn a_card_the_chief_asked_you_about_that_still_waits_for_you_is_never_stuck() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices"); // HT-1
    t.hold(&card, "blocked", "The API key is missing");
    let other = t.card(&t.ht, "ready", "Export contacts"); // HT-2
    t.hold(&other, "blocked", "The API key is missing too");
    t.coordinator_saw(&t.ht, 120 * MIN);
    let stuck = |items: &[gizai_core::heartbeat::Stuck]| items.iter().filter_map(|i| i.task.clone()).collect::<Vec<_>>();
    assert_eq!(stuck(&heartbeat::look(&t.st, ids::now_ms()).unwrap()), ["HT-1", "HT-2"]);
    // the Chief asks you about HT-1: it waits for you in the main chat
    tools::call(&t.st, &t.chief, "ask_you", json!({"title": "The API key", "kind": "question",
        "body_md": "Where can the agents find the API key?", "tasks": ["HT-1"]})).await.unwrap();
    assert_eq!(stuck(&heartbeat::look(&t.st, ids::now_ms()).unwrap()), ["HT-2"], "HT-1 is yours to answer");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_next_chat_turn_hears_what_its_heartbeat_said_and_its_session_stays_the_main_chats() {
    let t = setup().await;
    // you talk with the Chief first: the main chat has its session
    let (thread, done) = app_chat::send(&t.st, Some(t.main.clone()), "Good morning".into(), None).await.unwrap();
    assert_eq!(thread, t.main);
    let first = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the Chief's turn finished").unwrap();
    assert_eq!(first.status, "succeeded", "{first:?}");
    let session = chat::get_thread(&t.st.db, &t.main).unwrap().session_id.expect("the main chat's session");

    // a paused HT Coordinator hasn't taken its finding for 31 minutes: the heartbeat tells you in the main chat
    let card = t.card(&t.ht, "ready", "Export invoices");
    t.hold(&card, "blocked", "The API key is missing");
    team::set_agent_status(&t.st.db, &t.st.you_id, &t.coordinator(&t.ht).actor_id, "paused").unwrap();
    let t0 = ids::now_ms();
    assert!(board::tick_all(&t.st, t0).await.is_empty());
    assert!(t.beat(t0).await.is_none());
    assert!(board::tick_all(&t.st, t0 + 31 * MIN).await.is_empty());
    let s = t.beat(t0 + 31 * MIN).await.expect("a turn of the heartbeat");
    let said = t.posts()[0].body_md.clone().unwrap();
    assert!(s.posted.is_some() && !said.is_empty(), "{s:?}");
    // its turn left the main chat's session as it was
    assert_eq!(chat::get_thread(&t.st.db, &t.main).unwrap().session_id.as_deref(), Some(session.as_str()));

    // your next message resumes the main chat's session, and hears what the heartbeat said meanwhile
    let (_, done) = app_chat::send(&t.st, Some(t.main.clone()), "Anything new?".into(), None).await.unwrap();
    let next = tokio::time::timeout(Duration::from_secs(30), done).await.expect("the Chief's turn finished").unwrap();
    assert_eq!(next.status, "succeeded", "{next:?}");
    let call = t.calls().last().unwrap().clone();
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    let resumed = argv.iter().position(|a| a == "--resume").map(|i| argv[i + 1].clone());
    assert_eq!(resumed.as_deref(), Some(session.as_str()), "{argv:?}");
    let prompt = call["prompt"].as_str().unwrap();
    assert!(prompt.contains(&format!("[Hersir: since the user's last message here, your heartbeat said in this chat:\n- {said}]")), "{prompt}");
    assert!(prompt.ends_with("Anything new?"), "{prompt}");
}
