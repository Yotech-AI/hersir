//! HT-187: a chat answer is done when its text is done, also when a command it started still runs in the background (Claude
//! Code's Bash in the background: a job). Its Claude Code then stays for that job (`keep`), apart from the answers under way
//! (`ChatManager::live`): the chat is free, and its next message goes into that same session at once, as an answer of its own
//! (`answer_in`), while the job goes on. A job that ends may wake Claude Code: what it writes then is an answer of its own too
//! (`woken`). When the next message can't go in there, Claude Code ends, with its jobs, and the message resumes the session as it
//! always did. Only Claude Code's chat answers do this; a board check, the heartbeat, a look at a question and every other CLI
//! end with their turn, as before.
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_agents::chat_stream::{ChatEvent, Job, Jobs};
use gizai_agents::process::{self, Answers, Caps, RunHandle, StopHandle};
use gizai_core::chat::{self, ChatThread, Totals};
use gizai_core::{ids, runs as core_runs, tokens};
use serde::Serialize;
use serde_json::json;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use super::{Answering, Attempt, Plan, Showing, Told, TurnSummary, TurnTools};
use crate::AppState;
use crate::mcp::Now;
use crate::runs::Note;

/// How long a message written into a Claude Code that stayed may wait for its echo (`--replay-user-messages`): by then it has
/// taken the message in, or the message goes another way.
pub(super) const ECHO_LIMIT: Duration = Duration::from_secs(10);

/// How long after its last message an answer whose result line Claude Code holds back, while a job runs, counts as done.
pub(super) const HELD_BACK: Duration = Duration::from_secs(5);

/// How long stopping one job may take before its Claude Code is ended instead (`stop_job`).
const STOP_JOB: Duration = Duration::from_secs(5);

/// The longest a job may keep a Claude Code after its last answer (`ChatManager::set_job_max` for tests).
const JOB_MAX: Duration = Duration::from_secs(4 * 60 * 60);

/// How long a Claude Code whose last job ended may take to start the answer that job wakes it for. Then nothing more goes in, and
/// it ends by itself, as after any answer.
const WAKES_WITHIN: Duration = Duration::from_secs(60);

/// How long Hersir, as it quits, gives a Claude Code that only waits for a job to end after SIGTERM, before SIGKILL.
const QUIT_WAIT: Duration = Duration::from_secs(1);

/// The quiet line in the chat when its next message needed another Claude Code, word for word as the card has it.
pub const JOB_STOPPED: &str = "The background job was stopped to answer your message.";

/// The line in the chat when a job ran for `JOB_MAX`, word for word as the card has it.
pub const JOB_TOO_LONG: &str = "A background job ran for 4 hours, so Hersir stopped it.";

/// What those two lines are about (`meta.kind`).
pub const JOB_NOTE: &str = "background_job";

const WHY_MESSAGE: &str = "the chat's next message needs another Claude Code than the one that stayed for a background job";
const WHY_TOO_LONG: &str = "a background job of its chat ran for 4 hours after the last answer";
const WHY_STOP_JOB: &str = "its background job was stopped (Stop), and was still there after 5 s";

/// A background job that runs in a chat, as the window lists it (`chat_jobs`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatJob {
    pub thread_id: String,
    pub job_id: String,
    /// What it is: its description, else its command's first line; at most 200 characters, secrets left out.
    pub what: String,
    /// Since when it runs (ms since 1970).
    pub started_at: i64,
}

/// A chat's Claude Code that has, or had, a job: from its first job until it has ended, also during an answer.
pub(super) struct Kept {
    /// The run of its first answer, which tells it from another Claude Code of the same chat.
    first_run: String,
    stop: StopHandle,
    input: Answers,
    jobs: Vec<Job>,
    /// Hands the Claude Code over to the one who asks, while no answer runs in it (`mind`); None during an answer.
    take: Option<mpsc::UnboundedSender<oneshot::Sender<Box<Proc>>>>,
}

/// An answer that ended before its result line came (`HELD_BACK`): that line, when it comes, says what it cost.
pub(super) struct Held {
    run_id: String,
    /// The messages it answered, as its result line may name them.
    ids: Vec<String>,
    /// Its last text, which its result line repeats.
    text: String,
    /// Its tokens, by its calls to the model (`Read::used`): they stand when the line gives none (Claude Code was interrupted).
    used: (i64, i64),
    /// It was its Claude Code's first answer (`Proc::cost`).
    first: bool,
}

/// What `Proc::next` gives.
pub(super) enum Got {
    Event(ChatEvent),
    /// The time it was given is over.
    Time,
    /// Its output has ended, and it has.
    Ended,
}

/// The Claude Code (or another CLI) of a chat answer, with all it needs for the next answer in it.
pub(super) struct Proc {
    pub handle: RunHandle<ChatEvent>,
    /// The run of its first answer, which its token names (`mcp::Turns`).
    pub first_run: String,
    pub token: String,
    pub config_path: PathBuf,
    pub log_path: PathBuf,
    pub cwd: PathBuf,
    /// What it was started with: the next message fits only when that is still the same (`fits`).
    pub plan: Plan,
    pub instructions: Option<String>,
    pub dirs: Vec<String>,
    /// GA-351: its token has Claude Desktop's limits.
    pub desktop: bool,
    /// It takes messages during an answer (`Abilities::says`).
    pub says: bool,
    /// It is Claude Code, which lists its tools as it starts and may stay for a job.
    pub claude: bool,
    /// Its tools, and where its output's reader puts those its init line lists.
    pub tools: TurnTools,
    pub listed: Arc<Mutex<Vec<String>>>,
    pub session: String,
    pub model: String,
    pub saw_init: bool,
    /// The session's totals up to now.
    pub totals: Totals,
    /// How many answers it gave.
    pub answers: usize,
    pub jobs: Jobs,
    /// Whether the answer under way, or the last one, is to a message from the main chat in a Coordinator's own thread
    /// (`hand_back`), and so for each job that runs, by the answer that started it, and for those that ended since a job last
    /// woke it.
    pub handed: bool,
    pub job_handed: HashMap<String, bool>,
    pub ended_jobs: Vec<bool>,
    /// What was read of its output before its time: the start of an answer it was woken for.
    pub ahead: VecDeque<ChatEvent>,
    /// The messages the result line that follows names.
    pub result_of: Vec<String>,
    pub held: Vec<Held>,
    /// Its last answer's run, and every run whose questions may still come in (`asks`).
    pub last_run: String,
    pub asking: Vec<String>,
    pub exit: String,
    pub ended: bool,
    /// A message written into its last answer got no echo in time: it reads no more, so it doesn't stay.
    pub unread: bool,
    /// Tests: the program its chat's turns run.
    pub bin_override: Option<String>,
    /// The file that tells the next start of Hersir about it (`end_left_behind`).
    pub marker: Option<PathBuf>,
    pub cleaned: bool,
}

impl Proc {
    /// Its next event, at most until `until`.
    pub async fn next(&mut self, until: Option<Instant>) -> Got {
        if until.is_some_and(|t| t <= Instant::now()) {
            return Got::Time;
        }
        if let Some(ev) = self.ahead.pop_front() {
            return Got::Event(ev);
        }
        if self.ended {
            return Got::Ended;
        }
        let ev = match until {
            Some(t) => match tokio::time::timeout_at(t, self.handle.events.recv()).await {
                Ok(ev) => ev,
                Err(_) => return Got::Time,
            },
            None => self.handle.events.recv().await,
        };
        match ev {
            Some(ev) => Got::Event(ev),
            None => { self.ended = true; Got::Ended }
        }
    }

    /// Its init line: the session and the model it runs on, and the tools it lists, kept by its output's reader before.
    pub fn init(&mut self, session: String, model: String) {
        self.saw_init = true;
        if !session.is_empty() {
            self.session = session;
        }
        self.model = model;
        if let Ok(mut l) = self.listed.lock() {
            self.tools.listed.append(&mut l);
        }
    }

    /// What an answer that reports `now` cost on its own, and the session's totals after it. A CLI's first answer as before: it
    /// reports the session's totals so far (HT-101: one on ACP's wire the answer's own tokens). In a later answer of the same
    /// Claude Code the tokens are that answer's own, and the cost is still the session's so far.
    pub fn cost(&self, now: Totals, first: bool) -> (Totals, Totals) {
        if !first || self.plan.bin.spec.kind.counts_own_tokens() {
            chat::acp_turn_cost(self.totals, now)
        } else {
            (chat::turn_cost(self.totals, now), now.at_least(self.totals))
        }
    }

    /// The answer `run_id` ended without its result line, which may still come (`settle`).
    pub fn hold(&mut self, run_id: &str, ids: Vec<String>, text: String, used: (i64, i64)) {
        self.held.push(Held { run_id: run_id.to_string(), ids, text, used, first: self.answers == 0 });
    }

    /// Whether a result line is that of an answer that ended before (`hold`) and not of the one under way, which answers the
    /// messages `mine`, `began` to write and wrote `last_text` last. The messages it names say so (`uuids`); else one that comes
    /// before the answer wrote anything, or repeats the earlier one's text.
    pub fn of_held(&self, uuids: &[String], text: &str, is_error: bool, mine: &[String], began: bool, last_text: &str) -> bool {
        if self.held.is_empty() || uuids.iter().any(|u| mine.contains(u)) {
            return false;
        }
        if uuids.iter().any(|u| self.held.iter().any(|h| h.ids.contains(u))) {
            return true;
        }
        let text = text.trim();
        !is_error && (!began || (!text.is_empty() && text != last_text.trim() && self.held.iter().any(|h| h.text.trim() == text)))
    }

    /// Whether what it does next is an answer a job woke it for, already begun.
    fn woke(&self) -> bool {
        self.ahead.iter().any(|e| matches!(e, ChatEvent::TurnStart))
    }

    /// Whether the next message can go in, for a turn of `plan` with these instructions and folders that resumes `thread`'s
    /// session: it runs exactly that, and still reads.
    pub fn fits(&self, plan: &Plan, thread: &ChatThread, instructions: &Option<String>, dirs: &[String]) -> bool {
        let (mine, agent) = (&self.plan, &plan.agent);
        !self.ended && !self.desktop && self.handle.answers.reads()
            && thread.session_id.as_deref() == Some(self.session.as_str())
            && mine.cli.id == plan.cli.id && mine.bin == plan.bin && mine.shim == plan.shim
            && mine.agent.actor_id == agent.actor_id && mine.agent.model == agent.model && mine.agent.effort == agent.effort
            && self.instructions == *instructions && dirs.iter().all(|d| self.dirs.contains(d))
    }

    /// Whether what it writes of its own accord goes to the main chat too: the job that ended came from an answer to a message from
    /// there; while none ended (it only has news), one that runs did.
    fn for_main(&self) -> bool {
        if self.ended_jobs.is_empty() { self.jobs.running().iter().any(|j| self.job_handed.get(&j.id) == Some(&true)) }
        else { self.ended_jobs.contains(&true) }
    }

    /// It has ended: its token works no more, its files go, no question of its waits, and the chat has none of its jobs.
    pub fn clean_up(&mut self, st: &AppState, thread_id: &str) {
        for run in std::mem::take(&mut self.asking) {
            crate::asks::end(st, &run);
        }
        if std::mem::replace(&mut self.cleaned, true) {
            return;
        }
        let _ = tokens::revoke(&st.db, &self.token);
        crate::mcp::end_turn(st, &self.first_run);
        let _ = std::fs::remove_file(&self.config_path);
        if let Some(marker) = self.marker.take() {
            let _ = std::fs::remove_file(marker);
        }
        let gone = {
            let mut kept = st.chat.kept.lock().unwrap();
            kept.get(thread_id).is_some_and(|k| k.first_run == self.first_run) && kept.remove(thread_id).is_some()
        };
        if gone {
            changed(st);
        }
    }
}

/// The list of jobs changed, or a Claude Code that had one ended: the window hears it, and whoever waits for it.
fn changed(st: &AppState) {
    (st.notify)(Note::ChatChanged);
    st.chat.changed.notify_waiters();
}

/// What `ev` says of the jobs of the chat's Claude Code `p` (`Jobs::see`): the chat's list follows (`jobs`).
pub(super) fn see_jobs(st: &AppState, thread_id: &str, p: &mut Proc, ev: &ChatEvent) {
    if !p.claude {
        return;
    }
    let before: Vec<String> = p.jobs.running().iter().map(|j| j.id.clone()).collect();
    if !p.jobs.see(ev, ids::now_ms()) {
        return;
    }
    let running = p.jobs.running().to_vec();
    for j in running.iter().filter(|j| !before.contains(&j.id)) {
        p.job_handed.insert(j.id.clone(), p.handed);
    }
    for id in before.iter().filter(|id| !running.iter().any(|j| j.id == **id)) {
        p.ended_jobs.extend(p.job_handed.remove(id));
    }
    {
        let mut kept = st.chat.kept.lock().unwrap();
        match kept.get_mut(thread_id).filter(|k| k.first_run == p.first_run) {
            Some(k) => k.jobs = running,
            None => { kept.insert(thread_id.to_string(), listing(p, None)); }
        }
    }
    changed(st);
}

fn listing(p: &Proc, take: Option<mpsc::UnboundedSender<oneshot::Sender<Box<Proc>>>>) -> Kept {
    Kept { first_run: p.first_run.clone(), stop: p.handle.stop.clone(), input: p.handle.answers.clone(), jobs: p.jobs.running().to_vec(), take }
}

/// The background jobs that run now, in every chat, the oldest first.
pub fn jobs(st: &AppState) -> Vec<ChatJob> {
    let mut out: Vec<ChatJob> = st.chat.kept.lock().unwrap().iter()
        .flat_map(|(thread, k)| k.jobs.iter().map(|j| ChatJob { thread_id: thread.clone(), job_id: j.id.clone(), what: in_words(&j.what), started_at: j.since }))
        .collect();
    out.sort_by(|a, b| a.started_at.cmp(&b.started_at).then_with(|| a.job_id.cmp(&b.job_id)));
    out
}

/// What a job is, as the window shows it: one line, secrets left out as elsewhere (`redact`), at most 200 characters.
fn in_words(what: &str) -> String {
    let line = gizai_agents::redact::hidden(gizai_agents::redact::first_line(what));
    if line.chars().count() > 200 { line.chars().take(199).collect::<String>() + "…" } else { line }
}

/// Stop on one background job of the chat: only that one ends, and an answer under way and the other jobs go on. Claude Code is
/// asked first; when the job still runs after `STOP_JOB`, that Claude Code ends, with all it runs. No error for a job that has
/// ended already.
pub async fn stop_job(st: &AppState, thread_id: &str, job_id: &str) -> Result<(), String> {
    let runs = |st: &AppState| st.chat.kept.lock().unwrap().get(thread_id).is_some_and(|k| k.jobs.iter().any(|j| j.id == job_id));
    let Some((first_run, input, stop)) = st.chat.kept.lock().unwrap().get(thread_id).filter(|k| k.jobs.iter().any(|j| j.id == job_id))
        .map(|k| (k.first_run.clone(), k.input.clone(), k.stop.clone())) else { return Ok(()) };
    if input.stop_job(job_id).is_ok() && super::wait_until(st, Instant::now() + STOP_JOB, || !runs(st)).await {
        return Ok(());
    }
    // An answer written in it now ends as one you stopped.
    let (same, answering) = st.chat.kept.lock().unwrap().get(thread_id).filter(|k| k.first_run == first_run)
        .map_or((false, false), |k| (true, k.take.is_none()));
    if !same {
        return Ok(());
    }
    if answering && super::live_run(st, thread_id).is_some() {
        st.chat.stopped.lock().unwrap().insert(thread_id.to_string());
    }
    stop.stop_for(WHY_STOP_JOB);
    // it ends within 10 s, by force if it must (`StopHandle::stop`)
    super::wait_until(st, Instant::now() + Duration::from_secs(15), || !runs(st)).await;
    Ok(())
}

/// The Claude Code that stayed in the chat after its last answer, if one did: the caller, who has the chat's turn, has it from now
/// on, and keeps or ends it.
pub(super) async fn take(st: &AppState, thread_id: &str) -> Option<Box<Proc>> {
    let ask = st.chat.kept.lock().unwrap().get_mut(thread_id)?.take.take()?;
    let (tx, rx) = oneshot::channel();
    ask.send(tx).ok()?;
    rx.await.ok()
}

/// An answer in `p` is over, and `p` may still run: it stays for its job (`keep`), unless it reads no more.
pub(super) async fn stays(st: &AppState, thread_id: &str, p: Box<Proc>) {
    if p.ended {
        return;
    }
    if p.unread { end(st, thread_id, p, true).await } else { keep(st, thread_id, p) }
}

/// The chat's answer is over and its Claude Code stays for a background job: from now on `mind` reads it.
fn keep(st: &AppState, thread_id: &str, mut p: Box<Proc>) {
    p.handle.answers.rest_anyway();
    crate::mcp::turn_now(st, &p.first_run, Now::Rests);
    let _ = tokens::extend(&st.db, &p.token, i64::try_from(job_max(st).as_millis()).unwrap_or(i64::MAX / 2).saturating_add(super::token_ttl_ms(super::caps(st))));
    if p.marker.is_none() {
        let path = st.data_dir.join("chat").join(format!("{}{MARKER}", p.handle.pid));
        match std::fs::write(&path, json!({"pid": p.handle.pid, "cwd": p.cwd}).to_string()) {
            Ok(()) => p.marker = Some(path),
            Err(e) => eprintln!("hersir: noting the Claude Code that stays for a background job failed: {e}"),
        }
    }
    let (tx, rx) = mpsc::unbounded_channel();
    st.chat.kept.lock().unwrap().insert(thread_id.to_string(), listing(&p, Some(tx)));
    changed(st);
    // Hersir began to quit as the answer ended: nothing waits for a job.
    if crate::runs::is_closing(st) {
        p.handle.stop.terminate();
    }
    tokio::spawn(mind(st.clone(), thread_id.to_string(), p, rx));
}

fn job_max(st: &AppState) -> Duration {
    st.chat.job_max.lock().unwrap().unwrap_or(JOB_MAX)
}

impl super::ChatManager {
    /// Tests: a job keeps its Claude Code at most `max` after the last answer, instead of 4 hours, for those that stay from now on.
    pub fn set_job_max(&self, max: Duration) {
        *self.job_max.lock().unwrap() = Some(max);
    }
}

/// Reads a Claude Code that stayed for a background job, between two answers: its jobs come and go, and a result line it held back
/// says what its answer cost. Until the chat's next turn takes it (`take`), it starts an answer of its own accord (a job ended:
/// `woken`, once the chat is free), or it has ended: by itself once it has no job, or by Hersir when a job took too long.
async fn mind(st: AppState, thread_id: String, mut p: Box<Proc>, mut takes: mpsc::UnboundedReceiver<oneshot::Sender<Box<Proc>>>) {
    let too_long = Instant::now() + job_max(&st);
    let mut stopped = false;
    let mut wakes_by: Option<Instant> = None;
    loop {
        if p.woke() {
            if !crate::runs::is_closing(&st) && super::take_thread(&st, &thread_id) {
                // from here on it writes an answer, as when a turn takes it
                if let Some(k) = st.chat.kept.lock().unwrap().get_mut(&thread_id) {
                    k.take = None;
                }
                return wake(&st, &thread_id, p).await;
            }
            // a board check runs in the chat, or its next turn is about to take this over: what it writes waits for that
        }
        let woke = p.woke();
        wakes_by = if p.jobs.any() || woke { None } else { wakes_by.or_else(|| Some(Instant::now() + WAKES_WITHIN)) };
        // tried again soon besides, as the chat may have come free just before this listens
        let free = async {
            if !woke {
                return std::future::pending().await;
            }
            let _ = tokio::time::timeout(super::WAIT_TICK, st.chat.changed.notified()).await;
        };
        tokio::select! {
            Some(tx) = takes.recv() => match tx.send(p) {
                Ok(()) => return,
                // the turn that asked is gone
                Err(back) => p = back,
            },
            ev = p.handle.events.recv(), if !p.ended => match ev {
                None => {
                    p.ended = true;
                    if !p.woke() {
                        return p.clean_up(&st, &thread_id);
                    }
                }
                Some(ev) => ahead_or_between(&st, &thread_id, &mut p, ev),
            },
            _ = tokio::time::sleep_until(too_long), if p.jobs.any() && !stopped => {
                stopped = true;
                super::note(&st, &thread_id, JOB_TOO_LONG, json!({"kind": JOB_NOTE}));
                p.handle.stop.stop_for(WHY_TOO_LONG);
            }
            _ = sleep_until(wakes_by), if p.handle.answers.reads() => p.handle.answers.finish(),
            _ = free => {}
        }
        // what it began to write as Hersir quit isn't an answer any more
        if p.ended && crate::runs::is_closing(&st) {
            return p.clean_up(&st, &thread_id);
        }
    }
}

/// Until `at`; for ever without one.
async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(t) => tokio::time::sleep_until(t).await,
        None => std::future::pending().await,
    }
}

/// An event of `p` between two answers: once an answer it was woken for has begun, the event waits for it in `Proc::ahead`. Its jobs
/// are followed at once either way.
fn ahead_or_between(st: &AppState, thread_id: &str, p: &mut Proc, ev: ChatEvent) {
    if !p.woke() && ev != ChatEvent::TurnStart {
        return between(st, thread_id, p, ev);
    }
    if !p.woke() {
        // its limits count from here, also while it waits for the chat, and so do its calls of Hersir's tools
        p.handle.pace.begin(super::caps(st));
        crate::mcp::turn_now(st, &p.first_run, Now::Starts);
    }
    see_jobs(st, thread_id, p, &ev);
    if !matches!(ev, ChatEvent::Jobs { .. } | ChatEvent::JobStarted { .. } | ChatEvent::JobUpdated { .. } | ChatEvent::JobEnded { .. }) {
        p.ahead.push_back(ev);
    }
}

/// An event of `p` that belongs to no answer.
fn between(st: &AppState, thread_id: &str, p: &mut Proc, ev: ChatEvent) {
    see_jobs(st, thread_id, p, &ev);
    match ev {
        ChatEvent::Init { session_id, model, .. } => p.init(session_id, model),
        ChatEvent::Limits { info } => crate::limits::from_chat(st, &p.last_run, &info),
        ChatEvent::ResultOf { uuids } => p.result_of = uuids,
        ChatEvent::Result { .. } => {
            let uuids = std::mem::take(&mut p.result_of);
            settle(st, thread_id, p, &uuids, &ev);
        }
        // a subagent in the background asks: it waits under Waiting for you, as an answer's question does
        ChatEvent::PermissionAsk { request_id, tool, input, suggestions } => {
            let ask = crate::asks::Ask { request_id, tool, input, suggestions, since: ids::now_ms() };
            crate::asks::asked(st, &p.last_run, ask, st.chat.asks.deadline(Instant::now(), super::caps(st).max_time));
        }
        ChatEvent::Other { raw_type } if raw_type.starts_with("exit:") => p.exit = raw_type,
        _ => {}
    }
}

/// The result line of an answer that ended before it came (`Proc::hold`): that answer's run gets what it cost, in place of what
/// was known then, and the session its totals. Nothing else of it counts again: its text is in the chat.
pub(super) fn settle(st: &AppState, thread_id: &str, p: &mut Proc, uuids: &[String], result: &ChatEvent) {
    let ChatEvent::Result { text, cost_usd, input_tokens, output_tokens, cache_read_tokens, .. } = result else { return };
    if p.held.is_empty() {
        return;
    }
    let at = p.held.iter().position(|h| uuids.iter().any(|u| h.ids.contains(u)))
        .or_else(|| p.held.iter().position(|h| !text.trim().is_empty() && h.text.trim() == text.trim())).unwrap_or(0);
    let held = p.held.remove(at);
    let counted = *input_tokens + *output_tokens > 0;
    let (mut own, after) = p.cost(super::totals_of(*cost_usd, *input_tokens, *output_tokens), held.first);
    p.totals = after;
    if !counted {
        (own.input_tokens, own.output_tokens) = held.used;
    }
    if let Err(e) = core_runs::correct_chat(&st.db, &held.run_id, own.cost_usd_micros, own.input_tokens, own.output_tokens) {
        eprintln!("hersir: recording what a chat answer cost failed: {e}");
    }
    let _ = core_runs::set_cache_reads(&st.db, &held.run_id, super::cache_share(own.input_tokens, *cache_read_tokens, *input_tokens));
    if chat::get_thread(&st.db, thread_id).is_ok_and(|t| t.session_id.as_deref() == Some(p.session.as_str())) {
        let _ = chat::record_session_on(&st.db, thread_id, &p.session, &p.plan.cli.id, after);
    }
    (st.notify)(Note::RowsChanged("runs"));
}

/// Ends `p`, with the jobs it runs, as Stop does, and waits until it has. `say`: the chat's next message needs another Claude Code,
/// so the chat says that a job that ran was stopped for it.
async fn end(st: &AppState, thread_id: &str, mut p: Box<Proc>, say: bool) {
    let ran = p.jobs.any() && !p.ended;
    p.handle.stop.stop_for(WHY_MESSAGE);
    while let Got::Event(ev) = p.next(None).await {
        between(st, thread_id, &mut p, ev);
    }
    p.clean_up(st, thread_id);
    if ran && say {
        super::note(st, thread_id, JOB_STOPPED, json!({"kind": JOB_NOTE}));
    }
}

/// An answer in a Claude Code that gave one before.
struct Again<'a> {
    /// The messages it answers; none when a job woke it.
    ids: Vec<String>,
    told: Option<&'a Told>,
    carried: Option<&'a str>,
    caps: Caps,
    /// The message written for the answer after it (`Answering::next`).
    next: Option<(String, String)>,
}

/// One more answer in `p`, as any other: its own run, its own time and limits from now, and its own mark for tools from outside
/// Hersir. Whether it took in the message meant for the next one, too.
async fn answer_again(st: &AppState, thread: &ChatThread, p: &mut Proc, a: Again<'_>) -> (Attempt, bool) {
    let run_id = match core_runs::create_chat_on(&st.db, &p.plan.agent.actor_id, &thread.id, Some(&p.plan.cli.id), &p.session,
                                                 &p.cwd.to_string_lossy(), &p.log_path.to_string_lossy()) {
        Ok(r) => r,
        Err(e) => {
            // what it writes can't be recorded, so it stops
            p.handle.stop.stop();
            return (Attempt::failed("", e.to_string()), false);
        }
    };
    p.handle.pace.begin(a.caps);
    let _ = tokens::extend(&st.db, &p.token, super::token_ttl_ms(a.caps));
    if let Some(tool) = a.carried {
        super::mark_answer(st, &run_id, tool);
    }
    let showing = Showing::open(st, &run_id);
    p.handle.answers.go_on();
    // its own line, which Claude Code echoed already, is in `ids`
    let taken_before = p.handle.answers.taken().len();
    let mut answering = Answering { thread, run_id, caps: a.caps, started: Instant::now(), told: a.told, ids: a.ids, taken_before, next: a.next };
    super::under_way(st, p, &answering);
    // only now: a call of Hersir's tools finds the answer and its stream
    crate::mcp::turn_now(st, &p.first_run, Now::Answers(answering.run_id.clone()));
    let read = super::read_answer(st, p, &answering, &showing).await;
    let took = read.took_next;
    if answering.next.is_some() && !took {
        // the message it was told of is the next answer's, which hears it then
        answering.told = None;
    }
    (super::finish_answer(st, p, &answering, read, showing), took)
}

/// What came of an answer a job woke the chat for.
struct Woken {
    a: Attempt,
    /// It took in the message that waited for the next answer: it is the answer to that one too.
    took: bool,
    /// The job came from an answer to a message from the main chat, so its text goes there too. Done already, unless `took`.
    for_main: bool,
}

/// The answer a job that ended woke `p` for, which has begun (`Proc::woke`): an answer of its own, shown as it is written and ended
/// as any other, in a chat that is the caller's (`take_thread`, or a turn). `next`: the message written for the answer after it.
async fn woken(st: &AppState, thread_id: &str, p: &mut Proc, next: Option<(String, String)>, told: Option<&Told>) -> Woken {
    super::begin_answer(st, thread_id);
    // the picks are those of the message that waits, not this answer's
    let mut picks = HashMap::new();
    super::set_live(st, thread_id, |l| picks = std::mem::take(&mut l.picks));
    p.handed = p.for_main();
    let (a, took) = match chat::get_thread(&st.db, thread_id) {
        Ok(thread) => answer_again(st, &thread, p, Again { ids: vec![], told, carried: None, caps: super::caps(st), next }).await,
        Err(e) => {
            p.handle.stop.stop();
            (Attempt::failed("", e.to_string()), false)
        }
    };
    super::set_live(st, thread_id, |l| {
        l.picks.extend(picks);
        l.run_id.clear();
        l.stop = None;
        l.tool = None;
    });
    // a job that ended while it wrote is one it heard of
    let for_main = p.for_main();
    p.ended_jobs.clear();
    if !took {
        super::say_how_it_ended(st, thread_id, &p.plan, &a, &[]);
        if for_main && (a.summary.status != "succeeded" || super::said_something(st, thread_id, &a.summary.run_id)) {
            super::hand_back(st, thread_id, &p.plan, &a);
        }
    }
    Woken { a, took, for_main }
}

/// `woken` in a chat nobody else answers in (`mind`): then what was sent meanwhile goes, as after any answer.
async fn wake(st: &AppState, thread_id: &str, mut p: Box<Proc>) {
    let w = woken(st, thread_id, &mut p, None, None).await;
    let (chief, bin) = (p.plan.project.is_none(), p.bin_override.clone());
    stays(st, thread_id, p).await;
    let mut summary = w.a.summary;
    let next = super::next_turn(st, thread_id, &summary, bin.clone());
    (st.notify)(Note::ChatChanged);
    (st.notify)(Note::RowsChanged("runs"));
    (st.notify)(Note::RowsChanged("chat_threads"));
    if let Some((plan, new)) = next {
        summary = super::chain(st, thread_id, plan, new, bin).await;
    }
    if chief {
        crate::notifications::answered(st, thread_id, &summary);
    }
}

/// The chat's next messages for a Claude Code that stayed (`answer_in`).
pub(super) struct Next<'a> {
    /// The turn's messages, the last of which names the line (its uuid).
    pub ids: &'a [String],
    /// The line: what the turn would have resumed the session with.
    pub prompt: &'a str,
    pub told: &'a Told,
    pub carried: Option<&'a str>,
    pub caps: Caps,
    pub handed: bool,
}

/// What became of them.
pub(super) enum In {
    /// The answer, and whether it goes to the main chat also because of the job that woke the chat for it.
    Answered(Box<Proc>, Attempt, bool),
    /// You pressed Stop, or Hersir quits: no answer.
    Stopped(Attempt),
    /// That Claude Code has ended without an answer: the messages resume its session in another.
    Ended,
}

/// Writes the chat's next messages into `p`, which stayed after the last answer, and reads the answer. `fits` (`Proc::fits`): they
/// may go in; else `p` ends. So it does when it hasn't taken them in after `ECHO_LIMIT`. An answer a job woke it for that began
/// before comes first, as an answer of its own.
pub(super) async fn answer_in(st: &AppState, thread: &ChatThread, mut p: Box<Proc>, fits: bool, new: Next<'_>) -> In {
    let id = &thread.id;
    let stopped = || st.chat.stopped.lock().unwrap().contains(id) || crate::runs::is_closing(st);
    if p.woke() {
        let w = woken(st, id, &mut p, None, None).await;
        if w.a.summary.status == "cancelled" {
            stays(st, id, p).await;
            return In::Stopped(w.a);
        }
        super::begin_answer(st, id);
    }
    let line = new.ids.last().cloned().unwrap_or_else(ids::new_id);
    crate::mcp::turn_now(st, &p.first_run, Now::Starts);
    super::set_live(st, id, |l| l.stop = Some(p.handle.stop.clone()));
    if stopped() {
        p.handle.stop.stop();
    } else if p.ended || p.unread || !fits || p.handle.answers.say_next(&line, new.prompt).is_err() {
        end(st, id, p, true).await;
        super::set_live(st, id, |l| l.stop = None);
        return In::Ended;
    }
    let mut until = Instant::now() + ECHO_LIMIT;
    loop {
        match p.next(Some(until)).await {
            Got::Event(ev) if echoes(&ev, &line, new.prompt) => {
                p.handed = new.handed;
                let again = Again { ids: new.ids.to_vec(), told: Some(new.told), carried: new.carried, caps: new.caps, next: None };
                let (a, _) = answer_again(st, thread, &mut p, again).await;
                return In::Answered(p, a, false);
            }
            // a job ended just before Claude Code read the message: that answer comes first
            Got::Event(ChatEvent::TurnStart) => {
                p.ahead.push_front(ChatEvent::TurnStart);
                let w = woken(st, id, &mut p, Some((line.clone(), new.prompt.to_string())), Some(new.told)).await;
                if w.took {
                    return In::Answered(p, w.a, w.for_main);
                }
                if w.a.summary.status == "cancelled" {
                    stays(st, id, p).await;
                    return In::Stopped(w.a);
                }
                super::begin_answer(st, id);
                crate::mcp::turn_now(st, &p.first_run, Now::Starts);
                super::set_live(st, id, |l| l.stop = Some(p.handle.stop.clone()));
                if stopped() {
                    p.handle.stop.stop();
                }
                until = Instant::now() + ECHO_LIMIT;
            }
            Got::Event(ev) => between(st, id, &mut p, ev),
            Got::Time if !stopped() => {
                end(st, id, p, true).await;
                super::set_live(st, id, |l| l.stop = None);
                return In::Ended;
            }
            // it is ending
            Got::Time => until = Instant::now() + ECHO_LIMIT,
            Got::Ended => {
                p.clean_up(st, id);
                super::set_live(st, id, |l| l.stop = None);
                if !stopped() {
                    return In::Ended;
                }
                let error = if crate::runs::is_closing(st) { crate::runs::STOPPED_BY_QUIT } else { "stopped" };
                let a = Attempt { summary: TurnSummary { run_id: String::new(), status: "cancelled".into(), error: Some(error.into()) }, saw_init: false, limit: None };
                super::say_how_it_ended(st, id, &p.plan, &a, &[]);
                return In::Stopped(a);
            }
        }
    }
}

/// Whether `ev` is Claude Code's echo of the line `text` written with `uuid`: it has taken it in (as `Answers::taken` knows it).
pub(super) fn echoes(ev: &ChatEvent, uuid: &str, text: &str) -> bool {
    matches!(ev, ChatEvent::Replayed { uuid: u, text: t } if u.as_deref() == Some(uuid) || t == text)
}

/// Hersir quits: every Claude Code that only waits for a job gets SIGTERM, without a wait for the job. Returns how many.
pub(super) fn terminate_all(st: &AppState) -> usize {
    let stops = waiting(st);
    stops.iter().for_each(StopHandle::terminate);
    stops.len()
}

/// Those that are still there `QUIT_WAIT` after `terminate_all` end at once (SIGKILL).
pub(super) async fn end_rest(st: &AppState) {
    let gone = Instant::now() + QUIT_WAIT;
    super::wait_until(st, gone, || waiting(st).is_empty()).await;
    let rest = waiting(st);
    rest.iter().for_each(StopHandle::kill);
    if !rest.is_empty() {
        super::wait_until(st, Instant::now() + QUIT_WAIT, || waiting(st).is_empty()).await;
    }
}

/// `terminate_all` and `end_rest` for Hersir's last step, which waits for nothing else.
pub(super) fn end_all_now(st: &AppState) -> usize {
    let n = terminate_all(st);
    let t0 = std::time::Instant::now();
    while !waiting(st).is_empty() && t0.elapsed() < QUIT_WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    waiting(st).iter().for_each(StopHandle::kill);
    n
}

/// The Claude Codes that only wait for a job: no answer is written in them.
fn waiting(st: &AppState) -> Vec<StopHandle> {
    st.chat.kept.lock().unwrap().values().filter(|k| k.take.is_some()).map(|k| k.stop.clone()).collect()
}

/// The end of the name of the file, in the data folder's `chat`, of a Claude Code that stayed for a job: its run has ended, so the
/// next start of Hersir knows of it only by this.
const MARKER: &str = ".kept";

/// At start: ends each Claude Code a previous Hersir left waiting for a job (it crashed or was killed), when it is still that one
/// (`process::end_orphan_group`), and its jobs with it.
pub fn end_left_behind(data_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(data_dir.join("chat")) else { return };
    for path in entries.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(MARKER))) {
        let left: Option<serde_json::Value> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok());
        if let Some((pid, cwd)) = left.as_ref().and_then(|v| Some((u32::try_from(v["pid"].as_u64()?).ok()?, v["cwd"].as_str()?))) {
            process::end_orphan_group(pid, Path::new(cwd));
        }
        let _ = std::fs::remove_file(&path);
    }
}
