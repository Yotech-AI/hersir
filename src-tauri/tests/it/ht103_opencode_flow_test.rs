//! HT-103 QA: OpenCode as a kind of its own (`opencode`), saved through save_clis (`clis::save`) with a program named opencode
//! that is the node fake (crates/gizai-agents/tests/fake-opencode.cjs: `acp` is fake-acp.cjs with OpenCode's habits; a shell
//! script, on Windows opencode.cmd), runs HT-101's flows end to end with Hersir's own MCP server (the hersir-mcp shim):
//! - An answer streams, calls Hersir's tool (named hersir_<tool> by OpenCode) with no question shown, and ends; the next message
//!   resumes the session. The Chief's instructions go in OPENCODE_CONFIG_CONTENT, not in the prompt.
//! - A question: Allow, Always allow and Deny each send their option.
//! - The heartbeat (a board check) denies at once, and closes and deletes its session.
//! - An answer that filled more than 60% of the context makes the next message start fresh with a hand-over.
//! - Not signed in: Settings → Coding CLIs says no with `opencode auth login`, and the answer fails with it.
//! - A card's run ends with its HERSIR_RESULT line read; a stopped run continues its session.
//! - Every OpenCode command Hersir started other than `acp` had `--standalone`.
//! - An OpenCode entry saved as Other before stays Other with its own arguments.
//! - HT-117 QA: each answer counts its own turn's tokens, as an `acp` entry's does, and the session's totals add up.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, settings, tasks, team};
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-opencode.cjs");
const SIGN_IN: &str = "Not signed in: run `opencode auth login` in a terminal, then try again.";

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp")).with_extension(std::env::consts::EXE_EXTENSION);
    BUILT.call_once(|| {
        if path.is_file() {
            return;
        }
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// A program named opencode in `dir` that is the node fake: a shell script, on Windows opencode.cmd.
fn wrapper(dir: &Path) -> PathBuf {
    let node = gizai_agents::os::find_in("node", &std::env::var_os("PATH").unwrap_or_default()).expect("node on the PATH");
    if cfg!(windows) {
        let p = dir.join("opencode.cmd");
        std::fs::write(&p, format!("@\"{}\" \"{FAKE}\" %*\r\n", node.display())).unwrap();
        p
    } else {
        let p = dir.join("opencode");
        std::fs::write(&p, format!("#!/bin/sh\nexec '{}' '{FAKE}' \"$@\"\n", node.display())).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }
}

/// Every start of the fake opencode: {argv, config (OPENCODE_CONFIG_CONTENT)}.
fn starts(fake: &Path) -> Vec<Value> {
    std::fs::read_to_string(fake.join("fake-opencode-starts.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// Every start other than `acp` had `--standalone`.
fn all_standalone(fake: &Path) {
    let all = starts(fake);
    assert!(!all.is_empty());
    for s in all.iter().filter(|s| s["argv"] != json!(["acp"])) {
        assert!(s["argv"].as_array().unwrap().iter().any(|a| a == "--standalone"), "without --standalone: {s}");
    }
}

/// An entry of the kind opencode, the program `bin`, with `env` lines.
fn opencode_cli(bin: &Path, env: Vec<String>) -> Cli {
    // its arguments are left out: Hersir starts `opencode acp`
    Cli { name: "OpenCode".into(), kind: "opencode".into(), command: bin.display().to_string(), args: "run -m {model} {prompt}".into(), env,
          ..Default::default() }
}

struct T {
    st: AppState,
    chief: String,
    main: String,
    /// The fake's own folder (FAKE_ACP_DIR): its calls, sessions and starts.
    fake: PathBuf,
    _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// Hersir with the Chief on OpenCode saved through save_clis, project KADE, Hersir's MCP server and the main chat. `env`: more
/// lines of the entry.
async fn setup(env: &[&str]) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let bin = wrapper(dir.path());
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    let mut lines = vec![format!("FAKE_ACP_DIR={}", fake.display())];
    lines.extend(env.iter().map(|s| s.to_string()));
    list.push(opencode_cli(&bin, lines));
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let oc = saved.iter().find(|c| c.cli.kind == "opencode").expect("saved");
    assert_eq!(oc.problem, None, "the program is found: {:?}", oc.problem);
    assert!(oc.can.chat, "{:?}", oc.can);
    let cli = oc.cli.id.clone();
    gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), adapter: cli.clone(), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, fake, _dir: dir, _server: server }
}

impl T {
    async fn send(&self, text: &str) -> tokio::task::JoinHandle<app_chat::TurnSummary> {
        app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap().1
    }
    async fn turn(&self, text: &str) -> app_chat::TurnSummary {
        let done = self.send(text).await;
        tokio::time::timeout(Duration::from_secs(60), done).await.expect("turn finished").unwrap()
    }
    async fn ok(&self, text: &str) -> app_chat::TurnSummary {
        let s = self.turn(text).await;
        assert_eq!(s.status, "succeeded", "{s:?}");
        s
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.fake.join("fake-acp-calls.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn last(&self) -> Value {
        self.calls().pop().expect("a start of the fake")
    }
    fn session(&self) -> Option<String> {
        chat::get_thread(&self.st.db, &self.main).unwrap().session_id
    }
    fn answer(&self) -> String {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter().rev().find(|m| m.role == "agent").and_then(|m| m.body_md).unwrap_or_default()
    }
    async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn methods(call: &Value) -> Vec<String> {
    call["requests"].as_array().unwrap().iter().map(|r| r["method"].as_str().unwrap().to_string()).collect()
}

fn request<'a>(call: &'a Value, method: &str) -> &'a Value {
    &call["requests"].as_array().unwrap().iter().find(|r| r["method"] == method).unwrap_or_else(|| panic!("{method} in {call}"))["params"]
}

/// HT-117 QA: ACP's `end_turn` gives each answer's own usage (the fake: 1000 input and 100 output tokens), so every answer's chat
/// run has 1000 and 100 and the session's totals grow by them. Before HT-117 OpenCode went by Claude Code's session totals: its
/// second answer showed 0 and 0, and the totals stayed 1000/100.
#[tokio::test]
async fn each_opencode_answer_counts_its_own_turns_tokens_and_the_session_totals_add_up() {
    let t = setup(&[]).await;
    let own = |run_id: &str| {
        let run = gizai_core::runs::get(&t.st.db, run_id).unwrap();
        (run.input_tokens, run.output_tokens)
    };
    let totals = || {
        let th = chat::get_thread(&t.st.db, &t.main).unwrap();
        (th.input_tokens, th.output_tokens)
    };
    let one = t.ok("What is on the board?").await;
    assert_eq!((own(&one.run_id), totals()), ((1_000, 100), (1_000, 100)));
    let two = t.ok("Next").await;
    assert!(methods(&t.last()).contains(&"session/resume".to_string()), "the same session");
    assert_eq!(own(&two.run_id), (1_000, 100), "its own tokens, not 0 and 0");
    assert_eq!(totals(), (2_000, 200));
    // a failed answer with no result: no tokens of its own, and the earlier totals stay
    let failed = t.turn("Look around FAKE_CHAT_FAIL").await;
    assert_eq!(failed.status, "failed", "{failed:?}");
    assert_eq!((own(&failed.run_id), totals()), ((0, 0), (2_000, 200)));
}

#[tokio::test]
async fn an_opencode_answer_calls_hersirs_tool_without_a_question_gets_the_instructions_in_its_config_and_the_next_message_resumes() {
    let t = setup(&[]).await;
    t.ok("What is on the board?").await;
    let msgs = chat::messages(&t.st.db, &t.main).unwrap();
    assert_eq!(msgs.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), ["user", "agent", "tool", "agent"]);
    assert_eq!(msgs[1].body_md.as_deref(), Some("Sure, on it."));
    assert_eq!(msgs[2].tool_name.as_deref(), Some("mcp__hersir__get_overview"), "hersir_get_overview, as Hersir names it");
    assert_eq!(t.answer(), "Here is the overview.", "the instructions weren't in the prompt");
    let one = t.last();
    assert_eq!(one["kind"], "opencode");
    assert_eq!(one["argv"], json!(["acp"]), "the entry's own arguments are left out");
    assert_eq!(one["mcp"], json!(["hersir"]));
    assert!(one["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"allow-once\""), "{one}");
    assert!(gizai_lib::asks::open(&t.st).is_empty());
    let new = request(&one, "session/new");
    assert!(new.get("systemPrompt").is_none());
    assert!(!methods(&one).contains(&"authenticate".to_string()), "no authenticate: {:?}", methods(&one));
    // the Chief's instructions: a file named in OPENCODE_CONFIG_CONTENT's instructions, not the prompt
    let acp_start = starts(&t.fake).into_iter().rfind(|s| s["argv"] == json!(["acp"])).unwrap();
    let config: Value = serde_json::from_str(acp_start["config"].as_str().expect("OPENCODE_CONFIG_CONTENT")).unwrap();
    let file = config["instructions"][0].as_str().unwrap();
    let instructions = std::fs::read_to_string(file).unwrap();
    assert!(instructions.contains("Chief"), "{instructions}");
    let first_line = instructions.lines().find(|l| !l.trim().is_empty()).unwrap();
    assert!(!one["prompts"][0].as_str().unwrap().contains(first_line), "not in the prompt as well");
    let session = t.session().expect("the session is kept");

    t.ok("And now?").await;
    let two = t.last();
    let m = methods(&two);
    assert!(m.contains(&"session/resume".to_string()) && !m.contains(&"session/new".to_string()), "{m:?}");
    assert_eq!(request(&two, "session/resume")["sessionId"].as_str(), Some(session.as_str()));
    assert_eq!(t.session().as_deref(), Some(session.as_str()));
    all_standalone(&t.fake);
}

#[tokio::test]
async fn an_opencode_question_is_allowed_always_allowed_and_denied_from_the_chat() {
    let t = setup(&[]).await;
    for (answer, option, said) in [("allow", "allow-once", "Bash: allowed once"), ("always", "allow-always", "Bash: allowed always"),
                                   ("deny", "reject-once", "Bash: denied")] {
        let done = t.send("Run the tests\nFAKE_ASK Bash").await;
        t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
        let a = gizai_lib::asks::open(&t.st).remove(0);
        assert_eq!((a.ask.tool.as_str(), &a.ask.input["command"]), ("Bash", &json!("npm test")));
        let id = format!("permission:{}:{}", a.run_id, a.ask.request_id);
        assert!(gizai_lib::waiting::waiting(&t.st).await.unwrap().iter().any(|w| w.id == id), "{id} under Waiting for you");
        gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        let line = t.last()["answers"][0]["line"].as_str().unwrap().to_string();
        assert!(line.contains(&format!("\"optionId\":\"{option}\"")), "{answer}: {line}");
        assert!(t.answer().starts_with(said), "{answer}: {}", t.answer());
    }
}

#[tokio::test]
async fn an_opencode_board_check_denies_at_once_and_closes_and_deletes_its_session() {
    let t = setup(&[]).await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.\nFAKE_ASK Bash".into(), vec![], vec![]).unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap();
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = t.last();
    assert_eq!(call["kind"], "opencode");
    assert!(call["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"reject-once\""), "denied at once: {call}");
    let m = methods(&call);
    assert!(m.ends_with(&["session/close".to_string(), "session/delete".to_string()]), "{m:?}");
    all_standalone(&t.fake);
}

#[tokio::test]
async fn an_opencode_answer_that_filled_more_than_60_percent_makes_the_next_message_start_fresh_with_a_hand_over() {
    let t = setup(&[]).await;
    t.ok("Look around FAKE_CONTEXT 130000").await;
    let first = t.session().unwrap();
    t.ok("Next again").await;
    let call = t.last();
    let m = methods(&call);
    assert!(m.contains(&"session/new".to_string()) && !m.contains(&"session/resume".to_string()), "{m:?}");
    assert_ne!(t.session().as_deref(), Some(first.as_str()));
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("(This chat goes on in a new session, as the last session's context was more than 60% full"), "{prompt}");
    assert!(prompt.ends_with("Next again"), "{prompt}");
}

#[tokio::test]
async fn not_signed_in_to_opencode_the_row_says_opencode_auth_login_and_the_answer_fails_with_it() {
    let t = setup(&["FAKE_NOT_LOGGED_IN=1"]).await;
    // Settings → Coding CLIs: `opencode auth list --format json --standalone` answers [] (the fake's default)
    let row = gizai_lib::clis::list(&t.st).unwrap().into_iter().find(|c| c.cli.kind == "opencode").unwrap();
    assert_eq!((row.login, row.login_hint), ("no", Some("opencode auth login")));
    let s = t.turn("Hi").await;
    assert_eq!(s.status, "failed", "{s:?}");
    assert_eq!(s.error.as_deref(), Some(format!("OpenCode: {SIGN_IN}").as_str()), "{s:?}");
    // signed in: yes (an entry with other lines is asked again)
    let mut list: Vec<Cli> = gizai_lib::clis::list(&t.st).unwrap().into_iter().map(|c| c.cli).collect();
    let oc = list.iter_mut().find(|c| c.kind == "opencode").unwrap();
    oc.env.retain(|l| !l.starts_with("FAKE_NOT_LOGGED_IN"));
    oc.env.push(r#"FAKE_AUTH_LIST=[{"provider":"opencode","type":"api"}]"#.into());
    let saved = gizai_lib::clis::save(&t.st, list).unwrap();
    let row = saved.into_iter().find(|c| c.cli.kind == "opencode").unwrap();
    assert_eq!(row.login, "yes");
    let auth: Vec<_> = starts(&t.fake).into_iter().filter(|s| s["argv"][0] == "auth").collect();
    assert!(!auth.is_empty());
    for s in &auth {
        assert_eq!(s["argv"], json!(["auth", "list", "--format", "json", "--standalone"]));
    }
    all_standalone(&t.fake);
}

#[tokio::test]
async fn an_opencode_entry_saved_as_other_before_stays_other_with_its_own_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let bin = wrapper(dir.path());
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(Cli { name: "OpenCode".into(), kind: "other".into(), command: bin.display().to_string(), args: "run -m {model} {prompt}".into(),
                    ..Default::default() });
    gizai_lib::clis::save(&st, list).unwrap();
    let all = gizai_lib::clis::list(&st).unwrap();
    let oc = all.iter().find(|c| c.cli.name == "OpenCode").unwrap();
    assert_eq!((oc.cli.kind.as_str(), oc.cli.args.as_str()), ("other", "run -m {model} {prompt}"));
    assert_eq!(oc.login, "unknown", "an Other isn't asked whether you are signed in");
    let launch = gizai_lib::clis::launch(&st, &oc.cli, None).unwrap();
    assert_eq!(launch.spec.kind, gizai_agents::cli::Kind::Other);
    assert_eq!(launch.spec.args, "run -m {model} {prompt}");
    assert!(starts(dir.path()).is_empty() && !dir.path().join("fake-opencode-starts.jsonl").exists());
}

// ---- a card's run ----

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

#[tokio::test]
async fn a_cards_run_on_opencode_ends_with_its_result_line_read_and_a_stopped_run_continues_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let bin = wrapper(dir.path());
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(opencode_cli(&bin, vec![format!("FAKE_ACP_DIR={}", fake.display())]));
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "opencode").unwrap().cli.id;
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let agent = tasks::get(&st.db, &task).unwrap().assignee_id.unwrap();
    let name = team::agent(&st.db, &agent).unwrap().name;
    team::update_agent(&st.db, &st.you_id, &agent, AgentInput { name, role_key: "backend".into(), adapter: cli.clone(), ..Default::default() }).unwrap();
    let calls = || -> Vec<Value> {
        std::fs::read_to_string(fake.join("fake-acp-calls.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    };

    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);
    assert_eq!(tasks::get(&st.db, &task).unwrap().state_name, "Testing");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!(run.adapter.as_deref(), Some(cli.as_str()));
    assert_eq!(run.summary_md.as_deref(), Some("Done by the fake ACP CLI."));
    let call = calls().pop().unwrap();
    assert_eq!((call["kind"].as_str(), &call["argv"]), (Some("opencode"), &json!(["acp"])));
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("HERSIR_RESULT"), "the card's prompt went through the wire");
    assert!(prompt.contains(gizai_agents::prompt::OPENCODE_ALLOWS), "How this run works says what OpenCode allows");

    // a run stopped part-way continues its session
    let task2 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    tasks::update(&st.db, &st.you_id, &task2, TaskPatch { description_md: Some("Take your time. FAKE_CHAT_HANG".into()), ..Default::default() }).unwrap();
    let (run_id, done) = gizai_lib::runs::start(&st, &task2, None, None, "manual").await.unwrap();
    let log = gizai_core::runs::get(&st.db, &run_id).unwrap().log_path;
    let t0 = Instant::now();
    while !std::fs::read_to_string(Path::new(&log).with_extension("stderr.log")).unwrap_or_default().contains("\"method\":\"session/prompt\"") {
        assert!(t0.elapsed() < Duration::from_secs(30), "the run's prompt went in");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    gizai_lib::runs::stop(&st, &run_id);
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    assert_eq!(s.status, "cancelled", "{s:?}");
    let session = gizai_core::runs::get(&st.db, &run_id).unwrap().session_id.filter(|s| !s.is_empty()).expect("the stopped run's session");
    let (_, done) = gizai_lib::runs::continue_run(&st, &run_id, None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    let call = calls().pop().unwrap();
    assert_eq!(request(&call, "session/resume")["sessionId"].as_str(), Some(session.as_str()), "{call}");
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);

    // not signed in: the card goes on hold with OpenCode's sign-in line
    let task3 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    tasks::update(&st.db, &st.you_id, &task3, TaskPatch { description_md: Some("FAKE_NOT_LOGGED_IN".into()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task3, None, None).await.unwrap();
    assert_eq!(s.status, "failed", "{s:?}");
    assert!(s.error.as_deref().is_some_and(|e| e.contains(SIGN_IN)), "{s:?}");
    let card = tasks::get(&st.db, &task3).unwrap();
    assert!(card.hold_reason.as_deref().is_some_and(|r| r.contains("opencode auth login")), "{:?}", card.hold_reason);
    all_standalone(&fake);
}
