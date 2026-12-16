//! HT-100 QA: Settings → Coding CLIs (`clis::list`, `clis::save`: the commands list_clis and save_clis) and Runs on under the
//! chat's text box (`chat::clis`: chat_clis) answer what each CLI's kind can do (`can`, `gizai_agents::wire::Abilities`), in
//! the words of src/types.ts (CliCan, CliStatus, ChatCli); a CLI's status says whether you are signed in ("unknown" for now)
//! and what to type to sign in. gizai-core's list of the kinds that run the chat (`clis::chats`, `chat_problem`) says what
//! the kinds' table says. No program starts: the CLIs' commands aren't there.
use gizai_agents::kinds;
use gizai_agents::wire::Abilities;
use gizai_core::clis::{self as core_clis, Cli};
use serde_json::{Value, json};

const NO_CHAT: &str = "the chat runs on Claude Code only";

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

/// The CLIs of a test: the built-in Claude Code, a second Claude Code account, Codex and an Other CLI.
fn with_four(st: &gizai_lib::AppState) -> Vec<Cli> {
    let mut list = core_clis::list(&st.db).unwrap();
    assert_eq!(list.iter().map(|c| c.kind.as_str()).collect::<Vec<_>>(), ["claude_code"]);
    list.push(Cli { name: "Claude Work".into(), kind: "claude_code".into(), command: "/nowhere/claude-work".into(), ..Default::default() });
    list.push(Cli { name: "Codex".into(), kind: "codex".into(), command: "/nowhere/codex".into(), ..Default::default() });
    list.push(Cli { name: "Aider".into(), kind: "other".into(), command: "/nowhere/aider".into(), args: "--message {prompt}".into(),
                    ..Default::default() });
    list
}

#[test]
fn list_clis_and_save_clis_answer_what_each_kind_can_do_and_how_you_sign_in() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let saved = gizai_lib::clis::save(&st, with_four(&st)).unwrap();
    let listed = gizai_lib::clis::list(&st).unwrap();
    for statuses in [&saved, &listed] {
        assert_eq!(statuses.iter().map(|s| s.cli.name.as_str()).collect::<Vec<_>>(), ["Claude Code", "Claude Work", "Codex", "Aider"]);
        for s in statuses.iter() {
            assert_eq!(s.can, kinds::can(&s.cli.kind), "{}", s.cli.name);
            assert_eq!(s.login, "unknown", "{}: Hersir asks no CLI yet", s.cli.name);
        }
        let by = |name: &str| statuses.iter().find(|s| s.cli.name == name).unwrap();
        assert!(by("Claude Code").can.chat && by("Claude Work").can.chat && by("Claude Work").can.always_allow);
        // HT-102: Codex runs the chat on its own app server; it reports no cost in money
        assert_eq!(by("Codex").can, Abilities { chat: true, asks: true, always_allow: true, text_as_written: true, says: true,
                                                 context: true, limits: true, cost: false, models: true });
        assert_eq!(by("Aider").can, Abilities::default());
        assert_eq!(by("Claude Code").login_hint, Some("claude auth login"));
        assert_eq!(by("Claude Work").login_hint, Some("claude auth login"));
        assert_eq!(by("Codex").login_hint, Some("codex login"));
        assert_eq!(by("Aider").login_hint, None);
    }

    // as the screens get them (src/types.ts CliStatus): the CLI's own fields, and can, login and loginHint
    let codex = serde_json::to_value(listed.iter().find(|s| s.cli.kind == "codex").unwrap()).unwrap();
    assert_eq!(codex["can"], json!({"chat": true, "asks": true, "alwaysAllow": true, "textAsWritten": true, "says": true,
                                    "context": true, "limits": true, "cost": false, "models": true}));
    assert_eq!((&codex["login"], &codex["loginHint"]), (&json!("unknown"), &json!("codex login")));
    for k in ["id", "name", "kind", "command", "env", "args", "can", "login", "loginHint", "path", "problem", "chief", "agents"] {
        assert!(codex.get(k).is_some(), "{k} in {codex}");
    }
    assert!(codex.get("login_hint").is_none() && codex.get("cli").is_none(), "{codex}");
    let claude = serde_json::to_value(&listed[0]).unwrap();
    assert_eq!(keys(&claude["can"]), ["alwaysAllow", "asks", "chat", "context", "cost", "limits", "models", "says", "textAsWritten"]);
    assert!(claude["can"].as_object().unwrap().values().all(|b| *b == json!(true)), "{claude}");
    let other = serde_json::to_value(listed.iter().find(|s| s.cli.kind == "other").unwrap()).unwrap();
    assert_eq!(other["loginHint"], Value::Null, "null, not left out: {other}");
}

#[test]
fn chat_clis_answer_what_each_kind_can_do_and_why_one_cant_run_the_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    core_clis::save(&st.db, with_four(&st)).unwrap();
    let chat = gizai_lib::chat::clis(&st).unwrap();
    assert_eq!(chat.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Claude Code", "Claude Work", "Codex", "Aider"]);
    for c in &chat {
        assert_eq!(c.can, kinds::can(&c.kind), "{}", c.name);
    }
    let by = |name: &str| chat.iter().find(|c| c.name == name).unwrap();
    assert_eq!(by("Aider").problem.as_deref(), Some(NO_CHAT));
    // a Claude Code account or (HT-102) a Codex whose program isn't there: why is its own, not the kind's
    assert!(by("Claude Work").problem.as_deref().is_some_and(|p| p != NO_CHAT), "{:?}", by("Claude Work").problem);
    assert!(by("Codex").problem.as_deref().is_some_and(|p| p != NO_CHAT), "{:?}", by("Codex").problem);
    // as the screens get it (src/types.ts ChatCli)
    let v = serde_json::to_value(by("Aider")).unwrap();
    assert_eq!(keys(&v), ["can", "id", "kind", "name", "problem"]);
    assert_eq!(v["can"], serde_json::to_value(Abilities::default()).unwrap());
    assert_eq!(keys(&serde_json::to_value(by("Claude Code")).unwrap()["can"]).len(), 9);
}

/// The card's refusals that asked for a Claude Code CLI now ask the kind's abilities (`clis::chat_problem`): the Chief's
/// heartbeat and a look at an agent's question, for an agent on an Other CLI (HT-102: Codex's kind can run the chat).
#[test]
fn the_heartbeat_and_a_look_at_a_question_refuse_a_cli_whose_kind_cant_run_the_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let saved = gizai_lib::clis::save(&st, with_four(&st)).unwrap();
    let id = |name: &str| saved.iter().find(|s| s.cli.name == name).unwrap().cli.id.clone();
    let task = gizai_lib::test_task(&st, "", "backend");
    let agent = gizai_core::tasks::get(&st.db, &task).unwrap().assignee_id.unwrap();
    let on = |cli: &str| {
        let name = gizai_core::team::agent(&st.db, &agent).unwrap().name;
        gizai_core::team::update_agent(&st.db, &st.you_id, &agent, gizai_core::model::AgentInput { name, role_key: "backend".into(),
            adapter: cli.into(), ..Default::default() }).unwrap();
        gizai_core::team::agent(&st.db, &agent).unwrap()
    };
    for name in ["Aider"] {
        let m = on(&id(name));
        let e = gizai_lib::chat::question_ready(&st, &m).unwrap_err();
        assert_eq!(e, format!("{} runs on {name}: looking at a question needs a CLI that runs the chat, and {NO_CHAT}", m.name));
        let e = match gizai_lib::chat::start_heartbeat(&st, m.clone(), "Look at the board.".into(), vec![], vec![]) {
            Ok(_) => panic!("a heartbeat started on {name}"),
            Err(e) => e,
        };
        assert_eq!(e, format!("{} runs on {name}: its heartbeat needs a CLI that runs the chat, and {NO_CHAT}", m.name));
    }
    // a Claude Code account's kind can, and Codex's (HT-102): what stops it here is its program, which isn't there
    for name in ["Claude Work", "Codex"] {
        let m = on(&id(name));
        let e = gizai_lib::chat::question_ready(&st, &m).unwrap_err();
        assert!(!e.contains(NO_CHAT) && !e.contains("needs a CLI that runs the chat"), "{name}: {e}");
    }
}

#[test]
fn gizai_core_and_the_kinds_table_agree_on_which_kinds_run_the_chat() {
    for row in &kinds::ROWS {
        assert_eq!(core_clis::chats(row.key), row.can.chat, "{}", row.key);
    }
    assert!(core_clis::CHAT_KINDS.iter().all(|k| kinds::can(k).chat), "{:?}", core_clis::CHAT_KINDS);
    for key in ["claude_code", "codex", "other", "gemini", "opencode", "", " claude_code "] {
        let cli = Cli { name: "X".into(), kind: key.into(), ..Default::default() };
        assert_eq!(core_clis::chat_problem(&cli), gizai_lib::clis::chat_problem(&cli), "{key:?}");
    }
    assert_eq!(core_clis::chat_problem(&Cli { kind: "other".into(), ..Default::default() }).as_deref(), Some(NO_CHAT));
    assert_eq!(core_clis::chat_problem(&Cli { kind: "codex".into(), ..Default::default() }), None, "HT-102");
    assert_eq!(core_clis::chat_problem(&Cli { kind: "claude_code".into(), ..Default::default() }), None);
}
