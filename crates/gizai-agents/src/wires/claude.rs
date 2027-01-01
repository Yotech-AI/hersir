//! HT-100: Claude Code's stream-json as a wire (`wire::Wire`), the first one: the lines HT-16 and HT-63 wrote back in
//! `process.rs`, unchanged. It writes nothing as Claude Code starts (the prompt is on stdin already, `ClaudeArgs::exec`) and
//! nothing to stop it (Stop signals it). A question is answered with a `control_response` that sends its tool's input back
//! (`answer_line`), a message during an answer is a user line (`claude::user_line`). It reads task runs' `RunEvent`s and chat
//! turns' `ChatEvent`s alike (`process::StreamEvent::parse`).
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use crate::process::{Answer, StreamEvent};
use crate::wire::{Out, Wire};

/// HT-16: the line on a run's stdin that answers its question `request_id` (a `can_use_tool` control request) for a tool
/// that asked with `input`: Claude Code's `control_response`. Allow sends the input back unchanged (`updatedInput`) and,
/// when there are any, the permissions to add (`updatedPermissions`); Deny the message.
pub fn answer_line(request_id: &str, input: &Value, answer: Answer) -> String {
    let response = match answer {
        Answer::Allow { updated_permissions } if updated_permissions.is_empty() => json!({"behavior": "allow", "updatedInput": input}),
        Answer::Allow { updated_permissions } => json!({"behavior": "allow", "updatedInput": input, "updatedPermissions": updated_permissions}),
        Answer::Deny { message } => json!({"behavior": "deny", "message": message}),
    };
    format!("{}\n", json!({"type": "control_response", "response": {"subtype": "success", "request_id": request_id, "response": response}}))
}

/// HT-187: the line on a chat answer's stdin that stops its background job `id` (Claude Code's `stop_task` control request).
pub fn stop_job_line(id: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let request_id = format!("hersir-stop-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    format!("{}\n", json!({"type": "control_request", "request_id": request_id, "request": {"subtype": "stop_task", "task_id": id}}))
}

/// The questions a Claude Code run asked that wait for their answer, by request id, each with the input its tool asked for,
/// which the answer sends back (`answer_line`).
#[derive(Debug, Clone, Default)]
pub struct Questions(BTreeMap<String, Value>);

impl Questions {
    pub const fn new() -> Self {
        Questions(BTreeMap::new())
    }

    /// The questions among `events` (`StreamEvent::permission_ask`) wait from now on.
    pub fn asked<E: StreamEvent>(&mut self, events: &[E]) {
        for (id, input) in events.iter().filter_map(E::permission_ask) {
            self.0.insert(id.to_string(), input.clone());
        }
    }

    /// The line that answers `request_id`, which then waits no more; None when no such question waits.
    pub fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String> {
        let input = self.0.remove(request_id)?;
        Some(answer_line(request_id, &input, answer))
    }
}

/// Claude Code's stream-json, a line at a time (`process::ClaudeLines`).
#[derive(Debug, Clone, Default)]
pub struct ClaudeWire {
    questions: Questions,
}

impl ClaudeWire {
    pub const fn new() -> Self {
        ClaudeWire { questions: Questions::new() }
    }
}

impl<E: StreamEvent> Wire<E> for ClaudeWire {
    fn open(&mut self) -> Vec<String> {
        vec![]
    }

    fn line(&mut self, line: &str) -> Out<E> {
        let events = E::parse(line);
        self.questions.asked(&events);
        Out::events(events)
    }

    fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String> {
        self.questions.answer(request_id, answer)
    }

    fn say(&mut self, uuid: &str, text: &str) -> Option<String> {
        Some(crate::claude::user_line(uuid, text))
    }

    fn stop_job(&mut self, id: &str) -> Option<String> {
        Some(stop_job_line(id))
    }

    fn stop(&mut self) -> Vec<String> {
        vec![]
    }

    fn finish(&mut self) -> Vec<E> {
        vec![]
    }
}
