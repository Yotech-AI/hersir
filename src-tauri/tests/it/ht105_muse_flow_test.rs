//! HT-105 QA: Muse Code (kind `muse`), saved through save_clis as a program `muse` that starts the node fake with Muse Code's
//! habits (`ht101_acp_flow_test::muse_command`, FAKE_KIND=muse), end to end with Hersir's own MCP server. On Linux and macOS
//! (the fake is started by a shell script, as `muse` would be). HT-101's first chat flow runs on it too (`kinds()`). Here:
//! - A question (allow_once, allow_session, abort) shows under Waiting for you with Always allow; Allow, Always allow and Deny
//!   send allow_once, allow_session and abort. The heartbeat denies at once with abort.
//! - Not signed in: the real `muse acp`'s error, -32000 "log in to Muse before opening a session", fails the answer and holds a
//!   card with the sign-in line that says `muse`.
//! - Settings → Coding CLIs: signed in, its row says yes; with only `META_API_KEY` and no account login it says no, with
//!   `muse` to type. The check sends no prompt.
//! - A card's run on it ends with its HERSIR_RESULT line read, and How this run works says it is on Muse Code.
//! - A chat turn, the heartbeat and a card's run write nothing in the scratch `~/.config/muse` (its HOME and XDG_CONFIG_HOME).
#![cfg(unix)]
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{settings, tasks, team};
use serde_json::{Value, json};

use crate::ht101_acp_flow_test::{entry, git_repo, methods, setup_with};

const MUSE_SIGN_IN: &str = "Not signed in: run `muse` in a terminal, then try again.";

#[tokio::test]
async fn a_question_offers_always_allow_and_allow_always_allow_and_deny_send_allow_once_allow_session_and_abort() {
    let t = setup_with("muse", false, &[]).await;
    for (answer, option, said) in [("allow", "allow_once", "Bash: allowed once"), ("always", "allow_session", "Bash: allowed for the session"),
                                   ("deny", "abort", "Bash: denied")] {
        let done = t.send("Run the tests\nFAKE_ASK Bash").await;
        t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
        let a = gizai_lib::asks::open(&t.st).remove(0);
        assert_eq!((a.ask.tool.as_str(), &a.ask.input["command"]), ("Bash", &json!("npm test")));
        assert_eq!(a.ask.suggestions.len(), 1, "Always allow is offered: {:?}", a.ask.suggestions);
        let id = format!("permission:{}:{}", a.run_id, a.ask.request_id);
        let waiting = gizai_lib::waiting::waiting(&t.st).await.unwrap();
        assert!(waiting.iter().any(|w| w.id == id && w.kind == "permission"), "{id} under Waiting for you");
        gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        let last = t.last();
        assert_eq!(last["kind"], "muse");
        let line = last["answers"][0]["line"].as_str().unwrap();
        assert!(line.contains(&format!("\"optionId\":\"{option}\"")), "{answer}: {line}");
        assert!(t.answer().starts_with(said), "{answer}: {}", t.answer());
    }
}

#[tokio::test]
async fn the_heartbeat_on_muse_code_denies_a_question_at_once_with_abort() {
    let t = setup_with("muse", false, &[]).await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.\nFAKE_ASK Bash".into(), vec![], vec![]).unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    let call = t.last();
    assert!(call["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"abort\""), "denied at once: {call}");
    assert_eq!(call["instructions"], "system prompt", "the heartbeat's instructions as its system prompt: {call}");
    let m = methods(&call);
    assert!(!m.contains(&"session/close".to_string()) && !m.contains(&"session/delete".to_string()), "it offers neither: {m:?}");
}

#[tokio::test]
async fn not_signed_in_muses_own_error_fails_the_answer_with_the_line_that_says_muse() {
    // session/new answers the real muse acp's -32000 "log in to Muse before opening a session"
    let t = setup_with("muse", false, &["FAKE_NOT_LOGGED_IN=1".into(), "META_API_KEY=k".into()]).await;
    let s = t.turn("Hi").await;
    assert_eq!(s.status, "failed", "{s:?}");
    assert_eq!(s.error.as_deref(), Some(format!("Muse Code (fake): {MUSE_SIGN_IN}").as_str()), "{s:?}");
    // and from session/prompt
    let t = setup_with("muse", false, &[]).await;
    let s = t.turn("Hi FAKE_NOT_LOGGED_IN").await;
    assert_eq!(s.error.as_deref(), Some(format!("Muse Code (fake): {MUSE_SIGN_IN}").as_str()), "{s:?}");
}

// ---- Settings → Coding CLIs ----

/// Muse Code's row in Settings and its pill in the chat, for a fake `muse` with the entry's `lines`.
fn row(lines: &[&str]) -> (gizai_lib::clis::CliStatus, gizai_lib::chat::ChatCli, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "muse", false, &lines.iter().map(|l| l.to_string()).collect::<Vec<_>>()));
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let mine = saved.into_iter().find(|c| c.cli.kind == "muse").unwrap();
    let pill = gizai_lib::chat::clis(&st).unwrap().into_iter().find(|c| c.id == mine.cli.id).unwrap();
    // the check's session, if one opened, got no prompt
    let sessions: Value = std::fs::read_to_string(fake.join("fake-acp-sessions.json")).ok().and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(json!({}));
    for (id, s) in sessions.as_object().unwrap() {
        assert_eq!(s["turns"], json!([]), "{id}: no prompt");
    }
    (mine, pill, dir)
}

#[tokio::test]
async fn its_row_says_yes_when_signed_in_and_no_with_muse_to_type_with_only_meta_api_key() {
    let (yes, pill, _d) = row(&[]);
    assert_eq!((yes.login, yes.problem.as_deref()), ("yes", None), "{yes:?}");
    assert_eq!(yes.login_hint, Some("muse"));
    assert!(yes.can.chat && yes.can.asks && yes.can.always_allow, "{:?}", yes.can);
    assert_eq!(yes.version.as_deref(), Some("0.0.1"), "the fake's agentInfo, read from initialize");
    assert!(pill.can.chat);
    assert_eq!(pill.problem, None);

    let (no, pill, _d) = row(&["META_API_KEY=k", "FAKE_NOT_LOGGED_IN=1"]);
    assert_eq!(no.login, "no", "a key alone doesn't sign you in over ACP: {no:?}");
    assert_eq!(no.login_hint, Some("muse"), "what to type to sign in");
    assert_eq!(no.problem, None);
    assert!(pill.can.chat);
}

// ---- a card's run ----

#[tokio::test]
async fn a_cards_run_on_muse_code_ends_with_its_result_line_read_and_not_signed_in_holds_the_card_with_muse() {
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "muse", false, &[]));
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "muse").unwrap().cli.id;
    let on_muse = |task: &str| {
        let agent = tasks::get(&st.db, task).unwrap().assignee_id.unwrap();
        let name = team::agent(&st.db, &agent).unwrap().name;
        team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name, role_key: "backend".into(), adapter: cli.clone(), ..Default::default() }).unwrap();
    };
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    on_muse(&task);
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(cli.as_str()));
    assert_eq!(run.summary_md.as_deref(), Some("Done by the fake ACP CLI."));
    let call: Value = serde_json::from_str(std::fs::read_to_string(fake.join("fake-acp-calls.jsonl")).unwrap().lines().last().unwrap()).unwrap();
    assert_eq!((call["argv"].clone(), call["kind"].clone()), (json!(["acp"]), json!("muse")), "muse acp");
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("HERSIR_RESULT"));
    assert!(prompt.contains(gizai_agents::prompt::MUSE_SETUP), "How this run works says it is on Muse Code");
    assert_eq!(call["mcp"], json!([]), "a card's run gets no MCP server of Hersir's");

    let task3 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    on_muse(&task3);
    tasks::update(&st.db, &st.you_id, &task3, TaskPatch { description_md: Some("FAKE_NOT_LOGGED_IN".into()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task3, None, None).await.unwrap();
    assert_eq!(s.status, "failed", "{s:?}");
    assert!(s.error.as_deref().is_some_and(|e| e.contains(MUSE_SIGN_IN)), "{s:?}");
    let card = tasks::get(&st.db, &task3).unwrap();
    assert!(card.hold_reason.as_deref().is_some_and(|r| r.contains("`muse`")), "{:?}", card.hold_reason);
}

// ---- ~/.config/muse ----

/// Every file under `dir`, by its path in it, with its bytes.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.insert(format!("{}/", p.strip_prefix(dir).unwrap().display()), vec![]);
                todo.push(p);
            } else {
                out.insert(p.strip_prefix(dir).unwrap().display().to_string(), std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

#[tokio::test]
async fn a_chat_turn_the_heartbeat_and_a_cards_run_write_nothing_in_config_muse() {
    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join("home");
    let config = home.join(".config");
    let muse = config.join("muse");
    std::fs::create_dir_all(&muse).unwrap();
    std::fs::write(muse.join("settings.json"), "{\"mcpServers\": {}}\n").unwrap();
    std::fs::write(muse.join("auth.json"), "{}\n").unwrap();
    let before = tree(&home);

    let lines = vec![format!("HOME={}", home.display()), format!("XDG_CONFIG_HOME={}", config.display())];
    let t = setup_with("muse", false, &lines).await;
    t.ok("What is on the board?").await;
    assert_eq!(t.last()["env"]["HOME"].as_str(), Some(home.to_str().unwrap()), "the run's HOME is the scratch one");
    t.ok("Next").await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.".into(), vec![], vec![]).unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap().status, "succeeded");
    drop(t);

    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "muse", false, &lines));
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "muse").unwrap().cli.id;
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let agent = tasks::get(&st.db, &task).unwrap().assignee_id.unwrap();
    let name = team::agent(&st.db, &agent).unwrap().name;
    team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name, role_key: "backend".into(), adapter: cli, ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);

    assert_eq!(tree(&home), before, "Hersir wrote nothing in ~/.config/muse, nor anywhere else in the run's home");
}
