//! HT-100: the one shape every coding CLI fills in (docs/research/every-coding-cli.md, 7.1). A turn for any CLI is a `Turn`;
//! a CLI's way of talking is a `Wire`, which reads its output a line at a time and may write lines back (an answer to a
//! question, a message during an answer, the next request of a conversation such as ACP's); what a kind of CLI can do as
//! Hersir drives it is its `Abilities` (`crate::kinds`). Claude Code's stream is the first wire (`crate::wires::claude`).
//!
//! The names are the plan's, word for word: the cards after HT-100 count on them. `Out` and `Wire` take the event they give
//! as a parameter that is `ChatEvent` unless named, so a card's run reads `RunEvent`s through the same `process::spawn_exec`
//! (`cli::Parser`).
use std::path::PathBuf;

use serde::Serialize;

use crate::chat_stream::ChatEvent;
pub use crate::process::Answer;

/// One turn for any CLI: a chat answer, a board check or a card's run.
#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub prompt: String,
    /// The CLI's own session to continue; None: a new one.
    pub session: Option<String>,
    /// Hersir's instructions for the session (the Chief's or a Coordinator's prompt). A CLI that takes none gets them
    /// in front of the prompt of a new session.
    pub instructions: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The folder it works in, and more folders it may read.
    pub cwd: PathBuf,
    pub dirs: Vec<String>,
    /// The MCP servers of this turn only: Hersir's own, by name with its command, arguments and environment.
    pub mcp: Vec<McpServer>,
    pub asks: Asks,
    /// Don't keep the session (a board check).
    pub ephemeral: bool,
}

/// What happens with a permission question.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Asks {
    /// It goes to the chat and the turn waits (A2).
    Chat,
    /// Nobody watches: every question is denied at once (A2).
    #[default]
    Deny,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpServer { pub name: String, pub command: String, pub args: Vec<String>, pub env: Vec<(String, String)> }

/// What one line of the CLI's output leads to.
#[derive(Debug, Clone, PartialEq)]
pub struct Out<E = ChatEvent> {
    pub events: Vec<E>,
    /// Lines to write on the CLI's stdin, in order.
    pub write: Vec<String>,
    /// The turn is over: close stdin.
    pub close: bool,
}

impl<E> Default for Out<E> {
    fn default() -> Self {
        Out { events: vec![], write: vec![], close: false }
    }
}

impl<E> Out<E> {
    /// Only events: nothing to write, stdin stays as it is.
    pub fn events(events: Vec<E>) -> Self {
        Out { events, ..Out::default() }
    }
}

/// A CLI's way of talking (`process::spawn_exec` drives it): what to write once it has started, what each line of its output
/// leads to, and the lines that answer a question, write a message into an answer and stop the turn.
pub trait Wire<E = ChatEvent>: Send + 'static {
    /// The lines to write once the CLI has started.
    fn open(&mut self) -> Vec<String>;
    /// One line of the CLI's stdout.
    fn line(&mut self, line: &str) -> Out<E>;
    /// The line that answers the question `request_id`; None when no such question waits.
    fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String>;
    /// A message written during the answer (HT-63); None when this CLI takes none, and the message waits in the queue.
    fn say(&mut self, uuid: &str, text: &str) -> Option<String>;
    /// HT-187: the line that stops the background job `id`; None when this CLI has none to stop.
    fn stop_job(&mut self, _id: &str) -> Option<String> {
        None
    }
    /// What to write to stop the turn, before the process gets a signal.
    fn stop(&mut self) -> Vec<String>;
    /// The output ended: the events still due.
    fn finish(&mut self) -> Vec<E>;
}

/// A wire picked when the turn starts (`kinds::Row::chat`).
impl<E: 'static> Wire<E> for Box<dyn Wire<E>> {
    fn open(&mut self) -> Vec<String> { (**self).open() }
    fn line(&mut self, line: &str) -> Out<E> { (**self).line(line) }
    fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String> { (**self).answer(request_id, answer) }
    fn say(&mut self, uuid: &str, text: &str) -> Option<String> { (**self).say(uuid, text) }
    fn stop_job(&mut self, id: &str) -> Option<String> { (**self).stop_job(id) }
    fn stop(&mut self) -> Vec<String> { (**self).stop() }
    fn finish(&mut self) -> Vec<E> { (**self).finish() }
}

/// What a kind of CLI can do, as Hersir drives it. The screens read it (7.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Abilities {
    /// It can run the chat: it streams an answer, takes Hersir's MCP server for one run and resumes a session.
    pub chat: bool,
    /// Its permission questions can be answered.
    pub asks: bool,
    /// Always allow is offered.
    pub always_allow: bool,
    /// Text arrives as it is written (else a message at a time).
    pub text_as_written: bool,
    /// It takes a message during an answer.
    pub says: bool,
    /// It reports how full the session's context is (A11's 60%).
    pub context: bool,
    /// It reports your plan's limits.
    pub limits: bool,
    /// It reports a cost in money.
    pub cost: bool,
    /// It lists its models.
    pub models: bool,
}
