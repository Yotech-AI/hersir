// Linux and macOS only: the Chief's and the Coordinators' turns run a Python script as a fake Claude Code.
#![cfg(unix)]
//! HT-187 QA: a chat answer is done when its text is done, also while a command it started goes on in the background. End to end
//! with a fake Claude Code (fake-claude-jobs.py, never the real one) whose process stays for its jobs, in both ways it may do so:
//! the result line at once (`AT_ONCE`), or held back until the job ends (`HELD`).
//! - The answer is finished and the chat free right after its text, and `chat_jobs` lists the job; a Coordinator's answer to a
//!   hand-over is in the main chat at that moment, once.
//! - The next message (yours, in both chats, or a hand-over) is an answer of its own in the same process and session, and the job
//!   goes on. When it can't go in, the process ends, the session is resumed and the chat has the one quiet line.
//! - A job that ends starts an answer of its own. `stop_chat_job` stops one job; Stop, the 4 hours and quitting end them all.
//! - Limits, Hersir's tools, the mark for an outside tool, tokens and cost go by answer.
//!
//! The parts below the chat (the lines of Claude Code, and one process's clock): crates/gizai-agents/tests/it/ht187_jobs_test.rs.
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gizai_core::chat::{self, ChatMessage};
use gizai_core::model::*;
use gizai_core::{coordinator, ids, runs as core_runs, settings, tasks, team};
use gizai_lib::chat::{ChatJob, TurnSummary};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, board, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-jobs.py");

/// The two ways Claude Code's result line may come while a job runs, as words for the fake.
const AT_ONCE: &str = "";
const HELD: &str = " HELD";

/// The chat's two lines, word for word as the card has them.
const STOPPED_FOR_YOU: &str = "The background job was stopped to answer your message.";
const TOO_LONG: &str = "A background job ran for 4 hours, so Hersir stopped it.";

/// An answer whose result line is held back is done 5 s after its text; with some room for a busy computer.
const SOON: Duration = Duration::from_secs(12);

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

/// Whether the process is there, and not only its exit status.
fn alive(pid: i64) -> bool {
    if unsafe { libc::kill(pid as i32, 0) } != 0 {
        return false;
    }
    std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |s| s.rfind(')').is_some_and(|at| !s[at + 2..].starts_with(['Z', 'X'])))
}

struct T {
    st: AppState,
    chief: String,
    /// The main chat.
    main: String,
    /// Project HT, which the Chief made, so it has its Coordinator.
    ht: String,
    /// How often the window heard `chat-changed`.
    changed: Arc<AtomicUsize>,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

impl Drop for T {
    /// What a failed test leaves running: only the fakes this test started, each the leader of its own group, and their jobs.
    fn drop(&mut self) {
        for pid in self.turns().iter().filter_map(|t| t["pid"].as_i64()).filter(|p| alive(*p)) {
            unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
        }
    }
}

async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let changed = Arc::new(AtomicUsize::new(0));
    let c = changed.clone();
    st.notify = Arc::new(move |n: Note| if matches!(n, Note::ChatChanged) { c.fetch_add(1, Ordering::SeqCst); });
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(15), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let v = tools::call(&st, &chief, "create_project", json!({"name": "Hersir trimmed", "key": "HT"})).await.unwrap();
    let ht = v["project"]["id"].as_str().unwrap().to_string();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, ht, changed, _dir: dir, _server: server }
}

impl T {
    fn file(&self, name: &str) -> PathBuf {
        self.st.data_dir.join("chat").join(name)
    }
    fn lines(&self, name: &str) -> Vec<Value> {
        std::fs::read_to_string(self.file(name)).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// Every turn the fakes took, oldest first.
    fn turns(&self) -> Vec<Value> {
        self.lines("turns.jsonl")
    }
    /// The process of the last turn.
    fn pid(&self) -> i64 {
        self.turns().last().unwrap()["pid"].as_i64().unwrap()
    }
    /// The process of the job `id`.
    fn job_pid(&self, id: &str) -> i64 {
        std::fs::read_to_string(self.file(&format!("job-{id}.pid"))).unwrap().parse().unwrap()
    }
    /// The job `id` ends; `then`: "wake" and what the turn it wakes the chat for does, or nothing.
    fn end(&self, id: &str, then: &str) {
        // moved into place, so the fake never reads half of it
        std::fs::write(self.file("tmp"), then).unwrap();
        std::fs::rename(self.file("tmp"), self.file(&format!("end-{id}"))).unwrap();
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        self.within(Duration::from_secs(30), what, ok).await
    }
    async fn within(&self, most: Duration, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < most, "waited {most:?} for {what}; turns: {:#?}; chat: {:#?}", self.turns().iter().map(|t| &t["prompt"]).collect::<Vec<_>>(),
                    self.said(&self.main));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    /// Your message in the main chat, and its answer, which was done within `SOON`.
    async fn tell(&self, text: &str) -> TurnSummary {
        let (thread, done) = app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap();
        assert_eq!(thread, self.main);
        tokio::time::timeout(SOON, done).await.unwrap_or_else(|_| panic!("the answer to {text:?} isn't done after {SOON:?}")).unwrap()
    }
    async fn tell_well(&self, text: &str) -> Run {
        let s = self.tell(text).await;
        assert_eq!((s.status.as_str(), s.error.as_deref()), ("succeeded", None), "{text}: {s:?}");
        core_runs::get(&self.st.db, &s.run_id).unwrap()
    }
    /// Your message to HT's Coordinator, in its thread, and its answer.
    async fn tell_ht(&self, text: &str) -> Run {
        let sent = gizai_lib::coordinator::send(&self.st, &self.ht, text, &self.st.you_id).await.unwrap();
        let s = tokio::time::timeout(SOON, sent.done).await.expect("its answer is done").unwrap();
        assert_eq!((s.status.as_str(), s.error.as_deref()), ("succeeded", None), "{text}: {s:?}");
        core_runs::get(&self.st.db, &s.run_id).unwrap()
    }
    /// The Chief hands `request` to HT's Coordinator.
    async fn hand(&self, request: &str) {
        tools::call(&self.st, &self.chief, "hand_to_coordinator", json!({"project": "HT", "request_md": request})).await.unwrap();
    }
    fn thread(&self) -> String {
        coordinator::thread_id(&self.st.db, &self.ht).unwrap().expect("HT's Coordinator's thread")
    }
    fn live(&self, thread: &str) -> bool {
        app_chat::live(&self.st).iter().any(|l| l.thread_id == thread)
    }
    /// The jobs of `thread`, by id.
    fn jobs(&self, thread: &str) -> Vec<String> {
        app_chat::jobs(&self.st).into_iter().filter(|j| j.thread_id == thread).map(|j| j.job_id).collect()
    }
    /// The texts of `thread`: (role, text), without the tools.
    fn said(&self, thread: &str) -> Vec<(String, String)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role != "tool").map(|m| (m.role, m.body_md.unwrap_or_default())).collect()
    }
    fn count(&self, thread: &str, text: &str) -> usize {
        self.said(thread).iter().filter(|(_, t)| t == text).count()
    }
    /// The Coordinators' answers in the main chat.
    fn from_ht(&self) -> Vec<String> {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter().filter(|m: &ChatMessage| m.role == "agent"
            && m.meta.as_ref().is_some_and(|x| x["kind"] == "coordinator")).map(|m| m.body_md.unwrap_or_default()).collect()
    }
    /// Every chat run, oldest first.
    fn runs(&self, agent: &str) -> Vec<Run> {
        let mut r: Vec<Run> = core_runs::list_for_agent(&self.st.db, agent, 100).unwrap().into_iter().filter(|r| r.trigger == "chat").collect();
        r.sort_by_key(|r| r.created_at);
        r
    }
    fn cost(&self, run: &str) -> (i64, i64, i64) {
        let r = core_runs::get(&self.st.db, run).unwrap();
        (r.cost_usd_micros, r.input_tokens, r.output_tokens)
    }
    fn coordinator(&self) -> String {
        coordinator::of(&self.st.db, &self.ht).unwrap().unwrap().actor_id
    }
}

// ---- an answer is done when its text is ----

async fn an_answer_is_done_and_its_job_listed(held: &str) {
    let t = setup().await;
    let before = ids::now_ms();
    let run = t.tell_well(&format!("JOB ci{held}")).await;
    assert!(run.status == "succeeded" && run.ended_at.is_some(), "{run:?}");
    assert!(!t.live(&t.main), "chat_live doesn't list a chat that only waits for a job");
    assert_eq!(t.count(&t.main, &format!("Answer: JOB ci{held}")), 1);
    // what chat_jobs gives, as the screen gets it
    let jobs = app_chat::jobs(&t.st);
    assert_eq!(jobs.len(), 1, "the ambient one is left out: {jobs:?}");
    let j = serde_json::to_value(&jobs[0]).unwrap();
    assert_eq!(j, json!({"threadId": t.main, "jobId": "ci", "what": "Watch ci", "startedAt": jobs[0].started_at}));
    assert!((before..=ids::now_ms()).contains(&jobs[0].started_at));
    assert!(alive(t.pid()) && alive(t.job_pid("ci")), "the job goes on");

    // the list's change is heard, also when the job ends without a word
    let heard = t.changed.load(Ordering::SeqCst);
    t.end("ci", "");
    t.until("the job to leave the list", || app_chat::jobs(&t.st).is_empty()).await;
    assert!(t.changed.load(Ordering::SeqCst) > heard, "chat-changed");
    // the held result line came now: the text isn't saved twice
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(t.count(&t.main, &format!("Answer: JOB ci{held}")), 1);
    assert_eq!(t.runs(&t.chief).len(), 1);
    assert_eq!(t.cost(&run.id), (10_000, 1000, 100), "what it cost, from its result line");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_leaves_a_job_is_done_right_after_its_text_with_the_result_at_once() {
    an_answer_is_done_and_its_job_listed(AT_ONCE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_leaves_a_job_is_done_right_after_its_text_with_the_result_held_back() {
    an_answer_is_done_and_its_job_listed(HELD).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lines_that_keep_coming_while_it_waits_change_nothing_and_neither_does_a_cli_without_the_list() {
    for how in ["JOB ci CHATTY", "JOB ci CHATTY HELD", "JOB ci NOLIST", "JOB ci NOLIST HELD"] {
        let t = setup().await;
        // a job keeps it, so the 3-minute rule (1 s here) doesn't end it
        t.st.runs.set_after_result(Duration::from_secs(1));
        t.tell_well(how).await;
        assert!(!t.live(&t.main), "{how}");
        assert_eq!(t.jobs(&t.main), ["ci"], "{how}");
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(t.jobs(&t.main), ["ci"], "{how}: still there after the quiet time");
        assert!(alive(t.pid()), "{how}");
        t.end("ci", "");
        t.until("the job to end", || t.jobs(&t.main).is_empty()).await;
        // without a job the 3-minute rule holds again
        let pid = t.pid();
        t.until("the quiet process to end", || !alive(pid)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_without_a_description_is_named_by_its_commands_first_line_without_its_secret_in_200_characters() {
    for how in ["JOB ci BARE", "JOB ci BARE NOLIST"] {
        let t = setup().await;
        t.tell_well(how).await;
        let what = app_chat::jobs(&t.st)[0].what.clone();
        assert!(what.starts_with("curl -H 'Authorization: ***") && what.contains("https://ci.example/ci/xxx"), "{how}: {what}");
        assert!(!what.contains("abcdef") && !what.contains('\n') && !what.contains("echo 2"), "{how}: {what}");
        assert_eq!(what.chars().count(), 200, "{how}: {what}");
    }
}

// ---- a hand-over's answer ----

async fn a_hand_over_is_answered_in_the_main_chat(held: &str) {
    let t = setup().await;
    t.hand(&format!("JOB ci{held}")).await;
    let first = format!("Answer: JOB ci{held}");
    t.within(SOON, "its answer in the main chat", || t.from_ht() == [first.clone()]).await;
    let thread = t.thread();
    assert_eq!(t.jobs(&thread), ["ci"], "while the job goes on");
    t.until("its thread to be free", || !t.live(&thread)).await;

    // the next hand-over goes into that same process
    let pid = t.pid();
    t.hand("How is it?").await;
    t.within(SOON, "the second answer", || t.from_ht().len() == 2).await;
    assert_eq!(t.from_ht()[1], "Answer: How is it?");
    assert_eq!((t.pid(), t.jobs(&thread)), (pid, vec!["ci".to_string()]), "the same process, and the job goes on");
    // and your own message in its thread, whose answer stays there
    t.until("its thread to be free", || !t.live(&thread)).await;
    t.tell_ht("And for me?").await;
    assert_eq!((t.pid(), t.jobs(&thread)), (pid, vec!["ci".to_string()]));
    assert_eq!(t.count(&thread, "Answer: And for me?"), 1);

    // the job came from a hand-over: what it wakes the Coordinator for goes to the main chat too, once
    t.end("ci", "wake");
    t.until("the woken answer in the main chat", || t.from_ht().len() == 3).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(t.from_ht(), [first, "Answer: How is it?".into(), "Job ci is done. ".trim().into()]);
    let runs = t.runs(&t.coordinator());
    assert_eq!(runs.len(), 4, "each answer has its own run");
    assert!(runs.iter().all(|r| r.status == "succeeded"), "{runs:?}");
    assert_eq!(runs.iter().map(|r| (r.cost_usd_micros, r.input_tokens, r.output_tokens)).collect::<Vec<_>>(),
               [(10_000, 1000, 100), (10_000, 500, 50), (10_000, 500, 50), (10_000, 500, 50)], "each once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hand_overs_answer_and_what_its_job_says_later_reach_the_main_chat_once_with_the_result_at_once() {
    a_hand_over_is_answered_in_the_main_chat(AT_ONCE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hand_overs_answer_and_what_its_job_says_later_reach_the_main_chat_once_with_the_result_held_back() {
    a_hand_over_is_answered_in_the_main_chat(HELD).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hand_over_that_comes_while_an_answer_is_written_waits_for_that_answer() {
    let t = setup().await;
    t.hand("JOB ci").await;
    t.within(SOON, "the first answer", || t.from_ht().len() == 1).await;
    let thread = t.thread();
    t.until("its thread to be free", || !t.live(&thread)).await;
    t.hand("SLOW 2 first").await;
    t.until("it to be written", || t.turns().len() == 2).await;
    t.hand("second").await;
    assert_eq!(chat::queue(&t.st.db, &thread).unwrap().len(), 1, "it waits");
    t.within(SOON, "both answers", || t.from_ht().len() == 3).await;
    assert_eq!(t.from_ht()[1..], ["Answer: SLOW 2 first".to_string(), "Answer: second".to_string()]);
    assert_eq!(t.jobs(&thread), ["ci"]);
}

/// HT-188: what the status bar's chips, the Projects tab and the Coordinators on screen read: a Coordinator at work while it
/// answers, and idle once its answer is done, also while the job it started goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_that_only_waits_for_its_job_is_idle_on_every_screen() {
    let t = setup().await;
    let says = || {
        let c = gizai_lib::coordinator::states(&t.st).unwrap().into_iter().find(|c| c.project_id == t.ht).unwrap();
        let bar = serde_json::to_value(gizai_lib::status_bar::status_bar(&t.st).unwrap()).unwrap();
        let chip = bar.as_array().unwrap().iter().find(|s| s["project"]["id"] == t.ht.as_str()).unwrap()["state"].as_str().unwrap().to_string();
        (c.state, c.working, chip)
    };
    t.hand("JOB ci SLOW 2").await;
    t.until("it to be at work", || says() == ("working".to_string(), true, "working".to_string())).await;
    t.within(SOON, "its answer", || t.from_ht().len() == 1).await;
    let thread = t.thread();
    t.until("its thread to be free", || !t.live(&thread)).await;
    assert_eq!(t.jobs(&thread), ["ci"], "the job goes on");
    assert_eq!(says(), ("idle".to_string(), false, "idle".to_string()));
}

// ---- the next message ----

async fn the_next_message_goes_into_the_same_session(held: &str) {
    let t = setup().await;
    let first = t.tell_well(&format!("JOB ci{held}")).await;
    let pid = t.pid();
    for text in ["How is it?", "And now?"] {
        let sent = ids::now_ms();
        let run = t.tell_well(text).await;
        assert!(run.id != first.id && run.started_at.unwrap() >= sent && run.ended_at.is_some(), "a run of its own: {run:?}");
        let turn = t.turns().last().unwrap().clone();
        assert_eq!((turn["pid"].as_i64(), turn["session"].as_str()), (Some(pid), first.session_id.as_deref()), "in the same process and session");
        assert_eq!(run.session_id, first.session_id);
        // its line is a user line with an id, and has the message
        assert!(turn["uuid"].as_str().is_some_and(|u| !u.is_empty()) && turn["prompt"].as_str().unwrap().ends_with(text), "{turn}");
        assert_eq!(t.count(&t.main, &format!("Answer: {text}")), 1);
        assert_eq!(t.jobs(&t.main), ["ci"], "the job goes on");
        assert!(alive(t.job_pid("ci")));
        assert!(!t.live(&t.main));
    }
    assert_eq!(t.count(&t.main, STOPPED_FOR_YOU), 0);
    t.end("ci", "");
    t.until("the job to end", || t.jobs(&t.main).is_empty()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let costs: Vec<_> = t.runs(&t.chief).iter().map(|r| t.cost(&r.id)).collect();
    assert_eq!(costs, [(10_000, 1000, 100), (10_000, 500, 50), (10_000, 500, 50)], "tokens and cost once per answer");
}

#[tokio::test(flavor = "multi_thread")]
async fn your_next_message_is_answered_in_the_same_session_with_the_result_at_once() {
    the_next_message_goes_into_the_same_session(AT_ONCE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn your_next_message_is_answered_in_the_same_session_with_the_result_held_back() {
    the_next_message_goes_into_the_same_session(HELD).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_while_a_later_answer_is_written_goes_into_that_answer() {
    for held in [AT_ONCE, HELD] {
        let t = setup().await;
        t.tell_well(&format!("JOB ci{held}")).await;
        let (_, done) = app_chat::send(&t.st, Some(t.main.clone()), "SLOW 2 first".into(), None).await.unwrap();
        t.until("it to be written", || t.turns().len() == 2).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (_, sent) = app_chat::send(&t.st, Some(t.main.clone()), "and this".into(), None).await.unwrap();
        assert_eq!(sent.await.unwrap().status, "sent", "into the answer under way");
        let s = tokio::time::timeout(SOON, done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        t.until("the chat to be free", || !t.live(&t.main)).await;
        for text in ["Answer: SLOW 2 first", "Answer: and this"] {
            assert_eq!(t.count(&t.main, text), 1, "{held}: {text}");
        }
        assert_eq!(t.turns().len(), 3, "{held}: each message once");
        assert_eq!(t.jobs(&t.main), ["ci"]);
        assert!(chat::queue(&t.st.db, &t.main).unwrap().is_empty());
        t.tell_well("And now?").await;
        assert_eq!(t.turns().len(), 4);
    }
}

// ---- when it can't go in ----

async fn a_cli_that_doesnt_echo_is_ended_and_the_session_resumed(held: &str) {
    let t = setup().await;
    let first = t.tell_well(&format!("JOB ci NOECHO{held}")).await;
    let (pid, job) = (t.pid(), t.job_pid("ci"));
    let (_, done) = app_chat::send(&t.st, Some(t.main.clone()), "How is it?".into(), None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(25), done).await.expect("answered after the 10 s").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(!alive(pid) && !alive(job), "the process and its job are gone");
    let turn = t.turns().last().unwrap().clone();
    assert_eq!((turn["resumed"].as_bool(), turn["session"].as_str()), (Some(true), first.session_id.as_deref()), "the same session, resumed");
    assert_eq!(t.count(&t.main, STOPPED_FOR_YOU), 1, "the one quiet line");
    assert_eq!(t.count(&t.main, "Answer: How is it?"), 1);
    assert!(t.jobs(&t.main).is_empty() && !t.live(&t.main));
    // the held result line never came: its tokens stand as its calls gave them
    let (_, input, output) = t.cost(&first.id);
    assert_eq!((input, output), (1000, 100));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_echo_the_job_stops_and_the_message_is_answered_in_the_resumed_session_with_the_result_at_once() {
    a_cli_that_doesnt_echo_is_ended_and_the_session_resumed(AT_ONCE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_echo_the_job_stops_and_the_message_is_answered_in_the_resumed_session_with_the_result_held_back() {
    a_cli_that_doesnt_echo_is_ended_and_the_session_resumed(HELD).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_needs_another_process_ends_the_job_at_once_and_resumes_the_session() {
    for (what, change) in [("another model", AgentInput { model: Some("opus".into()), ..Default::default() }),
                           ("changed instructions", AgentInput { instructions_md: Some("Answer in Dutch.".into()), ..Default::default() })] {
        let t = setup().await;
        let first = t.tell_well("JOB ci").await;
        let (pid, job) = (t.pid(), t.job_pid("ci"));
        team::update_agent(&t.st.db, &t.st.you_id, &t.chief, AgentInput { name: "Chief".into(), role_key: "lead".into(), ..change }).unwrap();
        t.tell_well("How is it?").await;
        assert!(!alive(pid) && !alive(job), "{what}: the process and its job are gone");
        let turn = t.turns().last().unwrap().clone();
        assert_eq!((turn["resumed"].as_bool(), turn["session"].as_str()), (Some(true), first.session_id.as_deref()), "{what}");
        assert_eq!(t.count(&t.main, STOPPED_FOR_YOU), 1, "{what}");
        assert_eq!(t.count(&t.main, "Answer: How is it?"), 1, "{what}");
        assert!(t.jobs(&t.main).is_empty(), "{what}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_from_claude_desktop_and_one_after_it_each_get_another_process() {
    let t = setup().await;
    t.tell_well("JOB ci").await;
    let pid = t.pid();
    let sent = app_chat::send_from_desktop(&t.st, None, "JOB two".into()).await.unwrap();
    assert_eq!(tokio::time::timeout(SOON, sent.done).await.unwrap().unwrap().status, "succeeded");
    let desktop = t.pid();
    assert!(desktop != pid && !alive(pid), "Claude Desktop's message: its token has other limits");
    assert_eq!((t.jobs(&t.main), t.count(&t.main, STOPPED_FOR_YOU)), (vec!["two".to_string()], 1));
    t.tell_well("And mine?").await;
    assert!(t.pid() != desktop && !alive(desktop), "yours after it");
    assert_eq!((t.jobs(&t.main).len(), t.count(&t.main, STOPPED_FOR_YOU)), (0, 2));
    assert_eq!(t.turns().len(), 3, "each answered once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_session_ends_the_job_too() {
    let t = setup().await;
    let first = t.tell_well("JOB ci").await;
    let pid = t.pid();
    // more than 60% of the model's context is used: the next message starts a fresh session (HT-11)
    let state = chat::SessionState { context_tokens: Some(190_000), window: Some(200_000), ..chat::session_state(&t.st.db, &t.main).unwrap() };
    chat::record_session_state(&t.st.db, &t.main, &state).unwrap();
    let run = t.tell_well("How is it?").await;
    assert!(run.session_id != first.session_id && !alive(pid));
    assert_eq!((t.turns().last().unwrap()["resumed"].as_bool(), t.count(&t.main, STOPPED_FOR_YOU)), (Some(false), 1));
    assert!(t.jobs(&t.main).is_empty());
}

// ---- a job that ends wakes the chat ----

/// Your message `wait` ms after the end of a job that wakes the chat: just before the woken answer begins, or while it is written.
async fn a_message_as_a_job_ends(held: &str, wait: u64) {
    let t = setup().await;
    t.tell_well(&format!("JOB ci JOB other{held}")).await;
    t.end("ci", "wake TOOLS 1 SLOW 1.5");
    tokio::time::sleep(Duration::from_millis(wait)).await;
    app_chat::send(&t.st, Some(t.main.clone()), "Hello".into(), None).await.unwrap();
    t.until("both answers", || t.count(&t.main, "Answer: Hello") == 1 && t.count(&t.main, "Job ci is done. TOOLS 1 SLOW 1.5") == 1).await;
    t.until("the chat to be free", || !t.live(&t.main)).await;
    assert_eq!(t.turns().len(), 3, "{held} {wait}: each once");
    assert_eq!((t.jobs(&t.main), t.count(&t.main, STOPPED_FOR_YOU)), (vec!["other".to_string()], 0), "{held} {wait}");
    assert!(chat::queue(&t.st.db, &t.main).unwrap().is_empty(), "{held} {wait}");
    assert!(t.runs(&t.chief).iter().all(|r| r.status == "succeeded"), "{held} {wait}: {:?}", t.runs(&t.chief));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_as_a_job_ends_and_wakes_the_chat_is_answered_once_and_so_is_the_job_with_the_result_at_once() {
    tokio::join!(a_message_as_a_job_ends(AT_ONCE, 0), a_message_as_a_job_ends(AT_ONCE, 150), a_message_as_a_job_ends(AT_ONCE, 1000));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_as_a_job_ends_and_wakes_the_chat_is_answered_once_and_so_is_the_job_with_the_result_held_back() {
    tokio::join!(a_message_as_a_job_ends(HELD, 0), a_message_as_a_job_ends(HELD, 150), a_message_as_a_job_ends(HELD, 1000));
}

async fn a_job_that_ends_starts_an_answer(held: &str) {
    let t = setup().await;
    t.tell_well(&format!("JOB ci{held}")).await;
    t.end("ci", "wake TOOLS 1 SLOW 1.5");
    t.until("the woken answer to be shown live", || t.live(&t.main)).await;
    t.until("its text", || t.count(&t.main, "Job ci is done. TOOLS 1 SLOW 1.5") == 1).await;
    t.until("the chat to be free", || !t.live(&t.main)).await;
    let runs = t.runs(&t.chief);
    assert_eq!(runs.len(), 2, "a run of its own");
    assert_eq!(runs.iter().map(|r| (r.status.as_str(), t.cost(&r.id))).collect::<Vec<_>>(),
               [("succeeded", (10_000, 1000, 100)), ("succeeded", (10_000, 500, 50))]);
    // no job any more: it ends as any answer, and the next message resumes the session
    let pid = t.pid();
    t.until("the process to end", || !alive(pid)).await;
    t.tell_well("Thanks").await;
    assert_eq!(t.turns().last().unwrap()["resumed"], true);
    assert_eq!(t.count(&t.main, STOPPED_FOR_YOU), 0, "no job was stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_ends_starts_an_answer_of_its_own_with_the_result_at_once() {
    a_job_that_ends_starts_an_answer(AT_ONCE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_ends_starts_an_answer_of_its_own_with_the_result_held_back() {
    a_job_that_ends_starts_an_answer(HELD).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_ends_during_a_board_check_loses_neither_the_check_nor_its_answer() {
    let t = setup().await;
    t.hand("JOB ci").await;
    t.within(SOON, "the first answer", || t.from_ht().len() == 1).await;
    let thread = t.thread();
    t.until("its thread to be free", || !t.live(&thread)).await;
    let team = team::get(&t.st.db, &team::list(&t.st.db).unwrap()[0].id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: t.ht.clone(), title: "Export".into(), state_id: Some(todo), ..Default::default() }).unwrap();
    settings::set(&t.st.db, "agents_paused", &false).unwrap();
    let check = board::tick_all(&t.st, ids::now_ms() + 15 * 60_000).await;
    assert_eq!(check.len(), 1, "the check starts while the job runs");
    t.until("the check to work", || t.turns().len() == 2).await;
    t.end("ci", "wake");
    let s = tokio::time::timeout(Duration::from_secs(30), check.into_iter().next().unwrap()).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    t.until("the woken answer in the main chat", || t.from_ht().iter().any(|a| a == "Job ci is done.")).await;
    assert_eq!(t.count(&thread, "Job ci is done. ") + t.count(&thread, "Job ci is done."), 1);
}

// ---- stopping ----

#[tokio::test(flavor = "multi_thread")]
async fn stop_chat_job_stops_only_that_job_and_an_ended_one_is_no_error() {
    for how in ["JOB a JOB b", "JOB a JOB b HELD", "JOB a JOB b NOLIST"] {
        let t = setup().await;
        t.tell_well(how).await;
        let listed: Vec<ChatJob> = app_chat::jobs(&t.st);
        assert_eq!(listed.iter().map(|j| j.job_id.as_str()).collect::<Vec<_>>(), ["a", "b"], "{how}: the oldest first");
        let (pid, t0) = (t.pid(), Instant::now());
        app_chat::stop_job(&t.st, &t.main, "a").await.unwrap();
        assert!(t0.elapsed() < Duration::from_secs(4), "{how}: {:?}", t0.elapsed());
        assert_eq!(t.jobs(&t.main), ["b"], "{how}");
        assert!(alive(pid) && alive(t.job_pid("b")) && !alive(t.job_pid("a")), "{how}: only that one");
        assert_eq!(t.lines("stops.jsonl"), [json!("a")], "{how}");
        app_chat::stop_job(&t.st, &t.main, "a").await.expect("it has ended already");
        app_chat::stop_job(&t.st, "no such chat", "a").await.expect("no such chat");
        // the chat goes on in the same process
        t.tell_well("How is b?").await;
        assert_eq!((t.pid(), t.jobs(&t.main)), (pid, vec!["b".to_string()]), "{how}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_ignores_stop_is_gone_with_its_process_after_5_seconds() {
    let t = setup().await;
    t.tell_well("JOB a DEAF").await;
    let (pid, job, t0) = (t.pid(), t.job_pid("a"), Instant::now());
    app_chat::stop_job(&t.st, &t.main, "a").await.unwrap();
    assert!((Duration::from_secs(5)..Duration::from_secs(12)).contains(&t0.elapsed()), "{:?}", t0.elapsed());
    assert!(t.jobs(&t.main).is_empty() && !alive(pid) && !alive(job));
    t.tell_well("Hello").await;
    assert_eq!(t.turns().last().unwrap()["resumed"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_during_an_answer_ends_it_and_the_jobs_also_in_a_later_answer_of_the_process() {
    for held in [AT_ONCE, HELD] {
        let t = setup().await;
        // in the answer that started the job
        let (_, done) = app_chat::send(&t.st, Some(t.main.clone()), format!("JOB ci SLOW 20{held}"), None).await.unwrap();
        t.until("the job", || t.jobs(&t.main) == ["ci"]).await;
        assert!(t.live(&t.main), "it still writes");
        app_chat::stop(&t.st, &t.main);
        let s = tokio::time::timeout(SOON, done).await.unwrap().unwrap();
        assert_eq!(s.status, "cancelled", "{s:?}");
        let (pid, job) = (t.pid(), t.job_pid("ci"));
        t.until("all to be gone", || t.jobs(&t.main).is_empty() && !alive(pid) && !alive(job)).await;

        // and in a later one
        t.tell_well(&format!("JOB two{held}")).await;
        let (_, done) = app_chat::send(&t.st, Some(t.main.clone()), "SLOW 20".into(), None).await.unwrap();
        t.until("the later answer", || t.turns().len() == 3).await;
        assert_eq!(t.jobs(&t.main), ["two"]);
        tokio::time::sleep(Duration::from_millis(300)).await;
        app_chat::stop(&t.st, &t.main);
        let s = tokio::time::timeout(SOON, done).await.unwrap().unwrap();
        assert_eq!(s.status, "cancelled", "{s:?}");
        let (pid, job) = (t.pid(), t.job_pid("two"));
        t.until("all to be gone", || t.jobs(&t.main).is_empty() && !alive(pid) && !alive(job)).await;
        assert!(!t.live(&t.main));
        assert_eq!(t.count(&t.main, "Stopped."), 2);
    }
}

// ---- limits ----

#[tokio::test(flavor = "multi_thread")]
async fn each_answer_has_its_own_tool_calls() {
    let t = setup().await;
    settings::set(&t.st.db, "max_chat_tool_calls", &3u32).unwrap();
    t.tell_well("TOOLS 2 JOB ci").await;
    t.tell_well("TOOLS 3").await;
    t.tell_well("TOOLS 3 again").await;
    assert_eq!(t.turns().iter().map(|x| x["pid"].clone()).collect::<std::collections::HashSet<_>>().len(), 1, "one process");
    // SLOW: the limit ends it before its text
    let s = t.tell("TOOLS 4 SLOW 10").await;
    assert_eq!(s.status, "timed_out", "{s:?}");
    assert!(s.error.as_deref().is_some_and(|e| e.contains("3 tool calls")), "{s:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_runs_too_long_after_the_last_answer_is_stopped_with_its_line() {
    for held in [AT_ONCE, HELD] {
        let t = setup().await;
        t.st.chat.set_job_max(Duration::from_secs(4));
        t.tell_well(&format!("JOB ci{held}")).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        // the time counts from the last answer
        t.tell_well("How is it?").await;
        let (pid, job, t0) = (t.pid(), t.job_pid("ci"), Instant::now());
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(t.jobs(&t.main), ["ci"]);
        t.until("the job to be stopped", || t.jobs(&t.main).is_empty() && !alive(pid) && !alive(job)).await;
        assert!(t0.elapsed() >= Duration::from_millis(3500), "{:?}", t0.elapsed());
        assert_eq!(t.count(&t.main, TOO_LONG), 1);
        assert_eq!(t.said(&t.main).last().unwrap(), &("system".to_string(), TOO_LONG.to_string()));
        t.tell_well("Hello").await;
        assert_eq!(t.turns().last().unwrap()["resumed"], true);
    }
}

// ---- Hersir's tools ----

#[tokio::test(flavor = "multi_thread")]
async fn hersirs_tools_work_in_a_later_answer_with_its_own_mark_and_change_nothing_between_answers() {
    for held in [AT_ONCE, HELD] {
        let t = setup().await;
        let create = |title: &str| format!("CALL create_task {}", json!({"project": "HT", "title": title, "column": "To do"}));
        let card = |title: &str| tasks::list(&t.st.db, &Default::default()).unwrap().into_iter().find(|c| c.title == title);
        // answer 1 uses a tool from outside Hersir, so its card waits for your OK
        let thread = { t.tell_ht(&format!("OUTSIDE JOB ci {}{held}", create("One"))).await; t.thread() };
        assert!(card("One").expect("made").waits_for_your_ok(), "answer 1 is marked");
        // the first token would run out after the answer's time limit (15 minutes) and 15 more: it holds for the job's 4 hours now
        let left: i64 = t.st.db.read(|c| Ok(c.query_row("SELECT max(expires_at) FROM api_tokens WHERE revoked_at IS NULL", [], |r| r.get(0))?)).unwrap();
        assert!(left - ids::now_ms() > 4 * 60 * 60 * 1000, "{} minutes left", (left - ids::now_ms()) / 60_000);

        // between answers a call changes nothing
        std::fs::write(t.file("tmp"), r#"create_task {"project": "HT", "title": "Between"}"#).unwrap();
        std::fs::rename(t.file("tmp"), t.file("between")).unwrap();
        t.until("what came of it", || !t.lines("between-said").is_empty()).await;
        let said = t.lines("between-said")[0].clone();
        assert!(said[1] == true && said[0].as_str().unwrap().contains("nothing changed"), "{said}");
        assert!(card("Between").is_none());

        // answer 2, in the same process: the tool works and the mark starts clean
        let two = t.tell_ht(&create("Two")).await;
        assert!(!card("Two").expect("made in answer 2").waits_for_your_ok(), "answer 2 starts clean");
        // its call is a message of its own run
        let rows = chat::run_messages(&t.st.db, &thread, &two.id).unwrap();
        assert!(rows.iter().any(|m| m.tool_name.as_deref() == Some("mcp__hersir__create_task") && m.tool.as_ref().unwrap()["isError"] == false), "{rows:?}");
        // answer 3 is marked again by what it uses itself
        t.tell_ht(&format!("OUTSIDE {}", create("Three"))).await;
        assert!(card("Three").unwrap().waits_for_your_ok());
        assert_eq!(t.turns().iter().map(|x| x["pid"].clone()).collect::<std::collections::HashSet<_>>().len(), 1, "one process");
        // and an answer a job woke it for can use them too, clean
        t.end("ci", &format!("wake {}", create("Four")));
        t.until("the woken answer's card", || card("Four").is_some()).await;
        assert!(!card("Four").unwrap().waits_for_your_ok());
        t.until("its end", || !t.live(&thread)).await;
    }
}

// ---- quitting ----

#[tokio::test(flavor = "multi_thread")]
async fn quitting_with_only_a_job_ends_at_once_and_leaves_no_process() {
    for (held, at_once) in [(AT_ONCE, false), (HELD, false), (AT_ONCE, true)] {
        let t = setup().await;
        t.tell_well(&format!("JOB ci{held}")).await;
        let (pid, job, t0) = (t.pid(), t.job_pid("ci"), Instant::now());
        let n = if at_once { app_chat::kill_all(&t.st) } else { app_chat::stop_all(&t.st, Duration::from_secs(10)).await };
        assert_eq!(n, 1);
        assert!(t0.elapsed() < Duration::from_secs(4), "{:?}", t0.elapsed());
        t.within(Duration::from_secs(3), "no process left", || !alive(pid) && !alive(job)).await;
        t.until("no job listed", || app_chat::jobs(&t.st).is_empty()).await;
        assert!(t.said(&t.main).iter().all(|(r, _)| r != "system"), "the answer was done: {:?}", t.said(&t.main));
        assert_eq!(t.runs(&t.chief)[0].status, "succeeded");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_start_ends_what_a_crashed_hersir_left_waiting_for_a_job() {
    let t = setup().await;
    t.tell_well("JOB ci").await;
    let (pid, job) = (t.pid(), t.job_pid("ci"));
    // what the next start does first, with what the crashed one left in the data folder
    app_chat::end_left_behind(&t.st.data_dir);
    t.within(Duration::from_secs(10), "no process left", || !alive(pid) && !alive(job)).await;
    let left: Vec<_> = std::fs::read_dir(t.st.data_dir.join("chat")).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().ends_with(".kept")).collect();
    assert!(left.is_empty(), "{left:?}");
}
