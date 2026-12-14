// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
// GA-39: what a task run and the Team Lead's chat get of an agent's MCP servers, end to end with fake Claude Codes
// (crates/gizai-agents/tests/fake-claude-mcp-run.sh and fake-claude-mcp-chat.py keep their argv and a copy of the MCP
// config while the run lives), never the real one; secrets live in the in-memory keychain of `test_state`.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gizai_agents::mcp_run::UNTRUSTED;
use gizai_agents::oauth::Saved;
use gizai_agents::stream::RunEvent;
use gizai_core::clis::Cli;
use gizai_core::mcp_servers::{self as core_mcp, AgentServer, AgentTools, McpServer, ToolList};
use gizai_core::model::{AgentInput, ProjectInput};
use gizai_lib::AppState;
use gizai_lib::mcp_servers::{self as app_mcp, SecretLine, ServerInput};
use serde_json::{Value, json};

const FAKE_RUN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-mcp-run.sh");
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-mcp-chat.py");
const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
/// An init line with gizai connected, otus failed, docs needs-auth and wiki connected.
const INIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fixtures/run-mcp-init.jsonl");

const OTUS_SECRET: &str = "otus-env-SECRET-7f3a";
const DOCS_HEADER: &str = "docs-header-SECRET-91bc";
const DOCS_TOKEN: &str = "docs-token-SECRET-c0de";
const DOCS_REFRESH: &str = "docs-refresh-SECRET-d00d";
const JIRA_HEADER: &str = "jira-header-SECRET-5e5e";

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
    let st = gizai_lib::test_state(tmp.path());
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

fn lines(v: &[(&str, Option<&str>)]) -> Vec<SecretLine> {
    v.iter().map(|(n, val)| SecretLine { name: n.to_string(), value: val.map(str::to_string) }).collect()
}

/// Adds a command server with its environment lines (a value None: none in the keychain) and returns its id.
fn add_command(st: &AppState, name: &str, command: &str, args: &[&str], env: &[(&str, Option<&str>)]) -> String {
    let server = McpServer { name: name.into(), transport: "stdio".into(), command: command.into(), args: args.iter().map(|a| a.to_string()).collect(), ..Default::default() };
    app_mcp::save(st, ServerInput { server, env: lines(env), headers: vec![] }).unwrap().server.id
}

/// Adds an address server with its header lines and returns its id.
fn add_address(st: &AppState, name: &str, url: &str, headers: &[(&str, Option<&str>)]) -> String {
    let server = McpServer { name: name.into(), transport: "http".into(), url: url.into(), ..Default::default() };
    app_mcp::save(st, ServerInput { server, env: vec![], headers: lines(headers) }).unwrap().server.id
}

/// Signs the server in: tokens in the keychain that last a day, so no refresh happens.
fn sign_in(st: &AppState, id: &str, url: &str, token: &str) {
    st.tokens.save(id, &Saved {
        access_token: token.into(), refresh_token: Some(DOCS_REFRESH.into()), expires_at: Some(gizai_core::ids::now_ms() + 24 * 3_600_000),
        client_id: "gizai-test".into(), token_endpoint: "https://auth.example.test/token".into(), revocation_endpoint: None,
        resource: url.into(), issuer: "https://auth.example.test".into(), scope: None,
    }).unwrap();
}

/// What List tools found: the tools by name.
fn listed(st: &AppState, id: &str, tools: &[&str]) {
    core_mcp::set_tool_list(&st.db, id, &ToolList {
        server_name: "fake".into(), server_version: "1.0.0".into(), listed_at: gizai_core::ids::now_ms(),
        tools: tools.iter().map(|t| json!({"name": t, "description": format!("{t} things"), "inputSchema": {"type": "object"}})).collect(),
        ..Default::default()
    }).unwrap();
}

/// The agent form's switches: (server id, on, its tools off).
fn switch(st: &AppState, agent: &str, servers: &[(&str, bool, &[&str])]) {
    let mcp = servers.iter().map(|(id, on, off)| AgentServer { server_id: id.to_string(), on: *on, tools_off: off.iter().map(|t| t.to_string()).collect(), trusted: false }).collect();
    app_mcp::save_agent(st, agent, AgentTools { mcp }).unwrap();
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

// ---- HT-19: a Claude Code card's run goes on your CLI's own setup ----
// It gets none of the agent's MCP servers (agent form → Tools): no MCP config of Hersir's, no --strict-mcp-config, no MCP
// tools allowed or refused, and no secret of theirs; it has the MCP servers of your own settings and the project's.
// (Before HT-19 the tests here checked the run's own 0600 config and its secrets, its tools' rules, the servers left out and
// why, and the servers Claude Code signs in to: GA-39, GA-120, GA-262. Codex and Gemini, and the Chief's chat, are below.)

#[tokio::test]
async fn ht19_a_claude_code_run_gets_none_of_the_agents_servers_their_tool_rules_or_their_secrets() {
    let t = run_setup(false);
    let st = &t.st;
    let otus = add_command(st, "otus", "npx", &["-y", "@otus/mcp"], &[("OTUS_TOKEN", Some(OTUS_SECRET))]);
    listed(st, &otus, &["search", "delete_all"]);
    let docs = add_address(st, "docs", "https://docs.example.test/mcp", &[("X-Api-Key", Some(DOCS_HEADER))]);
    sign_in(st, &docs, "https://docs.example.test/mcp", DOCS_TOKEN);
    let jira = add_address(st, "jira", "https://jira.example.test/mcp", &[("X-Jira-Key", Some(JIRA_HEADER))]);
    app_mcp::sign_out(st, &jira).unwrap();
    let missing = add_command(st, "wiki", "wiki-mcp", &[], &[("WIKI_TOKEN", None)]);
    switch(st, &t.agent, &[(&otus, true, &["delete_all"]), (&docs, true, &[]), (&jira, true, &[]), (&missing, true, &[])]);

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
    // nothing of the agent's goes in, so nothing is left out of it either
    let evs = events(st, &s.run_id);
    assert!(notes(&evs).iter().all(|n| !n.contains("Left out")), "{:?}", notes(&evs));
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert!(log_notes(&read(Path::new(&run.log_path))).iter().all(|n| !n.contains("Left out")));
    // no secret reaches the fake, the run's events, its row, or any file Hersir keeps
    let evs = serde_json::to_string(&evs).unwrap();
    let row = format!("{run:?} {}", serde_json::to_string(&run).unwrap());
    for secret in [OTUS_SECRET, DOCS_HEADER, DOCS_TOKEN, DOCS_REFRESH, JIRA_HEADER] {
        assert!(!evs.contains(secret) && !row.contains(secret), "{secret}");
        for dir in [st.data_dir.clone(), t.out.clone(), t.tmp.path().join("repo")] {
            let hits = files_holding(&dir, secret, &[]);
            assert!(hits.is_empty(), "{secret} in {hits:?}");
        }
    }
}

#[tokio::test]
async fn ht19_the_init_lines_servers_are_your_own_and_one_that_didnt_connect_says_where_claude_code_shows_why() {
    // gizai connected, otus failed, docs needs-auth, wiki connected; none of them the agent's
    let t = run_setup(true);
    let st = &t.st;
    let s = gizai_lib::runs::run_once(st, &t.task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let evs = events(st, &s.run_id);
    let said = notes(&evs);
    assert!(said.contains(&"otus: failed to connect, so this run goes without it. In a terminal, run claude and type /mcp to see why.".to_string()),
            "{said:?}");
    assert!(said.contains(&gizai_agents::mcp_run::claude_code_not_connected("docs", "needs-auth").unwrap()), "Claude Code signs in to it: {said:?}");
    assert!(!said.iter().any(|n| n.starts_with("wiki") || n.starts_with("gizai") || n.starts_with("hersir") || n.contains("Settings → MCP servers")),
            "{said:?}");
    assert!(evs.iter().any(|e| matches!(e, RunEvent::McpServers { servers } if servers.len() == 3)), "{evs:?}");
}

/// GA-262's Settings half, which holds without runs: Settings → MCP servers and the agent form show a tool whose name isn't a
/// plain tool name left out.
#[tokio::test]
async fn a_tool_whose_name_isnt_a_plain_tool_name_is_shown_left_out_in_settings_and_the_agent_form() {
    let t = run_setup(false);
    let st = &t.st;
    let long = "a".repeat(65);
    let bad = ["x Bash", "mcp__a", long.as_str()];
    let srv = add_command(st, "srv", "srv-mcp", &[], &[]);
    listed(st, &srv, &["search", "x Bash", "mcp__a", long.as_str(), "delete_page"]);
    let otus = add_command(st, "otus", "otus-mcp", &[], &[]);
    listed(st, &otus, &["search", "delete_all"]);
    switch(st, &t.agent, &[(&srv, true, &[]), (&otus, true, &[])]);
    let v = app_mcp::get(st, &srv).unwrap();
    let shown = &v.listed.as_ref().expect("its tools").tools;
    assert_eq!(shown.len(), 5);
    for tool in shown {
        let want = bad.contains(&tool.name.as_str()).then_some("left out: its name isn't a plain tool name");
        assert_eq!(tool.left_out.as_deref(), want, "{}", tool.name);
    }
    let form = app_mcp::agent_view(st, &t.agent).unwrap();
    let s = form.servers.iter().find(|s| s.server_id == srv).unwrap();
    assert_eq!(s.tools.iter().filter(|x| x.left_out.is_some()).count(), 3, "{:?}", s.tools);
    assert!(app_mcp::get(st, &otus).unwrap().listed.unwrap().tools.iter().all(|x| x.left_out.is_none()));
}

// ---- the init line, and Codex and Gemini ----

#[tokio::test]
async fn a_server_the_init_line_shows_failed_is_named_in_the_run_and_the_agent_form_shows_each_servers_state_in_the_last_run() {
    let t = run_setup(true);
    let st = &t.st;
    let otus = add_command(st, "otus", "otus-mcp", &[], &[]);
    let docs = add_address(st, "docs", "https://docs.example.test/mcp", &[]);
    let wiki = add_command(st, "wiki", "wiki-mcp", &[], &[]);
    add_command(st, "jira", "jira-mcp", &[], &[]);
    switch(st, &t.agent, &[(&otus, true, &[]), (&docs, true, &[]), (&wiki, true, &[])]);

    let s = gizai_lib::runs::run_once(st, &t.task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    // read back from the log, as the Run panel shows a finished run. HT-19: the run's servers are your own Claude Code
    // settings', so a note says where Claude Code shows why, never Hersir's Settings.
    let evs = events(st, &s.run_id);
    let said = notes(&evs);
    assert!(said.contains(&"otus: failed to connect, so this run goes without it. In a terminal, run claude and type /mcp to see why.".to_string()),
            "{said:?}");
    assert!(said.contains(&gizai_agents::mcp_run::claude_code_not_connected("docs", "needs-auth").unwrap()), "{said:?}");
    assert!(!said.iter().any(|n| n.starts_with("wiki") || n.starts_with("gizai") || n.starts_with("hersir") || n.contains("Settings → MCP servers")),
            "{said:?}");
    assert!(evs.iter().any(|e| matches!(e, RunEvent::McpServers { servers } if servers.len() == 3)), "{evs:?}");

    let v = app_mcp::agent_view(st, &t.agent).unwrap();
    let state = |name: &str| v.servers.iter().find(|s| s.name == name).unwrap().last_run.clone();
    assert_eq!(state("otus").map(|l| l.status), Some("failed".into()));
    assert_eq!(state("docs").map(|l| l.status), Some("needs-auth".into()));
    assert_eq!(state("wiki").map(|l| l.status), Some("connected".into()));
    assert_eq!(state("jira"), None, "not in the run");
    assert!(state("otus").unwrap().at > 0);
    let all = core_mcp::last_runs(&st.db).unwrap();
    assert!(!all[&t.agent].contains_key("hersir"), "Gizai's own server isn't kept: {all:?}");
}

#[tokio::test]
async fn an_agent_on_codex_or_gemini_shows_why_mcp_is_off_and_its_run_goes_without_its_servers_and_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    let otus = add_command(&st, "otus", "otus-mcp", &[], &[("OTUS_TOKEN", Some(OTUS_SECRET))]);
    for (name, kind) in [("Codex", "codex"), ("Gemini", "gemini")] {
        let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
        // switched on while it ran on Claude Code, then moved to another CLI
        let agent = put_agent_on(&st, "claude_code");
        switch(&st, &agent, &[(&otus, true, &[])]);
        let cli = add_cli(&st, name, kind, FAKE_CLI, &[format!("FAKE_KIND={kind}")]);
        put_agent_on(&st, &cli);
        let v = app_mcp::agent_view(&st, &agent).unwrap();
        // GA-55: each CLI says why it can't have MCP servers or the browser (the same words as the agent form's).
        assert_eq!(v.disabled.as_deref(), core_mcp::mcp_not_on(kind), "{name}");
        let why = v.disabled.clone().unwrap_or_default();
        assert!(why.contains(name) && why.contains("the browser") && !why.contains("GA-55"), "{name}: {why}");
        let err = app_mcp::save_agent(&st, &agent, AgentTools { mcp: vec![AgentServer { server_id: otus.clone(), on: true, tools_off: vec![], trusted: false }] }).unwrap_err();
        assert!(err.contains("Claude Code") && err.contains(name), "{name}: {err}");

        let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
        assert_eq!(s.status, "succeeded", "{name}: {:?}", s.error);
        let said = notes(&events(&st, &s.run_id));
        assert!(said.contains(&format!("Backend Agent runs on {name}: MCP servers work on Claude Code for now, so this run goes without them.")),
                "{name}: {said:?}");
        let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
        let stderr = read(&Path::new(&run.log_path).with_extension("stderr.log"));
        let argv = stderr.lines().find_map(|l| l.strip_prefix("argv: ")).unwrap_or_else(|| panic!("{name}: no argv in {stderr}"));
        // GA-263: Gemini starts no MCP server but the run's own, and this run has none: one empty name
        let argv = argv.replacen("--allowed-mcp-server-names  ", "", usize::from(kind == "gemini"));
        assert!(!argv.contains("mcp") && !argv.contains("otus") && !stderr.contains(OTUS_SECRET), "{name}: {stderr}");
        assert!(config_files(&st.data_dir.join("runs")).is_empty(), "{name}");
        // back on Claude Code with nothing on, for the next CLI
        switch(&st, &agent, &[]);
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
    let st = gizai_lib::test_state(tmp.path());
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
    let mut st = gizai_lib::test_state(tmp.path());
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
async fn the_team_leads_chat_gets_its_servers_next_to_gizai_with_their_tools_allowed_or_refused_and_the_config_is_gone_after_the_turn() {
    let t = chat_setup();
    let st = &t.st;
    let otus = add_command(st, "otus", "npx", &["-y", "@otus/mcp"], &[("OTUS_TOKEN", Some(OTUS_SECRET))]);
    let docs = add_address(st, "docs", "https://docs.example.test/mcp", &[("X-Api-Key", Some(DOCS_HEADER))]);
    sign_in(st, &docs, "https://docs.example.test/mcp", DOCS_TOKEN);
    listed(st, &docs, &["search", "delete_page"]);
    let notes_srv = add_command(st, "notes", "notes-mcp", &[], &[]);
    switch(st, &t.lead, &[(&otus, true, &[]), (&docs, true, &["delete_page"]), (&notes_srv, false, &[])]);

    let (thread, s) = t.turn("What is on the board?").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let calls = t.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let call = &calls[0];
    let path = PathBuf::from(call["path"].as_str().unwrap());
    assert_eq!(path, st.data_dir.join("chat").join(format!("{}.mcp.json", s.run_id)));
    assert_eq!(call["mode"], "600", "only its owner reads it while the turn lives");
    assert!(!path.exists(), "the config is deleted after the turn");

    let config = call["config"].as_object().unwrap();
    assert_eq!(config.keys().collect::<Vec<_>>(), ["docs", "hersir", "otus"], "{config:?}");
    assert_eq!(config["hersir"]["command"], FAKE_CHAT);
    assert!(config["hersir"]["env"]["GIZAI_TOKEN"].as_str().is_some_and(|t| !t.is_empty()), "{config:?}");
    // GA-249: the shim gets the socket and the token under both names, the same values
    let env = config["hersir"]["env"].as_object().unwrap();
    let mut names: Vec<&String> = env.keys().collect();
    names.sort();
    assert_eq!(names, ["GIZAI_SOCKET", "GIZAI_TOKEN", "HERSIR_SOCKET", "HERSIR_TOKEN"], "{env:?}");
    assert_eq!((&env["HERSIR_SOCKET"], &env["HERSIR_TOKEN"]), (&env["GIZAI_SOCKET"], &env["GIZAI_TOKEN"]), "{env:?}");
    assert_eq!(env["HERSIR_SOCKET"].as_str().map(PathBuf::from), Some(st.mcp_socket.clone()));
    assert_eq!(config["otus"], json!({"type": "stdio", "command": "npx", "args": ["-y", "@otus/mcp"], "env": {"OTUS_TOKEN": OTUS_SECRET}}));
    assert_eq!(config["docs"]["headers"], json!({"X-Api-Key": DOCS_HEADER, "Authorization": format!("Bearer {DOCS_TOKEN}")}));

    let argv = argv_in(call);
    assert!(has(&argv, "--strict-mcp-config"), "{argv:?}");
    assert_eq!(values(&argv, "--allowedTools"), ["mcp__hersir", "mcp__otus", "mcp__docs__search"]);
    assert_eq!(values(&argv, "--disallowedTools"), ["mcp__docs__delete_page"]);
    assert_eq!(values(&argv, "--tools"), ["Read,Glob,Grep"], "still only the tools that read");
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    assert!(sys.contains(UNTRUSTED), "{sys}");
    assert!(t.system_notes(&thread).is_empty(), "nothing left out, all connected: {:?}", t.system_notes(&thread));
    // its secrets stay out of the chat, the run and every file Gizai keeps (the fake's own record left out)
    let msgs = format!("{:?}", gizai_core::chat::messages(&st.db, &thread).unwrap());
    for secret in [OTUS_SECRET, DOCS_HEADER, DOCS_TOKEN, DOCS_REFRESH] {
        assert!(!msgs.contains(secret), "{secret} in the chat");
        let hits = files_holding(&st.data_dir, secret, &["fake-mcp-calls.jsonl"]);
        assert!(hits.is_empty(), "{secret} in {hits:?}");
    }
}

#[tokio::test]
async fn a_chat_turn_names_a_server_that_did_not_connect_and_the_team_leads_form_shows_each_servers_state() {
    let t = chat_setup();
    let st = &t.st;
    let otus = add_command(st, "otus", "otus-mcp", &[], &[]);
    let docs = add_command(st, "docs", "docs-mcp", &[], &[]);
    switch(st, &t.lead, &[(&otus, true, &[]), (&docs, true, &[])]);
    let (thread, s) = t.turn("Look it up, mcp-status:docs=failed").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let said = t.system_notes(&thread);
    assert_eq!(said, ["docs: failed to connect, so this run goes without it. Settings → MCP servers → List tools shows why."], "{said:?}");
    let v = app_mcp::agent_view(st, &t.lead).unwrap();
    let state = |name: &str| v.servers.iter().find(|s| s.name == name).unwrap().last_run.clone().map(|l| l.status);
    assert_eq!(state("docs").as_deref(), Some("failed"));
    assert_eq!(state("otus").as_deref(), Some("connected"));
    assert!(!core_mcp::last_runs(&st.db).unwrap()[&t.lead].contains_key("hersir"));
}

#[tokio::test]
async fn a_chat_turn_leaves_out_a_server_whose_secret_is_missing_and_says_so_in_the_chat() {
    let t = chat_setup();
    let st = &t.st;
    let otus = add_command(st, "otus", "otus-mcp", &[], &[("OTUS_TOKEN", None)]);
    let wiki = add_command(st, "wiki", "wiki-mcp", &[], &[]);
    switch(st, &t.lead, &[(&otus, true, &[]), (&wiki, true, &[])]);
    let (thread, s) = t.turn("Anything new?").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = &t.calls()[0];
    assert_eq!(call["config"].as_object().unwrap().keys().collect::<Vec<_>>(), ["hersir", "wiki"]);
    assert_eq!(values(&argv_in(call), "--allowedTools"), ["mcp__hersir", "mcp__wiki"]);
    let said = t.system_notes(&thread);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("Left out otus: ") && said[0].contains("OTUS_TOKEN") && said[0].contains("keychain"), "{said:?}");
}

#[tokio::test]
async fn a_team_lead_without_servers_on_gets_only_gizai_and_no_untrusted_line() {
    let t = chat_setup();
    let st = &t.st;
    let otus = add_command(st, "otus", "otus-mcp", &[], &[]);
    switch(st, &t.lead, &[(&otus, false, &[])]);
    let (_, s) = t.turn("Hello").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = &t.calls()[0];
    assert_eq!(call["config"].as_object().unwrap().keys().collect::<Vec<_>>(), ["hersir"]);
    let argv = argv_in(call);
    assert_eq!(values(&argv, "--allowedTools"), ["mcp__hersir"]);
    assert!(!argv.iter().any(|a| a.starts_with("--disallowedTools")), "{argv:?}");
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    assert!(!sys.contains(UNTRUSTED), "{sys}");
    assert!(core_mcp::last_runs(&st.db).unwrap().get(&t.lead).is_none(), "no servers of its own: nothing kept");
}

// ---- GA-120: a server Claude Code signs in to (Settings → MCP servers → Who signs in) ----

const FIGMA_URL: &str = "https://mcp.figma.com/mcp";
const FIGMA_HEADER: &str = "figma-header-SECRET-a11c";
const FIGMA_CLAUDE_CODE: &str = "figma: Claude Code isn't signed in to it, so this run goes without it. In a terminal, run claude (for a second \
                                 account with its CLAUDE_CONFIG_DIR), type /mcp, pick figma and Authenticate.";
const DOCS_GIZAI: &str = "docs: needs sign-in, so this run goes without it. Sign in again in Settings → MCP servers.";

/// Sets Who signs in to Claude Code, keeping the server's header values.
fn to_claude_code(st: &AppState, id: &str) {
    let mut server = core_mcp::get(&st.db, id).unwrap();
    server.sign_in_by = "claude_code".into();
    let headers = server.header_names.iter().map(|n| SecretLine { name: n.clone(), value: None }).collect();
    let v = app_mcp::save(st, ServerInput { server, env: vec![], headers }).unwrap();
    assert_eq!(v.sign_in, "claude_code");
}

#[tokio::test]
async fn a_chat_turn_gets_a_server_claude_code_signs_in_to_without_gizais_token_and_its_needs_auth_says_to_sign_claude_code_in() {
    let t = chat_setup();
    let st = &t.st;
    let figma = add_address(st, "figma", FIGMA_URL, &[("X-Figma-Region", Some(FIGMA_HEADER))]);
    sign_in(st, &figma, FIGMA_URL, DOCS_TOKEN);
    core_mcp::change_tool_list(&st.db, &figma, |c| c.needs_sign_in = true).unwrap();
    to_claude_code(st, &figma);
    let docs = add_address(st, "docs", "https://docs.example.test/mcp", &[]);
    switch(st, &t.lead, &[(&figma, true, &[]), (&docs, true, &[])]);

    let (thread, s) = t.turn("Check the design, mcp-status:figma=needs-auth mcp-status:docs=needs-auth").await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let call = &t.calls()[0];
    let config = call["config"].as_object().unwrap();
    assert_eq!(config.keys().collect::<Vec<_>>(), ["docs", "figma", "hersir"], "{config:?}");
    assert_eq!(config["figma"], json!({"type": "http", "url": FIGMA_URL, "headers": {"X-Figma-Region": FIGMA_HEADER}}));
    assert!(has(&values(&argv_in(call), "--allowedTools"), "mcp__figma"));
    let mut said = t.system_notes(&thread);
    said.sort();
    assert_eq!(said, [DOCS_GIZAI, FIGMA_CLAUDE_CODE], "no Left out note, and each server's own needs-auth note");
}
