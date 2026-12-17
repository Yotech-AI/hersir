//! HT-17: what the CLI of the Chief's or a Coordinator's answer asks before a tool runs that your own CLI settings don't
//! allow. The answer runs on your CLI's own setup (`ClaudeArgs::cli_setup`) and asks through stdio
//! (`ClaudeArgs::permission_prompt`); each question waits under Waiting for you in the main chat as a `permission` entry
//! (`waiting::entries`), with Allow, Always allow and Deny (`answer`), and the answer goes on once it has one. A question
//! still open shortly before the answer's time limit is denied, "No answer in time" (`deadline`), so the answer can still
//! end well. A run nobody watches (a board check, the Chief's look at an agent's question) gets Deny at once
//! (`UNWATCHED`), and its summary says so (`unwatched_note`).
//!
//! An entry's id is `permission:<run id>:<request id>`, as HT-19's for an agent run's question: `answer_permission` takes
//! both.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use gizai_agents::process::{self, Answer, Answers};
use gizai_core::chat as core_chat;
use gizai_core::ids;
use gizai_core::model::Project;
use serde_json::{Value, json};

use crate::AppState;
use crate::runs::Note;

/// What the CLI reads when you deny its question.
pub const DENIED: &str = "The user denied this in Hersir's chat. Go on without it.";

/// What the CLI reads when nobody answered its question before the answer's time limit was near.
pub const NO_ANSWER: &str = "No answer in time: the user didn't answer this in Hersir's chat, so it was denied. Go on without it.";

/// What the CLI of a run nobody watches (a board check, the Chief's look at an agent's question) reads: its question is
/// denied at once.
pub const UNWATCHED: &str = "Denied: nobody watches this run, so nobody can allow this here. Go on without it.";

/// How long before the answer's time limit a question that still waits is denied, so the answer can still end: a
/// minute, or a quarter of the limit when that is shorter.
pub const BEFORE_LIMIT: Duration = Duration::from_secs(60);

/// A question whether a tool may run, as the CLI asked it (`ChatEvent::PermissionAsk`).
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub request_id: String,
    pub tool: String,
    pub input: Value,
    /// The CLI's own suggestions for Always allow, as it gave them.
    pub suggestions: Vec<Value>,
    /// When it came (ms).
    pub since: i64,
}

impl Ask {
    /// The command a Bash question asks to run (HT-108: or Codex's `Shell`, `wires::codex::SHELL`); None for another tool.
    pub fn command(&self) -> Option<String> {
        (self.tool == "Bash" || self.tool == gizai_agents::wires::codex::SHELL)
            .then(|| self.input.get("command").and_then(Value::as_str).map(|c| c.trim().to_string()))
            .flatten().filter(|c| !c.is_empty())
    }

    /// What it asks in one line: the command, else the tool and what it is for (`Write /w/src/a.rs`,
    /// `WebFetch https://docs.rs`), else the tool and its input (cut at 300 characters).
    pub fn what(&self) -> String {
        if let Some(c) = self.command() {
            return c;
        }
        let field = ["file_path", "notebook_path", "path", "url", "query", "pattern"].iter()
            .find_map(|k| self.input.get(*k).and_then(Value::as_str)).map(str::trim).filter(|s| !s.is_empty());
        let detail = match field {
            Some(f) => f.to_string(),
            None if self.input.as_object().is_some_and(|o| o.is_empty()) || self.input.is_null() => String::new(),
            None => self.input.to_string(),
        };
        let line = if detail.is_empty() { self.tool.clone() } else { format!("{} {detail}", self.tool) };
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() > 300 { line.chars().take(299).collect::<String>() + "…" } else { line }
    }

    /// What it asks to do, after "asks to" or "allowed … to": "run `npm test`", "use Write /w/a.rs".
    pub fn doing(&self) -> String {
        match self.command() {
            Some(c) => format!("run `{c}`"),
            None => format!("use {}", self.what()),
        }
    }
}

/// The project of a Coordinator's answer, as its questions name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskProject {
    pub id: String,
    pub key: String,
    pub name: String,
}

impl AskProject {
    pub fn of(p: &Project) -> AskProject {
        AskProject { id: p.id.clone(), key: p.key.clone(), name: p.name.clone() }
    }
}

/// Who asks, in words: "The Chief", or "HT's Coordinator" for a Coordinator's answer.
pub fn who(project: Option<&AskProject>) -> String {
    match project {
        Some(p) => format!("{}'s Coordinator", p.key),
        None => "The Chief".into(),
    }
}

/// The head of its block under Waiting for you: "The Chief asks to run a command", "HT's Coordinator asks to use Write".
pub fn title(ask: &Ask, project: Option<&AskProject>) -> String {
    let who = who(project);
    if ask.command().is_some() { format!("{who} asks to run a command") } else { format!("{who} asks to use {}", ask.tool) }
}

/// A question of a live answer that waits for you, with its run, chat and project (`waiting::entries`).
#[derive(Debug, Clone)]
pub struct OpenAsk {
    pub run_id: String,
    /// The chat the answer is written in: the main chat, or a Coordinator's own thread.
    pub thread_id: String,
    /// HT-44: the Coordinator's project; None: the Chief's.
    pub project: Option<AskProject>,
    pub ask: Ask,
}

/// A live answer that asks: its chat, its project, what answers it and its questions that wait, the oldest first.
struct Turn {
    thread_id: String,
    project: Option<AskProject>,
    answers: Answers,
    asks: Vec<Ask>,
}

/// The questions of the live answers of the Chief and the Coordinators, by run (`ChatManager::asks`).
#[derive(Default)]
pub struct Asks {
    turns: Mutex<HashMap<String, Turn>>,
    /// Tests: how long a question waits from when it came, instead of until shortly before the answer's time limit.
    wait: Mutex<Option<Duration>>,
}

impl Asks {
    /// Tests: a question waits `wait` from when it came, in the answers that ask from now on.
    pub fn set_wait(&self, wait: Duration) {
        *self.wait.lock().unwrap() = Some(wait);
    }

    /// When a question that comes now in an answer started at `started`, with the time limit `max_time`, is denied:
    /// `BEFORE_LIMIT` before the limit (a quarter of it when that is shorter), or at once when that time is past.
    pub fn deadline(&self, started: tokio::time::Instant, max_time: Duration) -> tokio::time::Instant {
        if let Some(w) = *self.wait.lock().unwrap() {
            return tokio::time::Instant::now() + w;
        }
        started + max_time.saturating_sub(BEFORE_LIMIT.min(max_time / 4))
    }
}

/// An answer of the Chief or a Coordinator started in `thread_id` as run `run_id`, and asks with `answers`: its questions
/// wait under Waiting for you from now on until it ends (`end`).
pub fn begin(st: &AppState, run_id: &str, thread_id: &str, project: Option<AskProject>, answers: Answers) {
    st.chat.asks.turns.lock().unwrap().insert(run_id.to_string(), Turn { thread_id: thread_id.to_string(), project, answers, asks: vec![] });
}

/// The answer `run_id` asks whether a tool may run: it waits under Waiting for you, until you answer it (`answer`), it is
/// denied at `deadline` ("No answer in time") or the answer ends.
pub fn asked(st: &AppState, run_id: &str, ask: Ask, deadline: tokio::time::Instant) {
    let request_id = ask.request_id.clone();
    {
        let mut turns = st.chat.asks.turns.lock().unwrap();
        let Some(t) = turns.get_mut(run_id) else { return };
        t.asks.push(ask);
    }
    (st.notify)(Note::RowsChanged("runs"));
    (st.notify)(Note::ChatChanged);
    let (st2, rid) = (st.clone(), run_id.to_string());
    tokio::spawn(async move {
        tokio::time::sleep_until(deadline).await;
        let _ = reply(&st2, &rid, &request_id, Reply::TimedOut);
    });
}

/// The answer `run_id` has ended: none of its questions waits any more.
pub fn end(st: &AppState, run_id: &str) {
    let had = st.chat.asks.turns.lock().unwrap().remove(run_id).is_some_and(|t| !t.asks.is_empty());
    if had {
        (st.notify)(Note::RowsChanged("runs"));
        (st.notify)(Note::ChatChanged);
    }
}

/// Whether `run_id` is a live answer of the Chief's or a Coordinator's that asks (so `answer` is for it).
pub fn has(st: &AppState, run_id: &str) -> bool {
    st.chat.asks.turns.lock().unwrap().contains_key(run_id)
}

/// The questions that wait for you, the oldest first.
pub fn open(st: &AppState) -> Vec<OpenAsk> {
    let turns = st.chat.asks.turns.lock().unwrap();
    let mut out: Vec<OpenAsk> = turns.iter().flat_map(|(run_id, t)| t.asks.iter().map(move |a| OpenAsk {
        run_id: run_id.clone(), thread_id: t.thread_id.clone(), project: t.project.clone(), ask: a.clone(),
    })).collect();
    out.sort_by(|a, b| a.ask.since.cmp(&b.ask.since).then_with(|| a.run_id.cmp(&b.run_id)));
    out
}

/// How many questions wait for you.
pub fn count(st: &AppState) -> usize {
    st.chat.asks.turns.lock().unwrap().values().map(|t| t.asks.len()).sum()
}

/// What became of a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Allow,
    Always,
    Deny,
    /// No answer by shortly before the answer's time limit: denied, "No answer in time".
    TimedOut,
}

impl Reply {
    /// `allow`, `always` or `deny`, as Waiting for you sends it.
    pub fn parse(answer: &str) -> Result<Reply, String> {
        match answer {
            "allow" => Ok(Reply::Allow),
            "always" => Ok(Reply::Always),
            "deny" => Ok(Reply::Deny),
            other => Err(format!("{other} isn't an answer: allow, always or deny")),
        }
    }
}

/// The line that stays in the chat once a question was answered: "You allowed the Chief to run `npm test`", "No answer in
/// time, so HT's Coordinator didn't get to use WebFetch https://docs.rs".
pub fn answer_line(reply: Reply, ask: &Ask, project: Option<&AskProject>) -> String {
    let (who, doing) = (who(project), ask.doing());
    let whom = if project.is_some() { who.clone() } else { "the Chief".into() };
    match reply {
        Reply::Allow => format!("You allowed {whom} to {doing}"),
        Reply::Always => format!("You always allowed {whom} to {doing}"),
        Reply::Deny => format!("You didn't allow {whom} to {doing}"),
        Reply::TimedOut => format!("No answer in time, so {whom} didn't get to {doing}"),
    }
}

/// HT-17: your answer to the question `request_id` of the live answer `run_id` (under Waiting for you): `allow` lets its
/// tool run this once; `always` lets it run and gives the CLI the question's own suggestions, so it asks no more for what
/// they cover (none: as `allow`); `deny` makes the tool's call fail, and the Chief or the Coordinator goes on without it.
/// The question leaves Waiting for you, and a line in the chat says what you answered. An error when the answer has
/// ended, or the question was answered.
pub fn answer(st: &AppState, run_id: &str, request_id: &str, answer: &str) -> Result<(), String> {
    reply(st, run_id, request_id, Reply::parse(answer)?)
}

fn reply(st: &AppState, run_id: &str, request_id: &str, reply: Reply) -> Result<(), String> {
    let (ask, answers, thread_id, project) = {
        let mut turns = st.chat.asks.turns.lock().unwrap();
        let Some(t) = turns.get_mut(run_id) else { return Err("This answer has ended, so it no longer waits for yours".into()) };
        let Some(at) = t.asks.iter().position(|a| a.request_id == request_id) else {
            return Err("This question was answered already".into());
        };
        // Answered, or it can't be any more: either way it waits no longer.
        let ask = t.asks.remove(at);
        (ask, t.answers.clone(), t.thread_id.clone(), t.project.clone())
    };
    // HT-61: the answer's working line no longer says it waits for this one
    crate::chat::step(st, &thread_id, run_id, |s, now| s.answered(request_id, now));
    let sent = answers.answer(request_id, match reply {
        Reply::Allow => Answer::Allow { updated_permissions: vec![] },
        Reply::Always => Answer::Allow { updated_permissions: ask.suggestions.clone() },
        Reply::Deny => Answer::Deny { message: DENIED.into() },
        Reply::TimedOut => Answer::Deny { message: NO_ANSWER.into() },
    }).map_err(|e| e.to_string());
    (st.notify)(Note::RowsChanged("runs"));
    (st.notify)(Note::ChatChanged);
    sent?;
    // The line goes where Waiting for you is: the Chief's chat, or the main chat for a Coordinator's question.
    let into = match &project {
        None => Some(thread_id),
        Some(_) => core_chat::main_thread_id(&st.db).ok().flatten(),
    };
    if let Some(into) = into {
        let said = match reply { Reply::Allow => "allow", Reply::Always => "always", Reply::Deny => "deny", Reply::TimedOut => "no_answer" };
        crate::chat::note(st, &into, &answer_line(reply, &ask, project.as_ref()),
                          json!({"kind": PERMISSION_NOTE, "answer": said, "run": run_id, "tool": ask.tool, "project": project.as_ref().map(|p| p.key.clone())}));
    }
    Ok(())
}

/// What a chat's note on an answered question says it is about (`meta.kind`).
pub const PERMISSION_NOTE: &str = "permission";

/// A run nobody watches asked whether a tool may run: denied at once (`UNWATCHED`). What it asked, for its summary
/// (`unwatched_note`); None when the answer couldn't be sent (the run has ended).
pub fn deny_unwatched(answers: &Answers, request_id: &str, tool: &str, input: &Value) -> Option<String> {
    let ask = Ask { request_id: request_id.into(), tool: tool.into(), input: input.clone(), suggestions: vec![], since: ids::now_ms() };
    answers.answer(request_id, process::Answer::Deny { message: UNWATCHED.into() }).ok().map(|_| ask.doing())
}

/// The note at the end of a board check's or a look's summary when its CLI asked and got Deny at once: "Denied at once, as
/// nobody watches this run: run `npm test`; use WebFetch https://docs.rs." Empty without any.
pub fn unwatched_note(denied: &[String]) -> String {
    if denied.is_empty() {
        return String::new();
    }
    format!("Denied at once, as nobody watches this run: {}.", denied.join("; "))
}
