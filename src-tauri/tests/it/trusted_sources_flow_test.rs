// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
//! GA-271 gave After the Chief uses it, Ask for my OK or Allow, per MCP server, the browser and Web. HT-18 took Allow per
//! source away: the Auto switch (GA-418) is the one setting, and a tool from outside Hersir counts per answer. Its tests of
//! what a source on Allow left unmarked, of the turn reading the sources on Allow and of an untrusted tool after a trusted
//! one went with it. What stays:
//! - Every tool from outside Hersir marks the answer, also one of a server, the browser or Web that was saved on Allow
//!   before (`trusted`, `webTrusted` stay saved, unread): what the Chief does after it in that answer waits for your
//!   Approve, and the next answer starts clean. The chat says nothing about it.
//! - From chat, update_agent and create_agent refuse `trusted`, `web_trusted` and `webTrusted`, and nothing changes.
//! HT-20: Hersir keeps no MCP servers and the agent form has no Tools section, so the servers and switches Hersir had are
//! written raw here, as they were saved before; `trusted`, `web_trusted` and `webTrusted` from chat hear that.
//! HT-46: a card's runs and comments are made in its project's Coordinator's thread, as the Chief's own chat turn can't any
//! more; the Coordinator has the same sources saved on Allow.
//! Chat turns run a fake Claude Code (never the real one) that starts the real gizai-mcp shim.
use std::path::{Path, PathBuf};

use gizai_core::cli_tools::CliTools;
use gizai_core::model::*;
use gizai_core::{chat, settings, team};
use gizai_lib::chat::marks_answer;
use gizai_lib::{AppState, chat as app_chat, mcp, pending, tools};
use serde_json::{Value, json};

use crate::main_chat;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat-outside.py");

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

/// What a call kept for Approve after `tool` says, word for word (GA-261; HT-18: this answer, not this chat).
fn kept_text(name: &str, tool: &str) -> String {
    format!("{name} wasn't run: this answer used {tool}, a tool from outside Hersir. Hersir keeps the call for the user to approve with one click. \
             Tell them in a sentence what it does.")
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
    card: String,
    otus: String,
    _dir: tempfile::TempDir,
}

/// A Chief (Chat on) with Otus (stdio) and Linear (http) as Hersir had them in Settings before HT-20 (written raw: Hersir
/// no longer saves them), a Backend Agent and its card KADE-1 in a linked repository. The queue is paused, so no card
/// starts by itself. The Chief's sources are set per test.
fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    // the secrets of the servers Hersir had go in a keychain in memory, the test's own
    st.keychain = std::sync::Arc::new(gizai_agents::secrets::MemoryKeychain::default());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let repo = git_repo(dir.path());
    let card = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let (otus, linear) = ("s-otus".to_string(), "s-linear");
    settings::set(&st.db, "mcp_servers", &json!([
        {"id": otus, "name": "otus", "transport": "stdio", "command": "/opt/otus/otus-mcp", "envNames": ["OTUS_TOKEN"]},
        {"id": linear, "name": "linear", "transport": "http", "url": "https://mcp.linear.example/mcp", "headerNames": ["Authorization"]},
    ])).unwrap();
    st.keychain.set(&format!("mcp/{otus}/env/OTUS_TOKEN"), "otus-secret").unwrap();
    st.keychain.set(&format!("mcp/{linear}/header/Authorization"), "Bearer linear-secret").unwrap();
    T { st, lead, card, otus, _dir: dir }
}

/// A server's switch as the agent form saved it before HT-20.
fn on(id: &str, trusted: bool) -> Value {
    json!({"serverId": id, "on": true, "toolsOff": [], "trusted": trusted})
}

impl T {
    /// The Chief's MCP switches, as the agent form saved them before HT-20: its row's raw `mcp` list, next to its CLI tools.
    fn servers(&self, mcp: Vec<Value>) {
        self.servers_of(&self.lead, mcp);
    }
    /// HT-46: as `servers`, on another agent's row (KADE's Coordinator's).
    fn servers_of(&self, actor: &str, mcp: Vec<Value>) {
        let mut extra: Value = serde_json::from_str(&self.extra_of(actor).unwrap_or_else(|| "{}".into())).unwrap();
        extra["mcp"] = json!(mcp);
        let rows = self.st.db.write(None, |w| {
            Ok(w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![actor, extra.to_string()])?)
        }).unwrap();
        assert_eq!(rows, 1, "{actor}'s row saved");
    }
    /// The Chief's row as saved: its switches from before HT-20 and its CLI tools.
    fn extra(&self) -> Option<String> {
        self.extra_of(&self.lead)
    }
    fn extra_of(&self, actor: &str) -> Option<String> {
        self.st.db.read(|c| Ok(c.query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [actor], |r| r.get(0))?)).unwrap()
    }
    /// The Chief's Web: search and fetching on, Allow or Ask, as saved before the agent form lost its Tools section.
    fn web(&self, trusted: bool) {
        self.web_auto(trusted, false);
    }
    /// As `web`, with the Chief's switch for tools from outside Hersir on Auto (GA-418) or Ask for my OK.
    fn web_auto(&self, trusted: bool, auto: bool) {
        let saved = gizai_lib::cli_tools::save(&self.st, &self.lead,
            CliTools { web_search: true, web_fetch: true, web_trusted: trusted, outside_auto: auto, ..Default::default() }).unwrap();
        assert_eq!((saved.web_trusted, saved.outside_auto), (trusted, auto), "saved as asked");
    }
    fn chief(&self) -> team::Member {
        team::agent(&self.st.db, &self.lead).unwrap()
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
    /// Hersir's notes in the chat. HT-18: a tool from outside Hersir adds none (GA-261's line went).
    fn notes(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "system").map(|m| m.body_md.unwrap_or_default()).collect()
    }
    fn comments(&self) -> Vec<String> {
        gizai_core::comments::list(&self.st.db, &self.card).unwrap().into_iter().map(|c| c.body_md).collect()
    }
    fn runs(&self) -> Vec<gizai_core::model::Run> {
        gizai_core::runs::list_for_task(&self.st.db, &self.card).unwrap()
    }
    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call_in(&self.st, &self.lead, None, name, args).await
    }
    /// HT-46: KADE's Coordinator (made when it isn't there yet), whose answers make a card's runs and comments now: its id.
    fn kade(&self) -> String {
        main_chat::actor_in(&self.st, &main_chat::coordinator_thread(&self.st, "KADE"), &self.lead)
    }
    /// HT-46: your message to KADE's Coordinator, and its answer in its own thread: (the thread's id, the answer's run).
    async fn coordinator_answer(&self, text: &str) -> (String, String) {
        let (id, s) = main_chat::coordinator_turn(&self.st, "KADE", text).await;
        assert_eq!(s.status, "succeeded", "{text}: {s:?}");
        (id, s.run_id)
    }
}

// ---- which tools mark the answer ----

#[test]
fn ht18_every_tool_from_outside_hersir_marks_the_answer_as_no_source_is_trusted_any_more() {
    for marks in ["mcp__otus__search", "mcp__otus__get_card", "mcp__chrome-devtools__navigate_page", "mcp__chrome-devtools__take_screenshot",
                  "mcp__linear__list_issues", "WebSearch", "WebFetch", "Bash", "Edit", "mcp__otus", "mcp__otus__", "mcp__otus___x", "mcp__otus__a__x",
                  "mcp__otusx__search", "mcp__ot__search", "mcp__OTUS__search", "mcp__chrome-devtoolsx__click", "mcp__chrome__click"] {
        assert!(app_chat::is_outside_tool(marks) && marks_answer(marks), "{marks} marks the answer");
    }
    for inside in ["Read", "Glob", "Grep", "mcp__hersir__get_overview"] {
        assert!(!marks_answer(inside), "{inside} is Hersir's own");
    }
}

// ---- in a chat turn ----

#[tokio::test]
async fn ht18_a_server_saved_on_allow_counts_for_nothing_start_agent_run_after_its_tool_is_kept_and_the_next_answer_starts_clean() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    t.servers(vec![on(&t.otus, true)]);
    // HT-46: a card's runs and comments are its project's Coordinator's now: the answers are KADE's Coordinator's, which has
    // Otus saved on Allow too
    t.servers_of(&t.kade(), vec![on(&t.otus, true)]);
    let start = r#"OUTSIDE Read the release notes in Otus, then start it. CALL start_agent_run {"task": "KADE-1", "agent": "Backend Agent"}"#;
    let (thread, run) = t.coordinator_answer(start).await;
    let msgs = t.tool_msgs(&thread);
    assert_eq!(msgs.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["mcp__otus__search", "mcp__hersir__start_agent_run"], "{msgs:?}");
    assert_eq!(t.last_tool(&thread), ("mcp__hersir__start_agent_run".into(), true, kept_text("start_agent_run", "mcp__otus__search")));
    assert!(t.runs().is_empty(), "no run started");
    assert_eq!(app_chat::answer_outside(&t.st, &run).as_deref(), Some("mcp__otus__search"));
    assert!(t.notes(&thread).is_empty(), "no line in the chat: {:?}", t.notes(&thread));
    let kept: Vec<String> = pending::list(&t.st, &thread).unwrap().into_iter().map(|p| p.action.tool).collect();
    assert_eq!(kept, ["start_agent_run"]);

    // the next answer in that thread uses only Hersir's tools: it starts clean, and what acts runs at once
    let (_, next) = t.coordinator_answer(r#"Tell the card. CALL comment_on_task {"task": "KADE-1", "body_md": "Release notes read."}"#).await;
    let last = t.last_tool(&thread);
    assert!(!last.1 && last.0 == "mcp__hersir__comment_on_task", "it ran: {last:?}");
    assert_eq!(t.comments(), ["Release notes read."]);
    assert_eq!(app_chat::answer_outside(&t.st, &next), None);
    assert_eq!(pending::list(&t.st, &thread).unwrap().len(), 1, "only the first answer's call waits");
}

#[tokio::test]
async fn ht18_web_saved_on_allow_counts_for_nothing_websearch_and_webfetch_mark_the_answer() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    // HT-46: a card's comments are its project's Coordinator's now: every answer is KADE's Coordinator's, in its one thread,
    // with Web saved there as on the Chief
    let (kade, thread) = (t.kade(), main_chat::coordinator_thread(&t.st, "KADE"));
    let mut kept = 0;
    for trusted in [true, false] {
        t.web(trusted);
        gizai_lib::cli_tools::save(&t.st, &kade, CliTools { web_search: true, web_fetch: true, web_trusted: trusted, ..Default::default() })
            .unwrap();
        assert_eq!(gizai_core::cli_tools::agent_cli_tools(&t.st.db, &t.lead).unwrap().web_trusted, trusted, "saved as it was");
        for tool in ["WebSearch", "WebFetch"] {
            let before = t.tool_msgs(&thread).len();
            // each comment its own: the same call made again would take the kept one's place
            let (same, run) = t.coordinator_answer(&format!(r#"OUTSIDE OUTSIDE_TOOL={tool} Look it up. CALL comment_on_task {{"task": "KADE-1", "body_md": "From {tool}, Allow saved: {trusted}."}}"#)).await;
            assert_eq!(same, thread);
            assert_eq!(t.tool_msgs(&thread)[before].0, tool, "this answer's first tool");
            assert_eq!(t.last_tool(&thread), ("mcp__hersir__comment_on_task".into(), true, kept_text("comment_on_task", tool)), "{tool}, Allow saved: {trusted}");
            assert_eq!(app_chat::answer_outside(&t.st, &run).as_deref(), Some(tool));
            assert!(t.notes(&thread).is_empty(), "{tool}: no line in the chat");
            kept += 1;
            assert_eq!(pending::list(&t.st, &thread).unwrap().len(), kept, "{tool}: one more waits");
        }
    }
    assert!(t.comments().is_empty(), "none ran");
}

// ---- only the user chooses ----

#[tokio::test]
async fn from_chat_update_agent_and_create_agent_refuse_trusted_and_webtrusted_and_change_nothing() {
    let t = setup();
    t.servers(vec![on(&t.otus, false)]);
    t.web(false);
    let before = t.extra();
    let agents = team::all_agents(&t.st.db).unwrap().len();
    // HT-20: Hersir keeps no MCP servers, so `trusted` hears that; neither line sends the user to a Tools section any more
    let mcp_line = "Hersir keeps no MCP servers: the agents and the Chief use the ones of the user's own CLI, which the user adds there, \
                    for example with claude mcp add. Nothing changed.";
    let web_line = "an agent's web search, fetching pages, browser and built-in tools (slash commands and skills among them) can't be switched from chat. \
                    Nothing changed.";
    for (key, line) in [("trusted", mcp_line), ("web_trusted", web_line), ("webTrusted", web_line)] {
        for agent in ["Team Lead", "Backend Agent"] {
            let e = t.call("update_agent", json!({"agent": agent, key: true})).await.unwrap_err();
            assert_eq!(e, line, "update_agent {agent} {key}");
        }
        let e = t.call("update_agent", json!({"agent": "Team Lead", "name": "Chief", key: true})).await.unwrap_err();
        assert_eq!(e, line, "with another change: {key}");
        let e = t.call("create_agent", json!({"name": "Scout", "role": "research", key: true})).await.unwrap_err();
        assert_eq!(e, line, "create_agent {key}");
    }
    assert_eq!(t.extra(), before, "nothing changed");
    assert_eq!(t.chief().name, "Team Lead");
    assert_eq!(team::all_agents(&t.st.db).unwrap().len(), agents, "no agent added");
    // the same calls without the key still work
    t.call("update_agent", json!({"agent": "Team Lead", "name": "Chief"})).await.unwrap();
    assert_eq!(t.chief().name, "Chief");
}
