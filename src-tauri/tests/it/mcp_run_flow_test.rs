// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
// GA-39, HT-17, HT-19, HT-20: what a task run and the Chief's chat get of MCP servers, end to end with fake Claude Codes
// (crates/gizai-agents/tests/fake-claude-mcp-run.sh and fake-claude-mcp-chat.py keep their argv and a copy of the MCP
// config while the run lives), never the real one; secrets live in the in-memory keychain of `test_state`.
// HT-20: Hersir keeps no list of MCP servers. Until an install's first start on HT-20 it still has what it kept before
// (`had_before`: the list, its secrets and an agent's switches): a run and a chat turn get none of it. A chat turn's
// `--mcp-config` holds `hersir` and nothing else; a card's run on Claude Code gets no `--mcp-config` at all.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_agents::mcp_run::UNTRUSTED;
use gizai_agents::stream::RunEvent;
use gizai_core::clis::Cli;
use gizai_core::model::{AgentInput, ProjectInput};
use gizai_lib::AppState;
use serde_json::{Value, json};

const FAKE_RUN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-mcp-run.sh");
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-mcp-chat.py");
const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
/// An init line with gizai connected, otus failed, docs needs-auth and wiki connected.
const INIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fixtures/run-mcp-init.jsonl");

const OTUS_SECRET: &str = "otus-env-SECRET-7f3a";
const DOCS_HEADER: &str = "docs-header-SECRET-91bc";
const DOCS_TOKEN: &str = "docs-token-SECRET-c0de";
const JIRA_HEADER: &str = "jira-header-SECRET-5e5e";

/// What Hersir kept before HT-20, as an install still has it until its first start on HT-20: the MCP servers in
/// `mcp_servers` (name, secret line's name, its value: an env line, a header line or a sign-in), their values in the
/// keychain under Hersir's keys, and each switched on for `agent` in its `mcp_extra_json`.
/// A test state whose keychain is one in memory, the test's own: never the system's, and never a file other tests write too.
fn memory_state(dir: &Path) -> AppState {
    let mut st = gizai_lib::test_state(dir);
    st.keychain = std::sync::Arc::new(gizai_agents::secrets::MemoryKeychain::default());
    st
}

fn had_before(st: &AppState, agent: &str, servers: &[(&str, &str, &str)]) {
    let mut list = vec![];
    for (name, line, secret) in servers {
        let id = format!("s-{name}");
        let (entry, key) = match *line {
            "oauth" => (json!({"id": id, "name": name, "transport": "http", "url": format!("https://{name}.example.test/mcp")}), format!("mcp/{id}/oauth")),
            l if l.starts_with("X-") => (json!({"id": id, "name": name, "transport": "http", "url": format!("https://{name}.example.test/mcp"),
                                               "headerNames": [l]}), format!("mcp/{id}/header/{l}")),
            l => (json!({"id": id, "name": name, "transport": "stdio", "command": format!("{name}-mcp"), "envNames": [l]}), format!("mcp/{id}/env/{l}")),
        };
        list.push(entry);
        st.keychain.set(&key, secret).unwrap();
    }
    gizai_core::settings::set(&st.db, "mcp_servers", &list).unwrap();
    let mcp: Vec<Value> = servers.iter().map(|(name, ..)| json!({"serverId": format!("s-{name}"), "on": true, "toolsOff": [], "trusted": true})).collect();
    st.db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![agent, json!({"mcp": mcp}).to_string()])?;
        Ok(())
    }).unwrap();
}

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// Adds a CLI in Settings → Coding CLIs and returns its id.
fn add_cli(st: &AppState, name: &str, kind: &str, command: &str, env: &[String]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.to_vec(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

/// Puts the backend agent of `test_task` on the CLI `cli` and returns its id.
fn put_agent_on(st: &AppState, cli: &str) -> String {
    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: cli.into(), ..Default::default() }).unwrap();
    agent.actor_id
}

/// A card for the backend agent on a fake Claude Code that keeps what it got in `out`.
struct RunSetup {
    tmp: tempfile::TempDir,
    st: AppState,
    task: String,
    agent: String,
    out: PathBuf,
}

/// `init`: the fake's init line names MCP servers (fixtures/run-mcp-init.jsonl).
fn run_setup(init: bool) -> RunSetup {
    let tmp = tempfile::tempdir().unwrap();
    let st = memory_state(tmp.path());
    let repo = git_repo(tmp.path());
    // never the real claude, whatever the agent runs on
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let out = tmp.path().join("fake-out");
    let mut env = vec![format!("FAKE_MCP_OUT={}", out.display())];
    if init {
        env.push(format!("FAKE_MCP_INIT={INIT}"));
    }
    let cli = add_cli(&st, "Claude Code (mcp)", "claude_code", FAKE_RUN, &env);
    let agent = put_agent_on(&st, &cli);
    RunSetup { tmp, st, task, agent, out }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The fake's arguments, one per line.
fn argv_of(out: &Path) -> Vec<String> {
    read(&out.join("argv")).lines().map(str::to_string).collect()
}

/// The values after `flag`, up to the next `--` option. GA-318: `--allowedTools` and `--disallowedTools` go as one argument,
/// `<flag>=<rule>,<rule>,…`: their rules, split at the commas outside parentheses as Claude Code splits them.
fn values(argv: &[String], flag: &str) -> Vec<String> {
    if flag.ends_with("Tools") {
        assert!(!argv.iter().any(|a| a == flag), "GA-318: {flag} as an argument of its own: {argv:?}");
        let prefix = format!("{flag}=");
        let Some(v) = argv.iter().find_map(|a| a.strip_prefix(prefix.as_str())) else { return vec![] };
        let (mut out, mut rule, mut depth) = (vec![], String::new(), 0);
        for c in v.chars() {
            match c {
                ',' if depth == 0 => out.push(std::mem::take(&mut rule)),
                _ => {
                    depth += (c == '(') as i32 - (c == ')') as i32;
                    rule.push(c);
                }
            }
        }
        out.push(rule);
        return out;
    }
    let Some(at) = argv.iter().position(|a| a == flag) else { return vec![] };
    argv[at + 1..].iter().take_while(|a| !a.starts_with("--")).cloned().collect()
}

fn has(list: &[String], s: &str) -> bool {
    list.iter().any(|x| x == s)
}

/// The run's events as the Run panel shows them (live, else read back from its log).
fn events(st: &AppState, run_id: &str) -> Vec<RunEvent> {
    gizai_lib::runs::events_for(st, run_id).into_iter().map(|e| e.event).collect()
}

fn notes(evs: &[RunEvent]) -> Vec<String> {
    evs.iter().filter_map(|e| match e { RunEvent::Note { text } => Some(text.clone()), _ => None }).collect()
}

/// Gizai's own note lines at the top of the run's log.
fn log_notes(log: &str) -> Vec<String> {
    log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["type"] == "gizai_note").map(|v| v["text"].as_str().unwrap().to_string()).collect()
}

/// Every file under `dir` (sockets and the like left out) that holds `needle`.
fn files_holding(dir: &Path, needle: &str, skip: &[&str]) -> Vec<PathBuf> {
    let mut hits = vec![];
    let Ok(entries) = std::fs::read_dir(dir) else { return hits };
    for e in entries.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            hits.extend(files_holding(&p, needle, skip));
        } else if ft.is_file() && !skip.iter().any(|s| p.file_name().is_some_and(|n| n == *s)) {
            let bytes = std::fs::read(&p).unwrap_or_default();
            if bytes.windows(needle.len()).any(|w| w == needle.as_bytes()) {
                hits.push(p);
            }
        }
    }
    hits
}

fn config_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".mcp.json")).collect())
        .unwrap_or_default()
}


// ---- HT-19, HT-20: a Claude Code card's run goes on your CLI's own setup ----
// It gets none of what Hersir kept of MCP servers: no MCP config of Hersir's, no --strict-mcp-config, no MCP tools allowed
// or refused, and no secret of theirs; it has the MCP servers of your own settings and the project's. (Before HT-19 the
// tests here checked the run's own 0600 config and its secrets, its tools' rules, the servers left out and why, and the
// servers Claude Code signs in to: GA-39, GA-120, GA-262. Codex and Other, and the Chief's chat, are below.)

#[tokio::test]
async fn a_claude_code_run_gets_none_of_the_servers_hersir_had_their_tool_rules_or_their_secrets() {
    let t = run_setup(false);
    let st = &t.st;
    had_before(st, &t.agent, &[("otus", "OTUS_TOKEN", OTUS_SECRET), ("docs", "X-Api-Key", DOCS_HEADER), ("jira", "X-Jira-Key", JIRA_HEADER),
                               ("figma", "oauth", DOCS_TOKEN)]);

    let s = gizai_lib::runs::run_once(st, &t.task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let argv = argv_of(&t.out);
    for gone in ["--strict-mcp-config", "--mcp-config"] {
        assert!(!has(&argv, gone), "{gone} in {argv:?}");
    }
    assert!(!argv.iter().any(|a| a.starts_with("--allowedTools") || a.contains("mcp__")), "{argv:?}");
    assert_eq!(values(&argv, "--setting-sources"), ["user,project,local"], "{argv:?}");
    assert!(!t.out.join("mcp.json").exists(), "no MCP config of Hersir's");
    assert!(config_files(&st.data_dir.join("runs")).is_empty(), "{:?}", config_files(&st.data_dir.join("runs")));
    // its MCP servers and web tools are your own, so its prompt says that outside content is data, once, at its end
    let prompt = read(&t.out.join("prompt"));
    assert_eq!(prompt.matches(UNTRUSTED).count(), 1, "{prompt}");
    assert!(prompt.trim_end().ends_with(UNTRUSTED), "{prompt}");
    // nothing of the agent's goes in, so nothing is left out of it, and no note on MCP servers
    let evs = events(st, &s.run_id);
    assert!(notes(&evs).iter().all(|n| !n.contains("Left out") && !n.contains("MCP")), "{:?}", notes(&evs));
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert!(log_notes(&read(Path::new(&run.log_path))).iter().all(|n| !n.contains("Left out")));
    // no secret reaches the fake, the run's events, its row, or any file Hersir keeps
    let evs = serde_json::to_string(&evs).unwrap();
    let row = format!("{run:?} {}", serde_json::to_string(&run).unwrap());
    for secret in [OTUS_SECRET, DOCS_HEADER, DOCS_TOKEN, JIRA_HEADER] {
        assert!(!evs.contains(secret) && !row.contains(secret), "{secret}");
        for dir in [st.data_dir.clone(), t.out.clone(), t.tmp.path().join("repo")] {
            let hits = files_holding(&dir, secret, &[]);
            assert!(hits.is_empty(), "{secret} in {hits:?}");
        }
    }
    // HT-20: a run keeps no state of its servers or the tools its init line named (mcp_last_run, cli_tools_seen)
    for key in ["mcp_last_run", "cli_tools_seen"] {
        assert_eq!(gizai_core::settings::get::<Value>(&st.db, key).unwrap(), None, "{key}");
    }
}

#[tokio::test]
async fn the_init_lines_servers_are_your_own_and_one_that_didnt_connect_says_where_claude_code_shows_why() {
    // gizai connected, otus failed, docs needs-auth, wiki connected; none of them Hersir's to set
    let t = run_setup(true);
    let st = &t.st;
    had_before(st, &t.agent, &[("otus", "OTUS_TOKEN", OTUS_SECRET), ("docs", "oauth", DOCS_TOKEN)]);
    let s = gizai_lib::runs::run_once(st, &t.task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let evs = events(st, &s.run_id);
    let said = notes(&evs);
    assert!(said.contains(&"otus: failed to connect, so this run goes without it. In a terminal, run claude and type /mcp to see why.".to_string()),
            "{said:?}");
    assert!(said.contains(&gizai_agents::mcp_run::own_not_connected("docs", "needs-auth").unwrap()), "Claude Code signs in to it: {said:?}");
    assert!(said.iter().any(|n| n.starts_with("docs: Claude Code isn't signed in to it")), "{said:?}");
    assert!(!said.iter().any(|n| n.starts_with("wiki") || n.starts_with("gizai") || n.starts_with("hersir") || n.contains("Settings → MCP servers")),
            "{said:?}");
    assert!(evs.iter().any(|e| matches!(e, RunEvent::McpServers { servers } if servers.len() == 3)), "{evs:?}");
    assert_eq!(gizai_core::settings::get::<Value>(&st.db, "mcp_last_run").unwrap(), None, "HT-20: no state kept per agent");
}

#[tokio::test]
async fn an_agent_on_codex_or_other_that_had_servers_on_runs_without_them_and_says_nothing_of_them() {
    let tmp = tempfile::tempdir().unwrap();
    let st = memory_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    for (name, kind) in [("Codex", "codex"), ("Other", "other")] {
        let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
        // switched on while it ran on Claude Code (before HT-20), then moved to another CLI
        let agent = put_agent_on(&st, "claude_code");
        had_before(&st, &agent, &[("otus", "OTUS_TOKEN", OTUS_SECRET)]);
        // HT-108: Codex is the fake of its app server, which writes each line Hersir sent it to its stderr ("read: …")
        let cli = match kind {
            "codex" => add_cli(&st, name, kind, crate::fake_codex::FAKE_CODEX, &[crate::fake_codex::dir_line(&crate::fake_codex::folder(tmp.path()))]),
            _ => add_cli(&st, name, kind, FAKE_CLI, &[format!("FAKE_KIND={kind}")]),
        };
        put_agent_on(&st, &cli);

        let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
        assert_eq!(s.status, "succeeded", "{name}: {:?}", s.error);
        let said = notes(&events(&st, &s.run_id));
        assert!(!said.iter().any(|n| n.contains("MCP")), "{name}: HT-20: Hersir has no servers of the agent's to leave out: {said:?}");
        let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
        let stderr = read(&Path::new(&run.log_path).with_extension("stderr.log"));
        let argv = stderr.lines().find_map(|l| l.strip_prefix("argv: ")).unwrap_or_else(|| panic!("{name}: no argv in {stderr}"));
        assert!(!argv.contains("mcp") && !argv.contains("otus") && !stderr.contains(OTUS_SECRET), "{name}: {stderr}");
        assert!(!stderr.contains("mcp_servers") && !stderr.contains("OTUS_TOKEN"), "{name}: {stderr}");
        assert!(config_files(&st.data_dir.join("runs")).is_empty(), "{name}");
    }
}

#[test]
fn mcp_configs_a_crashed_gizai_left_behind_are_removed_at_start_up() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    for dir in ["runs", "chat"] {
        std::fs::create_dir_all(data.join(dir)).unwrap();
        std::fs::write(data.join(dir).join("old-run.mcp.json"), format!("{{\"secret\":\"{OTUS_SECRET}\"}}")).unwrap();
        std::fs::write(data.join(dir).join("old-run.jsonl"), "{}\n").unwrap();
    }
    let st = memory_state(tmp.path());
    for dir in ["runs", "chat"] {
        assert!(!st.data_dir.join(dir).join("old-run.mcp.json").exists(), "{dir}: the config with its secrets is gone");
        assert!(st.data_dir.join(dir).join("old-run.jsonl").exists(), "{dir}: the log stays");
    }
}

// ---- the Team Lead's chat ----

struct ChatSetup {
    _tmp: tempfile::TempDir,
    st: AppState,
    lead: String,
}

fn chat_setup() -> ChatSetup {
    let tmp = tempfile::tempdir().unwrap();
    let mut st = memory_state(tmp.path());
    // The fake starts no MCP server: the helper only has to be there.
    st.mcp_shim = Some(PathBuf::from(FAKE_CHAT));
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap();
    gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    let lead = gizai_core::team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    ChatSetup { _tmp: tmp, st, lead }
}

impl ChatSetup {
    async fn turn(&self, text: &str) -> (String, gizai_lib::chat::TurnSummary) {
        let (id, done) = gizai_lib::chat::send(&self.st, None, text.into(), None).await.unwrap();
        let summary = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        (id, summary)
    }

    /// What each turn's Claude Code got: {argv, prompt, path, mode, config}.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-mcp-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn system_notes(&self, thread: &str) -> Vec<String> {
        gizai_core::chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "system").filter_map(|m| m.body_md).collect()
    }
}

fn argv_in(call: &Value) -> Vec<String> {
    serde_json::from_value(call["argv"].clone()).unwrap()
}


#[tokio::test]
async fn the_chiefs_chat_gets_only_hersir_in_its_config_whatever_hersir_had_and_the_config_is_gone_after_the_turn() {
    // HT-17, HT-20: the chat runs on your CLI's own setup, which loads your own MCP servers: Hersir gives it only its own
    // server, allows only that one's tools, and refuses and names nothing else, whatever it kept before HT-20
    let t = chat_setup();
    let st = &t.st;
    had_before(st, &t.lead, &[("otus", "OTUS_TOKEN", OTUS_SECRET), ("docs", "X-Api-Key", DOCS_HEADER), ("figma", "oauth", DOCS_TOKEN)]);
    gizai_core::settings::set(&st.db, "mcp_browser", &json!({"version": "1.10.1", "program": ""})).unwrap();

    let (thread, s) = t.turn("What is on the board? mcp-status:docs=failed").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let calls = t.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let call = &calls[0];
    let path = PathBuf::from(call["path"].as_str().unwrap());
    assert_eq!(path, st.data_dir.join("chat").join(format!("{}.mcp.json", s.run_id)));
    assert_eq!(call["mode"], "600", "only its owner reads it while the turn lives");
    assert!(!path.exists(), "the config is deleted after the turn");

    let config = call["config"].as_object().unwrap();
    assert_eq!(config.keys().collect::<Vec<_>>(), ["hersir"], "HT-20: hersir and nothing else, not the browser either: {config:?}");
    assert_eq!(config["hersir"]["command"], FAKE_CHAT);
    assert!(config["hersir"]["env"]["GIZAI_TOKEN"].as_str().is_some_and(|t| !t.is_empty()), "{config:?}");
    // GA-249: the shim gets the socket and the token under both names, the same values
    let env = config["hersir"]["env"].as_object().unwrap();
    let mut names: Vec<&String> = env.keys().collect();
    names.sort();
    assert_eq!(names, ["GIZAI_SOCKET", "GIZAI_TOKEN", "HERSIR_SOCKET", "HERSIR_TOKEN"], "{env:?}");
    assert_eq!((&env["HERSIR_SOCKET"], &env["HERSIR_TOKEN"]), (&env["GIZAI_SOCKET"], &env["GIZAI_TOKEN"]), "{env:?}");
    assert_eq!(env["HERSIR_SOCKET"].as_str().map(PathBuf::from), Some(st.mcp_socket.clone()));

    let argv = argv_in(call);
    assert_eq!(argv.iter().filter(|a| *a == "--mcp-config").count(), 1, "{argv:?}");
    assert!(!has(&argv, "--strict-mcp-config"), "HT-17: your own servers come beside it: {argv:?}");
    assert_eq!(values(&argv, "--allowedTools"), ["mcp__hersir"]);
    assert!(values(&argv, "--disallowedTools").is_empty(), "{argv:?}");
    assert!(values(&argv, "--tools").is_empty(), "HT-17: no --tools: {argv:?}");
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    assert!(sys.contains(UNTRUSTED), "{sys}");
    // GA-271: a server Hersir had on Allow is no source the Chief trusts any more
    assert!(!sys.contains("the otus server") && !sys.contains("the docs server"), "{sys}");
    assert!(t.system_notes(&thread).is_empty(), "nothing said about the servers: {:?}", t.system_notes(&thread));
    // its servers' secrets are in no file at all, the fake's own record too, nor in the chat
    let msgs = format!("{:?}", gizai_core::chat::messages(&st.db, &thread).unwrap());
    for secret in [OTUS_SECRET, DOCS_HEADER, DOCS_TOKEN] {
        assert!(!msgs.contains(secret), "{secret} in the chat");
        let hits = files_holding(&st.data_dir, secret, &[]);
        assert!(hits.is_empty(), "{secret} in {hits:?}");
    }
    // HT-20: the turn keeps no tools seen nor servers' states
    for key in ["mcp_last_run", "cli_tools_seen"] {
        assert_eq!(gizai_core::settings::get::<Value>(&st.db, key).unwrap(), None, "{key}");
    }
}

#[tokio::test]
async fn a_chief_without_servers_gets_only_hersir_and_the_untrusted_line_as_your_own_setup_may_have_outside_tools() {
    // HT-17: on your CLI's own setup its tools may come from outside Hersir whatever Hersir had: the line is always there
    let t = chat_setup();
    let (_, s) = t.turn("Hello").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = &t.calls()[0];
    assert_eq!(call["config"].as_object().unwrap().keys().collect::<Vec<_>>(), ["hersir"]);
    let argv = argv_in(call);
    assert_eq!(values(&argv, "--allowedTools"), ["mcp__hersir"]);
    assert!(!argv.iter().any(|a| a.starts_with("--disallowedTools")), "{argv:?}");
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    assert!(sys.ends_with(&format!("\n\n{UNTRUSTED}")), "{sys}");
}
