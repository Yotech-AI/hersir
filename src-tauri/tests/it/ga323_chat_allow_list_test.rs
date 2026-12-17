//! HT-21 (in GA-323's file: GA-323's allow list went with Hersir's tool rules). Hersir has no tool rules of its own, so
//! from chat:
//! - create_agent and update_agent with a permission mode or allowed commands (`permission_mode`, `permissionMode`,
//!   `allowed_tools`, `allowedTools`, `allowed_commands`, `disallowed_tools`, `disallowedTools`) are refused at once with
//!   "Hersir has no tool rules of its own. Set them in your CLI.", in any chat, outside one and after a tool from outside
//!   Hersir: nothing changes and nothing is kept for the user's Approve.
//! - Without one they save at once, as before; after a tool from outside Hersir they wait for Approve for that alone.
//! - A call an older Hersir kept for its new commands (`pending::NEW_COMMANDS`) still waits: Approve runs it as kept, and
//!   one with a tool rule fails with the sentence, changing nothing.
//! - get_agent shows no permission mode and no allowed commands, and the tools' schemas offer none.
//! Tools are called the way the MCP server calls them, in a chat thread (`tools::call_in`).
use gizai_core::model::*;
use gizai_core::{chat, team};
use gizai_lib::{AppState, chat as app_chat, pending, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

/// The card's sentence, word for word.
const SENTENCE: &str = "Hersir has no tool rules of its own. Set them in your CLI.";

/// Every argument that would be a tool rule, each with a value the old rules took.
fn rules() -> Vec<(&'static str, Value)> {
    vec![("permission_mode", json!("plan")), ("permissionMode", json!("acceptEdits")), ("allowed_tools", json!(["Bash(git status:*)"])),
         ("allowedTools", json!(["Bash(ls:*)"])), ("allowed_commands", json!(["Bash(awk:*)"])), ("disallowed_tools", json!(["Bash(rm:*)"])),
         ("disallowedTools", json!(["WebFetch"])), ("allowed_tools", json!([])), ("permission_mode", json!(""))]
}

/// The run of the Chief's answer in `thread` that these tests call from (HT-18: a mark is the answer's).
fn answer_of(thread: &str) -> String {
    format!("answer-in-{thread}")
}

struct T {
    st: AppState,
    lead: String,
    _dir: tempfile::TempDir,
}

/// A Chief (Chat on) and a Backend Agent made in the agent form. The queue is paused, so nothing starts by itself.
fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() })
        .unwrap();
    T { st, lead, _dir: dir }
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
    fn agent(&self, name: &str) -> Option<team::Member> {
        team::all_agents(&self.st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == name)
    }
    fn backend(&self) -> team::Member {
        self.agent("Backend Agent").unwrap()
    }
    /// The calls waiting in the chat.
    fn pending(&self, thread: &str) -> Vec<pending::PendingView> {
        pending::list(&self.st, thread).unwrap().into_iter().filter(|p| p.action.status == "pending").collect()
    }
    /// Every call kept anywhere, waiting or decided.
    fn all_kept(&self) -> i64 {
        self.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM pending_actions", [], |r| r.get(0))?)).unwrap()
    }
    /// The agent's permission mode and allowed commands as the database has them (the columns stay, HT-21 reads neither).
    fn saved_rules(&self, id: &str) -> (Option<String>, Option<String>) {
        self.st.db.read(|c| Ok(c.query_row("SELECT permission_mode, allowed_tools_json FROM agent_configs WHERE actor_id=?1", [id],
            |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap()
    }
    /// A call an older Hersir kept for the user's Approve in `thread` because it gave an agent new commands (GA-323).
    fn kept_by_an_older_hersir(&self, thread: &str, tool: &str, args: Value) -> String {
        gizai_core::pending::keep(&self.st.db, gizai_core::pending::NewPending { thread_id: thread.into(), actor_id: self.lead.clone(),
            tool: tool.into(), args, outside_tool: gizai_core::pending::NEW_COMMANDS.into(), ..Default::default() }).unwrap().id
    }
}

#[test]
fn the_sentence_is_the_cards() {
    assert_eq!(team::NO_TOOL_RULES, SENTENCE);
}

#[tokio::test]
async fn a_tool_rule_from_chat_is_refused_at_once_with_the_sentence_and_nothing_changes_or_waits() {
    let t = setup();
    let thread = t.thread("Give the Backend Agent what it needs");
    let id = t.backend().actor_id;
    let saved = t.saved_rules(&id);
    for (key, value) in rules() {
        let mut update = json!({"agent": "Backend Agent", "title": "Builder"});
        update[key] = value.clone();
        let e = t.call(Some(&thread), "update_agent", update).await.expect_err("update_agent is refused");
        assert_eq!(e, SENTENCE, "update_agent {key} {value}");
        let mut create = json!({"name": "New Agent", "role": "backend"});
        create[key] = value.clone();
        let e = t.call(Some(&thread), "create_agent", create).await.expect_err("create_agent is refused");
        assert_eq!(e, SENTENCE, "create_agent {key} {value}");
    }
    assert_eq!(t.backend().title, None, "the whole call isn't run");
    assert!(t.agent("New Agent").is_none(), "no agent made");
    assert_eq!(t.saved_rules(&id), saved, "its saved columns are as they were");
    assert!(t.pending(&thread).is_empty());
    assert_eq!(t.all_kept(), 0, "nothing kept for an Approve");
}

#[tokio::test]
async fn the_sentence_comes_before_any_other_refusal_and_outside_a_chat_too() {
    let t = setup();
    let thread = t.thread("Change the Backend Agent");
    // with a setting that is refused too, the tool rule is named: it could never work
    let e = t.call(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "cards_at_once": 99, "allowed_tools": ["Bash(awk:*)"]})).await
        .unwrap_err();
    assert_eq!(e, SENTENCE);
    let e = t.call(Some(&thread), "create_agent", json!({"name": "Late Agent", "role": "backend", "board_check_minutes": 2,
        "permission_mode": "auto"})).await.unwrap_err();
    assert_eq!(e, SENTENCE);
    // a shell, which GA-262 refused as an allowed command, is a tool rule like any other
    let e = t.call(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(bash:*)"]})).await.unwrap_err();
    assert_eq!(e, SENTENCE);
    // a call Hersir makes itself, outside a chat
    let e = t.call(None, "update_agent", json!({"agent": "Backend Agent", "title": "Builder", "allowed_tools": ["Bash(awk:*)"]})).await.unwrap_err();
    assert_eq!(e, SENTENCE);
    let e = t.call(None, "create_agent", json!({"name": "New Agent", "role": "backend", "allowedTools": ["Bash(awk:*)", "Bash(ssh:*)"]})).await
        .unwrap_err();
    assert_eq!(e, SENTENCE);
    assert_eq!(t.backend().title, None);
    assert!(t.agent("New Agent").is_none() && t.agent("Late Agent").is_none());
    assert_eq!(t.all_kept(), 0);
}

#[tokio::test]
async fn after_a_tool_from_outside_a_tool_rule_is_refused_at_once_and_not_kept() {
    let t = setup();
    let thread = t.thread("Read Otus, then give it commands");
    app_chat::mark_answer(&t.st, &answer_of(&thread), "mcp__otus__search");
    for (key, value) in rules() {
        let mut update = json!({"agent": "Backend Agent", "title": "Builder"});
        update[key] = value.clone();
        assert_eq!(t.call(Some(&thread), "update_agent", update).await.unwrap_err(), SENTENCE, "update_agent {key} {value}");
        let mut create = json!({"name": "New Agent", "role": "backend"});
        create[key] = value.clone();
        assert_eq!(t.call(Some(&thread), "create_agent", create).await.unwrap_err(), SENTENCE, "create_agent {key} {value}");
    }
    assert_eq!(t.all_kept(), 0, "nothing waits for an Approve that could never work");
    // without one, the call waits for the tool from outside alone; approving it saves it
    let e = t.call(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "title": "Builder"})).await.unwrap_err();
    assert!(e.starts_with("update_agent wasn't run: this answer used mcp__otus__search, a tool from outside Hersir."), "{e}");
    let kept = t.pending(&thread);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].action.outside_tool, "mcp__otus__search");
    assert_eq!(pending::approve(&t.st, &kept[0].action.id).await.unwrap().status, "approved");
    assert_eq!(t.backend().title.as_deref(), Some("Builder"));
}

#[tokio::test]
async fn without_a_tool_rule_create_agent_and_update_agent_save_at_once() {
    let t = setup();
    let thread = t.thread("Hire a few agents");
    for (name, role) in [("Backend Agent 2", "backend"), ("QA Agent", " QA "), ("DevOps Agent", "devops"), ("Docs Agent", "docs")] {
        let r = t.ok(Some(&thread), "create_agent", json!({"name": name, "role": role})).await;
        assert_eq!(r["ok"], true, "{name}: {r}");
        assert!(t.agent(name).is_some(), "{name}");
    }
    // null is as left out
    t.ok(Some(&thread), "update_agent", json!({"agent": "Backend Agent", "title": "Builder", "allowed_tools": null, "permission_mode": null})).await;
    assert_eq!(t.backend().title.as_deref(), Some("Builder"));
    assert!(t.pending(&thread).is_empty(), "nothing waits");
    // a new agent gets no permission mode and no allowed commands
    let qa = t.agent("QA Agent").unwrap().actor_id;
    let (mode, tools) = t.saved_rules(&qa);
    // none written: the column keeps its default (0001_init.sql's 'ask'), which nothing reads
    assert!(matches!(mode.as_deref(), None | Some("") | Some("ask")), "{mode:?}");
    assert!(matches!(tools.as_deref(), None | Some("") | Some("[]")), "{tools:?}");
}

#[tokio::test]
async fn approving_a_call_an_older_hersir_kept_for_new_commands_fails_with_the_sentence_and_changes_nothing() {
    let t = setup();
    let thread = t.thread("Give it awk");
    let update = t.kept_by_an_older_hersir(&thread, "update_agent",
        json!({"agent": "Backend Agent", "title": "Builder", "allowed_tools": ["Bash(git status:*)", "Bash(awk:*)"]}));
    let create = t.kept_by_an_older_hersir(&thread, "create_agent", json!({"name": "New Agent", "role": "backend", "permission_mode": "auto"}));
    assert_eq!(t.pending(&thread).len(), 2, "both still wait under Waiting for you");
    let id = t.backend().actor_id;
    let saved = t.saved_rules(&id);

    let done = pending::approve(&t.st, &update).await.unwrap();
    assert_eq!(done.status, "failed");
    assert!(done.result_md.as_deref().is_some_and(|r| r.ends_with(&format!("It failed: {}", SENTENCE.trim_end_matches('.')))), "{:?}", done.result_md);
    let done = pending::approve(&t.st, &create).await.unwrap();
    assert_eq!(done.status, "failed");
    assert!(done.result_md.as_deref().is_some_and(|r| r.ends_with(&format!("It failed: {}", SENTENCE.trim_end_matches('.')))), "{:?}", done.result_md);
    assert_eq!((t.backend().title, t.saved_rules(&id)), (None, saved), "nothing changed");
    assert!(t.agent("New Agent").is_none());
    assert!(t.pending(&thread).is_empty());

    // one without a tool rule runs as kept
    let plain = t.kept_by_an_older_hersir(&thread, "update_agent", json!({"agent": "Backend Agent", "title": "Builder"}));
    assert_eq!(pending::approve(&t.st, &plain).await.unwrap().status, "approved");
    assert_eq!(t.backend().title.as_deref(), Some("Builder"));
}

#[tokio::test]
async fn discard_of_an_older_kept_call_changes_nothing_and_the_chiefs_next_answer_hears_it() {
    let t = setup();
    let thread = t.thread("Give it awk");
    let id = t.kept_by_an_older_hersir(&thread, "update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(awk:*)"]}));
    assert_eq!(pending::discard(&t.st, &id).unwrap().status, "discarded");
    assert!(t.pending(&thread).is_empty());
    let heard = pending::for_turn(&t.st, &thread);
    assert_eq!(heard.ids, [id]);
    assert!(heard.line.contains("(your update_agent call)]") && !heard.line.contains("outside Hersir"), "{}", heard.line);
}

#[tokio::test]
async fn get_agent_shows_no_permission_mode_and_no_allowed_commands() {
    let t = setup();
    // an agent saved before HT-21, with both columns set
    let id = t.backend().actor_id;
    t.st.db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET permission_mode='bypassPermissions', allowed_tools_json='[\"Bash(*)\"]' WHERE actor_id=?1", [&id])?;
        Ok(())
    }).unwrap();
    let a = t.ok(None, "get_agent", json!({"agent": "Backend Agent"})).await;
    let agent = a.get("agent").unwrap_or(&a);
    let text = agent.to_string();
    for key in ["permission_mode", "permissionMode", "allowed_tools", "allowedTools"] {
        assert!(agent.get(key).is_none(), "{key}: {agent}");
    }
    assert!(!text.contains("bypassPermissions") && !text.contains("Bash(*)"), "{text}");
    assert_eq!(agent["name"], "Backend Agent", "{agent}");
}

#[test]
fn the_tools_schemas_offer_no_tool_rules_and_say_why() {
    let cat = tools::catalog();
    for tool in ["create_agent", "update_agent"] {
        let d = cat.iter().find(|d| d.name == tool).unwrap();
        for key in ["permission_mode", "permissionMode", "allowed_tools", "allowedTools", "allowed_commands", "disallowed_tools"] {
            assert!(d.input_schema["properties"].get(key).is_none(), "{tool}: {key}");
        }
        assert!(d.description.contains("Hersir has no tool rules of its own"), "{tool}: {}", d.description);
    }
    let docs = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/agent-tools.md")).unwrap();
    assert!(docs.contains(&format!("\"{SENTENCE}\"")), "docs/agent-tools.md quotes the sentence");
    assert!(!docs.contains("(`seed::CHAT_MAY_ADD`)"), "no allow list in the docs");
}
