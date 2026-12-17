// Linux and macOS only: the Coordinators' turns, checks and looks run a Python or a shell script as a fake Claude Code.
#![cfg(unix)]
//! HT-56 QA, end to end with fake Claude Codes (never the real one): where HT's Coordinator has the work HT-47 moved to it,
//! Hersir names it. HT-89 turned its Memory blocks around: Memory is the Chief's turns' only.
//! - An agent's question that HT's Coordinator escalates holds the card with "HT Coordinator escalated to you: <reason>", and
//!   the agent's run names HT Coordinator as the one that looked (the Runs tab). The Chief's CLI never runs.
//! - The Backend Agent's run on the card has no Memory block and no `learned` list.
//! - HT Coordinator's chat turn and its board check get no Memory block, not its own notes nor HT's; a session that had one
//!   (before HT-89) hears once that Memory is the Chief's now.
//! - HT Coordinator's look at an agent's question gets no Memory block and is told nothing of Memory or its tools.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{coordinator, ids, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::{AppState, ask_lead, board, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const RUN_FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const MIN: i64 = 60_000;

/// The Memory block's line in a Coordinator's conversation and board check (HT-56).
const SAVE_LINE: &str = "To keep something for later, save it with memory_append in your own folder, `Agents/HT Coordinator/` \
(like `Agents/HT Coordinator/Notes`, under `## Learned`)";
/// The Memory block's line in a run on a card.
const LEARNED_LINE: &str = "To keep something for your next runs, add a `learned` list to your HERSIR_RESULT line";

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let t0 = Instant::now();
    while !ok() {
        assert!(t0.elapsed() < Duration::from_secs(20), "timed out waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The text after `name` in a start of the fake (its argv).
fn flag(call: &Value, name: &str) -> String {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1).cloned()).unwrap_or_default()
}

/// What a start of the fake chat Claude Code was told: its rules and its message.
fn told(call: &Value) -> String {
    format!("{}\n\n{}", flag(call, "--append-system-prompt"), call["prompt"].as_str().unwrap_or_default())
}

/// HT-90: a note from before HT-90, as the move at start left it: in the Chief's archive under its old path. New notes go in
/// Chief/ only, so it is written there and moved in.
fn archived(db: &gizai_core::db::Db, you: &str, path: &str, body: &str) {
    use gizai_core::memory::{self, Who};
    let who = Who::Person(you.into());
    let at = format!("Chief/Archiving {}", path.replace('/', " - "));
    memory::write(db, &who, &at, body, None, None).unwrap();
    memory::move_note(db, &who, &at, &format!("Chief/Archive/{path}"), false).unwrap();
}

/// HT-89: a Coordinator's conversation gets no Memory block: not the save line, no notes, no `learned` list.
fn assert_no_memory(what: &str, text: &str) {
    for gone in ["## Memory", "Notes from Hersir's Memory", SAVE_LINE, "memory_append", "learned` list", "\"learned\":[",
                 "HT waits on the CSV sample.", "HT deploys on Fridays.", "Agents/HT Coordinator/", "Projects/HT"] {
        assert!(!text.contains(gone), "{what}: {gone}: {text}");
    }
}

// ---- HT Coordinator's chat turn and board check ----

struct T {
    st: AppState,
    chief: String,
    ht: String,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake chat Claude Code, the Chief, Hersir's MCP server and project HT (made by the Chief, so it has its
/// Coordinator).
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let v = tools::call(&st, &chief, "create_project", json!({"name": "Hersir trimmed", "key": "HT"})).await.unwrap();
    let ht = v["project"]["id"].as_str().unwrap().to_string();
    T { st, chief, ht, _dir: dir, _server: server }
}

impl T {
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn hts_coordinators_chat_turn_and_board_check_get_no_memory_block() {
    let t = setup().await;
    assert_eq!(coordinator::of(&t.st.db, &t.ht).unwrap().unwrap().name, "HT Coordinator");
    // its own notes and HT's, which HT-44 to HT-88 gave its turns (HT-90: in the Chief's archive now)
    archived(&t.st.db, &t.st.you_id, "Agents/HT Coordinator/Notes", "# Notes\n\n## Learned\n\n- HT waits on the CSV sample.\n");
    archived(&t.st.db, &t.st.you_id, "Projects/HT", "---\ntype: project\nproject: HT\n---\nHT deploys on Fridays.");
    // its chat turn
    let sent = gizai_lib::coordinator::send(&t.st, &t.ht, "What is on HT's board?", &t.chief).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let turn = t.calls().pop().expect("HT Coordinator's turn started Claude Code");
    assert_no_memory("its chat turn", &told(&turn));
    assert!(!told(&turn).contains(gizai_lib::chat::COORDINATOR_MEMORY_GONE), "a new session had no Memory to lose");
    until("HT's thread is free", || gizai_lib::status_bar::status_bar(&t.st).unwrap().iter().all(|p| p.state != "working")).await;

    // a session that had Memory before HT-89 (its fingerprint kept): its next turn hears once that it has none now
    let mut state = gizai_core::chat::session_state(&t.st.db, &sent.thread_id).unwrap();
    assert_eq!(state.told_memory.as_deref(), Some(""), "HT-89: no Memory told");
    state.told_memory = Some("4f1c0ffee".into());
    gizai_core::chat::record_session_state(&t.st.db, &sent.thread_id, &state).unwrap();
    for (n, text) in ["Anything new on HT?", "And now?"].into_iter().enumerate() {
        let sent = gizai_lib::coordinator::send(&t.st, &t.ht, text, &t.chief).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        let turn = t.calls().pop().unwrap();
        assert!(flag(&turn, "--resume").len() > 0, "the same session: {turn}");
        let prompt = turn["prompt"].as_str().unwrap().to_string();
        assert_eq!(prompt.matches(gizai_lib::chat::COORDINATOR_MEMORY_GONE).count(), if n == 0 { 1 } else { 0 }, "turn {n}: {prompt}");
        assert!(!prompt.contains("[Hersir: your Memory is empty now, or turned off.]"), "the Chief's line isn't a Coordinator's: {prompt}");
        assert_no_memory("a resumed turn", &told(&turn));
        until("HT's thread is free", || gizai_lib::status_bar::status_bar(&t.st).unwrap().iter().all(|p| p.state != "working")).await;
    }
    assert_eq!(gizai_lib::chat::COORDINATOR_MEMORY_GONE, "[Hersir: Memory is the Chief's now, so you have none: what the agents need goes in the \
repository's AGENTS.md through a card, decisions in record_decision.]");

    // its board check: a card in To do that no agent will start, two quiet minutes later
    let team = team::get(&t.st.db, &team::list(&t.st.db).unwrap()[0].id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: t.ht.clone(), title: "Export invoices".into(), state_id: Some(todo),
                                                      ..Default::default() }).unwrap();
    let t1 = ids::now_ms();
    assert!(board::tick_all(&t.st, t1).await.is_empty(), "it waits for two quiet minutes");
    let mut started = board::tick_all(&t.st, t1 + 2 * MIN).await;
    assert_eq!(started.len(), 1, "HT's check");
    let check = tokio::time::timeout(Duration::from_secs(30), started.remove(0)).await.expect("the check finished").unwrap();
    assert_eq!((check.project.as_str(), check.status.as_str()), ("HT", "succeeded"), "{check:?}");
    let calls = t.calls();
    assert_eq!(calls.len(), 4, "the three turns and the check");
    let told_check = told(&calls[3]);
    assert!(told_check.contains("Never write a HERSIR_RESULT line"), "a check's rules: {told_check}");
    assert_no_memory("its board check", &told_check);
}

// ---- an agent's question, which HT Coordinator looks at ----

/// The Claude Code of a look at a question (as in HT-47's test): keeps its prompt in fake-lead.log next to itself, then
/// leaves the question to you (LEAD_ESCALATE in the prompt).
const LEAD_FAKE: &str = r##"#!/usr/bin/env bash
here="$(cd "$(dirname "$0")" && pwd)"
case " $* " in
  *" --permission-prompt-tool stdio "*)
    IFS= read -r line
    prompt="$(printf '%s' "$line" | python3 -c 'import json, sys; m = json.load(sys.stdin); sys.stdout.write("\n".join(c["text"] for c in m["message"]["content"] if c.get("type") == "text"))')" ;;
  *) prompt="$(cat)" ;;
esac
{ printf 'argv>>'; printf '%s\n' "$@"; printf '<<argv\nprompt>>%s<<prompt\n' "$prompt"; } >> "$here/fake-lead.log"
init='{"type":"system","subtype":"init","session_id":"L1","model":"claude-opus-5-5","tools":["Read","Glob","Grep"]}'
say() {
  echo "$init"
  printf '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"%s"}]},"session_id":"L1"}\n' "$1"
  printf '{"type":"result","subtype":"success","is_error":false,"result":"%s","total_cost_usd":0.03,"num_turns":2,"session_id":"L1","usage":{"input_tokens":3000,"output_tokens":200}}\n' "$1"
}
case "$prompt" in
  *LEAD_ESCALATE*) say 'This is about money.\nHERSIR_RESULT: {\"outcome\":\"escalated\",\"reason\":\"the client pays per export, so it is about money\",\"options\":[\"CSV\",\"JSON\"],\"advice\":\"CSV\"}'; exit 0 ;;
esac
say 'No idea.'
"##;

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

/// Writes an executable script through a child `sh`, so this process never holds it open for writing ("Text file busy").
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

fn add_cli(st: &AppState, name: &str, command: &str, env: &[&str]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: "claude_code".into(), command: command.into(), env: env.iter().map(|e| e.to_string()).collect(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

struct Q {
    st: AppState,
    /// Card HT-1.
    task: String,
    ht: String,
    coordinator_dir: PathBuf,
    chief_dir: PathBuf,
    _tmp: tempfile::TempDir,
}

/// As HT-47's test: project HT (linked to a repository) with its Coordinator on Hersir's default Claude Code (the look fake);
/// card HT-1 with `description`, the Backend Agent's, on fake-claude.sh (which writes its prompt to its stderr log); the
/// Chief on a CLI of its own. Every column Manual.
fn question_setup(description: &str) -> Q {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    let (coordinator_dir, chief_dir) = (tmp.path().join("coordinator-cli"), tmp.path().join("chief-cli"));
    for d in [&coordinator_dir, &chief_dir] {
        std::fs::create_dir_all(d).unwrap();
        write_script(&d.join("claude"), LEAD_FAKE);
    }
    let fake = coordinator_dir.join("claude");
    st.mcp_shim = Some(fake.clone());
    settings::set(&st.db, "claude_bin", &fake.to_string_lossy().to_string()).unwrap();
    let repo = tmp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"]);
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(repo.display().to_string()), ..Default::default() }).unwrap();
    gizai_lib::coordinator::after_save(&st, &st.you_id, &ht);
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief_cli = add_cli(&st, "Chief CC", chief_dir.join("claude").to_str().unwrap(), &[]);
    team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), adapter: chief_cli,
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let be_cli = add_cli(&st, "Claude Code (prints its prompt)", RUN_FAKE, &["FAKE_TEMP=1"]);
    let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), adapter: be_cli,
        ..Default::default() }).unwrap();
    let team = team::get(&st.db, &team_id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let label = team.labels.iter().find(|l| l.name == "backend").unwrap().id.clone();
    let task = tasks::create(&st.db, &st.you_id, TaskInput { project_id: ht.clone(), title: "Export invoices as CSV".into(),
        description_md: description.into(), state_id: Some(todo), label_ids: vec![label], assignee_id: Some(be), ..Default::default() }).unwrap();
    for s in team.states {
        gizai_core::columns::set_column(&st.db, &st.you_id, &s.id, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
    }
    Q { st, task, ht, coordinator_dir, chief_dir, _tmp: tmp }
}

impl Q {
    /// The Backend Agent's run on the card, to its end (it asks), and HT Coordinator's look at its question, to its end.
    async fn asked_and_looked(&self) -> (Run, ask_lead::Settled) {
        let s = gizai_lib::runs::run_once(&self.st, &self.task, None, None).await.unwrap();
        let run = core_runs::get(&self.st.db, &s.run_id).unwrap();
        assert_eq!(run.outcome.as_deref(), Some("needs_decision"), "{:?}", run.error);
        let h = ask_lead::take(&self.st, &run.id).unwrap_or_else(|| panic!("nobody took the question of {}", run.id));
        let settled = tokio::time::timeout(Duration::from_secs(60), h).await.expect("the look ended").unwrap();
        (run, settled)
    }
    /// The prompt HT Coordinator's look was given (its rules and the question).
    fn look_log(&self) -> String {
        std::fs::read_to_string(self.coordinator_dir.join("fake-lead.log")).unwrap_or_default()
    }
}

/// The prompt fake-claude.sh was given (it writes it to stderr with FAKE_TEMP=1).
fn prompt_of(run: &Run) -> String {
    let err = std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap();
    let start = err.find("prompt>>").unwrap_or_else(|| panic!("no prompt in {err}")) + "prompt>>".len();
    let end = err[start..].find("<<prompt").unwrap() + start;
    err[start..end].to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_hts_coordinator_escalates_holds_the_card_with_hts_coordinators_name_and_the_card_run_has_no_memory() {
    let q = question_setup("Export the invoices. FAKE_ASKS LEAD_ESCALATE");
    let (asked, s) = q.asked_and_looked().await;
    // HT-89: the run on the card has no Memory block and no learned list
    let prompt = prompt_of(&asked);
    assert!(!prompt.contains(LEARNED_LINE) && !prompt.contains("\n## Memory\n") && !prompt.contains("memory_append"), "{prompt}");
    // HT Coordinator escalated: the hold names it, word for word, and the card is yours now
    assert_eq!((s.state.as_str(), s.reason.as_deref()), ("escalated", Some("the client pays per export, so it is about money")));
    let card = tasks::get(&q.st.db, &q.task).unwrap();
    assert_eq!((card.hold.as_deref(), card.hold_reason.as_deref(), card.with_lead, card.with_coordinator.as_deref()),
               (Some("needs_decision"), Some("HT Coordinator escalated to you: the client pays per export, so it is about money"), false, None));
    // the Runs tab names who looked
    let lead = core_runs::get(&q.st.db, &asked.id).unwrap().lead.expect("its question went to HT Coordinator");
    let hc = coordinator::of(&q.st.db, &q.ht).unwrap().unwrap();
    assert_eq!((lead.state.as_str(), lead.lead_id.as_deref(), lead.coordinator.as_deref()),
               ("escalated", Some(hc.actor_id.as_str()), Some("HT Coordinator")));
    assert!(lead.run_id.is_some(), "its look's run, for the cost on HT Coordinator's budget");
    assert!(!q.chief_dir.join("fake-lead.log").exists(), "the Chief didn't look");
}

#[tokio::test(flavor = "multi_thread")]
async fn hts_coordinators_look_at_a_question_gets_no_memory_block_and_no_word_of_memory_or_its_tools() {
    let q = question_setup("Export the invoices. FAKE_ASKS LEAD_ESCALATE");
    // HT's notes, which HT-56's look had in its Memory block (HT-90: in the Chief's archive now)
    archived(&q.st.db, &q.st.you_id, "Projects/HT", "---\ntype: project\nproject: HT\n---\nHT deploys on Fridays.");
    let (_, s) = q.asked_and_looked().await;
    assert_eq!(s.state, "escalated");
    let log = q.look_log();
    assert!(log.contains("You are HT Coordinator, the Coordinator of HT (Hersir trimmed)"), "HT Coordinator's look: {log}");
    // its rules: it only looks things up, at the card, the docs and its copy of the code; nothing of Memory
    assert!(log.contains("You only look things up: you can't change cards or start runs here."), "{log}");
    assert!(log.contains("- Look at the card first (get_task), then the project's docs (list_docs, read_doc; its decision records too)"), "{log}");
    for gone in ["## Memory", "memory_search", "memory_read", "memory_append", "Look in memory", "write memory", "learned` list", "\"learned\":[",
                 "HT deploys on Fridays.", "\"memory\":{"] {
        assert!(!log.contains(gone), "{gone}: {log}");
    }
}
