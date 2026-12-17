//! HT-104 QA: Grok Build (kind `grok`), saved through save_clis as a program that starts the node fake with Grok Build's habits
//! (`FAKE_KIND=grok`: `agent stdio`, `cached_token`, Hersir's tools through `use_tool`, its `_x.ai/*` lines, a user MCP server
//! that is unavailable with `AuthRequired` on stderr, a reply with the id `skills-reload`), end to end with Hersir's own MCP
//! server. On Linux and macOS (the fake is started by a shell script, as `grok` would be). HT-101's chat flow runs on it too
//! (`ht101_acp_flow_test`, `kinds()`).
//! - The chat: Hersir's tool through `use_tool` never asks; a question shows under Waiting for you and each answer sends its
//!   option; nothing of the unavailable server shows in the chat.
//! - The heartbeat denies a question at once and closes its session.
//! - A run starts with your Claude Code setup and Grok Build's memory off; with the entry's switch on, the setup is as your
//!   settings have it. Hersir writes nothing in the scratch `~/.grok`. The switch is saved for Grok Build only.
//! - Not signed in: the row says `grok login`, and the answer and a card's hold say it too.
//! - A card's run on it ends with its HERSIR_RESULT line read.
#![cfg(unix)]
use std::time::Duration;

use gizai_core::chat;
use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{settings, tasks, team};
use serde_json::{Value, json};

use crate::ht101_acp_flow_test::{entry, git_repo, methods, setup, setup_with};

const GROK_SIGN_IN: &str = "Not signed in: run `grok login` in a terminal, then try again.";
const SETUP: [&str; 5] =
    ["GROK_CLAUDE_SKILLS_ENABLED", "GROK_CLAUDE_RULES_ENABLED", "GROK_CLAUDE_AGENTS_ENABLED", "GROK_CLAUDE_MCPS_ENABLED", "GROK_CLAUDE_HOOKS_ENABLED"];

#[tokio::test]
async fn hersirs_tool_through_use_tool_never_asks_and_the_unavailable_server_shows_nothing_in_the_chat() {
    let t = setup("grok").await;
    t.ok("What is on the board?").await;
    let msgs = chat::messages(&t.st.db, &t.main).unwrap();
    assert_eq!(msgs.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), ["user", "agent", "tool", "agent"], "{msgs:?}");
    assert_eq!(msgs[2].tool_name.as_deref(), Some("mcp__hersir__get_overview"));
    let one = t.last();
    assert_eq!(one["answers"][0]["tool"], "use_tool", "the fake asked about use_tool: {one}");
    assert!(one["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"allow-once\""), "{one}");
    assert!(gizai_lib::asks::open(&t.st).is_empty());
    let auth = one["requests"].as_array().unwrap().iter().find(|r| r["method"] == "authenticate").expect("authenticate");
    assert_eq!(auth["params"]["methodId"], "cached_token", "its kept login");
    // nothing of server-1 (unavailable, AuthRequired) nor of skills-reload in the chat
    for m in &msgs {
        let body = m.body_md.as_deref().unwrap_or_default();
        assert!(!body.contains("server-1") && !body.contains("AuthRequired") && !body.contains("skills-reload"), "{m:?}");
        assert!(m.role != "system", "no error line: {m:?}");
    }
}

#[tokio::test]
async fn a_question_from_grok_waits_for_your_answer_and_each_answer_sends_its_option() {
    let t = setup("grok").await;
    for (answer, option, said) in [("allow", "allow-once", "Bash: allowed once"), ("always", "allow-always", "Bash: allowed always"),
                                   ("deny", "reject-once", "Bash: denied")] {
        let done = t.send("Run the tests\nFAKE_ASK Bash").await;
        t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
        let a = gizai_lib::asks::open(&t.st).remove(0);
        assert_eq!(a.ask.tool, "Bash");
        assert_eq!(a.ask.suggestions.len(), 1, "Always allow is offered");
        gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        let last = t.last();
        assert!(last["answers"][0]["line"].as_str().unwrap().contains(&format!("\"optionId\":\"{option}\"")), "{answer}: {last}");
        assert!(t.answer().starts_with(said), "{answer}: {}", t.answer());
    }
}

#[tokio::test]
async fn the_heartbeat_on_grok_denies_a_question_at_once_and_closes_its_session() {
    let t = setup("grok").await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.\nFAKE_ASK Bash".into(), vec![], vec![]).unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    let call = t.last();
    assert!(call["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"reject-once\""), "denied at once: {call}");
    assert!(methods(&call).contains(&"session/close".to_string()), "{:?}", methods(&call));
}

#[tokio::test]
async fn a_run_starts_with_the_claude_code_setup_off_unless_the_entrys_switch_is_on_and_writes_nothing_in_grok_home() {
    for on in [false, true] {
        let scratch = tempfile::tempdir().unwrap();
        let home = scratch.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let t = setup_with("grok", on, &[format!("HOME={}", home.display())]).await;
        let listed = gizai_lib::clis::list(&t.st).unwrap();
        let g = listed.iter().find(|c| c.cli.id == t.cli).unwrap();
        assert_eq!(g.cli.claude_setup, on, "the switch is saved");
        t.ok("What is on the board?").await;
        let env = &t.last()["env"];
        assert_eq!(env["HOME"].as_str(), Some(home.to_str().unwrap()), "{env}");
        assert_eq!(env["GROK_MEMORY"], "0", "A7: {env}");
        for name in SETUP {
            let want = if on { Value::Null } else { json!("false") };
            assert_eq!(env[name], want, "switch {on}: {name}: {env}");
        }
        assert!(!home.join(".grok").exists(), "Hersir writes nothing in ~/.grok");
    }
}

#[tokio::test]
async fn the_switch_is_saved_for_grok_build_only_and_left_out_of_the_setting_while_off() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "grok", true, &[]));
    list.push(Cli { claude_setup: true, ..entry(dir.path(), &fake, "", false, &[]) });
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let grok = saved.iter().find(|c| c.cli.kind == "grok").unwrap();
    assert!(grok.cli.claude_setup);
    assert_eq!(grok.login_hint, Some("grok login"), "the row says grok login");
    assert!(grok.can.chat);
    assert!(!saved.iter().find(|c| c.cli.kind == "acp").unwrap().cli.claude_setup, "not for another kind");
    let raw: Value = settings::get(&st.db, "clis").unwrap().unwrap();
    let rows = raw.as_array().unwrap();
    assert_eq!(rows.iter().filter(|r| r.get("claudeSetup").is_some()).count(), 1, "{raw}");
    // off again: left out of the setting
    let list: Vec<Cli> = saved.into_iter().map(|c| Cli { claude_setup: false, ..c.cli }).collect();
    gizai_lib::clis::save(&st, list).unwrap();
    let raw: Value = settings::get(&st.db, "clis").unwrap().unwrap();
    assert!(raw.as_array().unwrap().iter().all(|r| r.get("claudeSetup").is_none()), "{raw}");
}

#[tokio::test]
async fn not_signed_in_the_answer_says_grok_login() {
    let t = setup("grok").await;
    let s = t.turn("Hi FAKE_NOT_LOGGED_IN").await;
    assert_eq!(s.status, "failed", "{s:?}");
    assert_eq!(s.error.as_deref(), Some(format!("Grok (fake): {GROK_SIGN_IN}").as_str()), "{s:?}");
}

#[tokio::test]
async fn a_cards_run_on_grok_ends_with_its_result_line_read_and_not_signed_in_holds_the_card_with_grok_login() {
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "grok", false, &[]));
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "grok").unwrap().cli.id;
    let on_grok = |task: &str| {
        let agent = tasks::get(&st.db, task).unwrap().assignee_id.unwrap();
        let name = team::agent(&st.db, &agent).unwrap().name;
        team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name, role_key: "backend".into(), adapter: cli.clone(), ..Default::default() }).unwrap();
    };
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    on_grok(&task);
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(cli.as_str()));
    assert_eq!(run.summary_md.as_deref(), Some("Done by the fake ACP CLI."));
    let call: Value = serde_json::from_str(std::fs::read_to_string(fake.join("fake-acp-calls.jsonl")).unwrap().lines().last().unwrap()).unwrap();
    assert_eq!(call["argv"], json!(["agent", "stdio"]));
    assert_eq!(call["env"]["GROK_MEMORY"], "0");
    assert_eq!(call["env"]["GROK_CLAUDE_MCPS_ENABLED"], "false");
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("HERSIR_RESULT"));
    assert!(prompt.contains(gizai_agents::prompt::GROK_SETUP), "How this run works says it is on Grok Build");

    let task3 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    on_grok(&task3);
    tasks::update(&st.db, &st.you_id, &task3, TaskPatch { description_md: Some("FAKE_NOT_LOGGED_IN".into()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task3, None, None).await.unwrap();
    assert_eq!(s.status, "failed", "{s:?}");
    assert!(s.error.as_deref().is_some_and(|e| e.contains(GROK_SIGN_IN)), "{s:?}");
    let card = tasks::get(&st.db, &task3).unwrap();
    assert!(card.hold_reason.as_deref().is_some_and(|r| r.contains("grok login")), "{:?}", card.hold_reason);
}

// ---- QA round 2: the version in Settings → Coding CLIs ----

#[tokio::test]
async fn settings_shows_grok_1x_and_2x_versions_each_accounts_own_and_both_run_the_chat() {
    // 1.x gives its version only in initialize's _meta.agentVersion; "2.x" gives agentInfo (FAKE_GROK_AGENT_INFO)
    for (lines, want) in [(vec![], "1.0.112"), (vec!["FAKE_GROK_AGENT_INFO=2.0.21".to_string()], "2.0.21")] {
        let t = setup_with("grok", false, &lines).await;
        let listed = gizai_lib::clis::list(&t.st).unwrap();
        let g = listed.iter().find(|c| c.cli.id == t.cli).unwrap();
        assert_eq!(g.version.as_deref(), Some(want), "{lines:?}");
        assert_eq!(g.problem, None);
        assert!(t.calls().is_empty(), "the version read sends initialize alone and records no turn: {:?}", t.calls());
        t.ok("What is on the board?").await;
        assert_eq!(t.calls().len(), 1, "one turn");
        assert_eq!(t.last()["requests"][0]["method"], "initialize");
    }
}

#[tokio::test]
async fn two_grok_accounts_with_lines_of_their_own_each_show_their_own_version_and_an_other_acp_entry_shows_none() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    let one = Cli { name: "Grok one".into(), ..entry(dir.path(), &fake, "grok", false, &[]) };
    let two = Cli { name: "Grok two".into(), ..entry(dir.path(), &fake, "grok", false, &["FAKE_GROK_AGENT_INFO=2.0.21".into()]) };
    assert_eq!(one.command, two.command, "the same program");
    list.extend([one, two, entry(dir.path(), &fake, "", false, &[])]);
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let version = |name: &str| saved.iter().find(|c| c.cli.name == name).unwrap().version.clone();
    assert_eq!(version("Grok one").as_deref(), Some("1.0.112"));
    assert_eq!(version("Grok two").as_deref(), Some("2.0.21"), "its own lines, its own read");
    assert_eq!(version("Fake ACP"), None, "Hersir reads no version of an Other that speaks ACP");
    // read again from the cache: the same
    let again = gizai_lib::clis::list(&st).unwrap();
    assert_eq!(again.iter().find(|c| c.cli.name == "Grok two").unwrap().version.as_deref(), Some("2.0.21"));
    assert!(!fake.join("fake-acp-calls.jsonl").exists(), "no turn was started by the version reads");
}

#[tokio::test]
async fn a_grok_program_that_doesnt_answer_initialize_shows_no_version_and_no_problem() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let bin = dir.path().join("grok");
    std::fs::write(&bin, "#!/bin/sh\nexit 3\n").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(Cli { name: "Grok (broken)".into(), kind: "grok".into(), command: bin.display().to_string(), ..Default::default() });
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let g = saved.iter().find(|c| c.cli.kind == "grok").unwrap();
    assert_eq!((g.version.as_deref(), g.problem.as_deref()), (None, None), "{g:?}");
}
