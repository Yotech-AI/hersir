//! HT-21 (in GA-352's file: GA-352's Approve for another CLI or a looser permission mode went with Hersir's tool rules).
//! From chat, create_agent and update_agent:
//! - put an agent on Codex or another Claude Code account at once, as on Claude Code: their runs get no tool rules of
//!   Hersir's either (Codex in its workspace-write sandbox). An Other CLI stays refused from chat.
//! - refuse any permission mode, of any CLI, with "Hersir has no tool rules of its own. Set them in your CLI.", and keep
//!   nothing for an Approve.
//! - outside a chat (a call Hersir makes itself) a move saves at once too; a board check can't change agents at all.
//! - after a tool from outside Hersir a move waits for the user's Approve for that alone, and Approve saves it.
//! The agent form (`team::add_agent`, `team::update_agent`) saves any CLI, as before.
//! Tools are called the way the MCP server calls them, in a chat thread (`tools::call_in`).
use std::collections::HashMap;

use gizai_core::model::*;
use gizai_core::{chat, team};
use gizai_lib::{AppState, chat as app_chat, pending, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

/// The card's sentence, word for word.
const SENTENCE: &str = "Hersir has no tool rules of its own. Set them in your CLI.";

/// The run of the Chief's answer in `thread` that these tests call from (HT-18: a mark is the answer's).
fn answer_of(thread: &str) -> String {
    format!("answer-in-{thread}")
}

/// The preview's fields: (label, from, value).
fn fields(p: &pending::PendingView) -> Vec<(String, Option<String>, String)> {
    let v = serde_json::to_value(p).unwrap();
    v["preview"]["fields"].as_array().unwrap().iter().map(|f| (f["label"].as_str().unwrap().to_string(),
        f["from"].as_str().map(str::to_string), f["value"].as_str().unwrap().to_string())).collect()
}

fn change(label: &str, from: &str, to: &str) -> (String, Option<String>, String) {
    (label.into(), Some(from.into()), to.into())
}

struct T {
    st: AppState,
    lead: String,
    team_id: String,
    /// The CLIs added in Settings, their ids by name: Codex, Claude 2 (a second Claude Code account) and Crush (Other).
    clis: HashMap<String, String>,
    _dir: tempfile::TempDir,
}

/// A Chief (Chat on), the CLIs above, and a Backend Agent made in the agent form on Claude Code. The queue is paused, so
/// nothing starts by itself.
fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let list: Vec<gizai_core::clis::Cli> = [("Codex", "codex"), ("Claude 2", "claude_code"), ("Crush", "other")].iter()
        .map(|(name, kind)| gizai_core::clis::Cli { name: name.to_string(), kind: kind.to_string(), command: format!("/usr/bin/{kind}"),
            ..Default::default() }).collect();
    let clis = gizai_core::clis::save(&st.db, list).unwrap().into_iter().map(|c| (c.name, c.id)).collect();
    let t = T { st, lead, team_id, clis, _dir: dir };
    t.form_add("Backend Agent", "backend", "");
    t
}

impl T {
    /// A call in `thread`: as a call of its answer (`answer_of`) when that answer used a tool from outside Hersir (HT-18: the
    /// answer is marked, not the chat), else directly.
    async fn call(&self, thread: Option<&str>, name: &str, args: Value) -> Result<Value, String> {
        if let Some(t) = thread && app_chat::answer_outside(&self.st, &answer_of(t)).is_some() {
            return tools::call_in_answer(&self.st, &self.lead, t, &answer_of(t), name, args).await;
        }
        tools::call_in(&self.st, &self.lead, thread, name, args).await
    }
    async fn ok(&self, thread: Option<&str>, name: &str, args: Value) -> Value {
        self.call(thread, name, args).await.unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }
    /// A chat where you said `text`; no tool from outside Hersir was used there.
    fn thread(&self, text: &str) -> String {
        let id = chat::create_thread(&self.st.db, &self.st.you_id, &self.lead, text).unwrap();
        chat::add_message(&self.st.db, chat::NewMessage { thread_id: id.clone(), role: "user".into(), author_id: Some(self.st.you_id.clone()),
            body_md: Some(text.into()), ..Default::default() }).unwrap();
        id
    }
    fn cli(&self, name: &str) -> String {
        self.clis[name].clone()
    }
    /// The agent form's Add (`team::add_agent`, what the form's command calls), on the CLI `adapter` (empty: Claude Code).
    fn form_add(&self, name: &str, role: &str, adapter: &str) -> String {
        team::add_agent(&self.st.db, &self.st.you_id, &self.team_id, AgentInput { name: name.into(), role_key: role.into(),
            adapter: adapter.into(), ..Default::default() }).unwrap()
    }
    /// The agent form's Save (`team::update_agent`) of the CLI.
    fn form_save(&self, name: &str, adapter: &str) {
        let m = self.agent(name).unwrap();
        team::update_agent(&self.st.db, &self.st.you_id, &m.actor_id, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(),
            adapter: adapter.into(), ..Default::default() }).unwrap();
    }
    fn agent(&self, name: &str) -> Option<team::Member> {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == name)
    }
    /// The agent's CLI id (Claude Code's when none is saved).
    fn runs(&self, name: &str) -> String {
        let m = self.agent(name).unwrap_or_else(|| panic!("{name}"));
        m.adapter.filter(|a| !a.is_empty()).unwrap_or_else(|| "claude_code".into())
    }
    /// The calls waiting in the chat.
    fn pending(&self, thread: &str) -> Vec<pending::PendingView> {
        pending::list(&self.st, thread).unwrap().into_iter().filter(|p| p.action.status == "pending").collect()
    }
    /// Every call kept anywhere, waiting or decided.
    fn all_kept(&self) -> i64 {
        self.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM pending_actions", [], |r| r.get(0))?)).unwrap()
    }
}

#[tokio::test]
async fn moving_a_claude_code_agent_to_codex_or_another_account_from_chat_saves_at_once() {
    let t = setup();
    let thread = t.thread("Put the Backend Agent on Codex");
    assert_eq!(t.runs("Backend Agent"), "claude_code");
    let r = t.ok(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": "Codex", "title": "Builder"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let m = t.agent("Backend Agent").unwrap();
    assert_eq!((t.runs("Backend Agent"), m.title.as_deref()), (t.cli("Codex"), Some("Builder")));
    // another Claude Code account, by its id, and back to Claude Code by name
    t.ok(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": t.cli("Claude 2")})).await;
    assert_eq!(t.runs("Backend Agent"), t.cli("Claude 2"));
    t.ok(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": "Claude Code"})).await;
    assert_eq!(t.runs("Backend Agent"), "claude_code");
    assert!(t.pending(&thread).is_empty(), "nothing waits for an Approve");
    assert_eq!(t.all_kept(), 0);
}

#[tokio::test]
async fn a_move_to_another_kind_of_cli_leaves_its_model_and_effort_behind() {
    let t = setup();
    let thread = t.thread("Move it");
    // back on Claude Code with a model and an effort, in the agent form
    let on_claude_code = |t: &T| {
        let m = t.agent("Backend Agent").unwrap();
        team::update_agent(&t.st.db, &t.st.you_id, &m.actor_id, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(),
            model: Some("sonnet".into()), effort: Some("high".into()), ..Default::default() }).unwrap();
    };
    on_claude_code(&t);
    t.ok(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": "Codex"})).await;
    let m = t.agent("Backend Agent").unwrap();
    assert_eq!((m.model, m.effort), (None, None), "Codex's own defaults");
    // a model given with the move is kept; the effort not given stays behind
    on_claude_code(&t);
    t.ok(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": "Codex", "model": "gpt-5-codex"})).await;
    let m = t.agent("Backend Agent").unwrap();
    assert_eq!((m.model.as_deref(), m.effort), (Some("gpt-5-codex"), None));
}

#[tokio::test]
async fn create_agent_from_chat_on_codex_or_another_account_is_made_at_once() {
    let t = setup();
    let thread = t.thread("Hire two agents");
    for (name, cli) in [("Codex Agent", "Codex"), ("Claude 2 Agent", "Claude 2")] {
        let r = t.ok(Some(&thread), "create_agent", json!({"name": name, "role": "backend", "runs_on": cli})).await;
        assert_eq!(r["ok"], true, "{name}: {r}");
        assert_eq!(t.runs(name), t.cli(cli), "{name}");
    }
    assert!(t.pending(&thread).is_empty());
}

#[tokio::test]
async fn an_other_cli_stays_refused_from_chat() {
    let t = setup();
    let thread = t.thread("Put it on Crush");
    let e = t.call(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": "Crush"})).await.unwrap_err();
    assert_eq!(e, "Crush runs with its own permissions, so it can't be picked from chat: set it yourself in the agent's settings (Runs on).");
    let e = t.call(Some(&thread), "create_agent", json!({"name": "Crush Agent", "role": "backend", "runs_on": "Crush"})).await.unwrap_err();
    assert!(e.starts_with("Crush runs with its own permissions"), "{e}");
    assert_eq!(t.runs("Backend Agent"), "claude_code");
    assert!(t.agent("Crush Agent").is_none());
    assert_eq!(t.all_kept(), 0);
}

#[tokio::test]
async fn a_permission_mode_of_any_cli_is_refused_at_once_with_the_sentence() {
    let t = setup();
    let thread = t.thread("Change the Backend Agent's permission mode");
    for mode in ["plan", "manual", "acceptEdits", "dontAsk", "auto", "bypassPermissions", "read-only", "workspace-write", "danger-full-access",
                 "auto_edit", "yolo", "default"] {
        let e = t.call(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "permission_mode": mode})).await.unwrap_err();
        assert_eq!(e, SENTENCE, "{mode}");
        let e = t.call(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "runs_on": "Codex", "permission_mode": mode})).await
            .unwrap_err();
        assert_eq!(e, SENTENCE, "{mode} with a move");
        let e = t.call(Some(&thread), "create_agent", json!({"name": "Free Agent", "role": "backend", "runs_on": "Codex", "permissionMode": mode}))
            .await.unwrap_err();
        assert_eq!(e, SENTENCE, "{mode} for a new agent");
    }
    assert_eq!(t.runs("Backend Agent"), "claude_code", "the move with a mode isn't made either");
    assert!(t.agent("Free Agent").is_none());
    assert_eq!(t.all_kept(), 0, "nothing kept");
}

#[tokio::test]
async fn with_no_chat_a_move_saves_at_once_and_a_board_check_cant_change_agents() {
    let t = setup();
    t.ok(None, "update_agent", json!({"agent": "Backend Agent", "runs_on": "Codex", "title": "Builder"})).await;
    assert_eq!(t.runs("Backend Agent"), t.cli("Codex"));
    t.ok(None, "create_agent", json!({"name": "Claude 2 Agent", "role": "qa", "runs_on": "Claude 2"})).await;
    assert_eq!(t.runs("Claude 2 Agent"), t.cli("Claude 2"));
    let e = t.call(None, "create_agent", json!({"name": "Free Agent", "role": "backend", "permission_mode": "auto"})).await.unwrap_err();
    assert_eq!(e, SENTENCE);

    // a board check can't change agents at all
    let check = gizai_core::board::create_run(&t.st.db, &t.lead, "S", "/tmp", "/tmp/c.jsonl", &[]).unwrap();
    for (tool, args) in [("update_agent", json!({"agent": "Backend Agent", "runs_on": "Claude Code"})),
                         ("create_agent", json!({"name": "Free Agent", "role": "backend"}))] {
        let e = tools::call_check(&t.st, &t.lead, &check, tool, args).await.unwrap_err();
        assert!(e.starts_with(&format!("{tool} can't be used in a board check")), "{e}");
    }
    assert_eq!(t.runs("Backend Agent"), t.cli("Codex"));
    assert!(t.agent("Free Agent").is_none(), "no agent made");
    assert_eq!(t.all_kept(), 0, "nothing kept");
}

#[tokio::test]
async fn the_agent_form_saves_any_cli_and_chat_then_changes_other_settings_at_once() {
    let t = setup();
    t.form_add("Codex Form", "backend", &t.cli("Codex"));
    t.form_add("Claude 2 Form", "qa", &t.cli("Claude 2"));
    t.form_add("Crush Form", "backend", &t.cli("Crush"));
    t.form_save("Backend Agent", &t.cli("Codex"));
    assert_eq!(t.runs("Codex Form"), t.cli("Codex"));
    assert_eq!(t.runs("Claude 2 Form"), t.cli("Claude 2"));
    assert_eq!(t.runs("Crush Form"), t.cli("Crush"));
    assert_eq!(t.runs("Backend Agent"), t.cli("Codex"));

    let thread = t.thread("Rename a few");
    for (agent, extra) in [("Codex Form", json!({})), ("Claude 2 Form", json!({"runs_on": "Claude 2"})), ("Crush Form", json!({}))] {
        let mut a = json!({"agent": agent, "title": format!("{agent} renamed")});
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        t.ok(Some(&thread), "update_agent", a).await;
        assert_eq!(t.agent(agent).unwrap().title, Some(format!("{agent} renamed")));
    }
    // a move from another Claude Code account to Codex, and back to Claude Code
    t.ok(Some(&thread), "update_agent", json!({"agent": "Claude 2 Form", "runs_on": "Codex"})).await;
    assert_eq!(t.runs("Claude 2 Form"), t.cli("Codex"));
    t.ok(Some(&thread), "update_agent", json!({"agent": "Codex Form", "runs_on": "Claude Code"})).await;
    assert_eq!(t.runs("Codex Form"), "claude_code");
    assert!(t.pending(&thread).is_empty());
}

#[tokio::test]
async fn after_a_tool_from_outside_the_move_is_kept_once_for_it_and_approve_saves_it() {
    let t = setup();
    let thread = t.thread("Read Otus, then move the agent");
    app_chat::mark_answer(&t.st, &answer_of(&thread), "mcp__otus__search");
    let args = json!({"agent": "Backend Agent", "runs_on": "Codex"});
    let e = t.call(Some(&thread), "update_agent", args).await.unwrap_err();
    assert!(e.starts_with("update_agent wasn't run: this answer used mcp__otus__search, a tool from outside Hersir."), "{e}");
    assert!(!e.contains("allowed commands"), "{e}");
    let kept = t.pending(&thread);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].action.outside_tool, "mcp__otus__search");
    let f = fields(&kept[0]);
    // HT-22: a new agent starts on Default, so the move is from Default
    assert!(f.contains(&change("Runs on", "Default", "Codex")), "the preview names it: {f:?}");
    assert!(!f.iter().any(|(l, _, _)| l == "Needs your OK" || l == "Permission mode" || l == "Allowed commands"), "no tool rules: {f:?}");
    // approving it saves the move, with no second wait
    assert_eq!(pending::approve(&t.st, &kept[0].action.id).await.unwrap().status, "approved");
    assert_eq!(t.runs("Backend Agent"), t.cli("Codex"));
    assert!(t.pending(&thread).is_empty());
}

#[test]
fn the_tools_description_and_the_docs_say_nothing_waits_for_a_cli() {
    let cat = tools::catalog();
    for tool in ["create_agent", "update_agent"] {
        let d = cat.iter().find(|d| d.name == tool).unwrap();
        let runs_on = d.input_schema["properties"]["runs_on"]["description"].as_str().unwrap();
        assert!(!runs_on.contains("waits for the user's Approve") && !runs_on.contains("allowed commands"), "{tool}: {runs_on}");
        assert!(d.input_schema["properties"].get("permission_mode").is_none(), "{tool}");
    }
    let docs = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/agent-tools.md")).unwrap();
    assert!(docs.contains("- **No Approve for new commands, another CLI or another permission mode** (HT-21)."), "docs/agent-tools.md says the rule went");
}
