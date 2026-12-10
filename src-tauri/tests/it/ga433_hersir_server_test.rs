// Linux and macOS only: the terminal tests use GA-408's Python fake of Claude Code and Codex in a pseudo-terminal.
//! GA-433 QA: the Chief's MCP server is called hersir, so Claude Code names its tools `mcp__hersir__<tool>` and its
//! prompts say "hersir – Create Task".
//!
//! - `hersir chief` on Claude Code: `--mcp-config` has only `hersir`, no `gizai`; on Codex, `-c mcp_servers.hersir.command`
//!   and `-c mcp_servers.hersir.env_vars`; the terminal's system prompt says "Hersir's tools (mcp__hersir__…)" and never
//!   "gizai tools" or `mcp__gizai__`. Hersir's tools work through that server on both.
//! - The GA-408 hook in a marked session asks for `mcp__hersir__create_task`. A live `mcp__gizai__create_task` (a server of
//!   your own called gizai) is from outside Hersir: it marks the session and is never asked about as Hersir's. The
//!   look-alikes `mcp__hersir___x` and `mcp__hersir__a__x` aren't Hersir's either.
//! - A chat kept from before the rename, its tool messages named `mcp__gizai__…`: the phones' "The Chief waits for your
//!   OK" still names the cards its answers put on hold, as for `mcp__hersir__…`.
use gizai_core::chat::{self as core_chat, NewMessage};
use gizai_core::model::{AgentInput, HOLD_WAITING_FOR_OK, ProjectInput, TaskInput, TaskPatch};
use gizai_core::{projects, tasks, team};
use serde_json::json;

// ---- an old chat's held cards (any system) ----

#[test]
fn a_chat_from_before_with_mcp_gizai_tool_names_still_tells_its_held_cards_and_a_new_one_too() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let card = |title: &str| {
        let id = tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.clone(), title: title.into(), ..Default::default() }).unwrap();
        tasks::update(&st.db, &st.you_id, &id, TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Waiting for your OK".into()),
            hold_kind: Some(HOLD_WAITING_FOR_OK.into()), ..Default::default() }).unwrap();
        let t = tasks::get(&st.db, &id).unwrap();
        assert!(t.waits_for_your_ok(), "{title}");
        (id, t.identifier, t.hold_at)
    };
    let tells = |tool_names: &[&str]| {
        let thread = core_chat::create_thread(&st.db, &st.you_id, &lead, "Held cards").unwrap();
        let mut idents = vec![];
        for name in tool_names {
            let (id, identifier, at) = card(&format!("By {name}"));
            core_chat::add_message(&st.db, NewMessage { thread_id: thread.clone(), role: "tool".into(), author_id: Some(lead.clone()),
                tool_name: Some((*name).into()), tool: Some(json!({"id": format!("call-{name}"), "input": {}, "isError": false,
                    "result": json!({"on_hold": "needs_decision", "task": {"id": id, "identifier": identifier, "hold_at": at}}).to_string()})),
                ..Default::default() }).unwrap();
            idents.push(identifier);
        }
        let th = core_chat::get_thread(&st.db, &thread).unwrap();
        let msgs = core_chat::messages(&st.db, &thread).unwrap();
        (gizai_lib::notifications::waiting_for_ok(&st, &th, &msgs).map(|n| n.body), idents)
    };
    // a chat from before GA-433: its calls are mcp__gizai__…
    let (said, ids) = tells(&["mcp__gizai__create_task", "mcp__gizai__move_task", "mcp__gizai__update_task"]);
    assert_eq!(said, Some(format!("{} wait on hold for your OK", ids.join(", "))));
    // a chat since: mcp__hersir__…
    let (said, ids) = tells(&["mcp__hersir__create_task", "mcp__hersir__update_task"]);
    assert_eq!(said, Some(format!("{} wait on hold for your OK", ids.join(", "))));
    // not Hersir's: another server's create_task, a look-alike, a tool that doesn't hold
    let (said, _) = tells(&["mcp__otus__create_task", "mcp__hersirx__create_task", "mcp__gizai__comment_on_task"]);
    assert_eq!(said, None);
}

// ---- the Chief in the terminal (Linux and macOS) ----

#[cfg(unix)]
mod terminal {
    use gizai_lib::chief_terminal::{self, Opened};
    use serde_json::{Value, json};

    use super::super::ga408_chief_terminal_hook_test::{CODEX, T, after, create, ran, reason, setup};

    async fn open(t: &T, runs_on: Option<&str>) -> Opened {
        let (st, r) = (t.st.clone(), runs_on.map(String::from));
        tokio::task::spawn_blocking(move || chief_terminal::open(&st, 120, 40, r.as_deref(), false)).await.unwrap().unwrap()
    }

    fn argv(start: &Value) -> Vec<String> {
        serde_json::from_value(start["argv"].clone()).unwrap()
    }

    /// No word of the old name for Hersir's tools: "gizai tools", "the `gizai` tools" or mcp__gizai__.
    fn assert_no_gizai_tools(prompt: &str) {
        let lower = prompt.to_lowercase();
        assert!(!lower.contains("gizai tools") && !lower.contains("gizai` tools") && !prompt.contains("mcp__gizai"), "{prompt}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_claude_code_the_mcp_config_has_only_hersir_and_the_prompt_says_hersirs_tools() {
        let t = setup().await;
        let o = open(&t, None).await;
        let start = t.started(1).await;
        let config = after(&start["argv"], "--mcp-config").expect("--mcp-config");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        let servers = v["mcpServers"].as_object().unwrap();
        assert_eq!(servers.keys().collect::<Vec<_>>(), ["hersir"], "{v}");
        assert!(servers["hersir"]["command"].as_str().is_some_and(|c| c.contains("hersir-mcp")), "{v}");
        assert!(servers["hersir"]["env"]["HERSIR_TOKEN"].as_str().is_some_and(|k| !k.is_empty()), "{v}");
        assert!(!std::fs::read_to_string(&config).unwrap().contains("gizai\""), "no gizai server: {v}");
        let prompt = after(&start["argv"], "--append-system-prompt").expect("--append-system-prompt");
        assert!(prompt.contains("Each call of Hersir's tools (mcp__hersir__…) that acts isn't run"), "{prompt}");
        assert_no_gizai_tools(&prompt);
        // Hersir's tools answer through it, by their new names
        let u = t.using(&o.id, true, "mcp__hersir__list_tasks", json!({})).await;
        assert!(ran(&u.answer), "{}", u.answer);
        let u = t.using(&o.id, true, "mcp__hersir__create_task", create("Through hersir")).await;
        assert_eq!(u.decision, None, "an unmarked session runs it at once");
        assert!(ran(&u.answer), "{}", u.answer);
        assert_eq!(t.titled("Through hersir"), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_codex_the_settings_name_the_server_hersir_and_its_tools_work() {
        let t = setup().await;
        let o = open(&t, Some(CODEX)).await;
        let start = t.started(1).await;
        let args = argv(&start);
        let settings: Vec<&String> = args.iter().enumerate().filter(|(i, _)| *i > 0 && args[i - 1] == "-c").map(|(_, a)| a).collect();
        assert!(settings.iter().any(|s| s.starts_with("mcp_servers.hersir.command=") && s.contains("hersir-mcp")), "{settings:?}");
        assert!(settings.contains(&&"mcp_servers.hersir.env_vars=[\"HERSIR_SOCKET\",\"HERSIR_TOKEN\"]".to_string()), "{settings:?}");
        assert!(!args.iter().any(|a| a.contains("mcp_servers.gizai")), "{args:?}");
        let instructions = settings.iter().find(|s| s.starts_with("developer_instructions=")).expect("developer_instructions");
        let prompt: String = serde_json::from_str(&instructions["developer_instructions=".len()..]).unwrap();
        assert!(prompt.contains("Hersir's tools (mcp__hersir__…)"), "{prompt}");
        assert_no_gizai_tools(&prompt);
        let a = t.direct(&o.id, "list_tasks", json!({})).await;
        assert!(ran(&a), "the shim starts from mcp_servers.hersir.*: {a}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_live_mcp_gizai_tool_is_from_outside_hersir_it_marks_the_session_and_then_hersirs_acting_tools_ask() {
        let t = setup().await;
        let o = open(&t, None).await;
        t.started(1).await;
        let thread = o.thread_id.clone();
        // a server of your own called gizai: the hook decides nothing for it, as for any outside tool, and it marks
        let u = t.using(&o.id, true, "mcp__gizai__create_task", create("Your gizai server")).await;
        assert_eq!(u.decision, None, "never asked about as one of Hersir's tools");
        let notes = t.outside_notes(&thread);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("gizai"), "{notes:?}");
        assert_eq!(t.titled("Your gizai server"), 0, "Hersir didn't run it");
        // the marked session: Hersir's own create_task asks, with that tool as the reason
        let u = t.using(&o.id, false, "mcp__hersir__create_task", create("Asked")).await;
        assert_eq!(u.decision.as_deref(), Some("ask"));
        assert!(u.reason.as_deref().is_some_and(|r| r.contains("gizai") && r.ends_with("OK this call yourself.")), "{:?}", u.reason);
        assert!(!u.ran);
        assert_eq!(t.titled("Asked"), 0);
        // its reading tools still run without a prompt
        let u = t.using(&o.id, true, "mcp__hersir__list_tasks", json!({})).await;
        assert_eq!(u.decision, None);
        assert!(ran(&u.answer));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn look_alikes_of_hersirs_tools_are_not_hersirs_they_mark_and_are_never_asked_about() {
        let t = setup().await;
        let o = open(&t, None).await;
        t.started(1).await;
        let thread = o.thread_id.clone();
        for tool in ["mcp__hersir___x", "mcp__hersir__a__x"] {
            let u = t.using(&o.id, true, tool, json!({})).await;
            assert_eq!(u.decision, None, "{tool}: no ask, as it isn't one of Hersir's acting tools");
        }
        let notes = t.outside_notes(&thread);
        assert_eq!(notes.len(), 1, "the first one marks the session, the second adds no note: {notes:?}");
        let u = t.using(&o.id, true, "mcp__hersir__create_task", create("After a look-alike")).await;
        assert_eq!(u.decision.as_deref(), Some("ask"), "the session is marked");
        assert!(u.reason.as_deref().is_some_and(|r| r.ends_with("OK this call yourself.") && r != reason("fetching a web page")), "{:?}", u.reason);
        assert!(ran(&u.answer), "you said yes: {}", u.answer);
    }
}
