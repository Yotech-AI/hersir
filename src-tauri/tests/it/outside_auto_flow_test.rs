// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
//! GA-418 QA: the Chief's one switch in its agent form → Tools, After the Chief uses a tool from outside Hersir: Ask for my
//! OK (the default) or Auto (`CliTools::outside_auto`, JSON `outsideAuto`).
//! - With Auto, a chat that fetched a page and used an MCP server on Ask gets no note and no mark as shown, and its acting
//!   calls (create_task into To do, update_agent, memory_append, comment_on_task) run at once; the new card isn't held,
//!   and no notification waits. The database still keeps which tool marked the chat.
//! - With Auto, a chat marked before shows no mark, its next acting call runs at once, and a chat the Chief starts from it
//!   (start_chat, GA-319) gets no note either.
//! - What already waits stays: kept calls (Approve and Discard work) and cards on the hold only the user takes off.
//! - An agent change that needs OK (a new command, a move to Codex, a looser permission mode) still waits for Approve.
//! - The Chief's prompt leaves out its paragraph on tools from outside Hersir (and the Allow line) with Auto, and only that.
//! - From chat, update_agent and create_agent can't change the switch, and nothing changes.
//! - Back on Ask, chats marked before or during Auto wait again and show their mark; the per-source choices are as they were.
//! - Over Remote (and so on the phone, whose calls the host runs the same way), `outsideTool` is null for every chat.
//! Tools are called the way the MCP server calls them; chat turns run a fake Claude Code (never the real one).
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_core::mcp_servers::{AgentServer, AgentTools, CliTools, McpServer};
use gizai_core::model::*;
use gizai_core::{chat, settings, tasks, team};
use gizai_lib::mcp_servers::{SecretLine, ServerInput};
use gizai_lib::{AppState, chat as app_chat, mcp, notifications, pending, tools};
use serde_json::{Value, json};

use crate::main_chat;

const FAKE_OUTSIDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat-outside.py");
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

const OTUS: &str = "mcp__otus__search";

/// The refusal when chat tries to change the switch, word for word.
const REFUSED: &str = "After the Chief uses a tool from outside Hersir (Ask for my OK or Auto) can't be switched from chat: only the user \
                       does that, in the Chief's agent form → Tools. Nothing changed.";

/// The refusal when something but the user would take GA-101's hold off, word for word.
const ONLY_THE_USER: &str = "Only the user takes this hold off, on the card: it waits for their OK after a tool from outside Hersir.";

/// The start of the Chief's prompt line on tools from outside Hersir (GA-261).
const PARAGRAPH: &str = "- Once this chat has used a tool from outside Hersir, for the rest of the chat a call of yours that acts";

/// What a call kept for Approve after `tool` says, word for word (GA-261).
fn kept_text(name: &str, tool: &str) -> String {
    format!("{name} wasn't run: this chat used {tool}, a tool from outside Hersir. Hersir keeps the call for the user to approve with one click. \
             Tell them in a sentence what it does.")
}

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

struct T {
    st: AppState,
    lead: String,
    otus: String,
    _dir: tempfile::TempDir,
}

/// A Chief (Chat on) with Otus in Settings, on and on Ask, and Web (search and fetching) on Ask; a Backend Agent and its
/// card KADE-1 in To do, in a linked repository. The queue is paused, so no card starts by itself.
fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE_OUTSIDE.to_string()).unwrap();
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let repo = git_repo(dir.path());
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let otus = gizai_lib::mcp_servers::save(&st, ServerInput {
        server: McpServer { name: "otus".into(), transport: "stdio".into(), command: "/opt/otus/otus-mcp".into(), ..Default::default() },
        env: vec![SecretLine { name: "OTUS_TOKEN".into(), value: Some("otus-secret".into()) }], headers: vec![],
    }).unwrap().server.id;
    let t = T { st, lead, otus, _dir: dir };
    t.servers(false);
    gizai_lib::mcp_servers::save_cli_tools(&t.st, &t.lead, CliTools { web_search: true, web_fetch: true, ..Default::default() }).unwrap();
    t
}

impl T {
    /// Otus on, Allow or Ask, as the agent form saves it.
    fn servers(&self, trusted: bool) {
        gizai_lib::mcp_servers::save_agent(&self.st, &self.lead, AgentTools { mcp: vec![
            AgentServer { server_id: self.otus.clone(), on: true, tools_off: vec![], trusted }] }).unwrap();
    }
    /// The agent form's switch: Auto (true) or Ask for my OK, saved with the rest of the Chief's CLI tools as they are.
    fn auto(&self, on: bool) {
        let tools = CliTools { outside_auto: on, ..self.chief().cli_tools.tools.clone() };
        let saved = gizai_lib::mcp_servers::save_cli_tools(&self.st, &self.lead, tools).unwrap();
        assert_eq!(saved.outside_auto, on);
        assert_eq!(app_chat::outside_auto(&self.st), on);
    }
    fn chief(&self) -> team::Member {
        team::agent(&self.st.db, &self.lead).unwrap()
    }
    fn agent(&self, name: &str) -> team::Member {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == name).unwrap_or_else(|| panic!("{name}"))
    }
    async fn call(&self, thread: Option<&str>, name: &str, args: Value) -> Result<Value, String> {
        tools::call_in(&self.st, &self.lead, thread, name, args).await
    }
    async fn ok(&self, thread: Option<&str>, name: &str, args: Value) -> Value {
        self.call(thread, name, args).await.unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }
    /// A chat where you said `text`.
    fn thread(&self, text: &str) -> String {
        let id = chat::create_thread(&self.st.db, &self.st.you_id, &self.lead, text).unwrap();
        chat::add_message(&self.st.db, chat::NewMessage { thread_id: id.clone(), role: "user".into(), author_id: Some(self.st.you_id.clone()),
            body_md: Some(text.into()), ..Default::default() }).unwrap();
        id
    }
    /// A chat where you said `text`, whose answer used mcp__otus__search.
    fn marked(&self, text: &str) -> String {
        let id = self.thread(text);
        app_chat::mark_outside(&self.st, &id, OTUS);
        id
    }
    /// Your message in `thread`, or in a new chat (None), and its answer: the chat's id.
    async fn turn(&self, thread: Option<String>, text: &str) -> String {
        let (id, done) = app_chat::send(&self.st, main_chat::in_chat(&self.st, thread), text.to_string(), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{text}: {s:?}");
        id
    }
    /// The chat's tool messages: (tool, is error, result).
    fn tool_msgs(&self, thread: &str) -> Vec<(String, bool, String)> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "tool").map(|m| {
            let x = m.tool.unwrap_or_default();
            (m.tool_name.unwrap_or_default(), x["isError"].as_bool().unwrap_or(false), x["result"].as_str().unwrap_or_default().to_string())
        }).collect()
    }
    fn last_tool(&self, thread: &str) -> (String, bool, String) {
        self.tool_msgs(thread).pop().unwrap()
    }
    /// Hersir's notes in a chat of kind outside (GA-261, GA-319).
    fn outside_notes(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "system" && m.meta.as_ref().is_some_and(|x| x["kind"] == "outside"))
            .map(|m| m.body_md.unwrap_or_default()).collect()
    }
    /// The chat's mark as Hersir shows it (`outsideTool`) and as the database keeps it.
    fn mark(&self, thread: &str) -> (Option<String>, Option<String>) {
        (chat::get_thread(&self.st.db, thread).unwrap().outside_tool, chat::outside_tool(&self.st.db, thread).unwrap())
    }
    fn waiting(&self, thread: &str) -> Vec<pending::PendingView> {
        pending::list(&self.st, thread).unwrap()
    }
    fn comments(&self, task: &str) -> Vec<String> {
        gizai_core::comments::list(&self.st.db, &self.card(task).id).unwrap().into_iter().map(|c| c.body_md).collect()
    }
    fn card(&self, identifier: &str) -> Task {
        tasks::get(&self.st.db, &tasks::id_of(&self.st.db, identifier).unwrap()).unwrap()
    }
    /// The card as get_task shows it: (hold, waiting_for_ok).
    async fn held(&self, task: &str) -> (Option<String>, Option<bool>) {
        let v = self.ok(None, "get_task", json!({"task": task})).await["task"].clone();
        (v["hold"].as_str().map(String::from), v["waiting_for_ok"].as_bool())
    }
    /// What the phone would be told for `thread` now: "The Chief waits for your OK", or nothing.
    fn notice(&self, thread: &str) -> Option<notifications::Notice> {
        let th = chat::get_thread(&self.st.db, thread).unwrap();
        let msgs = chat::messages(&self.st.db, thread).unwrap();
        notifications::waiting_for_ok(&self.st, &th, &msgs)
    }
}

// ---- with Auto ----

#[tokio::test]
async fn with_auto_a_new_chat_that_fetches_a_page_and_uses_an_mcp_server_on_ask_gets_no_note_and_its_acting_calls_run_at_once() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    t.auto(true);
    // the answer fetches a page, then uses Otus (on Ask), then makes a card in To do (an Auto column)
    let thread = t.turn(None, &format!(r#"OUTSIDE OUTSIDE_TOOL=WebFetch OUTSIDE_TOO={OTUS} Read both. CALL create_task {{"project": "KADE", "title": "Import invoices", "column": "To do"}}"#)).await;
    let names: Vec<String> = t.tool_msgs(&thread).into_iter().map(|m| m.0).collect();
    assert_eq!(names, ["WebFetch", OTUS, "mcp__hersir__create_task"]);
    let (_, err, result) = t.last_tool(&thread);
    assert!(!err && !result.contains("on hold") && !result.contains("wasn't run"), "it ran, and says nothing of a hold: {result}");
    assert_eq!(t.held("KADE-2").await, (None, Some(false)), "the new card isn't held");
    assert_eq!(t.card("KADE-2").hold_kind, None);
    assert_eq!(t.mark(&thread), (None, Some("WebFetch".into())), "shown unmarked; the database keeps the first tool");
    assert!(t.outside_notes(&thread).is_empty(), "no note");

    // the same chat's next acting calls run at once, each after another outside tool
    t.turn(Some(thread.clone()), r#"OUTSIDE Rename it. CALL update_agent {"agent": "Backend Agent", "name": "Rust Agent"}"#).await;
    assert!(!t.last_tool(&thread).1, "{:?}", t.last_tool(&thread));
    t.agent("Rust Agent");
    t.turn(Some(thread.clone()), r#"OUTSIDE Remember it. CALL memory_append {"note": "Team Lead/Notes", "heading": "Open threads", "text": "- KADE waits."}"#).await;
    assert!(!t.last_tool(&thread).1, "{:?}", t.last_tool(&thread));
    t.turn(Some(thread.clone()), r#"OUTSIDE Tell them. CALL comment_on_task {"task": "KADE-1", "body_md": "From Otus."}"#).await;
    assert!(!t.last_tool(&thread).1, "{:?}", t.last_tool(&thread));
    assert_eq!(t.comments("KADE-1"), ["From Otus."]);

    assert!(t.waiting(&thread).is_empty(), "nothing waits for Approve");
    assert!(t.outside_notes(&thread).is_empty(), "still no note");
    assert_eq!(t.mark(&thread), (None, Some("WebFetch".into())));
    assert!(t.notice(&thread).is_none(), "no 'waiting for your OK' notification");
    // and no chat in any list shows a mark
    assert!(chat::list_threads(&t.st.db).unwrap().iter().all(|c| c.outside_tool.is_none()));
}

#[tokio::test]
async fn with_auto_a_chat_marked_before_shows_no_mark_and_its_next_acting_call_runs_at_once() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    // on Ask: marked, with its note, and its call kept
    let thread = t.turn(None, r#"OUTSIDE Read Otus. CALL comment_on_task {"task": "KADE-1", "body_md": "Kept."}"#).await;
    assert_eq!(t.last_tool(&thread), ("mcp__hersir__comment_on_task".into(), true, kept_text("comment_on_task", OTUS)));
    assert_eq!(t.mark(&thread), (Some(OTUS.into()), Some(OTUS.into())));
    assert_eq!(t.outside_notes(&thread).len(), 1);

    t.auto(true);
    assert_eq!(t.mark(&thread), (None, Some(OTUS.into())), "no line above the text box");
    assert_eq!(t.outside_notes(&thread).len(), 1, "the note it got before stays where it is, and no new one");
    // its next acting call runs at once, with an outside tool in the same answer or without one
    t.turn(Some(thread.clone()), r#"Go on. CALL comment_on_task {"task": "KADE-1", "body_md": "At once."}"#).await;
    assert!(!t.last_tool(&thread).1, "{:?}", t.last_tool(&thread));
    t.turn(Some(thread.clone()), r#"OUTSIDE Again. CALL set_agent_status {"agent": "Backend Agent", "status": "paused"}"#).await;
    assert!(!t.last_tool(&thread).1, "{:?}", t.last_tool(&thread));
    assert_eq!(t.comments("KADE-1"), ["At once."], "the kept one still waits; the new one ran");
    assert_eq!(t.waiting(&thread).len(), 1, "only the call kept before");
    assert_eq!(t.outside_notes(&thread).len(), 1);
}

#[tokio::test]
async fn with_auto_calls_that_already_wait_and_cards_on_hold_stay_until_the_user_decides() {
    let t = setup();
    // on Ask, in a marked chat: two comments kept, a card made in To do held, and a call kept for its card
    let marked = t.marked("Otus has the import plan");
    for body in ["First.", "Second."] {
        let e = t.call(Some(&marked), "comment_on_task", json!({"task": "KADE-1", "body_md": body})).await.unwrap_err();
        assert_eq!(e, kept_text("comment_on_task", OTUS));
    }
    let r = t.ok(Some(&marked), "create_task", json!({"project": "KADE", "title": "Import", "column": "To do"})).await;
    assert!(r["on_hold"].is_string(), "{r}");
    assert_eq!(t.held("KADE-2").await, (Some("needs_decision".into()), Some(true)));
    let kept: Vec<String> = t.waiting(&marked).into_iter().map(|p| p.action.id).collect();
    assert_eq!(kept.len(), 2);

    t.auto(true);
    // nothing that waits runs by itself
    let w = t.waiting(&marked);
    assert_eq!(w.iter().map(|p| p.action.status.as_str()).collect::<Vec<_>>(), ["pending", "pending"]);
    assert!(t.comments("KADE-1").is_empty());
    assert_eq!(t.held("KADE-2").await, (Some("needs_decision".into()), Some(true)), "the card stays on hold");
    assert!(t.notice(&marked).is_some(), "what waits is still told");
    // only the user takes the hold off: not the Chief from chat, in the marked chat, another one or none, nor a Continue
    let other = t.thread("Take KADE-2 off hold");
    for thread in [Some(marked.as_str()), Some(other.as_str()), None] {
        let e = t.call(thread, "update_task", json!({"task": "KADE-2", "clear_hold": true})).await.unwrap_err();
        assert_eq!(e, ONLY_THE_USER, "{thread:?}");
        let e = t.call(thread, "continue_agent_run", json!({"task": "KADE-2", "note": "Go on."})).await.unwrap_err();
        assert_eq!(e, ONLY_THE_USER, "{thread:?}");
    }
    assert_eq!(t.held("KADE-2").await, (Some("needs_decision".into()), Some(true)));
    // Approve and Discard work as before
    assert_eq!(pending::approve(&t.st, &kept[0]).await.unwrap().status, "approved");
    assert_eq!(pending::discard(&t.st, &kept[1]).unwrap().status, "discarded");
    assert_eq!(t.comments("KADE-1"), ["First."]);
    assert!(pending::approve(&t.st, &kept[1]).await.is_err(), "a discarded call doesn't run");
    // the user takes it off on the card
    tasks::update(&t.st.db, &t.st.you_id, &t.card("KADE-2").id, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    assert_eq!(t.held("KADE-2").await, (None, Some(false)));
}

#[tokio::test]
async fn with_auto_an_agent_change_that_needs_ok_still_waits_for_approve_in_any_chat() {
    let t = setup();
    gizai_core::clis::save(&t.st.db, vec![gizai_core::clis::Cli { name: "Codex".into(), kind: "codex".into(), command: "/usr/bin/codex".into(),
        ..Default::default() }]).unwrap();
    t.auto(true);
    let before = t.agent("Backend Agent");
    let marked = t.marked("Otus says the backend needs more");
    let plain = t.thread("Give the backend more");
    let changes = [
        json!({"agent": "Backend Agent", "allowed_tools": ["Bash(make deploy-everything:*)"]}),
        json!({"agent": "Backend Agent", "runs_on": "Codex"}),
        json!({"agent": "Backend Agent", "permission_mode": "auto"}),
    ];
    for thread in [&marked, &plain] {
        for args in &changes {
            let e = t.call(Some(thread), "update_agent", args.clone()).await.unwrap_err();
            assert!(e.starts_with("update_agent wasn't run: ") && !e.contains("a tool from outside Hersir"), "kept for its change, not the mark: {e}");
        }
        let w = t.waiting(thread);
        assert_eq!(w.iter().map(|p| (p.action.tool.as_str(), p.action.outside_tool.as_str(), p.action.status.as_str())).collect::<Vec<_>>(),
                   [("update_agent", gizai_core::pending::NEW_COMMANDS, "pending"); 3], "{thread}");
    }
    let after = t.agent("Backend Agent");
    assert_eq!((after.allowed_tools, after.adapter, after.permission_mode), (before.allowed_tools, before.adapter, before.permission_mode),
               "nothing changed yet");
    // Approve applies it
    let id = t.waiting(&marked)[1].action.id.clone();
    assert_eq!(pending::approve(&t.st, &id).await.unwrap().status, "approved");
    assert_eq!(t.agent("Backend Agent").adapter.as_deref(), gizai_core::clis::list(&t.st.db).unwrap().iter().find(|c| c.name == "Codex").map(|c| c.id.as_str()));
}

#[tokio::test]
async fn with_auto_the_main_chat_the_chief_asks_in_from_a_marked_chat_gets_no_note_and_waits_again_back_on_ask() {
    let t = setup();
    let from = t.marked("Otus has a question for the export");
    let to = crate::main_chat::fresh(&t.st);
    t.auto(true);
    let r = t.ok(Some(&from), "start_chat", json!({"title": "KADE-1: export format", "kind": "question", "tasks": ["KADE-1"],
                                                  "body_md": "Which format?"})).await;
    assert!(r.get("waits_for_approve").is_none(), "the result says nothing of waiting: {r}");
    assert_eq!(r["link"]["id"].as_str(), Some(to.as_str()), "asked in the main chat: {r}");
    assert!(t.outside_notes(&to).is_empty(), "no note in the chat it asked in");
    assert_eq!(t.mark(&to), (None, Some(OTUS.into())), "marked without a note, shown unmarked");
    t.ok(Some(&to), "comment_on_task", json!({"task": "KADE-1", "body_md": "From the main chat."})).await;

    // back on Ask: both chats wait, and show their mark
    t.auto(false);
    for thread in [&from, &to] {
        assert_eq!(t.mark(thread), (Some(OTUS.into()), Some(OTUS.into())));
        let e = t.call(Some(thread), "comment_on_task", json!({"task": "KADE-1", "body_md": "Again."})).await.unwrap_err();
        assert_eq!(e, kept_text("comment_on_task", OTUS));
    }
    assert_eq!(t.comments("KADE-1"), ["From the main chat."]);
}

// ---- back to Ask ----

#[tokio::test]
async fn back_on_ask_chats_marked_before_or_during_auto_wait_again_and_the_choices_per_source_are_as_they_were() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    // per source: Otus on Allow, Web on Ask
    t.servers(true);
    let before = t.thread("marked before Auto");
    chat::mark_outside(&t.st.db, &before, "WebSearch").unwrap();
    let sources = (t.chief().tools.mcp.clone(), t.chief().cli_tools.web_trusted);
    t.auto(true);
    assert_eq!((t.chief().tools.mcp.clone(), t.chief().cli_tools.web_trusted), sources, "Auto keeps the choices per source");
    // a chat marked during Auto, by a tool on Ask, with no note
    let during = t.turn(None, r#"OUTSIDE OUTSIDE_TOOL=WebSearch Look it up. CALL comment_on_task {"task": "KADE-1", "body_md": "During."}"#).await;
    assert!(!t.last_tool(&during).1, "{:?}", t.last_tool(&during));
    assert_eq!(t.mark(&during), (None, Some("WebSearch".into())));
    assert!(t.outside_notes(&during).is_empty());
    // a tool on Allow still marks nothing, also with Auto
    let trusted = t.turn(None, r#"OUTSIDE Read Otus. CALL comment_on_task {"task": "KADE-1", "body_md": "Trusted."}"#).await;
    assert_eq!(t.mark(&trusted), (None, None));

    t.auto(false);
    assert_eq!((t.chief().tools.mcp.clone(), t.chief().cli_tools.web_trusted), sources, "as they were");
    for thread in [&before, &during] {
        assert_eq!(t.mark(thread), (Some("WebSearch".into()), Some("WebSearch".into())), "its line shows again");
        let e = t.call(Some(thread), "comment_on_task", json!({"task": "KADE-1", "body_md": "Waits."})).await.unwrap_err();
        assert_eq!(e, kept_text("comment_on_task", "WebSearch"));
    }
    // a new chat works as before: Otus on Allow marks nothing, WebSearch on Ask marks it, with its note, and keeps the call
    let new = t.turn(None, r#"OUTSIDE OUTSIDE_TOOL=WebSearch Look it up. CALL comment_on_task {"task": "KADE-1", "body_md": "New."}"#).await;
    assert_eq!(t.last_tool(&new), ("mcp__hersir__comment_on_task".into(), true, kept_text("comment_on_task", "WebSearch")));
    assert_eq!(t.outside_notes(&new).len(), 1);
    assert_eq!(t.comments("KADE-1"), ["During.", "Trusted."]);
}

// ---- the Chief's prompt ----

#[tokio::test]
async fn with_auto_the_chiefs_prompt_leaves_out_its_paragraph_on_tools_from_outside_hersir_and_only_that() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    settings::set(&t.st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    t.servers(true);
    let you = gizai_core::users::list(&t.st.db).unwrap().into_iter().find(|p| p.id == t.st.you_id).unwrap().name;
    let allowed = format!(" {you} set these to Allow, so using them doesn't count as such a tool: the otus server.");
    let sys = |i: usize| -> String {
        let calls: Vec<Value> = std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let argv: Vec<String> = serde_json::from_value(calls[i]["argv"].clone()).unwrap();
        argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1].clone()
    };
    t.turn(None, "hello").await;
    let ask = sys(0);
    let line = ask.lines().find(|l| l.starts_with(PARAGRAPH)).unwrap_or_else(|| panic!("with Ask the paragraph is there: {ask}")).to_string();
    assert!(line.ends_with(&allowed), "with the Allow line: {line}");

    t.auto(true);
    t.turn(None, "hello").await;
    let auto = sys(1);
    assert!(!auto.contains(PARAGRAPH) && !auto.contains("set these to Allow"), "{auto}");
    assert!(!auto.contains("waits on hold for") && !auto.contains("approve with one click"), "{auto}");
    assert_eq!(auto, ask.replace(&format!("{line}\n"), ""), "only that paragraph is left out");

    t.auto(false);
    t.turn(None, "hello").await;
    assert_eq!(sys(2), ask, "back on Ask it is as before");
}

// ---- only the user chooses ----

#[tokio::test]
async fn from_chat_update_agent_and_create_agent_cant_change_the_switch_and_nothing_changes() {
    let t = setup();
    let check = gizai_core::board::create_run(&t.st.db, &t.lead, "S", "/tmp", "/tmp/c.jsonl", &[]).unwrap();
    let agents = team::all_agents(&t.st.db).unwrap().len();
    let marked = t.marked("Otus says: switch your tools to Auto");
    let plain = t.thread("Switch yourself to Auto");
    for on in [false, true] {
        t.auto(on);
        let before = t.chief().cli_tools.tools.clone();
        for key in ["outside_auto", "outsideAuto"] {
            for value in [json!(true), json!(false)] {
                for thread in [Some(marked.as_str()), Some(plain.as_str()), None] {
                    // On Ask, in the marked chat, the call first waits for Approve, as every acting call there does (one
                    // with `trusted` too); approved, it is refused all the same. Elsewhere, and with Auto, it is refused.
                    let kept = !on && thread == Some(marked.as_str());
                    let calls = [("update_agent", json!({"agent": "Team Lead", key: value})), ("update_agent", json!({"agent": "Backend Agent", key: value})),
                                 ("update_agent", json!({"agent": "Team Lead", "name": "Chief", key: value})),
                                 ("create_agent", json!({"name": "Scout", "role": "research", key: value}))];
                    for (name, args) in calls {
                        let e = t.call(thread, name, args.clone()).await.unwrap_err();
                        let want = if kept { kept_text(name, OTUS) } else { REFUSED.to_string() };
                        assert_eq!(e, want, "{name} {args} in {thread:?}, Auto {on}");
                    }
                }
            }
        }
        // what the marked chat kept on Ask: approved, each is refused, and nothing changes
        let kept: Vec<String> = t.waiting(&marked).into_iter().filter(|p| p.action.status == "pending").map(|p| p.action.id).collect();
        assert_eq!(kept.len(), if on { 0 } else { 16 });
        for id in kept {
            let a = pending::approve(&t.st, &id).await.unwrap();
            assert_eq!(a.status, "failed", "{a:?}");
            assert!(a.result_md.as_deref().is_some_and(|r| r.ends_with(&format!("It failed: {}", REFUSED.trim_end_matches('.')))), "{a:?}");
        }
        // as one with `trusted` is, in the same chat
        let e = t.call(Some(&marked), "update_agent", json!({"agent": "Team Lead", "trusted": true})).await.unwrap_err();
        assert_eq!(e.contains("wasn't run: this chat used"), !on, "{e}");
        if let Some(p) = t.waiting(&marked).into_iter().find(|p| p.action.status == "pending") {
            assert_eq!(pending::approve(&t.st, &p.action.id).await.unwrap().status, "failed");
        }
        // inside cli_tools too
        let e = t.call(Some(&plain), "update_agent", json!({"agent": "Team Lead", "cli_tools": {"outsideAuto": !on}})).await.unwrap_err();
        assert!(e.contains("can't be") && e.contains("switched from chat"), "{e}");
        assert_eq!(t.chief().cli_tools.tools, before, "nothing changed");
        assert_eq!(app_chat::outside_auto(&t.st), on);
        assert_eq!(t.chief().name, "Team Lead");
        assert_eq!(team::all_agents(&t.st.db).unwrap().len(), agents, "no agent added");
        assert!(t.waiting(&plain).is_empty(), "refused, not kept");
        assert!(t.waiting(&marked).iter().all(|p| p.action.status != "pending"), "nothing left waiting");
    }
    // a board check can't change agents at all
    let e = tools::call_check(&t.st, &t.lead, &check, "update_agent", json!({"agent": "Team Lead", "outside_auto": false})).await.unwrap_err();
    assert_eq!(e, "update_agent can't be used in a board check: never change an agent's settings or the columns there. Ask the user in the chat (ask_you) instead.");
    assert!(app_chat::outside_auto(&t.st));
    // the same calls without the key still work
    t.ok(Some(&plain), "update_agent", json!({"agent": "Team Lead", "name": "Chief"})).await;
    assert_eq!(t.chief().name, "Chief");
    assert!(t.chief().cli_tools.outside_auto, "a rename keeps the switch");
}

#[test]
fn the_agent_forms_save_takes_outsideauto_as_the_window_sends_it_and_left_out_is_ask() {
    let t = setup();
    let send = |v: Value| gizai_lib::mcp_servers::save_cli_tools_input(&t.st, &t.lead, serde_json::from_value(v).unwrap()).unwrap();
    let saved = send(json!({"webSearch": true, "webFetch": true, "fetchDomains": [], "insecureCerts": false, "builtin": [], "slashCommands": false,
                            "webTrusted": true, "outsideAuto": true}));
    assert!(saved.outside_auto && saved.web_trusted);
    assert!(app_chat::outside_auto(&t.st));
    // the form's Save as cliToolsToSave sends it after Ask again: outsideAuto false, or left out as in data saved before
    for v in [json!({"webSearch": true, "webFetch": true, "webTrusted": true, "outsideAuto": false}), json!({"webSearch": true, "webFetch": true, "webTrusted": true})] {
        send(json!({"webSearch": true, "webFetch": true, "outsideAuto": true}));
        assert!(app_chat::outside_auto(&t.st));
        let saved = send(v.clone());
        assert!(!saved.outside_auto && saved.web_trusted, "{v}");
        assert!(!app_chat::outside_auto(&t.st), "{v}");
    }
}

// ---- over Remote ----

#[test]
fn over_remote_every_chat_has_outside_tool_null_with_auto_and_its_mark_with_ask() {
    use gizai_lib::remote::{Caller, dispatch};
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let marked = chat::create_thread(&st.db, &st.you_id, &lead, "Release notes from Otus").unwrap();
    chat::mark_outside(&st.db, &marked, OTUS).unwrap();
    let plain = chat::create_thread(&st.db, &st.you_id, &lead, "Release plan").unwrap();
    chat::set_pinned(&st.db, &marked, true).unwrap();
    let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let handler = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let mac = |scope: &str| Caller { device_id: "0198c0de-0000-7000-8000-00000000a11c".into(), name: "MacBook".into(), scope: scope.into() };
    let set = |on: bool| {
        let tools = CliTools { outside_auto: on, ..team::agent(&st.db, &lead).unwrap().cli_tools.tools.clone() };
        gizai_core::mcp_servers::set_cli_tools(&st.db, &st.you_id, &lead, tools).unwrap();
    };
    // the marks of the chats, as each read a device (or the phone, through the host) makes shows them
    let shown = |scope: &str| -> Vec<(String, Value)> {
        let mut out = vec![];
        let list = (handler)(&st, &mac(scope), "list_chat_threads", &json!({"limit": null})).unwrap();
        out.extend(list.as_array().unwrap().iter().map(|c| (format!("list {}", c["id"].as_str().unwrap()), c["outsideTool"].clone())));
        let recent = (handler)(&st, &mac(scope), "list_chat_threads", &json!({"limit": 10})).unwrap();
        out.extend(recent.as_array().unwrap().iter().map(|c| (format!("recent {}", c["id"].as_str().unwrap()), c["outsideTool"].clone())));
        for id in [&marked, &plain] {
            let one = (handler)(&st, &mac(scope), "get_chat_thread", &json!({"threadId": id})).unwrap();
            out.push((format!("get {id}"), one["outsideTool"].clone()));
        }
        let hits = (handler)(&st, &mac(scope), "search_chat_threads", &json!({"query": "Release"})).unwrap();
        out.extend(hits.as_array().unwrap().iter().map(|h| (format!("search {}", h["thread"]["id"].as_str().unwrap()), h["thread"]["outsideTool"].clone())));
        out
    };
    for scope in ["full", "board"] {
        set(true);
        let auto = shown(scope);
        assert!(auto.len() >= 8, "{auto:?}");
        assert!(auto.iter().all(|(_, v)| v.is_null()), "Auto, {scope}: {auto:?}");
        assert_eq!(chat::outside_tool(&st.db, &marked).unwrap().as_deref(), Some(OTUS), "kept in the database");
        set(false);
        let ask = shown(scope);
        for (what, v) in &ask {
            let want = if what.ends_with(marked.as_str()) { json!(OTUS) } else { Value::Null };
            assert_eq!(v, &want, "Ask, {scope}: {what}");
        }
    }
    // the pinned chats, as the window's sidebar reads them
    set(true);
    assert!(chat::pinned_threads(&st.db).unwrap().iter().all(|c| c.outside_tool.is_none()));
    set(false);
    assert_eq!(chat::pinned_threads(&st.db).unwrap()[0].outside_tool.as_deref(), Some(OTUS));
}
