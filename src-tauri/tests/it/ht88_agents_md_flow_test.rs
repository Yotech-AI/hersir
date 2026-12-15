// Linux and macOS only: the turns, checks and runs start Python and shell scripts as fake CLIs.
#![cfg(unix)]
//! HT-88 QA: agents read AGENTS.md on every CLI, and a Coordinator gets its project's. End to end with the fake CLIs (never
//! the real ones) and a scratch data folder.
//! - A Coordinator's first turn has its project's AGENTS.md under `## AGENTS.md (N of 10,000 characters)`; a later turn only
//!   when the file changed (or is gone), and a new session again. Over the limit, the over-limit line follows the file; a
//!   Laravel Boost block doesn't count. A project without one gets nothing, and the Chief never does.
//! - Each board check and each look at an agent's question by a Coordinator starts with it.
//! - A card run in a worktree with AGENTS.md has the run line with its size on every CLI; one without has nothing new.
//! - A Gemini run's settings file names AGENTS.md and GEMINI.md, and keeps the names your system settings had.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_agents::agents_md::OVER_LIMIT;
use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, coordinator, ids, projects, settings, tasks, team};
use gizai_lib::{AppState, ask_lead, board, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
const CHANGED: &str = "[Hersir: AGENTS.md changed since you last had it; this is it now, in place of what you had:]";
const GONE: &str = "[Hersir: AGENTS.md is gone from your copy of the code.]";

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

/// A repository at `dir` on main, with README.md and, when given, AGENTS.md committed; its path as on disk (macOS: /private/var).
fn repo(dir: &Path, agents: Option<&str>) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "readme\n").unwrap();
    std::fs::write(dir.join(".gitignore"), ".env\ntarget/\n").unwrap();
    if let Some(text) = agents {
        std::fs::write(dir.join("AGENTS.md"), text).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "init"]);
    dir.canonicalize().unwrap()
}

/// Commits AGENTS.md as `text` on the repository's main, or its removal with None.
fn commit_agents(dir: &Path, text: Option<&str>) {
    match text {
        Some(t) => {
            std::fs::write(dir.join("AGENTS.md"), t).unwrap();
            git(dir, &["add", "AGENTS.md"]);
        }
        None => git(dir, &["rm", "-q", "AGENTS.md"]),
    }
    git(dir, &["commit", "-q", "-m", "AGENTS.md"]);
}

/// An AGENTS.md of exactly `n` characters of its own, starting with `# <title>`.
fn sized(title: &str, n: usize) -> String {
    let mut s = format!("# {title}\n\n");
    let line = "- Run `source scripts/env.sh` before any cargo or npm command.\n";
    while s.chars().count() + line.len() <= n {
        s.push_str(line);
    }
    while s.chars().count() < n {
        s.push('.');
    }
    assert_eq!(gizai_agents::agents_md::own_chars(&s), n);
    s
}

/// What a Coordinator's message holds for `text` with `own` characters of its own: the heading, then the file.
fn part(own: &str, text: &str) -> String {
    format!("## AGENTS.md ({own} of 10,000 characters)\n\n{}", text.trim())
}

/// The value after `name` in a start of the fake (its argv).
fn flag(call: &Value, name: &str) -> Option<String> {
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1).cloned())
}

fn prompt(call: &Value) -> String {
    call["prompt"].as_str().unwrap().to_string()
}

struct T {
    st: AppState,
    /// The Chief's agent id; it checks its board every 15 minutes.
    chief: String,
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the fake Claude Code (chat), the Chief and Hersir's MCP server.
async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), board_check_minutes: Some(15), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, chief, dir, _server: server }
}

impl T {
    /// A project the Chief makes with create_project, linked to `repo`: its id. It gets its Coordinator.
    async fn project(&self, key: &str, repo: &Path) -> String {
        let v = tools::call(&self.st, &self.chief, "create_project",
                            json!({"name": format!("Project {key}"), "key": key, "repo_path": repo.display().to_string()})).await.unwrap();
        v["project"]["id"].as_str().unwrap().to_string()
    }
    /// The Chief's message to the Coordinator of `project`, its turn to its end, and the start of the fake it made.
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
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn thread(&self, project: &str) -> String {
        coordinator::thread_id(&self.st.db, project).unwrap().expect("its Coordinator's thread")
    }
    /// The Coordinator's chat's last answer ended `ago` ms before now, as if it had.
    fn answered_ago(&self, project: &str, ago: i64) {
        let th = self.thread(project);
        let mut s = chat::session_state(&self.st.db, &th).unwrap();
        s.at = Some(ids::now_ms() - ago);
        chat::record_session_state(&self.st.db, &th, &s).unwrap();
    }
    /// A card of `project` in To do with no agent on the column: a waiting finding for its board check.
    fn card(&self, project: &str, title: &str) -> String {
        let team = team::get(&self.st.db, &team::list(&self.st.db).unwrap()[0].id).unwrap();
        let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), state_id: Some(todo),
                                                                ..Default::default() }).unwrap()
    }
    /// One heartbeat at `now`: every check it started, to its end.
    async fn beat(&self, now: i64) -> Vec<app_chat::CheckSummary> {
        let mut out = vec![];
        for h in board::tick_all(&self.st, now).await {
            out.push(tokio::time::timeout(Duration::from_secs(30), h).await.expect("the check finished").unwrap());
        }
        out
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_first_turn_has_its_projects_agents_md_under_the_heading_and_a_later_turn_only_when_the_file_changed() {
    let t = setup().await;
    let v1 = sized("HT rules v1", 2_345);
    let ht_repo = repo(&t.dir.path().join("ht-repo"), Some(&v1));
    let ga_repo = repo(&t.dir.path().join("ga-repo"), None);
    let ht = t.project("HT", &ht_repo).await;
    let ga = t.project("GA", &ga_repo).await;

    // the first turn: the file under its heading, with its size, before your message; its system prompt doesn't have it
    let one = t.send(&ht, "Hello").await;
    let p = prompt(&one);
    assert!(p.contains(&part("2,345", &v1)), "{p}");
    assert_eq!(p.matches("## AGENTS.md").count(), 1, "{p}");
    assert!(p.find("## AGENTS.md").unwrap() < p.find("Hello").unwrap() && p.ends_with("\n\nHello"), "{p}");
    assert!(!p.contains(OVER_LIMIT) && !p.contains(CHANGED), "{p}");
    let system = flag(&one, "--append-system-prompt").unwrap();
    assert!(!system.contains("HT rules v1"), "in the message, not the system prompt: {system}");
    let session = chat::get_thread(&t.st.db, &t.thread(&ht)).unwrap().session_id.expect("a session");

    // the next turn, nothing changed: no AGENTS.md, the same session and system prompt
    let two = t.send(&ht, "Again").await;
    assert!(!prompt(&two).contains("AGENTS.md"), "{}", prompt(&two));
    assert_eq!(flag(&two, "--resume").as_deref(), Some(session.as_str()));
    assert_eq!(flag(&two, "--append-system-prompt").as_deref(), Some(system.as_str()));

    // the file changed on main: the next turn has it again, said to be in place of the old one
    let v2 = sized("HT rules v2", 3_456);
    commit_agents(&ht_repo, Some(&v2));
    let three = t.send(&ht, "After the change").await;
    let p = prompt(&three);
    assert!(p.contains(&format!("{CHANGED}\n\n{}", part("3,456", &v2))), "{p}");
    assert!(!p.contains("HT rules v1") && p.ends_with("\n\nAfter the change"), "{p}");
    assert_eq!(flag(&three, "--resume").as_deref(), Some(session.as_str()), "a changed file doesn't renew the session");
    assert_eq!(flag(&three, "--append-system-prompt").as_deref(), Some(system.as_str()));
    assert!(!prompt(&t.send(&ht, "Still there?").await).contains("AGENTS.md"));

    // 10,001 characters of its own: over its limit, the line after the file
    let over = sized("HT rules long", 10_001);
    commit_agents(&ht_repo, Some(&over));
    let p = prompt(&t.send(&ht, "Longer now").await);
    assert!(p.contains(&format!("{}\n\n{OVER_LIMIT}", part("10,001", &over))), "{}", &p[p.len().saturating_sub(400)..]);
    assert_eq!(p.matches(OVER_LIMIT).count(), 1);

    // 10,000 of its own and a Laravel Boost block: not over, its heading counts its own text
    let boost = format!("{}\n<laravel-boost-guidelines>\n{}</laravel-boost-guidelines>\n", sized("HT rules boost", 9_999),
                        "- a generated guideline line\n".repeat(300)).trim_end_matches('\n').to_string();
    commit_agents(&ht_repo, Some(&boost));
    let p = prompt(&t.send(&ht, "With Boost").await);
    assert!(p.contains(&format!("{CHANGED}\n\n{}", part("10,000", &boost))), "{}", &p[..400.min(p.len())]);
    assert!(!p.contains(OVER_LIMIT), "a Boost block doesn't count");

    // removed: told once that it is gone, then nothing
    commit_agents(&ht_repo, None);
    let p = prompt(&t.send(&ht, "Gone?").await);
    assert!(p.contains(GONE) && !p.contains("## AGENTS.md"), "{p}");
    assert!(!prompt(&t.send(&ht, "And now?").await).contains("AGENTS.md"));
    // back: the file again, under its heading
    commit_agents(&ht_repo, Some(&v1));
    let p = prompt(&t.send(&ht, "Back?").await);
    assert!(p.contains(&part("2,345", &v1)) && !p.contains(GONE), "{p}");

    // a new session (13 quiet hours): the file again, whole, though it didn't change
    t.answered_ago(&ht, 13 * HOUR);
    let fresh = t.send(&ht, "Good morning").await;
    assert!(flag(&fresh, "--resume").is_none(), "a new session: {:?}", fresh["argv"]);
    let p = prompt(&fresh);
    assert!(p.contains(&part("2,345", &v1)) && !p.contains(CHANGED), "{p}");
    assert!(!prompt(&t.send(&ht, "Thanks").await).contains("AGENTS.md"));

    // GA has none: nothing, and nothing of HT's
    let p = prompt(&t.send(&ga, "Hello GA").await);
    assert!(!p.contains("AGENTS.md") && !p.contains("HT rules"), "{p}");
    // one that comes later is given as new, not as changed
    let ga_md = sized("GA rules", 1_200);
    commit_agents(&ga_repo, Some(&ga_md));
    let p = prompt(&t.send(&ga, "And now GA?").await);
    assert!(p.contains(&part("1,200", &ga_md)) && !p.contains(CHANGED), "{p}");

    // the Chief has no repository: its turn never has an AGENTS.md
    let main = app_chat::main_chat(&t.st).unwrap().id;
    let (_, done) = app_chat::send(&t.st, Some(main), "How are HT and GA?".into(), None).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(30), done).await.unwrap().unwrap().status, "succeeded");
    let chief = t.calls().pop().unwrap();
    // HT-90: the Chief's Memory intro names AGENTS.md (where a project's agents find what they need to know), but its turn
    // has no AGENTS.md: no heading, no line from Hersir about one, and nothing of HT's or GA's file
    for text in [prompt(&chief), flag(&chief, "--append-system-prompt").unwrap()] {
        assert!(!text.contains("## AGENTS.md") && !text.contains("[Hersir: AGENTS.md") && !text.contains("This repository's AGENTS.md")
            && !text.contains("HT rules") && !text.contains("GA rules") && !text.contains("before any cargo or npm command"), "{chief}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_board_check_of_a_coordinator_starts_with_its_projects_agents_md() {
    let t = setup().await;
    let md = sized("HT rules", 4_321);
    let ht_repo = repo(&t.dir.path().join("ht-repo"), Some(&md));
    let ht = t.project("HT", &ht_repo).await;
    // its copy of the code is there (a check doesn't wait for a refresh): made by a turn
    t.send(&ht, "Hello").await;

    let t0 = ids::now_ms();
    for (n, title, at) in [(1, "Export invoices", t0 + 2 * MIN), (2, "Import contacts", t0 + 30 * MIN)] {
        t.card(&ht, title);
        let s = t.beat(at).await;
        assert_eq!(s.iter().map(|s| (s.project.as_str(), s.status.as_str())).collect::<Vec<_>>(), [("HT", "succeeded")], "check {n}: {s:?}");
        let call = t.calls().pop().unwrap();
        let p = prompt(&call);
        assert!(p.starts_with(&format!("{}\n\n", part("4,321", &md))), "check {n}: the file first: {}", &p[..300.min(p.len())]);
        assert_eq!(p.matches("## AGENTS.md").count(), 1, "check {n}");
        assert!(p.contains(title), "check {n}: then the check's own message: {p}");
        // the request kept in the thread is the check's own message, without the file
        let reqs: Vec<chat::ChatMessage> = chat::messages(&t.st.db, &t.thread(&ht)).unwrap().into_iter()
            .filter(|m| m.role == "user" && m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str) == Some("board_check")).collect();
        assert_eq!(reqs.len(), n, "{reqs:?}");
        assert!(reqs.iter().all(|r| !r.body_md.as_deref().unwrap_or_default().contains("AGENTS.md")), "{reqs:?}");
    }
}

// ---- a look at an agent's question, and card runs ----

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

/// Adds a CLI in Settings → Coding CLIs and returns its id.
fn add_cli(st: &AppState, name: &str, kind: &str, command: &str, env: &[String]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.to_vec(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

/// Puts the backend agent on the CLI `cli` and returns its id.
fn backend_on(st: &AppState, cli: &str) -> String {
    let (_, agent) = team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: cli.into(), ..Default::default() }).unwrap();
    agent.actor_id
}

fn stderr_of(run: &Run) -> String {
    std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap()
}

/// The prompt a fake CLI printed (FAKE_TEMP=1).
fn prompt_of(run: &Run) -> String {
    let err = stderr_of(run);
    let start = err.find("prompt>>").unwrap_or_else(|| panic!("no prompt in {err}")) + "prompt>>".len();
    let end = err[start..].find("<<prompt").unwrap() + start;
    err[start..end].to_string()
}

fn run_line(own: &str) -> String {
    format!("- This repository's AGENTS.md has its rules for every coding agent ({own} of 10,000 characters of its own text). Read it \
first if your CLI didn't load it. What the next agent here needs to know (a command, a convention, a gotcha) goes in it, in this pull \
request, in its section and within its limit; never a secret.\n")
}

/// "How this run works" of a run's prompt.
fn section(p: &str) -> &str {
    &p[p.find("## How this run works").unwrap_or_else(|| panic!("no section in {p}"))..]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_look_at_an_agents_question_starts_with_agents_md_and_the_card_run_heard_the_run_line() {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    let lead_dir = tmp.path().join("coordinator-cli");
    std::fs::create_dir_all(&lead_dir).unwrap();
    write_script(&lead_dir.join("claude"), LEAD_FAKE);
    let fake = lead_dir.join("claude");
    // the fake ignores --mcp-config: any file will do as the helper
    st.mcp_shim = Some(fake.clone());
    settings::set(&st.db, "claude_bin", &fake.to_string_lossy().to_string()).unwrap();
    let md = sized("HT rules", 7_412);
    let repo = repo(&tmp.path().join("repo"), Some(&md));
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(repo.display().to_string()), ..Default::default() }).unwrap();
    gizai_lib::coordinator::after_save(&st, &st.you_id, &ht);
    assert!(coordinator::of(&st.db, &ht).unwrap().is_some(), "HT has its Coordinator");
    // its copy of the code, as a turn of its would make it
    gizai_lib::code::before_turn_of(&st, "qa", Some("HT")).await;
    assert!(gizai_lib::code::dir_of(&st, "HT").join("AGENTS.md").is_file(), "the copy has AGENTS.md");
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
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
    // the card run (Claude Code) heard the run line with the worktree's AGENTS.md's size, first in How this run works
    let p = prompt_of(&asked);
    assert!(section(&p).starts_with(&format!("## How this run works\n\n{}", run_line("7,412"))), "{}", section(&p));

    let h = ask_lead::take(&st, &asked.id).unwrap_or_else(|| panic!("nobody took the question of {}", asked.id));
    let settled = tokio::time::timeout(Duration::from_secs(60), h).await.expect("the look ended").unwrap();
    assert_eq!(settled.state, "answered", "{:?}", settled.reason);
    let log = std::fs::read_to_string(lead_dir.join("fake-lead.log")).unwrap();
    let look = log.split("prompt>>").nth(1).expect("the look's prompt").split("<<prompt").next().unwrap();
    assert!(look.starts_with(&format!("{}\n\n", part("7,412", &md))), "the file first: {}", &look[..300.min(look.len())]);
    assert_eq!(look.matches("## AGENTS.md").count(), 1);
    // the request kept in the Coordinator's thread is the question, without the file
    let th = coordinator::thread_id(&st.db, &ht).unwrap().unwrap();
    let req: Vec<chat::ChatMessage> = chat::messages(&st.db, &th).unwrap().into_iter()
        .filter(|m| m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str) == Some("question")).collect();
    assert_eq!(req.len(), 1);
    assert!(!req[0].body_md.as_deref().unwrap_or_default().contains("AGENTS.md"), "{:?}", req[0].body_md);
    // let the continued run end before the folder goes
    if let Some((_, done)) = settled.continued {
        let _ = tokio::time::timeout(Duration::from_secs(60), done).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_run_on_every_cli_hears_the_run_line_with_agents_md_and_nothing_new_without_it() {
    let md = sized("Rules", 812);
    // (test_task puts every card in project KADE, so each repository gets a Hersir of its own)
    for has in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let st = gizai_lib::test_state(tmp.path());
        let repo = repo(&tmp.path().join("repo"), has.then_some(md.as_str()));
        for (name, kind, command) in [("QA Claude Code", "claude_code", FAKE_CLAUDE), ("QA Codex", "codex", FAKE_CLI),
                                      ("QA Gemini", "gemini", FAKE_CLI), ("QA Plain", "other", FAKE_CLI)] {
            let cli = add_cli(&st, name, kind, command, &[format!("FAKE_KIND={kind}"), "FAKE_TEMP=1".into()]);
            let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
            backend_on(&st, &cli);
            let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
            let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
            assert_eq!(run.status, "succeeded", "{name} {has}: {:?}", run.error);
            assert_eq!(Path::new(run.worktree_path.as_deref().unwrap()).join("AGENTS.md").is_file(), has, "{name}");
            let p = prompt_of(&run);
            let sec = section(&p);
            if has {
                assert!(sec.starts_with(&format!("## How this run works\n\n{}", run_line("812"))), "{name}: {sec}");
                assert_eq!(p.matches("AGENTS.md has its rules").count(), 1, "{name}: {p}");
            } else {
                assert!(!sec.contains("AGENTS.md"), "{name}: nothing new without one: {sec}");
            }
        }
        if !has {
            continue;
        }
        // a continued run reads it again, as it is now in its worktree
        let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
        let first = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
        let first = gizai_core::runs::get(&st.db, &first.run_id).unwrap();
        let wt = PathBuf::from(first.worktree_path.clone().unwrap());
        std::fs::write(wt.join("AGENTS.md"), sized("Rules", 1_500)).unwrap();
        let again = gizai_lib::runs::run_once(&st, &task, Some(first.agent_id.clone()), None).await.unwrap();
        let again = gizai_core::runs::get(&st.db, &again.run_id).unwrap();
        assert_eq!(again.worktree_path, first.worktree_path, "the same worktree");
        assert!(section(&prompt_of(&again)).starts_with(&format!("## How this run works\n\n{}", run_line("1,500"))), "{}", prompt_of(&again));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gemini_runs_settings_file_names_agents_md_and_gemini_md_and_keeps_the_names_your_system_settings_had() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = repo(&tmp.path().join("repo"), Some(&sized("Rules", 900)));
    // your system settings, with a context file of your own and ignoreLocalEnv off
    let yours = tmp.path().join("gemini-system").join("settings.json");
    std::fs::create_dir_all(yours.parent().unwrap()).unwrap();
    std::fs::write(&yours, r#"{"context": {"fileName": ["TEAM.md", "GEMINI.md"]}, "advanced": {"ignoreLocalEnv": false}, "ui": {"theme": "x"}}"#).unwrap();
    // a fake Gemini that prints the settings file its run was given, then runs as fake-cli.sh
    let gemini = tmp.path().join("gemini");
    write_script(&gemini, &format!("#!/bin/sh\n{{ printf 'settings-path>>%s<<settings-path\\nsettings>>' \"$GEMINI_CLI_SYSTEM_SETTINGS_PATH\"; \
cat \"$GEMINI_CLI_SYSTEM_SETTINGS_PATH\"; printf '<<settings\\n'; }} >&2\nexec bash '{FAKE_CLI}' \"$@\"\n"));
    let cli = add_cli(&st, "QA Gemini", "gemini", gemini.to_str().unwrap(),
                      &["FAKE_KIND=gemini".into(), "FAKE_TEMP=1".into(), format!("GEMINI_CLI_SYSTEM_SETTINGS_PATH={}", yours.display())]);
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    backend_on(&st, &cli);
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.status, "succeeded", "{:?}", run.error);
    let err = stderr_of(&run);
    let path = err.split("settings-path>>").nth(1).and_then(|r| r.split("<<settings-path").next()).unwrap_or_else(|| panic!("{err}"));
    assert_eq!(Path::new(path), st.data_dir.join("runs").join(format!("{}.gemini.json", s.run_id)), "the run's own settings file");
    let text = err.split("settings>>").nth(1).and_then(|r| r.split("<<settings").next()).unwrap_or_else(|| panic!("{err}"));
    let v: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(v, json!({"context": {"fileName": ["AGENTS.md", "GEMINI.md", "TEAM.md"]}, "advanced": {"ignoreLocalEnv": true}, "ui": {"theme": "x"}}));
    // your own file stays as it was, and the run's goes when the run ends
    assert!(std::fs::read_to_string(&yours).unwrap().contains(r#"["TEAM.md", "GEMINI.md"]"#));
    assert!(!Path::new(path).exists(), "the run's settings file is gone");
    // its prompt has the run line too
    assert!(section(&prompt_of(&run)).starts_with(&format!("## How this run works\n\n{}", run_line("900"))));
}
