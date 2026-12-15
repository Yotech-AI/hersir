// Linux and macOS only: the checks run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-64 QA: Hersir watches the boards every minute and wakes a project's Coordinator when something happens on its board.
//! End to end with the fake Claude Code (never the real one), with the Chief's own board check empty.
//! - A card put on hold in HT starts a check by HT's Coordinator within 3 minutes: two quiet minutes after the change.
//! - Two changes a minute apart in one project go in one check; a project with nothing new gets none, and nothing is spent.
//! - A card in Review on the hold of a refused merge wakes its project's Coordinator, with GitHub's words and the rule to ask you.
//! - A check's message lists the cards that reached Review, Deploy or Done since the Coordinator's last check; those alone
//!   start no check.
//! - Settings → Runs → watch the boards is on by default; off, no check starts.
//! - HT-110: a project with open findings whose Coordinator had no check for 2 hours gets one quiet safety check, and not before;
//!   your answer to a question and a failed run each wake the Coordinator once.
//! - HT-110: a new hold, a run that stopped or hit a limit, and an agent's question the Coordinator can't take in its own
//!   conversation each wake it once; a question it takes there starts no board check. A run that moves a card on, QA's fail,
//!   a hold taken off, a person's column move and a merge wake no one, and the next check lists them; its own moves it doesn't.
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::{chat, coordinator, ids, pulls, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, board, chat as app_chat, mcp, runs, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const MIN: i64 = 60_000;

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
pub(crate) fn shim() -> PathBuf {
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
    /// Projects HT and GA, which the Chief made, so each has its Coordinator.
    ht: String,
    ga: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code, the Chief with its board check empty, Hersir's MCP server and projects HT and GA.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: None, ..Default::default() }).unwrap();
    assert_eq!(team::agent(&st.db, &chief).unwrap().board_check_minutes, None, "the Chief's board check is empty");
    let server = mcp::start(&st).unwrap();
    let mut made = vec![];
    for (name, key) in [("Hersir trimmed", "HT"), ("Gizai", "GA")] {
        let v = tools::call(&st, &chief, "create_project", json!({"name": name, "key": key})).await.unwrap();
        made.push(v["project"]["id"].as_str().unwrap().to_string());
    }
    T { st, chief, ht: made[0].clone(), ga: made[1].clone(), _dir: dir, _server: server }
}

fn meta_kind(m: &ChatMessage) -> Option<&str> {
    m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str)
}

impl T {
    fn state(&self, category: &str) -> String {
        let team = team::get(&self.st.db, &team::list(&self.st.db).unwrap()[0].id).unwrap();
        team.states.iter().find(|s| s.category == category).unwrap().id.clone()
    }
    /// A card of `project` in the column of `category`. In To do, with no agent on it: a waiting finding at once.
    fn card(&self, project: &str, category: &str, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(),
            state_id: Some(self.state(category)), ..Default::default() }).unwrap()
    }
    fn hold(&self, task: &str, why: &str) {
        tasks::update(&self.st.db, &self.st.you_id, task, TaskPatch { hold: Some("blocked".into()), hold_reason: Some(why.into()),
            ..Default::default() }).unwrap();
    }
    fn move_to(&self, task: &str, category: &str) {
        std::thread::sleep(Duration::from_millis(3));
        tasks::move_to(&self.st.db, &self.st.you_id, task, &self.state(category), "a1").unwrap();
    }
    /// One beat at `now`: every check it started, to its end, sorted by project key.
    async fn beat(&self, now: i64) -> Vec<app_chat::CheckSummary> {
        let mut out = vec![];
        for h in board::tick_all(&self.st, now).await {
            out.push(tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap());
        }
        out.sort_by(|a, b| a.project.cmp(&b.project));
        out
    }
    fn projects(s: &[app_chat::CheckSummary]) -> Vec<&str> {
        s.iter().map(|s| s.project.as_str()).collect()
    }
    fn coordinator(&self, project: &str) -> team::Member {
        coordinator::of(&self.st.db, project).unwrap().expect("its Coordinator")
    }
    fn checks(&self, agent: &str) -> Vec<Run> {
        core_runs::list_for_agent(&self.st.db, agent, 100).unwrap().into_iter().filter(|r| r.trigger == "board_check").collect()
    }
    fn all_checks(&self) -> i64 {
        self.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM runs WHERE trigger='board_check'", [], |r| r.get(0))?)).unwrap()
    }
    /// Hersir's latest request for a board check in the project's Coordinator's thread.
    fn request(&self, project: &str) -> String {
        let thread = coordinator::thread_id(&self.st.db, project).unwrap().expect("its thread");
        chat::messages(&self.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user" && meta_kind(m) == Some("board_check"))
            .last().and_then(|m| m.body_md).unwrap_or_default()
    }
    /// What the fake Claude Code was started with, oldest first.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// The prompt of the latest start of Claude Code.
    fn prompt(&self) -> String {
        self.calls().last().expect("a start of Claude Code")["prompt"].as_str().unwrap().to_string()
    }
    fn system_prompt(&self) -> String {
        let call = self.calls().last().expect("a start of Claude Code").clone();
        let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
        argv[argv.iter().position(|a| a == "--append-system-prompt").expect("its rules") + 1].clone()
    }
    /// Sets the latest change of card `task` to `at` (Unix ms), as if it was made then: the board check counts two quiet
    /// minutes from a card's latest change (`Finding::changed_at`, from the change's clock).
    fn changed_at(&self, task: &str, at: i64) {
        self.st.db.write(None, |w| {
            let n = w.conn().execute("UPDATE changes SET hlc = ?1 || substr(hlc, instr(hlc, '-'))
                               WHERE seq = (SELECT max(seq) FROM changes WHERE row_id = ?2)", rusqlite::params![at.to_string(), task])?;
            assert_eq!(n, 1);
            Ok(())
        }).unwrap();
    }
}

// ---- criterion 1 ----

#[tokio::test(flavor = "multi_thread")]
async fn with_the_chiefs_board_check_empty_a_card_put_on_hold_in_ht_starts_a_check_by_hts_coordinator_within_3_minutes() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices");
    // its first check saw it waiting
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    let n = t.calls().len();
    assert!(t.beat(ids::now_ms() + 4 * MIN).await.is_empty(), "nothing new");

    // QA puts it on hold
    t.hold(&card, "The API key is missing");
    let held = ids::now_ms();
    assert!(t.beat(held).await.is_empty(), "the board may not be quiet yet");
    assert!(t.beat(held + MIN).await.is_empty());
    let s = t.beat(held + 2 * MIN).await;
    assert_eq!(T::projects(&s), ["HT"], "{s:?}");
    assert_eq!(s[0].status, "succeeded", "{s:?}");
    let agent = t.coordinator(&t.ht);
    assert_eq!(t.checks(&agent.actor_id).len(), 2, "by HT's Coordinator");
    assert!(t.checks(&t.chief).is_empty(), "not the Chief");
    assert_eq!(t.calls().len(), n + 1);
    let request = t.request(&t.ht);
    assert!(request.starts_with("Board check of HT, ") && request.ends_with(": 1 new finding: HT-1 (held)."), "{request}");
    let prompt = t.prompt();
    assert!(prompt.contains("What happened since your last check (") && prompt.contains("- HT-1 (To do): On hold (blocked): The API key is missing"),
            "{prompt}");
    assert_eq!(team::agent(&t.st.db, &t.chief).unwrap().board_check_minutes, None, "still empty");
}

// ---- criterion 2 ----

#[tokio::test(flavor = "multi_thread")]
async fn two_changes_a_minute_apart_go_in_one_check_and_a_project_with_nothing_new_gets_none_and_nothing_is_spent() {
    let t = setup().await;
    let (a, b) = (t.card(&t.ht, "ready", "Export invoices"), t.card(&t.ht, "ready", "Export contacts"));
    t.card(&t.ga, "ready", "Import contacts");
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["GA", "HT"], "the first checks saw them waiting");
    let n = t.calls().len();
    let ga_checks = t.checks(&t.coordinator(&t.ga).actor_id).len();

    // QA holds HT-1, and a minute later HT-2
    let t0 = ids::now_ms() + 5 * MIN;
    t.hold(&a, "The API key is missing");
    t.changed_at(&a, t0);
    assert!(t.beat(t0).await.is_empty());
    t.hold(&b, "Which date format?");
    t.changed_at(&b, t0 + MIN);
    assert!(t.beat(t0 + MIN).await.is_empty());
    assert!(t.beat(t0 + 2 * MIN).await.is_empty(), "two minutes after HT-1, one after HT-2: not quiet yet");
    assert_eq!(t.calls().len(), n, "nothing spent while it waits");
    // two quiet minutes after HT-2: one check with both, for HT only
    let s = t.beat(t0 + 3 * MIN).await;
    assert_eq!(T::projects(&s), ["HT"], "{s:?}");
    assert_eq!(t.calls().len(), n + 1, "one Claude Code");
    let request = t.request(&t.ht);
    assert!(request.ends_with(": 2 new findings: HT-1 (held), HT-2 (held)."), "{request}");
    let prompt = t.prompt();
    assert!(prompt.contains("- HT-1 (To do): On hold (blocked): The API key is missing\n- HT-2 (To do): On hold (blocked): Which date format?"),
            "{prompt}");
    // GA had nothing new: no check, nothing spent
    assert_eq!(t.checks(&t.coordinator(&t.ga).actor_id).len(), ga_checks);
    for m in [4, 10, 30] {
        assert!(t.beat(t0 + m * MIN).await.is_empty(), "{m}: nothing new anywhere");
    }
    assert_eq!(t.calls().len(), n + 1);
}

// ---- criterion 3, in the board check ----

#[tokio::test(flavor = "multi_thread")]
async fn a_review_card_held_after_a_refused_merge_wakes_its_coordinator_with_githubs_words_and_the_rule_to_ask_you() {
    let t = setup().await;
    let card = t.card(&t.ht, "review", "Export invoices");
    assert!(t.beat(ids::now_ms() + 2 * MIN).await.is_empty(), "a free card in Review is no finding");
    let words = "GitHub refused the merge: pull request #7 has merge conflicts with main (GitHub: mergeable CONFLICTING, merge state DIRTY)";
    assert!(tasks::hold_refused_merge(&t.st.db, &card, "merge_conflict", words).unwrap());
    let s = t.beat(ids::now_ms() + 2 * MIN).await;
    assert_eq!(T::projects(&s), ["HT"], "{s:?}");
    assert!(t.request(&t.ht).ends_with(": 1 new finding: HT-1 (held)."), "{}", t.request(&t.ht));
    let prompt = t.prompt();
    assert!(prompt.contains(&format!("- HT-1 (Review): On hold (merge_conflict): {words}")), "{prompt}");
    // HT-86: a merge_conflict goes back to QA without asking you; only blocked still asks you
    let sys = t.system_prompt();
    assert!(sys.contains(&ht86_rule(&sys)), "{sys}");
    assert!(!sys.contains("A card in Review held merge_conflict or blocked"), "the old rule is gone: {sys}");
    // the fake Coordinator only read: the hold stays
    assert_eq!(tasks::get(&t.st.db, &card).unwrap().hold.as_deref(), Some("merge_conflict"));
}

/// HT-86: the Coordinator's rule for a card in Review held merge_conflict or blocked, word for word as the card gives it, with
/// `{you}` the name the check's rules use (`sys`).
fn ht86_rule(sys: &str) -> String {
    let you = sys.split("in Hersir: ").nth(1).and_then(|s| s.split("'s desktop app").next()).expect("the rules name you");
    "A card in Review held merge_conflict: its pull request conflicts with the main branch. Send it back to QA at once, without asking {you}: \
     assign it to the QA agent on its team's Testing column (update_task), take the hold off (update_task with clear_hold), move it to Testing \
     (move_task), and say in a comment that QA merges the main branch in, fixes the conflicts, runs the tests of the part they touch and pushes. \
     Ask {you} (ask_you, with your recommendation) only when QA says a conflict needs a product choice. A card in Review held blocked: GitHub \
     refused its merge for another reason, in the words of the hold's reason. It needs {you}: ask them (ask_you) with your recommendation, \
     unless you already did, and leave that hold to them.".replace("{you}", you)
}

#[tokio::test(flavor = "multi_thread")]
async fn ht86_a_review_card_the_pr_check_held_for_a_conflict_wakes_its_coordinator_with_the_reason_and_the_rule_to_send_it_back_to_qa() {
    let t = setup().await;
    let card = t.card(&t.ht, "review", "Export invoices");
    assert!(t.beat(ids::now_ms() + 2 * MIN).await.is_empty(), "a free card in Review is no finding");
    let reason = "Pull request #463 conflicts with main: its Coordinator sends it back to QA.";
    assert!(tasks::hold_conflicting_pull(&t.st.db, &card, reason).unwrap());
    let s = t.beat(ids::now_ms() + 2 * MIN).await;
    assert_eq!(T::projects(&s), ["HT"], "{s:?}");
    assert_eq!(t.checks(&t.coordinator(&t.ht).actor_id).len(), 1, "HT's Coordinator, not the Chief");
    assert!(t.request(&t.ht).ends_with(": 1 new finding: HT-1 (held)."), "{}", t.request(&t.ht));
    let prompt = t.prompt();
    assert!(prompt.contains(&format!("- HT-1 (Review): On hold (merge_conflict): {reason}")), "{prompt}");
    let sys = t.system_prompt();
    assert!(sys.contains(&ht86_rule(&sys)), "{sys}");
    // the review rule points a conflict at that hold's rule, and no longer sends conflicts to you
    assert!(sys.contains("Failed checks or a merge GitHub blocks need") && sys.contains("A conflict puts the card on hold merge_conflict: send it back to QA as that hold's rule says."),
            "{sys}");
    assert!(!sys.contains("Failed checks, conflicts or a merge GitHub blocks"), "{sys}");
    // blocked and stalled holds are cleared by their cause only outside Review
    assert!(sys.contains("Holds blocked and stalled outside Review: find the cause in the card's runs and clear the hold only when the cause is gone; otherwise ask."),
            "{sys}");
    // seen once: the next beat starts no second check for it
    assert!(t.beat(ids::now_ms() + 4 * MIN).await.is_empty());
}

// ---- criterion 4 ----

#[tokio::test(flavor = "multi_thread")]
async fn a_checks_message_lists_the_cards_that_reached_review_deploy_or_done_since_the_last_check_and_those_alone_start_none() {
    let t = setup().await;
    let waiting = t.card(&t.ht, "ready", "Export invoices"); // HT-1
    let before = t.card(&t.ht, "backlog", "Old work"); // HT-2
    t.move_to(&before, "review");
    // HT's first check, before the other cards moved
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    let first = t.checks(&t.coordinator(&t.ht).actor_id)[0].created_at;
    assert_eq!(gizai_core::board::last_check_at(&t.st.db, &t.coordinator(&t.ht).actor_id).unwrap(), Some(first));
    let n = t.calls().len();

    // QA passes HT-3; HT-4 goes to Review; HT-5 is merged; HT-6 is done; GA-1 goes to Review on GA's board
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    let qa = team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let passed = t.card(&t.ht, "backlog", "Export contacts");
    let r = core_runs::create(&t.st.db, &qa, &passed, "qa", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
    core_runs::finish(&t.st.db, &r, "succeeded", Some(&Outcome { outcome: "qa_pass".into(), summary: "Passed".into(), issues: vec![] }),
                      1, 0, 0, None).unwrap();
    t.move_to(&passed, "review");
    let plain = t.card(&t.ht, "backlog", "Import contacts");
    t.move_to(&plain, "review");
    let merged = t.card(&t.ht, "backlog", "Invoice PDF");
    t.move_to(&merged, "review");
    std::thread::sleep(Duration::from_millis(3));
    assert_eq!(pulls::merged(&t.st.db, &t.st.you_id, &merged, "https://github.com/acme/shop/pull/5").unwrap().as_deref(), Some("Deploy"));
    let done = t.card(&t.ht, "backlog", "Readme");
    t.move_to(&done, "done");
    let ga = t.card(&t.ga, "backlog", "Import");
    t.move_to(&ga, "review");
    // those alone start no check, and nothing is spent
    for m in [3, 5, 15] {
        assert!(t.beat(ids::now_ms() + m * MIN).await.is_empty(), "{m}");
    }
    assert_eq!(t.calls().len(), n);

    // then HT-1 goes on hold: its check's message says what happened since the last check, one line per card
    t.hold(&waiting, "The API key is missing");
    let s = t.beat(ids::now_ms() + 2 * MIN).await;
    assert_eq!(T::projects(&s), ["HT"], "{s:?}");
    let prompt = t.prompt();
    let lines = "- HT-1 (To do): On hold (blocked): The API key is missing\n\
                 - HT-3 passed QA: waits for your review\n\
                 - HT-4 is in Review: waits for your review\n\
                 - HT-5 merged: waits in Deploy\n\
                 - HT-6 is done\n\n";
    assert!(prompt.contains("What happened since your last check (") && prompt.contains(lines), "{prompt}");
    assert!(!prompt.contains("HT-2 ") && !prompt.contains("GA-1"), "HT-2 reached Review before the last check, GA-1 is GA's: {prompt}");
    // the next check names only what happened since this one
    t.hold(&waiting, "The API key is still missing");
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    let prompt = t.prompt();
    assert!(prompt.contains("- HT-1 (To do): On hold (blocked): The API key is still missing\n\n") && !prompt.contains("HT-3"), "{prompt}");
}

// ---- criterion 5 ----

#[tokio::test(flavor = "multi_thread")]
async fn watching_the_boards_is_on_by_default_and_off_starts_no_checks() {
    let t = setup().await;
    let mut set = runs::get_settings(&t.st);
    assert!(set.watch_boards, "on by default");
    let v = serde_json::to_value(&set).unwrap();
    assert_eq!(v["watchBoards"], true, "the window gets it as watchBoards: {v}");
    set.watch_boards = false;
    runs::save_settings(&t.st, &set).unwrap();
    assert!(!runs::get_settings(&t.st).watch_boards, "saved");
    t.card(&t.ht, "ready", "Export invoices");
    t.card(&t.ga, "ready", "Import contacts");
    for m in [2, 5, 15, 60] {
        assert!(t.beat(ids::now_ms() + m * MIN).await.is_empty(), "{m}");
    }
    assert_eq!(t.all_checks(), 0);
    assert!(t.calls().is_empty(), "nothing spent");
    // on again: what is new then starts its checks
    set.watch_boards = true;
    runs::save_settings(&t.st, &set).unwrap();
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["GA", "HT"]);
}

// ---- HT-110: a safety check, and each change wakes the Coordinator once ----

#[tokio::test(flavor = "multi_thread")]
async fn ht110_a_project_with_open_findings_and_no_check_for_2_hours_gets_one_quiet_safety_check_and_not_before() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Export invoices");
    t.hold(&card, "The API key is missing");
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"], "its first check");
    let agent = t.coordinator(&t.ht).actor_id;
    let first = t.checks(&agent)[0].created_at;
    let n = t.calls().len();
    // nothing new: no check before 2 hours, and nothing spent
    for m in [5, 60, 119] {
        assert!(t.beat(first + m * MIN).await.is_empty(), "{m} min");
    }
    assert_eq!(t.calls().len(), n);
    // 2 hours after its last check: one quiet safety check, which says so
    let s = t.beat(first + 120 * MIN).await;
    assert_eq!(T::projects(&s), ["HT"], "{s:?}");
    assert_eq!(t.calls().len(), n + 1);
    let request = t.request(&t.ht);
    assert!(request.starts_with("Safety check of HT, ") && request.ends_with(": nothing new for 2 h, 1 finding still open."), "{request}");
    let prompt = t.prompt();
    assert!(prompt.starts_with("Safety check, ") && prompt.contains("Nothing changed on the board since your last check ("), "{prompt}");
    assert!(prompt.contains("This is only a safety check") && prompt.contains("saying nothing is fine"), "{prompt}");
    assert!(prompt.contains("\"task\": \"HT-1\"") && prompt.contains("The API key is missing"), "{prompt}");
    // once per quiet spell: no second safety check while nothing changes
    for m in [121, 241, 600, 1440] {
        assert!(t.beat(first + m * MIN).await.is_empty(), "{m} min");
    }
    assert_eq!(t.calls().len(), n + 1);
    // GA has no open findings: never a safety check
    assert!(t.checks(&t.coordinator(&t.ga).actor_id).is_empty());
    // something new: an ordinary check; 2 hours after it, one more safety check
    t.hold(&card, "The API key is still missing");
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    assert!(t.request(&t.ht).starts_with("Board check of HT, "), "{}", t.request(&t.ht));
    let last = t.checks(&agent).iter().map(|r| r.created_at).max().unwrap();
    assert!(t.beat(last + 119 * MIN).await.is_empty());
    assert_eq!(T::projects(&t.beat(last + 120 * MIN).await), ["HT"]);
    assert!(t.request(&t.ht).starts_with("Safety check of HT, "), "{}", t.request(&t.ht));
}

#[test]
fn ht110_safety_due_needs_a_last_check_two_hours_old_that_was_not_a_safety_check() {
    use gizai_core::board::{SAFETY_CHECK_MS, safety_due};
    assert_eq!(SAFETY_CHECK_MS, 2 * 60 * MIN);
    let now = 1_000_000_000;
    assert!(!safety_due(None, now), "no check yet: its findings are new anyway");
    assert!(!safety_due(Some((now - 119 * MIN, false)), now));
    assert!(safety_due(Some((now - 120 * MIN, false)), now));
    assert!(safety_due(Some((now - 120 * MIN + 3_000, false)), now), "a beat a few seconds short counts");
    assert!(!safety_due(Some((now - 600 * MIN, true)), now), "the last one was a safety check");
}

#[tokio::test(flavor = "multi_thread")]
async fn ht110_your_answer_to_a_question_wakes_the_coordinator_once() {
    let t = setup().await;
    let card = t.card(&t.ht, "ready", "Date format");
    tasks::update(&t.st.db, &t.st.you_id, &card, TaskPatch { hold: Some("needs_decision".into()),
        hold_reason: Some("Which date format?".into()), ..Default::default() }).unwrap();
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    assert!(t.beat(ids::now_ms() + 4 * MIN).await.is_empty());
    std::thread::sleep(Duration::from_millis(3));
    gizai_core::comments::add(&t.st.db, &t.st.you_id, &card, "ISO dates, please", None).unwrap();
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    assert!(t.request(&t.ht).ends_with(": 1 new finding: HT-1 (answered)."), "{}", t.request(&t.ht));
    assert!(t.prompt().contains("- HT-1 (To do): A person answered after the card was put on hold"), "{}", t.prompt());
    for m in [4, 30] {
        assert!(t.beat(ids::now_ms() + m * MIN).await.is_empty(), "once: {m}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ht110_an_agent_run_that_failed_wakes_the_coordinator_once() {
    let t = setup().await;
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    let dev = team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: "Backend".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let card = t.card(&t.ht, "in_progress", "Export invoices");
    let run = core_runs::create(&t.st.db, &dev, &card, "manual", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
    assert!(t.beat(ids::now_ms() + 2 * MIN).await.is_empty(), "a run at work is no finding");
    core_runs::finish(&t.st.db, &run, "failed", None, 1, 0, 0, Some("claude exited with 1")).unwrap();
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    assert!(t.prompt().contains("- HT-1 (In progress): Its run failed: claude exited with 1"), "{}", t.prompt());
    for m in [4, 30] {
        assert!(t.beat(ids::now_ms() + m * MIN).await.is_empty(), "once: {m}");
    }
}

// ---- HT-110, QA's second round: each change that needs the Coordinator wakes it once; what goes on by itself wakes no one ----

impl T {
    fn agent(&self, name: &str, role: &str) -> String {
        let team_id = team::list(&self.st.db).unwrap()[0].id.clone();
        team::add_agent(&self.st.db, &self.st.you_id, &team_id, AgentInput { name: name.into(), role_key: role.into(), ..Default::default() }).unwrap()
    }
    /// A run of `agent` on `task`, at work (queued).
    fn run(&self, agent: &str, task: &str, role: &str) -> String {
        std::thread::sleep(Duration::from_millis(3));
        core_runs::create(&self.st.db, agent, task, role, "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap()
    }
    /// Run `run` ends `status` with `outcome`, and Hersir applies its verdict to the card, as a card's run does.
    fn verdict(&self, run: &str, status: &str, outcome: &str, summary: &str) -> gizai_core::workflow::GateResult {
        self.verdict_with(run, status, outcome, summary, &[])
    }
    /// `verdict`, with commands the agent asks you to run for it (`run_for_me`).
    fn verdict_with(&self, run: &str, status: &str, outcome: &str, summary: &str, run_for_me: &[String]) -> gizai_core::workflow::GateResult {
        std::thread::sleep(Duration::from_millis(3));
        let o = Outcome { outcome: outcome.into(), summary: summary.into(), issues: vec![] };
        core_runs::finish(&self.st.db, run, status, Some(&o), 1, 0, 0, None).unwrap();
        gizai_core::workflow::apply_outcome_with(&self.st.db, run, Some(&o), run_for_me).unwrap()
    }
    fn column(&self, task: &str) -> String {
        tasks::get(&self.st.db, task).unwrap().state_name
    }
    /// The change wakes the Coordinator of HT once: one check two quiet minutes on, and none at the next looks.
    async fn wakes_once(&self, what: &str) -> String {
        let n = self.checks(&self.coordinator(&self.ht).actor_id).len();
        let s = self.beat(ids::now_ms() + 2 * MIN).await;
        assert_eq!(T::projects(&s), ["HT"], "{what}: {s:?}");
        assert_eq!(self.checks(&self.coordinator(&self.ht).actor_id).len(), n + 1, "{what}");
        let prompt = self.prompt();
        for m in [4, 30, 90] {
            assert!(self.beat(ids::now_ms() + m * MIN).await.is_empty(), "{what}: once, nothing at {m} min");
        }
        assert_eq!(self.checks(&self.coordinator(&self.ht).actor_id).len(), n + 1, "{what}");
        prompt
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ht110_a_new_hold_an_agents_question_and_a_run_that_stopped_or_timed_out_each_wake_the_coordinator_once() {
    let t = setup().await;
    let dev = t.agent("Backend", "backend");
    // four cards Backend works on (a run at work is no finding), and one in To do that waits for Backend's free slot
    let cards: Vec<(String, String)> = ["Export invoices", "Date format", "Import contacts", "Invoice PDF"].iter()
        .map(|title| { let c = t.card(&t.ht, "in_progress", title); let r = t.run(&dev, &c, "manual"); (c, r) }).collect();
    let waiting = t.card(&t.ht, "ready", "Readme"); // HT-5
    assert!(t.beat(ids::now_ms() + 2 * MIN).await.is_empty(), "nothing to do yet");

    // a new hold, put on by a person
    t.hold(&waiting, "The licence isn't clear");
    let p = t.wakes_once("a new hold").await;
    assert!(t.request(&t.ht).ends_with(": 1 new finding: HT-5 (held)."), "{}", t.request(&t.ht));
    assert!(p.contains("- HT-5 (To do): On hold (blocked): The licence isn't clear"), "{p}");

    // an agent's question: its run ends needs_decision, and HT's Coordinator takes it in its own conversation (GA-70,
    // `ask_lead::start` at the run's end, once): the board check doesn't wake it for it a second time
    let g = t.verdict(&cards[1].1, "succeeded", "needs_decision", "Which date format, ISO or the user's own?");
    assert_eq!(g.lead.as_deref(), Some(t.coordinator(&t.ht).actor_id.as_str()), "handed to HT's Coordinator");
    assert_eq!(tasks::get(&t.st.db, &cards[1].0).unwrap().hold.as_deref(), Some("needs_decision"));
    let n = t.calls().len();
    for m in [2, 4, 30] {
        assert!(t.beat(ids::now_ms() + m * MIN).await.is_empty(), "with the Coordinator: no board check, {m} min");
    }
    assert_eq!(t.calls().len(), n);
    // a question the Coordinator can't take in its conversation (the agent asks you to run a command): the board check
    // wakes it once
    let asks = t.card(&t.ht, "in_progress", "Install a package"); // HT-6
    let run = t.run(&dev, &asks, "manual");
    let g = t.verdict_with(&run, "succeeded", "needs_decision", "I need libfoo", &["sudo pacman -S libfoo".to_string()]);
    assert_eq!(g.lead, None);
    let p = t.wakes_once("an agent's question").await;
    assert!(t.request(&t.ht).ends_with(": 1 new finding: HT-6 (held)."), "{}", t.request(&t.ht));
    assert!(p.contains("- HT-6 (In progress): On hold (needs_decision): I need libfoo"), "{p}");

    // a run a person stopped
    std::thread::sleep(Duration::from_millis(3));
    core_runs::finish(&t.st.db, &cards[2].1, "cancelled", None, 1, 0, 0, None).unwrap();
    let p = t.wakes_once("a stopped run").await;
    assert!(p.contains("- HT-3 (In progress): A person stopped its run"), "{p}");

    // a run that hit a limit
    std::thread::sleep(Duration::from_millis(3));
    core_runs::finish(&t.st.db, &cards[3].1, "timed_out", None, 1, 0, 0, Some("it ran for 45 min")).unwrap();
    let p = t.wakes_once("a run that timed out").await;
    assert!(p.contains("- HT-4 (In progress): Its run stopped at a limit: it ran for 45 min"), "{p}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ht110_what_goes_on_by_itself_wakes_no_one_and_the_next_check_lists_it() {
    let t = setup().await;
    let (dev, qa) = (t.agent("Backend", "backend"), t.agent("QA Agent", "qa"));
    let anchor = t.card(&t.ht, "ready", "Anchor"); // HT-1, waiting: no agent will start it
    let built = t.card(&t.ht, "in_progress", "Export invoices"); // HT-2
    let build_run = t.run(&dev, &built, "manual");
    let tested = t.card(&t.ht, "in_progress", "Import contacts"); // HT-3
    t.move_to(&tested, "testing");
    let qa_run = t.run(&qa, &tested, "qa");
    let held = t.card(&t.ht, "in_progress", "Invoice PDF"); // HT-4
    t.hold(&held, "Wait for the designer");
    let moved = t.card(&t.ht, "review", "Readme"); // HT-5
    let merged = t.card(&t.ht, "review", "Changelog"); // HT-6
    let own = t.card(&t.ht, "review", "Licence"); // HT-7
    // the Coordinator's check sees HT-1 waiting and HT-4's hold
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    let n = t.calls().len();
    let you: String = t.st.db.read(|c| Ok(c.query_row("SELECT name FROM actors WHERE id=?1", [&t.st.you_id], |r| r.get(0))?)).unwrap();

    // a successful run moves HT-2 on to Testing, and QA's run starts on it
    t.verdict(&build_run, "succeeded", "ready_for_testing", "Built it");
    assert_eq!(t.column(&built), "Testing");
    t.run(&qa, &built, "qa");
    // QA fails HT-3: back to its builder in In progress, whose run starts again
    t.verdict(&qa_run, "succeeded", "qa_fail", "The totals are wrong");
    assert_eq!(t.column(&tested), "In progress");
    t.run(&dev, &tested, "manual");
    // a person takes HT-4's hold off
    std::thread::sleep(Duration::from_millis(3));
    tasks::update(&t.st.db, &t.st.you_id, &held, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    assert_eq!(tasks::get(&t.st.db, &held).unwrap().hold, None);
    t.run(&dev, &held, "manual");
    // a person moves HT-5 back to Backlog
    t.move_to(&moved, "backlog");
    // HT-6 is merged on GitHub: to Deploy
    std::thread::sleep(Duration::from_millis(3));
    assert_eq!(pulls::merged(&t.st.db, &t.st.you_id, &merged, "https://github.com/acme/shop/pull/6").unwrap().as_deref(), Some("Deploy"));
    // the Coordinator itself moves HT-7: it knows what it did
    std::thread::sleep(Duration::from_millis(3));
    let coord = t.coordinator(&t.ht).actor_id;
    tasks::move_to(&t.st.db, &coord, &own, &t.state("backlog"), "a1").unwrap();

    // none of these wakes anyone, and nothing is spent
    for m in [2, 3, 5, 15, 60] {
        assert!(t.beat(ids::now_ms() + m * MIN).await.is_empty(), "{m} min");
    }
    assert_eq!(t.calls().len(), n);

    // the next change that needs the Coordinator: its check lists them all, one line each, the earliest first
    t.hold(&anchor, "The API key is missing");
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    assert_eq!(t.calls().len(), n + 1);
    assert!(t.request(&t.ht).ends_with(": 1 new finding: HT-1 (held)."), "{}", t.request(&t.ht));
    let prompt = t.prompt();
    let lines = format!("- HT-1 (To do): On hold (blocked): The API key is missing\n\
                         - HT-2 moved from In progress to Testing after Backend's run\n\
                         - HT-3 failed QA: back in In progress\n\
                         - HT-4 came off hold: taken off by {you}\n\
                         - HT-5 moved from Review to Backlog by {you}\n\
                         - HT-6 merged: waits in Deploy\n\n");
    assert!(prompt.contains(&lines), "{prompt}");
    assert!(!prompt.contains("HT-7"), "the Coordinator's own move isn't listed: {prompt}");
    assert!(prompt.contains("Everything else on the board is as it was at your last check"), "{prompt}");
    // the check after it lists only what came since
    t.hold(&anchor, "The API key is still missing");
    assert_eq!(T::projects(&t.beat(ids::now_ms() + 2 * MIN).await), ["HT"]);
    let prompt = t.prompt();
    assert!(prompt.contains("- HT-1 (To do): On hold (blocked): The API key is still missing\n\n") && !prompt.contains("HT-2 "), "{prompt}");
}
