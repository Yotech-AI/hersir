// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
//! GA-271: After the Chief uses it, Ask for my OK (the default) or Allow, per MCP server, the browser and Web.
//! - A tool of a source the Chief has on Allow doesn't mark the chat (GA-261's mark): what the Chief does after it runs at
//!   once, and the chat says nothing about it. With Ask, the chat is marked and the call is kept for Approve as before.
//! - Every other tool from outside Hersir still marks the chat, also after a trusted one in the same answer.
//! - From chat, update_agent and create_agent refuse `trusted`, `web_trusted` and `webTrusted`, and nothing changes.
//! HT-20: nothing is on Allow any more. Hersir keeps no MCP servers, and the choices per source went with the agent form's
//! Tools section: a server Hersir had on Allow before (its switch still saved) and a Web on Allow saved before (`webTrusted`,
//! kept in the data, A8) mark the chat like any other tool from outside Hersir. Auto (GA-418) is the one switch left.
//! Chat turns run a fake Claude Code (never the real one) that starts the real gizai-mcp shim.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_core::cli_tools::{self as core_tools, CliTools};
use gizai_core::model::*;
use gizai_core::{chat, settings, team};
use gizai_lib::chat::{Trusted, marks_chat};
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

/// What a call kept for Approve after `tool` says, word for word (GA-261).
fn kept_text(name: &str, tool: &str) -> String {
    format!("{name} wasn't run: this chat used {tool}, a tool from outside Hersir. Hersir keeps the call for the user to approve with one click. \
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
    linear: String,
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
    let (otus, linear) = ("s-otus".to_string(), "s-linear".to_string());
    settings::set(&st.db, "mcp_servers", &json!([
        {"id": otus, "name": "otus", "transport": "stdio", "command": "/opt/otus/otus-mcp", "envNames": ["OTUS_TOKEN"]},
        {"id": linear, "name": "linear", "transport": "http", "url": "https://mcp.linear.example/mcp", "headerNames": ["Authorization"]},
    ])).unwrap();
    st.keychain.set(&format!("mcp/{otus}/env/OTUS_TOKEN"), "otus-secret").unwrap();
    st.keychain.set(&format!("mcp/{linear}/header/Authorization"), "Bearer linear-secret").unwrap();
    T { st, lead, card, otus, linear, _dir: dir }
}

/// A server's switch as the agent form saved it before HT-20.
fn on(id: &str, trusted: bool) -> Value {
    json!({"serverId": id, "on": true, "toolsOff": [], "trusted": trusted})
}

impl T {
    /// The Chief's MCP switches, as the agent form saved them before HT-20: its row's raw `mcp` list, next to its CLI tools.
    fn servers(&self, mcp: Vec<Value>) {
        let mut extra: Value = serde_json::from_str(&self.extra().unwrap_or_else(|| "{}".into())).unwrap();
        extra["mcp"] = json!(mcp);
        self.st.db.write(None, |w| {
            w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![self.lead, extra.to_string()])?;
            Ok(())
        }).unwrap();
    }
    /// The Chief's row as saved: its switches from before HT-20 and its CLI tools.
    fn extra(&self) -> Option<String> {
        self.st.db.read(|c| Ok(c.query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [&self.lead], |r| r.get(0))?)).unwrap()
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
    /// GA-261's line in the chat (Hersir's notes of kind outside).
    fn outside_lines(&self, thread: &str) -> Vec<String> {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "system" && m.meta.as_ref().is_some_and(|x| x["kind"] == "outside"))
            .map(|m| m.body_md.unwrap_or_default()).collect()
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
}

// ---- which tools mark the chat ----

#[test]
fn a_trusted_servers_tools_and_the_browsers_dont_mark_the_chat_every_other_outside_tool_does() {
    let t = Trusted { servers: vec!["otus".into(), core_tools::BROWSER.into()], web: false };
    for trusted in ["mcp__otus__search", "mcp__otus__get_card", "mcp__chrome-devtools__navigate_page", "mcp__chrome-devtools__take_screenshot"] {
        assert!(app_chat::is_outside_tool(trusted) && !marks_chat(trusted, &t), "{trusted} is outside but trusted");
    }
    for marks in ["mcp__linear__list_issues", "WebSearch", "WebFetch", "Bash", "Edit", "mcp__otus", "mcp__otus__", "mcp__otus___x", "mcp__otus__a__x",
                  "mcp__otusx__search", "mcp__ot__search", "mcp__OTUS__search", "mcp__chrome-devtoolsx__click", "mcp__chrome__click"] {
        assert!(marks_chat(marks, &t), "{marks} marks the chat");
    }
    for inside in ["Read", "Glob", "Grep", "mcp__hersir__get_overview"] {
        assert!(!marks_chat(inside, &t) && !marks_chat(inside, &Trusted::default()), "{inside} is Hersir's own");
    }
    // nothing on Allow: every outside tool marks the chat, as GA-261 made it
    for tool in ["mcp__otus__search", "mcp__chrome-devtools__navigate_page", "WebSearch", "WebFetch"] {
        assert!(marks_chat(tool, &Trusted::default()), "{tool}");
    }
}

#[test]
fn web_on_allow_leaves_websearch_and_webfetch_unmarked_and_nothing_else() {
    let web = Trusted { servers: vec![], web: true };
    assert!(!marks_chat("WebSearch", &web) && !marks_chat("WebFetch", &web));
    for tool in ["mcp__otus__search", "mcp__chrome-devtools__navigate_page", "Bash", "WebSearchX", "websearch"] {
        assert!(marks_chat(tool, &web), "{tool}");
    }
    let ask = Trusted { servers: vec!["otus".into()], web: false };
    assert!(marks_chat("WebSearch", &ask) && marks_chat("WebFetch", &ask));
}

/// HT-20: the turn trusts no source, whatever Hersir had on Allow before (Otus, the browser, Web): Hersir keeps no MCP server
/// to set to Allow, the turn's servers are your CLI's own, and a Web on Allow saved before stays in the data but isn't read.
#[test]
fn the_turn_trusts_no_source_hersir_had_on_allow_not_even_web_as_saved() {
    let t = setup();
    // nothing chosen yet: everything on Ask
    t.servers(vec![on(&t.otus, false), on(&t.linear, false)]);
    assert_eq!(Trusted::by_name(&t.chief()), Trusted::default());

    // Otus and the browser on Allow as Hersir had them, Linear on Ask, Web on Allow
    t.servers(vec![on(&t.otus, true), on(&t.linear, false), on(core_tools::BROWSER, true)]);
    t.web(true);
    assert!(t.chief().cli_tools.web_trusted, "Web on Allow stays as saved (A8)");
    let trusted = Trusted::by_name(&t.chief());
    assert_eq!(trusted, Trusted::default(), "but the turn doesn't read it");
    for tool in ["mcp__otus__search", "mcp__chrome-devtools__navigate_page", "mcp__linear__list_issues", "WebSearch", "WebFetch"] {
        assert!(marks_chat(tool, &trusted), "{tool} marks the chat");
    }
    t.web(false);
    assert_eq!(Trusted::by_name(&t.chief()), Trusted::default());
}

// ---- in a chat turn ----

/// HT-20: Otus on Allow as Hersir had it no longer counts: its tool marks the chat and start_agent_run after it is kept for
/// Approve, as with Ask (GA-261). Only Web can still be on Allow (below).
#[tokio::test]
async fn a_server_hersir_had_on_allow_marks_the_chat_now_and_start_agent_run_after_its_tool_is_kept() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    let start = r#"OUTSIDE Read the release notes in Otus, then start it. CALL start_agent_run {"task": "KADE-1", "agent": "Backend Agent"}"#;
    for trusted in [true, false] {
        t.servers(vec![on(&t.otus, trusted)]);
        let thread = t.turn(None, start).await;
        let msgs = t.tool_msgs(&thread);
        assert_eq!(msgs.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["mcp__otus__search", "mcp__hersir__start_agent_run"], "{msgs:?}");
        assert_eq!(t.last_tool(&thread), ("mcp__hersir__start_agent_run".into(), true, kept_text("start_agent_run", "mcp__otus__search")),
                   "Otus saved on Allow: {trusted}");
        assert!(t.runs().is_empty(), "no run started (Otus saved on Allow: {trusted})");
        assert_eq!(app_chat::used_outside(&t.st, &thread).as_deref(), Some("mcp__otus__search"));
        assert_eq!(t.outside_lines(&thread).len(), 1, "{:?}", t.outside_lines(&thread));
        let kept: Vec<String> = pending::list(&t.st, &thread).unwrap().into_iter().map(|p| p.action.tool).collect();
        assert_eq!(kept, ["start_agent_run"]);
    }
}

/// HT-20: a Web on Allow saved before HT-20 counts no more (QA's round 1: nothing shows or changes it): WebSearch and
/// WebFetch mark the chat with their note, and comment_on_task and start_agent_run after them are kept for Approve, as with
/// Ask. With Auto (GA-418), nothing waits.
#[tokio::test]
async fn web_saved_on_allow_marks_the_chat_like_ask_and_the_calls_after_it_wait_for_approve_but_with_auto() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    for saved in [true, false] {
        t.web(saved);
        for tool in ["WebSearch", "WebFetch"] {
            let thread = t.turn(None, &format!(r#"OUTSIDE OUTSIDE_TOOL={tool} Look it up. CALL comment_on_task {{"task": "KADE-1", "body_md": "From {tool}."}}"#)).await;
            assert_eq!(t.tool_msgs(&thread)[0].0, tool);
            assert_eq!(t.last_tool(&thread), ("mcp__hersir__comment_on_task".into(), true, kept_text("comment_on_task", tool)),
                       "Web saved on Allow: {saved}");
            assert_eq!(app_chat::used_outside(&t.st, &thread).as_deref(), Some(tool), "Web saved on Allow: {saved}");
            assert_eq!(t.outside_lines(&thread).len(), 1, "{tool}, Web saved on Allow: {saved}");
            let kept: Vec<String> = pending::list(&t.st, &thread).unwrap().into_iter().map(|p| p.action.tool).collect();
            assert_eq!(kept, ["comment_on_task"], "{tool}, Web saved on Allow: {saved}");
        }
    }
    assert!(t.comments().is_empty(), "none ran: {:?}", t.comments());

    // start_agent_run after WebSearch, with Web saved on Allow: kept, no run starts
    t.web(true);
    let start = r#"OUTSIDE OUTSIDE_TOOL=WebSearch Read the release notes, then start it. CALL start_agent_run {"task": "KADE-1", "agent": "Backend Agent"}"#;
    let thread = t.turn(None, start).await;
    assert_eq!(t.last_tool(&thread), ("mcp__hersir__start_agent_run".into(), true, kept_text("start_agent_run", "WebSearch")));
    assert!(t.runs().is_empty(), "no run started");

    // with Auto (and Web still saved on Allow) nothing waits: the comment is written at once, with no note in the chat
    t.web_auto(true, true);
    for tool in ["WebSearch", "WebFetch"] {
        let thread = t.turn(None, &format!(r#"OUTSIDE OUTSIDE_TOOL={tool} Look it up. CALL comment_on_task {{"task": "KADE-1", "body_md": "Auto {tool}."}}"#)).await;
        assert!(!t.last_tool(&thread).1, "{tool}: {:?}", t.last_tool(&thread));
        assert!(t.outside_lines(&thread).is_empty() && pending::list(&t.st, &thread).unwrap().is_empty(), "{tool}");
    }
    assert_eq!(t.comments(), ["Auto WebSearch.", "Auto WebFetch."], "both ran at once with Auto");
}

/// HT-20: no source is on Allow any more, so in an answer that uses WebSearch (Web saved on Allow) and then a tool of an MCP
/// server (Hersir had Otus on Allow, Linear on Ask), WebSearch is the tool that marks the chat: the first one from outside.
#[tokio::test]
async fn web_saved_on_allow_marks_the_chat_first_also_before_another_tool_from_outside_in_the_same_answer() {
    let t = setup();
    let _server = mcp::start(&t.st).unwrap();
    t.servers(vec![on(&t.otus, true), on(&t.linear, false)]);
    t.web(true);
    for too in ["mcp__linear__list_issues", "mcp__otus__search"] {
        let thread = t.turn(None, &format!(r#"OUTSIDE OUTSIDE_TOOL=WebSearch OUTSIDE_TOO={too} Read both. CALL comment_on_task {{"task": "KADE-1", "body_md": "Both say so."}}"#)).await;
        let names: Vec<String> = t.tool_msgs(&thread).into_iter().map(|m| m.0).collect();
        assert_eq!(names, ["WebSearch", too, "mcp__hersir__comment_on_task"]);
        assert_eq!(t.last_tool(&thread), ("mcp__hersir__comment_on_task".into(), true, kept_text("comment_on_task", "WebSearch")));
        assert_eq!(app_chat::used_outside(&t.st, &thread).as_deref(), Some("WebSearch"), "marked by WebSearch, the first");
        assert_eq!(t.outside_lines(&thread).len(), 1);
    }
    assert!(t.comments().is_empty());

    // and the mark lasts: the next message in that chat, which uses no tool from outside, is kept too
    let thread = t.turn(None, r#"OUTSIDE OUTSIDE_TOOL=WebSearch Read it."#).await;
    t.turn(Some(thread.clone()), r#"CALL comment_on_task {"task": "KADE-1", "body_md": "Hersir only."}"#).await;
    assert_eq!(t.last_tool(&thread), ("mcp__hersir__comment_on_task".into(), true, kept_text("comment_on_task", "WebSearch")));
    assert!(t.comments().is_empty());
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
