//! HT-101 QA: an Other CLI that speaks ACP (kind `acp`), saved through save_clis (`clis::save`) as the node fake
//! (crates/gizai-agents/tests/fake-acp.cjs: `node '<path>' acp`, so it runs on Linux, macOS and Windows), runs the Chief's chat,
//! the heartbeat and a card, end to end with Hersir's own MCP server (the hersir-mcp shim):
//! - An answer streams, calls a tool of Hersir's (create_task makes the card) with no question shown, and ends; the next message
//!   resumes the session. The same for the habits of OpenCode, Grok Build, Antigravity and (HT-105) Muse Code.
//! - A question shows under Waiting for you; Allow, Always allow and Deny each send their option; without allow_always no Always
//!   allow is offered. A message written during the answer waits in the queue.
//! - The heartbeat (a run nobody watches) denies at once, and closes and deletes its session.
//! - A CLI without a system prompt gets the Chief's instructions in front of a new session's first prompt, not after a resume.
//! - An answer that filled more than 60% of the context (its `usage_update`) makes the next message start a new session with a
//!   hand-over.
//! - Not signed in: the answer fails with the kind's sign-in line, named by the CLI's name.
//! - A card's run on the kind ends with its HERSIR_RESULT line read; a stopped run continues its session.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, settings, tasks, team};
use gizai_lib::{AppState, chat as app_chat, mcp};
use serde_json::{Value, json};

pub(crate) const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-acp.cjs");
pub(crate) const SIGN_IN: &str = "Not signed in: sign in to this CLI in a terminal, as its own docs say, then try again.";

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

pub(crate) struct T {
    pub(crate) st: AppState,
    pub(crate) chief: String,
    pub(crate) main: String,
    /// The fake's own folder (FAKE_ACP_DIR): its calls and sessions.
    pub(crate) fake: PathBuf,
    /// HT-104 QA: the CLI's id.
    pub(crate) cli: String,
    pub(crate) _dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

/// HT-104 QA: the kinds of fake habits these flows run with. Grok Build (`grok`) is a kind of its own, started as
/// `<command> agent stdio`: here a script that starts the fake (`grok_command`), on Linux and macOS. HT-105 QA: Muse Code
/// (`muse`) too, started as `<command> acp` (`muse_command`), on Linux and macOS.
pub(crate) fn kinds() -> Vec<&'static str> {
    ["", "opencode", "grok", "antigravity", "muse"].into_iter().filter(|k| cfg!(unix) || !["grok", "muse"].contains(k)).collect()
}

/// HT-105 QA: a program `muse` in `dir` that starts the fake with its arguments (`muse acp`), as Muse Code's would be (Linux
/// and macOS).
#[cfg(unix)]
pub(crate) fn muse_command(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("muse");
    std::fs::write(&path, format!("#!/bin/sh\nexec node '{FAKE}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}
#[cfg(not(unix))]
pub(crate) fn muse_command(_dir: &Path) -> String {
    unreachable!("Muse Code's fake runs as `muse` on Linux and macOS")
}

/// HT-104 QA: a program in `dir` that starts the fake with its arguments, as `grok` would be (Linux and macOS).
#[cfg(unix)]
pub(crate) fn grok_command(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("grok");
    std::fs::write(&path, format!("#!/bin/sh\nexec node '{FAKE}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}
#[cfg(not(unix))]
pub(crate) fn grok_command(_dir: &Path) -> String {
    unreachable!("Grok Build's fake runs on Linux and macOS")
}

/// HT-107 QA: a program `agy` in `dir`, as Antigravity's would be (Linux and macOS): `agy login --status` answers as the
/// entry's FAKE_AGY_LOGIN says (none: signed in, exit 0; `no`: exit 1; `nokeyring`: exit 1 with the error agy gives without a
/// keyring; `odd`: exit 2), anything else starts the fake with its arguments (`agy acp`).
#[cfg(unix)]
pub(crate) fn agy_command(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("agy");
    std::fs::write(&path, format!("#!/bin/sh\n\
if [ \"$1 $2\" = \"login --status\" ]; then\n\
  case \"$FAKE_AGY_LOGIN\" in\n\
    no) echo 'You are not signed in. Run agy login.' >&2; exit 1 ;;\n\
    nokeyring) echo 'Checking your login'; echo 'Error: failed to retrieve token: secret keyring is locked' >&2; exit 1 ;;\n\
    odd) echo 'unexpected: boom' >&2; exit 2 ;;\n\
    *) echo 'Signed in with Google'; exit 0 ;;\n\
  esac\n\
fi\n\
exec node '{FAKE}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}
#[cfg(not(unix))]
pub(crate) fn agy_command(_dir: &Path) -> String {
    unreachable!("Antigravity's fake runs as `agy` on Linux and macOS")
}

/// HT-104 QA: the entry for the fake of habits `kind`: Grok Build (kind `grok`, its switch `claude_setup`) for "grok", else an
/// Other that speaks ACP. HT-107 QA: Antigravity (kind `antigravity`, `agy_command`) for "antigravity" on Linux and macOS; on
/// Windows an Other that speaks ACP with its habits. HT-105 QA: Muse Code (kind `muse`, `muse_command`) for "muse", on Linux
/// and macOS.
pub(crate) fn entry(dir: &Path, fake: &Path, kind: &str, claude_setup: bool, env: &[String]) -> Cli {
    let mut e = vec![format!("FAKE_ACP_DIR={}", fake.display()), format!("FAKE_KIND={kind}")];
    e.extend(env.iter().cloned());
    if kind == "grok" {
        Cli { name: "Grok (fake)".into(), kind: "grok".into(), command: grok_command(dir), env: e, claude_setup, ..Default::default() }
    } else if kind == "antigravity" && cfg!(unix) {
        Cli { name: "Antigravity (fake)".into(), kind: "antigravity".into(), command: agy_command(dir), env: e, ..Default::default() }
    } else if kind == "muse" {
        Cli { name: "Muse Code (fake)".into(), kind: "muse".into(), command: muse_command(dir), env: e, ..Default::default() }
    } else {
        Cli { name: "Fake ACP".into(), kind: "acp".into(), command: "node".into(), args: format!("'{FAKE}' acp"), env: e, ..Default::default() }
    }
}

/// Hersir with the Chief on an ACP CLI saved through save_clis, of the fake's habits `kind` ("" for every ability), project KADE,
/// Hersir's MCP server and the main chat.
pub(crate) async fn setup(kind: &str) -> T {
    setup_with(kind, false, &[]).await
}

/// HT-104 QA: `setup`, with Grok Build's switch and more lines for the entry.
pub(crate) async fn setup_with(kind: &str, claude_setup: bool, env: &[String]) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.mcp_shim = Some(shim());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    let mine = entry(dir.path(), &fake, kind, claude_setup, env);
    let want = mine.kind.clone();
    list.push(mine);
    let saved = gizai_lib::clis::save(&st, list).unwrap();
    let acp = saved.iter().find(|c| c.cli.kind == want).expect("saved");
    assert_eq!(acp.problem, None, "node is found: {:?}", acp.problem);
    if want == "acp" {
        assert_eq!(acp.cli.args, format!("'{FAKE}' acp"), "its arguments are kept");
    }
    assert!(acp.can.chat, "{:?}", acp.can);
    let cli = acp.cli.id.clone();
    projects_kade(&st);
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), adapter: cli.clone(), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    let main = app_chat::main_chat(&st).unwrap().id;
    T { st, chief, main, fake, cli, _dir: dir, _server: server }
}

fn projects_kade(st: &AppState) {
    gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
}

impl T {
    pub(crate) async fn send(&self, text: &str) -> tokio::task::JoinHandle<app_chat::TurnSummary> {
        app_chat::send(&self.st, Some(self.main.clone()), text.into(), None).await.unwrap().1
    }
    pub(crate) async fn turn(&self, text: &str) -> app_chat::TurnSummary {
        let done = self.send(text).await;
        tokio::time::timeout(Duration::from_secs(60), done).await.expect("turn finished").unwrap()
    }
    pub(crate) async fn ok(&self, text: &str) -> app_chat::TurnSummary {
        let s = self.turn(text).await;
        assert_eq!(s.status, "succeeded", "{s:?}");
        s
    }
    /// One line per start of the fake: {argv, kind, requests, prompts, answers, instructions, session, mcp}.
    pub(crate) fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.fake.join("fake-acp-calls.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    pub(crate) fn last(&self) -> Value {
        self.calls().pop().expect("a start of the fake")
    }
    pub(crate) fn session(&self) -> Option<String> {
        chat::get_thread(&self.st.db, &self.main).unwrap().session_id
    }
    /// The Chief's last answer in the main chat.
    pub(crate) fn answer(&self) -> String {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter().rev().find(|m| m.role == "agent").and_then(|m| m.body_md).unwrap_or_default()
    }
    pub(crate) async fn until(&self, what: &str, ok: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(30), "waited 30 s for {what}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

pub(crate) fn methods(call: &Value) -> Vec<String> {
    call["requests"].as_array().unwrap().iter().map(|r| r["method"].as_str().unwrap().to_string()).collect()
}

pub(crate) fn request<'a>(call: &'a Value, method: &str) -> &'a Value {
    &call["requests"].as_array().unwrap().iter().find(|r| r["method"] == method).unwrap_or_else(|| panic!("{method} in {call}"))["params"]
}

#[tokio::test]
async fn a_chat_answer_streams_calls_hersirs_tool_without_a_question_and_the_next_message_resumes_its_session() {
    for kind in kinds() {
        let t = setup(kind).await;
        t.ok("What is on the board?").await;
        // the answer as it was written, block by block: its first message, Hersir's tool (through Hersir's own server), its last
        let msgs = chat::messages(&t.st.db, &t.main).unwrap();
        assert_eq!(msgs.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(), ["user", "agent", "tool", "agent"], "{kind}");
        assert_eq!(msgs[1].body_md.as_deref(), Some("Sure, on it."), "{kind}");
        assert_eq!(msgs[2].tool_name.as_deref(), Some("mcp__hersir__get_overview"), "{kind}: as Hersir names it");
        // (the fake ends its answer with a HERSIR_RESULT line when its prompt names it: the Chief's instructions do, and a CLI
        // without a system prompt gets them in front of the prompt)
        assert!(t.answer().starts_with("Here is the overview."), "{kind}: {}", t.answer());
        let one = t.last();
        assert_eq!(one["mcp"], json!(["hersir"]), "{kind}: {one}");
        let argv = if kind == "grok" { json!(["agent", "stdio"]) } else { json!(["acp"]) };
        assert_eq!(one["argv"], argv, "{kind}");
        let new = request(&one, "session/new");
        assert_eq!(new["mcpServers"][0]["name"], "hersir", "{kind}");
        // its question about Hersir's tool was answered by the wire, and never showed
        assert_eq!(one["answers"].as_array().unwrap().len(), 1, "{kind}: {one}");
        // HT-105 QA: Muse Code's option is named allow_once
        let once = if kind == "muse" { "allow_once" } else { "allow-once" };
        assert!(one["answers"][0]["line"].as_str().unwrap().contains(&format!("\"optionId\":\"{once}\"")), "{kind}: {one}");
        assert!(gizai_lib::asks::open(&t.st).is_empty());
        let notes: Vec<_> = chat::messages(&t.st.db, &t.main).unwrap().into_iter()
            .filter(|m| m.meta.as_ref().and_then(|x| x.get("kind")).and_then(Value::as_str) == Some(gizai_lib::asks::PERMISSION_NOTE)).collect();
        assert!(notes.is_empty(), "{kind}: no answered question in the chat: {notes:?}");
        // as it was written: the answer's text came in parts (`agent_message_chunk`)
        let session = t.session().expect("the session is kept");
        assert_eq!(one["session"].as_str(), Some(session.as_str()), "{kind}");

        // the next message resumes it (HT-105 QA: Muse Code has no resume: it loads it)
        t.ok("And now?").await;
        let two = t.last();
        let m = methods(&two);
        let open = if kind == "muse" { "session/load" } else { "session/resume" };
        assert!(m.contains(&open.to_string()) && !m.contains(&"session/new".to_string()), "{kind}: {m:?}");
        assert_eq!(request(&two, open)["sessionId"].as_str(), Some(session.as_str()), "{kind}");
        assert_eq!(t.session().as_deref(), Some(session.as_str()), "{kind}");
        assert_eq!(t.answer(), "Here is the overview.", "{kind}: after a resume the prompt is the message alone");
    }
}

#[tokio::test]
async fn an_answer_streams_its_text_as_it_is_written() {
    let t = setup("").await;
    let done = t.send("What is on the board?\nFAKE_ASK Bash").await;
    // it waits on the question with its first message shown in the chat as it is written
    t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
    let run = gizai_lib::asks::open(&t.st)[0].run_id.clone();
    let log = gizai_core::runs::get(&t.st.db, &run).unwrap().log_path;
    let so_far = std::fs::read_to_string(&log).unwrap();
    assert!(so_far.contains("\"sessionUpdate\":\"agent_message_chunk\""), "the answer's text is in before it ended: {so_far}");
    assert!(!so_far.contains("\"stopReason\""), "{so_far}");
    gizai_lib::waiting::answer_permission(&t.st, &run, &gizai_lib::asks::open(&t.st)[0].ask.request_id, "allow").unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
}

#[tokio::test]
async fn a_question_shows_under_waiting_for_you_and_allow_always_allow_and_deny_each_send_their_option() {
    let t = setup("").await;
    for (answer, option, said) in [("allow", "allow-once", "Bash: allowed once"), ("always", "allow-always", "Bash: allowed always"),
                                   ("deny", "reject-once", "Bash: denied")] {
        let done = t.send("Run the tests\nFAKE_ASK Bash").await;
        t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
        let open = gizai_lib::asks::open(&t.st);
        assert_eq!(open.len(), 1);
        let a = &open[0];
        assert_eq!((a.ask.tool.as_str(), &a.ask.input["command"]), ("Bash", &json!("npm test")));
        assert_eq!(a.ask.suggestions.len(), 1, "Always allow is offered: {:?}", a.ask.suggestions);
        let id = format!("permission:{}:{}", a.run_id, a.ask.request_id);
        let waiting = gizai_lib::waiting::waiting(&t.st).await.unwrap();
        let entry = waiting.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("{id} under Waiting for you"));
        assert_eq!(entry.kind, "permission");
        assert_eq!(entry.commands.as_deref(), Some(&["npm test".to_string()][..]));
        gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, answer).unwrap();
        let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
        assert_eq!(s.status, "succeeded", "{answer}: {s:?}");
        assert!(gizai_lib::asks::open(&t.st).is_empty());
        let last = t.last();
        let line = last["answers"][0]["line"].as_str().unwrap();
        assert!(line.contains(&format!("\"optionId\":\"{option}\"")), "{answer}: {line}");
        assert!(t.answer().starts_with(said), "{answer}: {}", t.answer());
    }

    // FAKE_NO_ALWAYS: no Always allow to offer
    let done = t.send("Write it\nFAKE_ASK Write\nFAKE_NO_ALWAYS").await;
    t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
    let a = gizai_lib::asks::open(&t.st).remove(0);
    assert!(a.ask.suggestions.is_empty(), "{:?}", a.ask.suggestions);
    // Always allow without one is Allow
    gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, "always").unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert!(t.last()["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"allow-once\""));
}

#[tokio::test]
async fn a_message_written_during_an_answer_waits_in_the_queue() {
    let t = setup("").await;
    let done = t.send("Run it\nFAKE_ASK Bash").await;
    t.until("the question", || !gizai_lib::asks::open(&t.st).is_empty()).await;
    let (_, later) = app_chat::send(&t.st, Some(t.main.clone()), "One more thing".into(), None).await.unwrap();
    let later = tokio::time::timeout(Duration::from_secs(10), later).await.unwrap().unwrap();
    assert_eq!(later.status, "queued", "ACP takes no message during an answer: {later:?}");
    let a = gizai_lib::asks::open(&t.st).remove(0);
    gizai_lib::waiting::answer_permission(&t.st, &a.run_id, &a.ask.request_id, "allow").unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    // the queued message gets its own answer after this one
    t.until("the queued message's turn", || t.calls().iter().any(|c| c["prompts"].as_array().is_some_and(|p| p.iter().any(|x| x.as_str().is_some_and(|x| x.contains("One more thing")))))).await;
    let first = &t.calls()[0];
    assert!(!first["prompts"][0].as_str().unwrap().contains("One more thing"), "not into the answer under way");
}

#[tokio::test]
async fn the_heartbeat_denies_a_question_at_once_and_closes_and_deletes_its_session() {
    let t = setup("").await;
    let chief = team::agent(&t.st.db, &t.chief).unwrap();
    let h = gizai_lib::chat::start_heartbeat(&t.st, chief, "Look at the board.\nFAKE_ASK Bash".into(), vec![], vec![]).unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), h).await.unwrap().unwrap();
    assert!(gizai_lib::asks::open(&t.st).is_empty(), "nothing waits for you");
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = t.last();
    assert!(call["answers"][0]["line"].as_str().unwrap().contains("\"optionId\":\"reject-once\""), "denied at once: {call}");
    let m = methods(&call);
    assert!(m.ends_with(&["session/close".to_string(), "session/delete".to_string()]), "{m:?}");
    assert!(s.summary.as_deref().is_some_and(|x| x.contains("npm test")), "its summary says what was denied: {:?}", s.summary);
    let sessions: Value = serde_json::from_str(&std::fs::read_to_string(t.fake.join("fake-acp-sessions.json")).unwrap()).unwrap();
    assert!(sessions.as_object().unwrap().get(call["session"].as_str().unwrap()).is_none(), "deleted: {sessions}");
}

#[tokio::test]
async fn a_cli_without_a_system_prompt_gets_the_instructions_in_front_of_the_first_prompt_only() {
    // the Chief's instructions, as a CLI with a system prompt gets them
    let t = setup("").await;
    t.ok("Hello").await;
    let one = t.last();
    assert_eq!(one["instructions"], "system prompt");
    let instructions = request(&one, "session/new")["systemPrompt"]["text"].as_str().unwrap().to_string();
    assert!(instructions.contains("Chief"), "{instructions}");
    let first_line = instructions.lines().next().unwrap().to_string();
    assert!(!one["prompts"][0].as_str().unwrap().contains(&first_line), "not in the prompt as well");
    drop(t);
    for kind in ["opencode", "antigravity"] {
        let t = setup(kind).await;
        t.ok("Hello").await;
        let one = t.last();
        assert!(one["instructions"].is_null(), "{kind}: {one}");
        assert!(request(&one, "session/new").get("systemPrompt").is_none(), "{kind}");
        let prompt = one["prompts"][0].as_str().unwrap();
        assert!(prompt.starts_with(&format!("{first_line}\n")), "{kind}: the instructions in front: {}", &prompt[..prompt.len().min(300)]);
        assert!(prompt.contains("\n\n[Hersir: today is ") && prompt.ends_with("Hello"), "{kind}: then the message: {prompt}");
        t.ok("Next").await;
        let two = t.last();
        assert!(methods(&two).contains(&"session/resume".to_string()), "{kind}");
        assert!(!two["prompts"][0].as_str().unwrap().contains(&first_line), "{kind}: not again after a resume: {}", two["prompts"][0]);
    }
}

#[tokio::test]
async fn an_answer_that_filled_more_than_60_percent_of_the_context_makes_the_next_message_start_fresh() {
    let t = setup("").await;
    t.ok("Look around FAKE_CONTEXT 110000").await;
    let first = t.session().unwrap();
    let s = chat::session_state(&t.st.db, &t.main).unwrap();
    assert_eq!((s.context_tokens, s.window), (Some(110_000), Some(200_000)), "from its usage_update");
    t.ok("Next").await;
    assert!(methods(&t.last()).contains(&"session/resume".to_string()));
    assert_eq!(t.session().as_deref(), Some(first.as_str()));

    t.ok("Even more FAKE_CONTEXT 130000").await;
    assert_eq!(chat::session_state(&t.st.db, &t.main).unwrap().context_tokens, Some(130_000));
    t.ok("Next again").await;
    let call = t.last();
    let m = methods(&call);
    assert!(m.contains(&"session/new".to_string()) && !m.contains(&"session/resume".to_string()), "{m:?}");
    assert_ne!(t.session().as_deref(), Some(first.as_str()));
    let prompt = call["prompts"][0].as_str().unwrap();
    assert!(prompt.contains("(This chat goes on in a new session, as the last session's context was more than 60% full"), "{prompt}");
    assert!(prompt.ends_with("Next again"), "{prompt}");
    let fresh = chat::messages(&t.st.db, &t.main).unwrap().into_iter()
        .filter(|m| m.role == "system" && m.body_md.as_deref() == Some(app_chat::STARTED_FRESH)).count();
    assert_eq!(fresh, 1);
}

#[tokio::test]
async fn not_signed_in_the_answer_fails_with_the_kinds_sign_in_line() {
    let t = setup("").await;
    let s = t.turn("Hi FAKE_NOT_LOGGED_IN").await;
    assert_eq!(s.status, "failed", "{s:?}");
    assert_eq!(s.error.as_deref(), Some(format!("Fake ACP: {SIGN_IN}").as_str()), "{s:?}");
    let s = t.turn("Hi FAKE_CHAT_FAIL").await;
    assert_eq!(s.error.as_deref(), Some("Fake ACP: Internal error: the fake failed"), "{s:?}");
}

// ---- a card's run ----

pub(crate) fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

#[tokio::test]
async fn a_cards_run_on_the_kind_ends_with_its_result_line_read_and_a_stopped_run_continues_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let fake = dir.path().join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let st = gizai_lib::test_state(dir.path());
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(Cli { name: "Fake ACP".into(), kind: "acp".into(), command: "node".into(), args: format!("'{FAKE}' acp"),
                    env: vec![format!("FAKE_ACP_DIR={}", fake.display())], ..Default::default() });
    let cli = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.kind == "acp").unwrap().cli.id;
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
    assert!(!run.session_id.as_deref().unwrap_or_default().is_empty(), "its session is kept: {run:?}");
    let call = calls().pop().unwrap();
    assert!(call["prompts"][0].as_str().unwrap().contains("HERSIR_RESULT"), "the card's prompt went through the wire");
    assert_eq!(call["mcp"], json!([]), "a card's run gets no MCP server of Hersir's");
    let evs: Vec<_> = gizai_lib::runs::events_for(&st, &run.id).into_iter().map(|e| e.event).collect();
    assert!(evs.iter().any(|e| matches!(e, gizai_agents::stream::RunEvent::Init { .. })), "{evs:?}");
    assert!(evs.iter().any(|e| matches!(e, gizai_agents::stream::RunEvent::Result { is_error: false, .. })), "{evs:?}");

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
    let stopped = gizai_core::runs::get(&st.db, &run_id).unwrap();
    let session = stopped.session_id.clone().filter(|s| !s.is_empty()).expect("the stopped run's session");
    let (again, done) = gizai_lib::runs::continue_run(&st, &run_id, None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(60), done).await.unwrap().unwrap();
    assert_eq!(s.run_id, again);
    let call = calls().pop().unwrap();
    assert_eq!(request(&call, "session/resume")["sessionId"].as_str(), Some(session.as_str()), "{call}");
    assert!(!methods(&call).contains(&"session/new".to_string()));
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "{:?}", s.error);

    // not signed in: the run couldn't start working, so the card goes on hold with the kind's sign-in line
    let task3 = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    tasks::update(&st.db, &st.you_id, &task3, TaskPatch { description_md: Some("FAKE_NOT_LOGGED_IN".into()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task3, None, None).await.unwrap();
    assert_eq!(s.status, "failed", "{s:?}");
    assert!(s.error.as_deref().is_some_and(|e| e.contains(SIGN_IN)), "{s:?}");
    let card = tasks::get(&st.db, &task3).unwrap();
    assert!(card.hold.is_some(), "the card is on hold: {card:?}");
    assert!(card.hold_reason.as_deref().is_some_and(|r| r.contains("Not signed in:")), "{:?}", card.hold_reason);
}
