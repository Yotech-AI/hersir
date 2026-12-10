//! The demo data (`hersir-tui --demo`): sample answers to the window's commands, kept in `demo/` and built into the
//! program, so it needs no Hersir. `demo/make-demo.mjs` makes them from the window's browser preview
//! (`src/browser/fixtures.json`), in its format: a command's answer, or `{"$by": <argument>, "$answers": {<value>: …}}`
//! for an answer per value of one argument.
//!
//! The Inbox's writes change the demo data in memory, as Hersir would change its own, until hersir-tui closes: Approve,
//! Discard and Approve all take a call off its chat (nothing runs), Clear hold and OK take a card's hold off, × and an
//! answer stop a chat waiting (the Chief doesn't reply in the demo). A card's other writes (GA-412: a new card, a field,
//! a move, a comment, archive, Run, Stop, Continue) say the demo doesn't do them; their lists (people, the suggested agent,
//! the archived cards) answer from the demo's own data. The writes of projects, clients, the team's columns, agents,
//! people and labels (GA-414) say the demo doesn't do them.
//!
//! The Chief in the terminal (`DemoTerm`): `chief_terminal_open` starts a session on "Claude Code" with a screen to begin
//! with, in the chat "Chief in the terminal" (two calls wait there); what you type shows, Enter answers that nothing runs,
//! Ctrl+C starts a new line, Ctrl+D on an empty line ends the session (as the CLI exiting), `terminal_close` ends it.
//! GA-432: several sessions, each by its name (`DemoTerms`, as GA-431's Hersir: `chief_terminal_list`, a name checked,
//! nine at most), each with its own terminal (`demo_terminal`) and chat (`demo_thread`, where no call waits);
//! `hersir-tui --demo` (`DemoSource::new`) has `DSO` running beside the default from the start, `DemoSource::at` none.
use crate::live::Live;
use crate::source::{Answer, Connection, Source, SourceError};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// One file per command.
const ANSWERS: &[(&str, &str)] = &[
    ("you_id", include_str!("../demo/you_id.json")),
    ("list_teams", include_str!("../demo/list_teams.json")),
    ("get_team", include_str!("../demo/get_team.json")),
    ("list_projects", include_str!("../demo/list_projects.json")),
    ("list_tasks", include_str!("../demo/list_tasks.json")),
    ("get_task", include_str!("../demo/get_task.json")),
    ("get_builds_on", include_str!("../demo/get_builds_on.json")),
    ("list_comments", include_str!("../demo/list_comments.json")),
    ("list_runs", include_str!("../demo/list_runs.json")),
    ("list_files", include_str!("../demo/list_files.json")),
    ("live_runs", include_str!("../demo/live_runs.json")),
    ("list_chat_threads", include_str!("../demo/list_chat_threads.json")),
    ("chat_messages", include_str!("../demo/chat_messages.json")),
    ("pending_actions", include_str!("../demo/pending_actions.json")),
    ("chat_live", include_str!("../demo/chat_live.json")),
    ("run_events", include_str!("../demo/run_events.json")),
    ("card_changes", include_str!("../demo/card_changes.json")),
    ("run_changes", include_str!("../demo/run_changes.json")),
    ("card_file_diff", include_str!("../demo/card_file_diff.json")),
    ("list_screenshots", include_str!("../demo/list_screenshots.json")),
    ("open_file", include_str!("../demo/open_file.json")),
    // GA-414
    ("get_project", include_str!("../demo/get_project.json")),
    ("check_repo", include_str!("../demo/check_repo.json")),
    ("project_time", include_str!("../demo/project_time.json")),
    ("list_clients", include_str!("../demo/list_clients.json")),
    ("get_client", include_str!("../demo/get_client.json")),
    ("list_contacts", include_str!("../demo/list_contacts.json")),
    ("list_labels", include_str!("../demo/list_labels.json")),
    ("get_agent", include_str!("../demo/get_agent.json")),
    ("agent_runs", include_str!("../demo/agent_runs.json")),
    ("role_template", include_str!("../demo/role_template.json")),
    ("role_tools", include_str!("../demo/role_tools.json")),
    // GA-415: Memory, Docs, Usage and Settings, written by hand (make-demo.mjs leaves them)
    ("memory_notes", include_str!("../demo/memory_notes.json")),
    ("memory_recent", include_str!("../demo/memory_recent.json")),
    ("memory_search", include_str!("../demo/memory_search.json")),
    ("memory_enabled", include_str!("../demo/memory_enabled.json")),
    ("list_docs", include_str!("../demo/list_docs.json")),
    ("get_doc", include_str!("../demo/get_doc.json")),
    ("docs_index", include_str!("../demo/docs_index.json")),
    ("usage_summary", include_str!("../demo/usage_summary.json")),
    ("subscription_limits", include_str!("../demo/subscription_limits.json")),
    ("get_settings", include_str!("../demo/get_settings.json")),
    ("list_clis", include_str!("../demo/list_clis.json")),
    ("list_mcp_servers", include_str!("../demo/list_mcp_servers.json")),
    ("ask_lead_enabled", include_str!("../demo/ask_lead_enabled.json")),
    ("list_old_worktrees", include_str!("../demo/list_old_worktrees.json")),
    ("claude_desktop_status", include_str!("../demo/claude_desktop_status.json")),
    ("backup_status", include_str!("../demo/backup_status.json")),
    ("list_backups", include_str!("../demo/list_backups.json")),
    ("restore_status", include_str!("../demo/restore_status.json")),
    ("update_status", include_str!("../demo/update_status.json")),
    ("remote_status", include_str!("../demo/remote_status.json")),
    ("cloud_status", include_str!("../demo/cloud_status.json")),
    ("terminal_client_status", include_str!("../demo/terminal_client_status.json")),
    ("cloud_computers", include_str!("../demo/cloud_computers.json")),
];

/// Every demo screenshot's picture: a board, as a PNG.
const PICTURE: &[u8] = include_bytes!("../demo/shot.png");

/// When the demo's times were written (ms).
const WRITTEN_AT: &str = include_str!("../demo/writtenAt.json");

/// The demo's Chief terminal, its chat and its CLI.
pub const DEMO_TERMINAL: &str = "demo-chief-terminal";
pub const DEMO_THREAD: &str = "demo-chat-terminal";
pub const DEMO_CLI: &str = "Claude Code";

/// The demo's Chief session as it starts: a request, the Chief's answer, two of Hersir's tools (one waiting for your
/// OK), then the prompt.
const DEMO_SCREEN: &str = "\x1b[2m>\x1b[0m Split GA-403's plan into cards\r\n\r\n\
\x1b[1m●\x1b[0m I'll make one card per phase, in Backlog.\r\n\r\n\
\x1b[32m●\x1b[0m \x1b[1mhersir - create_task\x1b[0m (MCP)\r\n\
\x20 ⎿  Made GA-404 in Backlog\r\n\
\x1b[32m●\x1b[0m \x1b[1mhersir - move_task\x1b[0m (MCP)\r\n\
\x20 ⎿  \x1b[33mWaiting for your OK\x1b[0m: move GFW-7 to In progress\r\n\r\n";

/// The prompt, and what Enter answers.
const DEMO_PROMPT: &str = "\x1b[1m>\x1b[0m ";
const DEMO_REPLY: &str = "\x1b[2mThe demo's Chief doesn't answer: nothing runs.\x1b[0m\r\n\r\n";

/// GA-432: the session `--demo` runs beside the default one from the start (`DemoSource::new`).
pub const DEMO_SESSION: &str = "DSO";

/// GA-431's sentences for an open Hersir refuses, word for word as contract C2 has them.
const BAD_NAME: &str = "A session's name is 1 to 24 letters, digits, -, _ or ., and not open, resume, start, stop or new.";
const NINE_RUN: &str = "Nine sessions of the Chief run already: end one first.";

/// GA-432: the terminal of the demo's Chief session `name` (None: the default's, `DEMO_TERMINAL`).
pub fn demo_terminal(name: Option<&str>) -> String {
    match name {
        Some(n) => format!("{DEMO_TERMINAL}-{}", n.to_lowercase()),
        None => DEMO_TERMINAL.into(),
    }
}

/// GA-432: the chat of the demo's Chief session `name` (None: the default's, `DEMO_THREAD`).
pub fn demo_thread(name: Option<&str>) -> String {
    match name {
        Some(n) => format!("{DEMO_THREAD}-{}", n.to_lowercase()),
        None => DEMO_THREAD.into(),
    }
}

/// A named session's screen as it starts: a request and the Chief's answer, then the prompt.
fn named_screen(name: &str) -> String {
    format!("\x1b[2m>\x1b[0m What waits in {name}?\r\n\r\n\x1b[1m●\x1b[0m Three cards wait in To do, none on hold.\r\n\r\n")
}

/// One of the demo's Chief sessions in the terminal: its name, open or not, what it wrote (for an attach).
#[derive(Default)]
struct DemoTerm {
    /// GA-432: its name, spelled as it was first; None: the default session.
    name: Option<String>,
    open: bool,
    attached: bool,
    kept: Vec<u8>,
    seq: u64,
    /// The line typed since the last Enter, Ctrl+C or Ctrl+D.
    line: String,
    /// The CLI it runs on, when `runsOn` named one (`[chief] runs_on`); else `DEMO_CLI`.
    cli: Option<String>,
}

impl DemoTerm {
    fn id(&self) -> String {
        demo_terminal(self.name.as_deref())
    }

    fn runs_on(&self) -> &str {
        self.cli.as_deref().unwrap_or(DEMO_CLI)
    }

    /// Writes to its screen: kept, and sent while attached.
    fn write(&mut self, text: &str, live: &mut Vec<Live>) {
        self.kept.extend_from_slice(text.as_bytes());
        if self.attached && !text.is_empty() {
            self.seq += 1;
            live.push(Live::Output { id: self.id(), seq: self.seq, data: text.as_bytes().to_vec() });
        }
    }

    /// What you type: shown as a terminal echoes it. Whether it ended (Ctrl+D on an empty line).
    fn input(&mut self, data: &str, live: &mut Vec<Live>) -> bool {
        // a paste: its text, line breaks shown as new lines
        if let Some(text) = data.strip_prefix("\x1b[200~").and_then(|d| d.strip_suffix("\x1b[201~")) {
            self.line.push_str(text);
            self.write(&text.replace('\r', "\r\n"), live);
            return false;
        }
        // other escape sequences (the arrows, Esc): nothing shows
        if data.starts_with('\x1b') {
            return false;
        }
        let mut out = String::new();
        for c in data.chars() {
            match c {
                '\r' => {
                    out.push_str("\r\n");
                    if !self.line.trim().is_empty() {
                        out.push_str(DEMO_REPLY);
                    }
                    out.push_str(DEMO_PROMPT);
                    self.line.clear();
                }
                '\x7f' | '\x08' => {
                    if let Some(gone) = self.line.pop() {
                        let w = unicode_width::UnicodeWidthChar::width(gone).unwrap_or(1).max(1);
                        out.push_str(&"\x08 \x08".repeat(w));
                    }
                }
                '\x03' => {
                    out.push_str("^C\r\n");
                    out.push_str(DEMO_PROMPT);
                    self.line.clear();
                }
                '\x04' if self.line.is_empty() => {
                    self.write(&out, live);
                    self.write("\r\n", live);
                    return true;
                }
                c if !c.is_control() => {
                    self.line.push(c);
                    out.push(c);
                }
                _ => {}
            }
        }
        self.write(&out, live);
        false
    }
}

/// The demo's Chief sessions (GA-432: the default and named ones, the default first, then in the order they opened) and
/// what they say by themselves.
#[derive(Default)]
struct DemoTerms {
    sessions: Vec<DemoTerm>,
    live: Vec<Live>,
}

impl DemoTerms {
    /// The session `name` (regardless of case), open or not.
    fn named(&mut self, name: Option<&str>) -> Option<&mut DemoTerm> {
        self.sessions.iter_mut().find(|s| match (&s.name, name) {
            (None, None) => true,
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        })
    }

    /// The open session whose terminal is `id`.
    fn by_id(&mut self, id: &str) -> Option<&mut DemoTerm> {
        self.sessions.iter_mut().find(|s| s.open && s.id() == id)
    }

    /// Opens the session `name` (continuing; `fresh` is a new one) on `asked` (None: its CLI, else the demo's), as
    /// Hersir does: refused for a name that isn't one, another CLI or `fresh` while it runs, and a tenth session.
    fn open(&mut self, name: Option<&str>, asked: Option<String>, fresh: bool) -> Answer<Value> {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        if let Some(n) = name {
            let fits = n.chars().count() <= 24 && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            if !fits || ["open", "resume", "start", "stop", "new"].iter().any(|w| w.eq_ignore_ascii_case(n)) {
                return Err(SourceError(BAD_NAME.into()));
            }
        }
        if let Some(s) = self.named(name).filter(|s| s.open) {
            let runs_on = s.runs_on().to_string();
            if fresh || asked.as_ref().is_some_and(|a| *a != runs_on) {
                return Err(SourceError(format!("The Chief already runs in a terminal on {runs_on}: end that session first.")));
            }
            return Ok(json!({ "id": s.id(), "threadId": demo_thread(s.name.as_deref()), "runsOn": runs_on, "resumed": true, "name": s.name }));
        }
        if self.sessions.iter().filter(|s| s.open).count() >= 9 {
            return Err(SourceError(NINE_RUN.into()));
        }
        // spelled as it was first
        let spelled = self.named(name).map(|s| s.name.clone()).unwrap_or_else(|| name.map(str::to_string));
        self.sessions.retain(|s| s.open);
        let mut s = DemoTerm { name: spelled, open: true, cli: asked, ..DemoTerm::default() };
        match &s.name {
            None => s.write(DEMO_SCREEN, &mut self.live),
            Some(n) => s.write(&named_screen(n), &mut self.live),
        }
        s.write(DEMO_PROMPT, &mut self.live);
        let answer = json!({ "id": s.id(), "threadId": demo_thread(s.name.as_deref()), "runsOn": s.runs_on(), "resumed": false, "name": s.name });
        // the default first, then the others in the order they opened
        if s.name.is_none() {
            self.sessions.insert(0, s);
        } else {
            self.sessions.push(s);
        }
        Ok(answer)
    }

    /// Hersir's terminals as `terminals-changed` lists them: each open session's, where it shows.
    fn terminals(&self) -> Value {
        Value::Array(self.sessions.iter().filter(|s| s.open).map(|s| {
            let name = s.name.as_ref().map_or_else(|| "Chief".to_string(), |n| format!("Chief · {n}"));
            json!({ "id": s.id(), "name": name, "ended": null, "attachedTo": if s.attached { json!("hersir-tui") } else { Value::Null } })
        }).collect())
    }

    /// The session with the terminal `id` ends (the CLI exited, or `terminal_close`): Hersir's terminals change.
    fn end(&mut self, id: &str) {
        if let Some(s) = self.by_id(id) {
            s.open = false;
            s.attached = false;
            let payload = self.terminals();
            self.live.push(Live::Event { name: "terminals-changed".into(), payload });
        }
    }
}

/// What a card's writes answer in the demo.
pub const DEMO_CARDS: &str = "The demo doesn't change cards.";

/// What the writes of projects, clients, the team's columns, agents, people and labels answer in the demo (GA-414).
pub const DEMO_SETUP: &str = "The demo doesn't change projects, clients, the team, agents, people or labels.";

/// What the writes of Memory, Docs and Settings answer in the demo (GA-415).
pub const DEMO_WRITES: &str = "The demo doesn't change this: it has no Hersir.";

/// The writes of Memory, Docs and Settings (GA-415): none changes the demo.
const GA415_WRITES: &[&str] = &[
    "memory_create", "memory_move", "set_memory_enabled", "create_doc", "save_doc", "rename_doc", "save_settings", "save_clis",
    "find_clis", "detect_claude", "save_mcp_server", "remove_mcp_server", "mcp_sign_in", "mcp_sign_out", "set_ask_lead_enabled",
    "remove_old_worktrees", "remove_old_worktree_anyway", "claude_desktop_connect", "claude_desktop_disconnect", "back_up_now",
    "save_backup_settings", "start_restore", "cancel_restore", "restart_to_restore", "check_for_updates", "set_update_auto_check",
    "start_update", "stop_update", "restart_gizai", "remote_set", "remote_pair_start", "remote_pair_answer", "remote_pair_cancel",
    "remote_remove_device", "remote_disconnect_all", "cloud_sign_in", "cloud_cancel_sign_in", "cloud_sign_out", "cloud_open_account",
    "cloud_back_up_now", "cloud_save_settings", "terminal_client_new_key",
];

pub struct DemoSource {
    answers: Mutex<Map<String, Value>>,
    term: Mutex<DemoTerms>,
    /// The calls decided here, by id, and how: a second Approve or Discard is refused as Hersir refuses it.
    decided: Mutex<BTreeMap<String, String>>,
    /// The demo's now, and when that was: new messages and dismissals get their times from them.
    now: i64,
    started: i64,
}

impl DemoSource {
    /// The demo data with its times moved to now: what was 2 hours before it was written is 2 hours ago. GA-432: as
    /// `hersir-tui --demo` shows it, the Chief's session `DSO` (`DEMO_SESSION`) runs beside the default one.
    pub fn new() -> DemoSource {
        DemoSource::at(now_ms()).with_session(DEMO_SESSION)
    }

    /// GA-432: the Chief's session `name` runs from the start (as if opened in another place before), on the demo's CLI,
    /// with a screen of its own; nothing is attached to it. `at` alone has none: the default opens with the pane.
    pub fn with_session(self, name: &str) -> DemoSource {
        let _ = lock(&self.term).open(Some(name), None, false);
        self
    }

    /// The demo data with its times moved so that it was written at `now` (ms).
    pub fn at(now: i64) -> DemoSource {
        let written: i64 = WRITTEN_AT.trim().parse().expect("demo/writtenAt.json holds a number");
        let mut answers = Map::new();
        for (cmd, text) in ANSWERS {
            let mut value: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("demo/{cmd}.json isn't JSON: {e}"));
            shift_times(&mut value, now - written);
            answers.insert((*cmd).to_string(), value);
        }
        DemoSource { answers: Mutex::new(answers), term: Mutex::new(DemoTerms::default()), decided: Mutex::new(BTreeMap::new()), now, started: now_ms() }
    }

    /// Now, in the demo's time.
    fn time(&self) -> i64 {
        self.now + (now_ms() - self.started).max(0)
    }

    /// The Inbox's writes (see the module's comment); None: not a write the demo does.
    fn write(&self, cmd: &str, args: &Value) -> Option<Answer<Value>> {
        let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Some(match cmd {
            // the demo's Hersir is set up (>setup says so)
            "onboarding_pending" => Ok(Value::Bool(false)),
            "approve_pending_action" => self.decide(&text("id"), "approved"),
            "discard_pending_action" => self.decide(&text("id"), "discarded"),
            "approve_pending_actions" => {
                let ids: Vec<String> = args.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let mut done = Vec::new();
                let mut skipped = Vec::new();
                for id in ids {
                    match self.decide(&id, "approved") {
                        Ok(a) => done.push(a),
                        Err(e) => skipped.push(e.0),
                    }
                }
                if done.is_empty() && !skipped.is_empty() { Err(SourceError(skipped.join(" "))) } else { Ok(Value::Array(done)) }
            }
            w if GA415_WRITES.contains(&w) => Err(SourceError(DEMO_WRITES.into())),
            "create_task" | "move_task" | "set_task_labels" | "add_builds_on" | "remove_builds_on" | "add_comment" | "archive_task"
            | "archive_tasks" | "restore_task" | "start_run" | "stop_run" | "continue_run" => Err(SourceError(DEMO_CARDS.into())),
            "save_project" | "save_client" | "save_contact" | "remove_contact" | "add_user" | "save_label" | "update_agent" | "add_agent"
            | "set_agent_status" | "set_column" | "add_column_agent" | "remove_column_agent" | "rename_state" => Err(SourceError(DEMO_SETUP.into())),
            // what moving a project to another team would do: its cards, by the demo's own data
            "project_team_move" => {
                let answers = lock(&self.answers);
                let id = text("id");
                let name_of = |list: &str, key: &str, id: &str| answers.get(list).and_then(Value::as_array).and_then(|a| a.iter().find(|x| x["id"] == id)).and_then(|x| x[key].as_str()).unwrap_or("").to_string();
                let project = name_of("list_projects", "name", &id);
                let from = answers.get("list_projects").and_then(Value::as_array).and_then(|a| a.iter().find(|x| x["id"] == id.as_str())).and_then(|x| x["teamName"].as_str()).unwrap_or("").to_string();
                let to = name_of("list_teams", "name", &text("teamId"));
                let cards = answers.get("list_tasks").and_then(Value::as_array).map(|a| a.iter().filter(|t| t["projectId"] == id.as_str()).count()).unwrap_or(0);
                Ok(json!({ "project": project, "from": from, "to": to, "cards": cards }))
            }
            // you, as the only person
            "list_users" => {
                let you = lock(&self.answers).get("you_id").cloned().unwrap_or(Value::Null);
                Ok(json!([{ "id": you, "name": "You", "handle": "you", "title": null, "email": null, "openTasks": 0 }]))
            }
            "suggest_agent" => Ok(Value::Null),
            "list_archived_tasks" => Ok(json!([])),
            "update_task" => {
                let clears = args.pointer("/patch/hold").and_then(Value::as_str) == Some("");
                let only_hold = args.get("patch").and_then(Value::as_object).is_some_and(|p| p.len() == 1);
                if !(clears && only_hold) {
                    return Some(Err(SourceError(DEMO_CARDS.into())));
                }
                let id = text("id");
                let mut answers = lock(&self.answers);
                let off = |t: &mut Value| {
                    for k in ["hold", "holdReason", "holdAt", "holdKind"] {
                        t[k] = Value::Null;
                    }
                    t["runForMe"] = json!([]);
                };
                if let Some(tasks) = answers.get_mut("list_tasks").and_then(Value::as_array_mut) {
                    tasks.iter_mut().filter(|t| t["id"] == id.as_str()).for_each(off);
                }
                if let Some(t) = answers.get_mut("get_task").and_then(|a| a.pointer_mut(&format!("/$answers/{id}"))) {
                    off(t);
                }
                Ok(Value::Null)
            }
            "dismiss_chat" => {
                let now = self.time();
                self.thread(&text("threadId"), |t| {
                    t["waiting"] = json!(false);
                    t["dismissedAt"] = json!(now);
                });
                Ok(Value::Null)
            }
            "send_chat" => {
                let id = text("threadId");
                let now = self.time();
                self.thread(&id, |t| {
                    t["waiting"] = json!(false);
                    t["answeredAt"] = json!(now);
                    t["updatedAt"] = json!(now);
                });
                let mut answers = lock(&self.answers);
                if let Some(list) = answers.get_mut("chat_messages").and_then(|a| a.pointer_mut(&format!("/$answers/{id}"))).and_then(Value::as_array_mut) {
                    let n = list.len() + 1;
                    list.push(json!({ "id": format!("demo-msg-{id}-sent-{n}"), "threadId": id, "role": "user", "authorName": "You",
                        "bodyMd": text("text"), "createdAt": now }));
                }
                Ok(Value::String(id))
            }
            _ => return None,
        })
    }

    /// The Chief in the terminal's commands (see the module's comment); None: not one of them.
    fn terminal(&self, cmd: &str, args: &Value) -> Option<Answer<Value>> {
        let mut t = lock(&self.term);
        let t = &mut *t;
        let id = args.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        // GA-431: the session by its name; null, missing or "" is the default
        let name = args.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
        Some(match cmd {
            "chief_terminal_open" => {
                let fresh = args.get("fresh").and_then(Value::as_bool).unwrap_or(false);
                let asked = args.get("runsOn").and_then(Value::as_str).map(str::trim).filter(|r| !r.is_empty()).map(str::to_string);
                t.open(name.as_deref(), asked, fresh)
            }
            "chief_terminal_thread" => {
                let s = t.named(name.as_deref()).filter(|s| s.open);
                let spelled = s.as_ref().map_or(name.clone(), |s| s.name.clone());
                Ok(json!({ "threadId": demo_thread(spelled.as_deref()), "terminalId": s.as_ref().map(|s| s.id()),
                           "runsOn": s.as_ref().map(|s| s.runs_on().to_string()), "name": spelled }))
            }
            "chief_terminal_list" => Ok(Value::Array(t.sessions.iter().filter(|s| s.open).map(|s| {
                json!({ "name": s.name, "threadId": demo_thread(s.name.as_deref()), "terminalId": s.id(), "runsOn": s.runs_on() })
            }).collect())),
            "terminal_close" => {
                t.end(&id);
                Ok(Value::Null)
            }
            "terminal_input" => {
                let data = args.get("data").and_then(Value::as_str).unwrap_or("");
                let DemoTerms { sessions, live } = t;
                if let Some(s) = sessions.iter_mut().find(|s| s.open && s.id() == id)
                    && s.input(data, live)
                {
                    t.end(&id);
                }
                Ok(Value::Null)
            }
            "terminal_resize" | "terminal_ack" => Ok(Value::Null),
            // a named session's chat has no call that waits (`--demo`'s DSO)
            "pending_actions" if args.get("threadId").and_then(Value::as_str).is_some_and(|th| th.starts_with(&format!("{DEMO_THREAD}-"))) => {
                Ok(json!([]))
            }
            _ => return None,
        })
    }

    /// Changes the chat `id` in the chats' list.
    fn thread(&self, id: &str, change: impl Fn(&mut Value)) {
        let mut answers = lock(&self.answers);
        if let Some(threads) = answers.get_mut("list_chat_threads").and_then(Value::as_array_mut) {
            threads.iter_mut().filter(|t| t["id"] == id).for_each(change);
        }
    }

    /// Approves or discards the call `id`: it leaves its chat's list, and its chat counts one call less. Nothing runs.
    fn decide(&self, id: &str, how: &str) -> Answer<Value> {
        if let Some(was) = lock(&self.decided).get(id) {
            return Err(SourceError(match was.as_str() {
                "discarded" => "It was discarded already.".into(),
                _ => "It was approved already, so it doesn't run again.".into(),
            }));
        }
        let mut call = None;
        {
            let mut answers = lock(&self.answers);
            if let Some(chats) = answers.get_mut("pending_actions").and_then(|a| a.get_mut("$answers")).and_then(Value::as_object_mut) {
                for list in chats.values_mut().filter_map(Value::as_array_mut) {
                    if let Some(i) = list.iter().position(|a| a["id"] == id) {
                        call = Some(list.remove(i));
                    }
                }
            }
        }
        let Some(mut call) = call else { return Err(SourceError(format!("There is no call {id} waiting."))) };
        lock(&self.decided).insert(id.to_string(), how.to_string());
        let what = lower_first(call.pointer("/preview/line").and_then(Value::as_str).unwrap_or("the call"));
        let result = if how == "approved" { format!("Approved: {what}. The demo data doesn't run it.") } else { format!("Discarded: {what}.") };
        call["status"] = json!(how);
        call["resultMd"] = json!(result);
        call["decidedAt"] = json!(self.time());
        let thread = call["threadId"].as_str().unwrap_or("").to_string();
        self.thread(&thread, |t| {
            let n = t["pendingActions"].as_i64().unwrap_or(0);
            t["pendingActions"] = json!((n - 1).max(0));
        });
        Ok(call)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// "Move GFW-7 to In progress" → "move GFW-7 to In progress", after "Approved: ".
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

impl Default for DemoSource {
    fn default() -> Self {
        DemoSource::new()
    }
}

impl Source for DemoSource {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        if let Some(written) = self.write(cmd, &args) {
            return written;
        }
        if let Some(answer) = self.terminal(cmd, &args) {
            return answer;
        }
        // as Hersir answers the terminal: where the file is on this computer (written for the demo)
        if cmd == "screenshot_bytes" {
            let id = args.get("fileId").and_then(Value::as_str).unwrap_or("shot");
            return demo_file(id, PICTURE).map(|path| serde_json::json!({ "path": path, "mime": "image/png" }));
        }
        if cmd == "open_file" {
            let file = self.answer(cmd, &args)?;
            let id = args.get("id").and_then(Value::as_str).unwrap_or("file");
            let bytes = if file.get("picture").and_then(Value::as_bool) == Some(true) {
                PICTURE.to_vec()
            } else {
                file.get("text").and_then(Value::as_str).unwrap_or("").as_bytes().to_vec()
            };
            return demo_file(id, &bytes).map(|path| serde_json::json!({ "path": path, "mime": file.get("mime") }));
        }
        self.answer(cmd, &args)
    }

    fn connection(&self) -> Connection {
        Connection { text: "Demo data".into(), problem: false }
    }

    /// The demo's Chief terminals only (each session's): what it wrote, from its start, then what you type.
    fn attach(&self, terminal_id: &str) -> Answer<()> {
        let mut t = lock(&self.term);
        let DemoTerms { sessions, live } = &mut *t;
        let Some(s) = sessions.iter_mut().find(|s| s.open && s.id() == terminal_id) else {
            return Err(SourceError("The terminal has ended.".into()));
        };
        s.attached = true;
        s.seq = 0;
        let kept = String::from_utf8_lossy(&s.kept).into_owned();
        s.kept.clear();
        s.write(&kept, live);
        Ok(())
    }

    fn detach(&self, terminal_id: &str) -> Answer<()> {
        if let Some(s) = lock(&self.term).by_id(terminal_id) {
            s.attached = false;
        }
        Ok(())
    }

    fn take_live(&self) -> Vec<Live> {
        std::mem::take(&mut lock(&self.term).live)
    }
}

/// Writes a demo file where Hersir would keep it (`hersir-tui-demo` in the temporary folder, named by its id, without
/// an extension, as Hersir's stored files are) and gives its path.
fn demo_file(id: &str, bytes: &[u8]) -> Answer<String> {
    let fail = |e: std::io::Error| SourceError(format!("The demo couldn't write its file: {e}"));
    let dir = std::env::temp_dir().join("hersir-tui-demo");
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let name: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let path = dir.join(name);
    if std::fs::metadata(&path).map(|m| m.len() != bytes.len() as u64).unwrap_or(true) {
        std::fs::write(&path, bytes).map_err(fail)?;
    }
    Ok(path.to_string_lossy().into_owned())
}

impl DemoSource {
    fn answer(&self, cmd: &str, args: &Value) -> Answer<Value> {
        let answers = lock(&self.answers);
        let Some(answer) = answers.get(cmd) else {
            return Err(SourceError(format!("The demo data has no answer to {cmd}")));
        };
        let Some(by) = answer.get("$by").and_then(Value::as_str) else {
            return Ok(answer.clone());
        };
        let key = match args.get(by) {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => "null".to_string(),
        };
        answer
            .get("$answers")
            .and_then(|a| a.get(&key))
            .cloned()
            .ok_or_else(|| SourceError(format!("The demo data has no answer to {cmd} for {by} {key}")))
    }
}

/// Moves every time (a field named `at` or ending in `At`, above 0) by `delta` ms, as the browser preview does.
fn shift_times(v: &mut Value, delta: i64) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(|x| shift_times(x, delta)),
        Value::Object(fields) => {
            for (k, x) in fields.iter_mut() {
                match x.as_i64() {
                    Some(t) if t > 0 && (k == "at" || k.ends_with("At")) => *x = Value::from(t + delta),
                    _ => shift_times(x, delta),
                }
            }
        }
        _ => {}
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
