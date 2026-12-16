//! HT-107 QA: Antigravity (kind `antigravity`), saved through save_clis as a program `agy` that starts the node fake with
//! Antigravity's habits (`ht101_acp_flow_test::agy_command`), end to end with Hersir's own MCP server. On Linux and macOS (the
//! fake is started by a shell script, as `agy` would be). HT-101's chat flows run on it too (`ht101_acp_flow_test`, `kinds()`),
//! without Antigravity's `_meta` (the instructions in front of the first prompt). Here, with FAKE_AGY_META=1, it answers as
//! Antigravity 1.5.32 did in Jefsev's recording (the card's notes; the recording itself wasn't given to the card):
//! - The chat: the Chief's instructions go in the session's `_meta.antigravity.systemPrompt.append`, not in the prompt; Hersir's
//!   server is named in `eagerMcpServers`; its tools as `mcp_hersir_<tool>`, or through `call_mcp_tool` when it loads them
//!   lazily, run with no question shown; the next message resumes the session with the prompt alone.
//! - A question (a string id, allow and deny alone) shows under Waiting for you with no Always allow; Allow, Always allow and
//!   Deny each send their option. The heartbeat denies at once.
//! - Each answer counts the tokens of its `_meta.antigravity.turnUsage`.
//! - A run writes nothing in the scratch `~/.gemini` (its HOME): the tree is as it was.
//! - Settings → Coding CLIs: `agy login --status` exit 0 is signed in, 1 not; without a keyring the row and the chat's pill say
//!   what `agy` said. Not signed in: the answer and a card's hold say `agy login`.
//! - A card's run on it ends with its HERSIR_RESULT line read, and How this run works says it is on Antigravity.
#![cfg(unix)]
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, runs as core_runs, settings, tasks, team};
use serde_json::{Value, json};

use crate::ht101_acp_flow_test::{entry, git_repo, methods, request, setup_with};

const AGY_SIGN_IN: &str = "Not signed in: run `agy login` in a terminal, then try again.";
const META: &str = "FAKE_AGY_META=1";

fn meta(more: &[&str]) -> Vec<String> {
    std::iter::once(META).chain(more.iter().copied()).map(String::from).collect()
}

#[tokio::test]
async fn the_chiefs_instructions_go_in_the_sessions_meta_hersirs_tool_never_asks_and_the_next_message_resumes() {
    let t = setup_with("antigravity", false, &meta(&[])).await;
    t.ok("What is on the board?").await;
    let msgs = chat::messages(&t.st.db, &t.main).unwrap();
    assert_eq!(msgs.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), ["user", "agent", "tool", "agent"], "{msgs:?}");
    assert_eq!(msgs[2].tool_name.as_deref(), Some("mcp__hersir__get_overview"), "as Hersir names it");
    assert!(t.answer().starts_with("Here is the overview."), "{}", t.answer());
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    let one = t.last();
    assert_eq!(one["argv"], json!(["acp"]), "agy acp");
    assert_eq!(one["kind"], "antigravity");
    assert_eq!(one["instructions"], "_meta", "{one}");
    let instructions = one["metaPrompt"].as_str().unwrap().to_string();
    assert!(instructions.contains("Chief"), "{instructions}");
    let new = request(&one, "session/new");
    assert!(new.get("systemPrompt").is_none(), "not ACP's own systemPrompt: {new}");
    let first_line = instructions.lines().next().unwrap().to_string();
    let prompt = one["prompts"][0].as_str().unwrap();
    assert!(!prompt.contains(&first_line), "not in the prompt as well: {prompt}");
    assert!(prompt.ends_with("What is on the board?"), "{prompt}");
    assert_eq!(one["eager"], json!(["hersir"]), "Hersir's tools are loaded from the start");
    assert_eq!(one["mcp"], json!(["hersir"]));
    assert_eq!(one["answers"][0]["tool"], "mcp_hersir_get_overview", "{one}");
    let line = one["answers"][0]["line"].as_str().unwrap();
    assert!(line.contains("\"optionId\":\"allow\"") && line.contains("\"id\":\"1\""), "allowed, by its string id: {line}");
    for m in &msgs {
        assert!(m.role != "system", "no error line: {m:?}");
    }

    let session = t.session().expect("the session is kept");
    t.ok("And now?").await;
    let two = t.last();
    let m = methods(&two);
    assert!(m.contains(&"session/resume".to_string()) && !m.contains(&"session/new".to_string()), "{m:?}");
    assert_eq!(request(&two, "session/resume")["sessionId"].as_str(), Some(session.as_str()));
    assert_eq!(two["prompts"][0].as_str().map(|p| p.contains(&first_line)), Some(false), "the prompt alone: {}", two["prompts"][0]);
    assert!(two["prompts"][0].as_str().unwrap().ends_with("And now?"));
    assert_eq!(t.session().as_deref(), Some(session.as_str()));
}

#[tokio::test]
async fn hersirs_tool_through_call_mcp_tool_never_asks_either() {
    let t = setup_with("antigravity", false, &meta(&["FAKE_AGY_LAZY=1"])).await;
    t.ok("What is on the board?").await;
    let one = t.last();
    assert_eq!(one["answers"][0]["tool"], "call_mcp_tool", "{one}");
    assert!(one["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"allow\""), "{one}");
    let msgs = chat::messages(&t.st.db, &t.main).unwrap();
    assert_eq!(msgs.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), ["user", "agent", "tool", "agent"], "{msgs:?}");
    assert_eq!(msgs[2].tool_name.as_deref(), Some("mcp__hersir__get_overview"), "read as Hersir's own: {msgs:?}");
    assert!(gizai_lib::asks::open(&t.st).is_empty());
    assert!(t.answer().starts_with("Here is the overview."), "Hersir's tool answered: {}", t.answer());
}

#[tokio::test]
async fn a_question_offers_no_always_allow_and_allow_always_allow_and_deny_each_send_their_option() {
    let t = setup_with("antigravity", false, &meta(&[])).await;
    for (answer, option, said) in [("allow", "allow", "Bash: allowed once"), ("always", "allow", "Bash: allowed once"), ("deny", "deny", "Bash: denied")] {
        let done = t.send("Run the tests\nFAKE_ASK Bash").await;
        t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
        let a = gizai_lib::asks::open(&t.st).remove(0);
        assert_eq!(a.ask.tool, "Bash");
        assert!(a.ask.suggestions.is_empty(), "no Always allow is offered: {:?}", a.ask.suggestions);
        gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        let last = t.last();
        assert!(last["answers"][0]["line"].as_str().unwrap().contains(&format!("\"optionId\":\"{option}\"")), "{answer}: {last}");
        assert!(t.answer().starts_with(said), "{answer}: {}", t.answer());
    }
}

#[tokio::test]
async fn the_heartbeat_on_antigravity_denies_a_question_at_once() {
    let t = setup_with("antigravity", false, &meta(&[])).await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.\nFAKE_ASK Bash".into(), vec![], vec![]).unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    let call = t.last();
    assert!(call["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"deny\""), "denied at once: {call}");
    assert_eq!(call["instructions"], "_meta", "the heartbeat's instructions in _meta too: {call}");
}

#[tokio::test]
async fn each_answer_counts_the_tokens_of_its_meta_turn_usage() {
    let t = setup_with("antigravity", false, &meta(&[])).await;
    let own = |run_id: &str| {
        let run = core_runs::get(&t.st.db, run_id).unwrap();
        (run.input_tokens, run.output_tokens)
    };
    let totals = || {
        let th = chat::get_thread(&t.st.db, &t.main).unwrap();
        (th.input_tokens, th.output_tokens)
    };
    let one = t.ok("What is on the board?").await;
    assert_eq!(own(&one.run_id), (1_000, 100));
    assert_eq!(totals(), (1_000, 100));
    let two = t.ok("And now?").await;
    assert_eq!(own(&two.run_id), (1_000, 100), "its own turn's, not 0 and 0");
    assert_eq!(totals(), (2_000, 200));
}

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
async fn a_chat_turn_the_heartbeat_and_a_cards_run_write_nothing_in_gemini_home() {
    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join("home");
    let gemini = home.join(".gemini");
    std::fs::create_dir_all(gemini.join("antigravity")).unwrap();
    std::fs::write(gemini.join("settings.json"), "{\"mcpServers\": {}}\n").unwrap();
    std::fs::write(gemini.join("GEMINI.md"), "My own rules.\n").unwrap();
    std::fs::write(gemini.join("antigravity").join("mcp_config.json"), "{}\n").unwrap();
    let before = tree(&gemini);

    let home_line = format!("HOME={}", home.display());
    let t = setup_with("antigravity", false, &meta(&[home_line.as_str()])).await;
    t.ok("What is on the board?").await;
    assert_eq!(t.last()["env"]["HOME"].as_str(), Some(home.to_str().unwrap()), "the run's HOME is the scratch one");
    t.ok("Next").await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.".into(), vec![], vec![]).unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap().status, "succeeded");

    drop(t);

    // a card's run on an entry with the same HOME
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "antigravity", false, &meta(&[home_line.as_str()])));
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "antigravity").unwrap().cli.id;
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let agent = tasks::get(&st.db, &task).unwrap().assignee_id.unwrap();
    let name = team::agent(&st.db, &agent).unwrap().name;
    team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name, role_key: "backend".into(), adapter: cli, ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);

    assert_eq!(tree(&gemini), before, "Hersir wrote nothing in ~/.gemini");
    let top: Vec<String> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(top, [".gemini"], "nor anything else in the run's home");
}

// ---- Settings → Coding CLIs: agy login --status ----

/// Antigravity's row in Settings and its pill in the chat, for an `agy` whose `login --status` answers as `login` says.
fn row(login: Option<&str>) -> (gizai_lib::clis::CliStatus, gizai_lib::chat::ChatCli, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    let lines: Vec<String> = login.map(|l| format!("FAKE_AGY_LOGIN={l}")).into_iter().collect();
    list.push(entry(dir.path(), &fake, "antigravity", false, &lines));
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let mine = saved.into_iter().find(|c| c.cli.kind == "antigravity").unwrap();
    let pill = gizai_lib::chat::clis(&st).unwrap().into_iter().find(|c| c.id == mine.cli.id).unwrap();
    assert!(!fake.join("fake-acp-calls.jsonl").exists(), "the checks started no turn");
    (mine, pill, dir)
}

#[tokio::test]
async fn settings_reads_agy_login_status_exit_0_as_signed_in_and_1_as_not_with_agy_login() {
    let (yes, pill, _d) = row(None);
    assert_eq!((yes.login, yes.problem.as_deref()), ("yes", None), "{yes:?}");
    assert_eq!(yes.login_hint, Some("agy login"));
    assert!(yes.can.chat && yes.can.asks && !yes.can.always_allow, "{:?}", yes.can);
    assert_eq!(yes.version.as_deref(), Some("0.0.1"), "the fake's agentInfo, read from initialize");
    assert_eq!(pill.problem, None);
    let (no, _, _d) = row(Some("no"));
    assert_eq!((no.login, no.problem.as_deref()), ("no", None), "a plain no: {no:?}");
}

#[tokio::test]
async fn without_a_keyring_its_row_and_the_chats_pill_say_what_agy_said() {
    let (k, pill, _d) = row(Some("nokeyring"));
    assert_eq!(k.login, "unknown", "{k:?}");
    let said = "`agy login --status` said: Checking your login Error: failed to retrieve token: secret keyring is locked";
    assert_eq!(k.problem.as_deref(), Some(said), "not a blank failure");
    assert_eq!(pill.problem.as_deref(), Some(said), "the chat's pill says the same");
    let (odd, _, _d) = row(Some("odd"));
    assert_eq!(odd.login, "unknown");
    assert_eq!(odd.problem.as_deref(), Some("`agy login --status` ended with exit code 2: unexpected: boom"));
}

#[tokio::test]
async fn not_signed_in_the_answer_says_agy_login() {
    let t = setup_with("antigravity", false, &meta(&[])).await;
    let s = t.turn("Hi FAKE_NOT_LOGGED_IN").await;
    assert_eq!(s.status, "failed", "{s:?}");
    assert_eq!(s.error.as_deref(), Some(format!("Antigravity (fake): {AGY_SIGN_IN}").as_str()), "{s:?}");
}

#[tokio::test]
async fn a_cards_run_on_antigravity_ends_with_its_result_line_read_and_not_signed_in_holds_the_card_with_agy_login() {
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(entry(dir.path(), &fake, "antigravity", false, &meta(&[])));
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "antigravity").unwrap().cli.id;
    let on_agy = |task: &str| {
        let agent = tasks::get(&st.db, task).unwrap().assignee_id.unwrap();
        let name = team::agent(&st.db, &agent).unwrap().name;
        team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name, role_key: "backend".into(), adapter: cli.clone(), ..Default::default() }).unwrap();
    };
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    on_agy(&task);
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(cli.as_str()));
    assert_eq!(run.summary_md.as_deref(), Some("Done by the fake ACP CLI."));
    let call: Value = serde_json::from_str(std::fs::read_to_string(fake.join("fake-acp-calls.jsonl")).unwrap().lines().last().unwrap()).unwrap();
    assert_eq!(call["argv"], json!(["acp"]));
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("HERSIR_RESULT"));
    assert!(prompt.contains(gizai_agents::prompt::ANTIGRAVITY_SETUP), "How this run works says it is on Antigravity");
    assert_eq!(call["mcp"], json!([]), "a card's run gets no MCP server of Hersir's");

    let task3 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    on_agy(&task3);
    tasks::update(&st.db, &st.you_id, &task3, TaskPatch { description_md: Some("FAKE_NOT_LOGGED_IN".into()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task3, None, None).await.unwrap();
    assert_eq!(s.status, "failed", "{s:?}");
    assert!(s.error.as_deref().is_some_and(|e| e.contains(AGY_SIGN_IN)), "{s:?}");
    let card = tasks::get(&st.db, &task3).unwrap();
    assert!(card.hold_reason.as_deref().is_some_and(|r| r.contains("agy login")), "{:?}", card.hold_reason);
}
