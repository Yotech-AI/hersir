// Linux and macOS only: the turns, checks and looks start Python and shell scripts as fake CLIs.
#![cfg(unix)]
//! HT-113 QA: team rules, end to end with the fake CLIs (never the real ones) and a scratch data folder.
//! - The Chief's chat turn and a Coordinator's have the team rules under "## Team rules" in the message (not the system
//!   prompt), before AGENTS.md; a later turn only when they changed (with Hersir's line), once "empty now" when emptied, and
//!   again in a new session.
//! - Each board check of a Coordinator, its look at an agent's question and the Chief's heartbeat start with them.
//! - set_team_rules works for the Chief (and you) and is refused for a Coordinator, a board check and an agent, and over
//!   3,000 characters with the reason.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_core::chat::ChatMessage;
use gizai_core::model::*;
use gizai_core::{board as core_board, chat, coordinator, ids, projects, settings, tasks, team, team_rules};
use gizai_lib::{AppState, ask_lead, board, chat as app_chat, heartbeat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
const CHANGED: &str = "[Hersir: the team rules changed since you last had them; these are they now, in place of what you had:]";
const GONE: &str = "[Hersir: the team rules are empty now.]";
const REFUSED: &str = "set_team_rules is the Chief's: say in your answer what you need.";

/// The card's fixture: the section the four Coordinators have now, word for word.
const FIXTURE: &str = "1. New cards go to To do. Only when one request makes 5 or more cards, ask the user first and propose Backlog for part of them.
2. An open pull request that conflicts with the main branch goes straight back to QA for a merge round (merge main in, resolve, test the touched part, push), without asking. Only a conflict that needs a product choice goes to the user.
3. A card may skip QA (testing off) only when it changes UI or copy alone; touches no logic, data, migrations, sign-in, payments, permissions, settings, jobs or APIs; its builder runs the tests of the files it changed and the build before pushing; and CI still runs. Say why on the card; when in doubt, keep testing on. Never skip QA for payments, sign-in, migrations, security, deploy work, or a fix for a bug QA found.
4. Paused agents (the \"2\" twins) take no cards: assign only active agents.
5. While CI is still running, a refused merge needs no answer to the user; report only what changed.";

/// Rule 6, HT-110's decision, as the Chief adds it.
const RULE_6: &str = "6. Coordinators are woken only by changes that need them to act; other changes are summarised at the next check.";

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

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git").args(["-c", "user.name=QA", "-c", "user.email=qa@example.com", "-c", "init.defaultBranch=main"])
        .args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

/// A repository at `dir` on main with README.md and, when given, AGENTS.md committed; its path as on disk.
fn repo(dir: &Path, agents: Option<&str>) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "readme\n").unwrap();
    if let Some(text) = agents {
        std::fs::write(dir.join("AGENTS.md"), text).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "init"]);
    dir.canonicalize().unwrap()
}

fn block(text: &str) -> String {
    format!("## Team rules\n\n{text}")
}

fn flag(call: &Value, name: &str) -> Option<String> {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1).cloned())
}

fn prompt(call: &Value) -> String {
    call["prompt"].as_str().unwrap().to_string()
}

struct T {
    st: AppState,
    chief: String,
    team: String,
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code (chat), the Chief (heartbeat every `beat` minutes) and Hersir's MCP server.
async fn setup(beat: i64) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(beat), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, chief, team: team_id, dir, _server: server }
}

impl T {
    async fn project(&self, key: &str, repo: Option<&Path>) -> String {
        let mut args = json!({"name": format!("Project {key}"), "key": key});
        if let Some(r) = repo {
            args["repo_path"] = json!(r.display().to_string());
        }
        let v = tools::call(&self.st, &self.chief, "create_project", args).await.unwrap();
        let id = v["project"]["id"].as_str().unwrap().to_string();
        if coordinator::of(&self.st.db, &id).unwrap().is_none() {
            gizai_lib::coordinator::after_save(&self.st, &self.st.you_id, &id);
        }
        id
    }
    fn rules(&self, text: &str) {
        team_rules::set(&self.st.db, &self.st.you_id, &self.team, text).unwrap();
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// The Chief's message to the Coordinator of `project`, its turn to its end: the start of the fake it made.
    async fn send(&self, project: &str, text: &str) -> Value {
        let before = self.calls().len();
        let sent = gizai_lib::coordinator::send(&self.st, project, text, &self.chief).await.unwrap();
        assert!(!sent.queued, "nothing ran in the thread");
        let s = tokio::time::timeout(Duration::from_secs(30), sent.done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        let calls = self.calls();
        assert_eq!(calls.len(), before + 1, "one start of Claude Code");
        calls.last().unwrap().clone()
    }
    /// Your message in the main chat (the Chief's), its turn to its end: the start of the fake it made.
    async fn chief_turn(&self, text: &str) -> Value {
        let main = app_chat::main_chat(&self.st).unwrap().id;
        let (_, done) = app_chat::send(&self.st, Some(main), text.into(), None).await.unwrap();
        assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
        self.calls().into_iter().rev().find(|c| prompt(c).contains(text)).expect("the Chief's turn")
    }
    fn thread(&self, project: &str) -> String {
        coordinator::thread_id(&self.st.db, project).unwrap().expect("its Coordinator's thread")
    }
    fn answered_ago(&self, project: &str, ago: i64) {
        let th = self.thread(project);
        let mut s = chat::session_state(&self.st.db, &th).unwrap();
        s.at = Some(ids::now_ms() - ago);
        chat::record_session_state(&self.st.db, &th, &s).unwrap();
    }
    fn state(&self, category: &str) -> String {
        let team = team::get(&self.st.db, &self.team).unwrap();
        team.states.iter().find(|s| s.category == category).unwrap().id.clone()
    }
    fn card(&self, project: &str, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), state_id: Some(self.state("ready")),
                                                                ..Default::default() }).unwrap()
    }
    async fn beat(&self, now: i64) -> Vec<app_chat::CheckSummary> {
        let mut out = vec![];
        for h in board::tick_all(&self.st, now).await {
            out.push(tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap());
        }
        out
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_turn_has_the_team_rules_in_its_message_only_when_they_changed() {
    let t = setup(15).await;
    // no rules: nothing about them
    let p = prompt(&t.chief_turn("Hello without rules").await);
    assert!(!p.contains("## Team rules") && !p.contains("[Hersir: the team rules"), "{p}");

    // rules now: the next turn has them under the heading, before your message, not as changed (it never had any)
    t.rules(FIXTURE);
    let one = t.chief_turn("How is the board?").await;
    let p = prompt(&one);
    assert!(p.contains(&block(FIXTURE)), "{p}");
    assert_eq!(p.matches("## Team rules").count(), 1, "{p}");
    assert!(p.find("## Team rules").unwrap() < p.find("How is the board?").unwrap(), "{p}");
    assert!(!p.contains(CHANGED), "{p}");
    let system = flag(&one, "--append-system-prompt").unwrap();
    assert!(!system.contains("New cards go to To do. Only when"), "in the message, not the system prompt");

    // nothing changed: not again, and the same system prompt (the prompt cache holds)
    let two = t.chief_turn("And now?").await;
    assert!(!prompt(&two).contains("## Team rules") && !prompt(&two).contains("[Hersir: the team rules"), "{}", prompt(&two));
    assert_eq!(flag(&two, "--append-system-prompt").as_deref(), Some(system.as_str()));

    // the Chief adds rule 6 with set_team_rules: the next turn has Hersir's line, then the whole new text
    let v = tools::call(&t.st, &t.chief, "set_team_rules", json!({"text": format!("{FIXTURE}\n{RULE_6}")})).await.unwrap();
    assert_eq!(v["ok"], json!(true), "{v}");
    let p = prompt(&t.chief_turn("Rule 6 is in").await);
    assert!(p.contains(&format!("{CHANGED}\n\n{}", block(&format!("{FIXTURE}\n{RULE_6}")))), "{p}");
    let p = prompt(&t.chief_turn("Once more").await);
    assert!(!p.contains("## Team rules"), "{p}");

    // emptied: told once, then nothing
    t.rules("");
    let p = prompt(&t.chief_turn("Rules gone").await);
    assert!(p.contains(GONE) && !p.contains("## Team rules"), "{p}");
    let p = prompt(&t.chief_turn("Still gone").await);
    assert!(!p.contains(GONE) && !p.contains("## Team rules"), "{p}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_turn_has_the_team_rules_before_agents_md_again_only_when_changed_or_in_a_new_session() {
    let t = setup(15).await;
    t.rules(FIXTURE);
    let md = "# HT\n\n- Run the tests.\n";
    let ht_repo = repo(&t.dir.path().join("ht-repo"), Some(md));
    let ht = t.project("HT", Some(&ht_repo)).await;
    let ga = t.project("GA", None).await;

    let one = t.send(&ht, "Hello HT").await;
    let p = prompt(&one);
    assert!(p.contains(&block(FIXTURE)), "{p}");
    assert_eq!(p.matches("## Team rules").count(), 1, "{p}");
    let (r, a, m) = (p.find("## Team rules").unwrap(), p.find("## AGENTS.md").expect("its AGENTS.md"), p.find("Hello HT").unwrap());
    assert!(r < a && a < m, "team rules, then AGENTS.md, then the message: {p}");
    assert!(!flag(&one, "--append-system-prompt").unwrap().contains("New cards go to To do. Only when"));

    // the next turn: nothing changed, nothing again
    let p = prompt(&t.send(&ht, "Again").await);
    assert!(!p.contains("## Team rules"), "{p}");
    // changed: Hersir's line and the new text
    t.rules(&format!("{FIXTURE}\n{RULE_6}"));
    let p = prompt(&t.send(&ht, "Changed?").await);
    assert!(p.contains(&format!("{CHANGED}\n\n{}", block(&format!("{FIXTURE}\n{RULE_6}")))), "{p}");
    // a new session after 12 quiet hours: the whole text again, not as changed
    t.answered_ago(&ht, 13 * HOUR);
    let p = prompt(&t.send(&ht, "Morning").await);
    assert!(p.contains(&block(&format!("{FIXTURE}\n{RULE_6}"))) && !p.contains(CHANGED), "{p}");

    // the other project of the same team: the same rules, without an AGENTS.md
    let p = prompt(&t.send(&ga, "Hello GA").await);
    assert!(p.contains(&block(&format!("{FIXTURE}\n{RULE_6}"))) && !p.contains("## AGENTS.md"), "{p}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_board_check_of_a_coordinator_starts_with_the_team_rules_then_agents_md() {
    let t = setup(15).await;
    t.rules(FIXTURE);
    let ht_repo = repo(&t.dir.path().join("ht-repo"), Some("# HT\n\n- Run the tests.\n"));
    let ht = t.project("HT", Some(&ht_repo)).await;
    t.send(&ht, "Hello").await;
    let t0 = ids::now_ms();
    for (n, title, at) in [(1, "Export invoices", t0 + 2 * MIN), (2, "Import contacts", t0 + 30 * MIN)] {
        t.card(&ht, title);
        let s = t.beat(at).await;
        assert_eq!(s.iter().map(|s| (s.project.as_str(), s.status.as_str())).collect::<Vec<_>>(), [("HT", "succeeded")], "check {n}: {s:?}");
        let p = prompt(&t.calls().pop().unwrap());
        assert!(p.starts_with(&format!("{}\n\n## AGENTS.md", block(FIXTURE))), "check {n}: {}", &p[..400.min(p.len())]);
        assert_eq!(p.matches("## Team rules").count(), 1, "check {n}");
        assert!(p.contains(title), "check {n}: {p}");
        // the request kept in the thread is the check's own message, without the rules
        let reqs: Vec<ChatMessage> = chat::messages(&t.st.db, &t.thread(&ht)).unwrap().into_iter()
            .filter(|m| m.role == "user" && m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str) == Some("board_check")).collect();
        assert!(reqs.iter().all(|r| !r.body_md.as_deref().unwrap_or_default().contains("## Team rules")), "{reqs:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chiefs_heartbeat_starts_with_the_team_rules() {
    let t = setup(5).await;
    t.rules(FIXTURE);
    let ht = t.project("HT", None).await;
    let be = team::add_agent(&t.st.db, &t.st.you_id, &t.team, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    // a card whose run stopped part way, that nobody continued for 61 minutes and its Coordinator saw: stuck
    let card = t.card(&ht, "Export invoices");
    let r = gizai_core::runs::create(&t.st.db, &be, &card, "backend", "S", "/tmp", "/tmp", "gizai/x", "/tmp/r.jsonl").unwrap();
    gizai_core::runs::finish(&t.st.db, &r, "timed_out", None, 0, 0, 0, Some("it stopped at the 45 min limit")).unwrap();
    tasks::update(&t.st.db, &t.st.you_id, &card, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("The API key is missing".into()),
        ..Default::default() }).unwrap();
    let agent = coordinator::of(&t.st.db, &ht).unwrap().unwrap();
    let mine: Vec<core_board::Finding> = board::findings(&t.st, ids::now_ms()).unwrap().into_iter()
        .filter(|f| f.project_id.as_deref() == Some(ht.as_str())).collect();
    assert!(!mine.is_empty());
    let th = coordinator::thread_id(&t.st.db, &ht).unwrap();
    let run = core_board::create_run_in(&t.st.db, &agent.actor_id, th.as_deref(), "S", "/tmp", "/tmp/c.jsonl", &core_board::seen_of(&mine)).unwrap();
    core_board::finish_run(&t.st.db, &run, "succeeded", 0, 0, 0, None, Some("Looked.")).unwrap();
    t.st.db.write(None, |w| {
        w.conn().execute("UPDATE runs SET created_at = created_at - ?2, started_at = created_at - ?2 WHERE id=?1", rusqlite::params![run, 61 * MIN])?;
        Ok(())
    }).unwrap();

    let h = heartbeat::tick(&t.st, ids::now_ms()).await.expect("a turn of the Chief");
    let s = tokio::time::timeout(Duration::from_secs(30), h).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = t.calls().into_iter().rev().find(|c| prompt(c).contains("Heartbeat, ")).expect("the heartbeat's start");
    let p = prompt(&call);
    assert!(p.starts_with(&format!("{}\n\nHeartbeat, ", block(FIXTURE))), "{}", &p[..400.min(p.len())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn set_team_rules_works_for_the_chief_and_you_and_is_refused_for_a_coordinator_a_board_check_and_an_agent() {
    let t = setup(15).await;
    let ht = t.project("HT", None).await;
    let get = || team_rules::get(&t.st.db, &t.team).unwrap().text;

    // the Chief, called directly, and in its own chat
    let v = tools::call(&t.st, &t.chief, "set_team_rules", json!({"text": FIXTURE})).await.unwrap();
    assert_eq!((v["ok"].clone(), v["chars"].clone(), v["max"].clone()), (json!(true), json!(team_rules::chars(FIXTURE)), json!(3000)), "{v}");
    assert_eq!(get(), FIXTURE);
    let main = app_chat::main_chat(&t.st).unwrap().id;
    tools::call_in(&t.st, &t.chief, Some(&main), "set_team_rules", json!({"text": format!("{FIXTURE}\n{RULE_6}")})).await.unwrap();
    assert_eq!(get(), format!("{FIXTURE}\n{RULE_6}"));
    // you
    let name = team::get(&t.st.db, &t.team).unwrap().name;
    tools::call(&t.st, &t.st.you_id, "set_team_rules", json!({"text": FIXTURE, "team": name})).await.unwrap();
    assert_eq!(get(), FIXTURE);

    // over 3,000 characters: refused with the reason, nothing changes
    let e = tools::call(&t.st, &t.chief, "set_team_rules", json!({"text": "x".repeat(3_214)})).await.unwrap_err();
    assert!(e.contains("Team rules are at most 3,000 characters, and this text has 3,214: make it shorter."), "{e}");
    assert_eq!(get(), FIXTURE);

    // a Coordinator: directly, and in its own thread
    let c = coordinator::of(&t.st.db, &ht).unwrap().unwrap().actor_id;
    assert_eq!(tools::call(&t.st, &c, "set_team_rules", json!({"text": "Mine"})).await.unwrap_err(), REFUSED);
    let th = coordinator::thread(&t.st.db, &t.st.you_id, &ht).unwrap();
    assert_eq!(tools::call_in(&t.st, &c, Some(&th), "set_team_rules", json!({"text": "Mine"})).await.unwrap_err(), REFUSED);
    // a board check
    let e = tools::call_check(&t.st, &c, "no-such-check", "set_team_rules", json!({"text": "Mine"})).await.unwrap_err();
    assert!(e == REFUSED || e.contains("never changes the team rules"), "{e}");
    // an agent
    let be = team::add_agent(&t.st.db, &t.st.you_id, &t.team, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        ..Default::default() }).unwrap();
    assert_eq!(tools::call(&t.st, &be, "set_team_rules", json!({"text": "Mine"})).await.unwrap_err(), REFUSED);
    assert_eq!(get(), FIXTURE, "nothing changed");

    // empty takes them away
    let v = tools::call(&t.st, &t.chief, "set_team_rules", json!({"text": ""})).await.unwrap();
    assert_eq!(v["done"], json!("team rules emptied"), "{v}");
    assert_eq!(get(), "");
    // it is in the catalog, for the Chief
    assert!(tools::catalog().iter().any(|d| d.name == "set_team_rules"));
    assert!(tools::CHIEF_TOOLS.contains(&"set_team_rules"));
}

// ---- a Coordinator's look at an agent's question ----

/// A fake Claude Code for the Coordinator's look at a question: logs its prompt to fake-lead.log next to it, and answers.
const LEAD_FAKE: &str = r##"#!/usr/bin/env bash
here="$(cd "$(dirname "$0")" && pwd)"
case " $* " in
  *" --permission-prompt-tool stdio "*)
    IFS= read -r line
    prompt="$(printf '%s' "$line" | python3 -c 'import json, sys; m = json.load(sys.stdin); sys.stdout.write("\n".join(c["text"] for c in m["message"]["content"] if c.get("type") == "text"))')" ;;
  *) prompt="$(cat)" ;;
esac
{ printf 'prompt>>%s<<prompt\n' "$prompt"; } >> "$here/fake-lead.log"
init='{"type":"system","subtype":"init","session_id":"L1","model":"claude-opus-5-5","tools":["Read","Glob","Grep"]}'
echo "$init"
text='The repository exports CSV.\nHERSIR_RESULT: {\"outcome\":\"answered\",\"answer\":\"Use CSV with semicolons.\"}'
printf '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"%s"}]},"session_id":"L1"}\n' "$text"
printf '{"type":"result","subtype":"success","is_error":false,"result":"%s","total_cost_usd":0.03,"num_turns":2,"session_id":"L1","usage":{"input_tokens":3000,"output_tokens":200}}\n' "$text"
"##;

/// Writes an executable script through a child `sh`, so this process never holds it open for writing ("Text file busy").
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

fn add_cli(st: &AppState, name: &str, kind: &str, command: &str, env: &[String]) -> String {
    let mut list: Vec<gizai_core::clis::Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(gizai_core::clis::Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.to_vec(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_look_at_an_agents_question_starts_with_the_team_rules_then_agents_md() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    let lead_dir = tmp.path().join("coordinator-cli");
    std::fs::create_dir_all(&lead_dir).unwrap();
    write_script(&lead_dir.join("claude"), LEAD_FAKE);
    let fake = lead_dir.join("claude");
    st.mcp_shim = Some(fake.clone());
    settings::set(&st.db, "claude_bin", &fake.to_string_lossy().to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team_rules::set(&st.db, &st.you_id, &team_id, FIXTURE).unwrap();
    let repo = repo(&tmp.path().join("repo"), Some("# HT\n\n- Run the tests.\n"));
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(repo.display().to_string()), ..Default::default() }).unwrap();
    gizai_lib::coordinator::after_save(&st, &st.you_id, &ht);
    gizai_lib::code::before_turn_of(&st, "qa", Some("HT")).await;
    let be_cli = add_cli(&st, "Claude Code (prints its prompt)", "claude_code", FAKE_CLAUDE, &["FAKE_TEMP=1".into()]);
    let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(),
        adapter: be_cli, ..Default::default() }).unwrap();
    let team = team::get(&st.db, &team_id).unwrap();
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let label = team.labels.iter().find(|l| l.name == "backend").unwrap().id.clone();
    let task = tasks::create(&st.db, &st.you_id, TaskInput { project_id: ht.clone(), title: "Export invoices as CSV".into(),
        description_md: "Export the invoices. FAKE_ASKS LEAD_ANSWER".into(), state_id: Some(todo), label_ids: vec![label], assignee_id: Some(be),
        ..Default::default() }).unwrap();
    for s in team.states {
        gizai_core::columns::set_column(&st.db, &st.you_id, &s.id, gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
    }

    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    let asked = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(asked.outcome.as_deref(), Some("needs_decision"), "{:?}", asked.error);
    let h = ask_lead::take(&st, &asked.id).unwrap_or_else(|| panic!("nobody took the question of {}", asked.id));
    let settled = tokio::time::timeout(Duration::from_secs(60), h).await.expect("the look ended").unwrap();
    assert_eq!(settled.state, "answered", "{:?}", settled.reason);
    let log = std::fs::read_to_string(lead_dir.join("fake-lead.log")).unwrap();
    let look = log.split("prompt>>").nth(1).expect("the look's prompt").split("<<prompt").next().unwrap();
    assert!(look.starts_with(&format!("{}\n\n## AGENTS.md", block(FIXTURE))), "{}", &look[..400.min(look.len())]);
    assert_eq!(look.matches("## Team rules").count(), 1);
    if let Some((_, done)) = settled.continued {
        let _ = tokio::time::timeout(Duration::from_secs(60), done).await;
    }
}
