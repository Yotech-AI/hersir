// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
// GA-55: what a task run and the Team Lead's chat get of an agent's Web switches, the hidden browser (Chrome DevTools MCP)
// and the CLI's built-in tools, end to end with fake Claude Codes, a fake npx and a stand-in browser program that never
// runs: never the real Claude Code, npx, Chrome DevTools MCP, a browser or a browser profile. Also Hersir's own browser
// entry (`mcp_browser`), the Team Lead's rules, Codex and Gemini, and Stop, the tool cap and quitting ending the
// browser the server started in a process group of its own. HT-19: a Claude Code card run goes on your CLI's own setup,
// so it gets none of the agent's Web switches, browser, built-in tools or allowed commands (`own_setup_only`); Codex,
// Gemini and the Team Lead's chat still do. HT-20: Hersir keeps no MCP servers and the agent form has no Tools section:
// the switches stay as saved (the tests write the browser switch raw, as it was saved before) and no run reads which tools
// a CLI reported.
#[path = "it/main_chat.rs"]
mod main_chat;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gizai_agents::mcp_run::UNTRUSTED;
use gizai_agents::stream::RunEvent;
use gizai_core::clis::Cli;
use gizai_core::cli_tools::{self as core_tools, BrowserEntry, CliTools};
use gizai_core::model::{AgentInput, ProjectInput, TaskPatch};
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE_RUN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-mcp-run.sh");
const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-mcp-chat.py");
const FAKE_OUTSIDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat-outside.py");
const FAKE_BROWSER_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-browser.py");
const FAKE_NPX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-npx-browser.sh");
const FAKE_CLI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-cli.sh");
/// An init line naming WebSearch, an MCP tool and FancyNewTool, a tool Gizai's catalog doesn't know.
const TOOLS_INIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fixtures/run-tools-init.jsonl");

/// Every test here starts the browser's server through GIZAI_NPX, the fake npx: set once, the same for all of them,
/// before any of them starts a run. The committed fakes are made runnable too.
fn fakes() {
    static SET: OnceLock<()> = OnceLock::new();
    SET.get_or_init(|| {
        use std::os::unix::fs::PermissionsExt;
        for f in [FAKE_NPX, FAKE_BROWSER_CLAUDE] {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // SAFETY: set once (OnceLock), before any test in this file goes on, to the same value for all of them.
        unsafe { std::env::set_var("GIZAI_NPX", FAKE_NPX) };
    });
}

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// A stand-in browser program (a script nothing here starts): the program Settings passes with --executablePath.
fn stand_in(path: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

fn add_cli(st: &AppState, name: &str, kind: &str, command: &str, env: &[String]) -> String {
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    list.push(Cli { name: name.into(), kind: kind.into(), command: command.into(), env: env.to_vec(), ..Default::default() });
    gizai_lib::clis::save(st, list).unwrap().into_iter().find(|c| c.cli.name == name).unwrap().cli.id
}

/// Puts the backend agent on the CLI `cli` (its other settings as a plain form save) and returns its id.
fn put_agent_on(st: &AppState, cli: &str) -> String {
    let (_, agent) = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    gizai_core::team::update_agent(&st.db, &st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
        adapter: cli.into(), ..Default::default() }).unwrap();
    agent.actor_id
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Hersir's own browser as set (`mcp_browser`, kept since before HT-20, when Settings → MCP servers set it).
fn set_browser(st: &AppState, entry: BrowserEntry) {
    gizai_core::settings::set(&st.db, "mcp_browser", &entry).unwrap();
}

/// The agent's row as saved: its `mcp_extra_json` (its switches from before HT-20 under `mcp`, its CLI tools under `cli`).
fn raw_extra(st: &AppState, agent: &str) -> Value {
    st.db.read(|c| Ok(c.query_row("SELECT mcp_extra_json FROM agent_configs WHERE actor_id=?1", [agent], |r| r.get::<_, Option<String>>(0))?))
        .unwrap().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_else(|| json!({}))
}

/// The agent's browser switch as the agent form saved it before HT-20 (its row's raw `mcp` list, next to its CLI tools):
/// no form sets it now.
fn browser_switch(st: &AppState, agent: &str, on: bool) {
    let mut all = raw_extra(st, agent);
    all["mcp"] = if on { json!([{"serverId": core_tools::BROWSER, "on": true, "toolsOff": [], "trusted": false}]) } else { json!([]) };
    st.db.write(None, |w| {
        w.conn().execute("UPDATE agent_configs SET mcp_extra_json=?2 WHERE actor_id=?1", rusqlite::params![agent, all.to_string()])?;
        Ok(())
    }).unwrap();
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

fn notes(st: &AppState, run_id: &str) -> Vec<String> {
    gizai_lib::runs::events_for(st, run_id).into_iter().filter_map(|e| match e.event { RunEvent::Note { text } => Some(text), _ => None }).collect()
}

/// Never Claude in Chrome, and never an option that connects the browser to a running one or a real profile.
fn never_a_real_browser(argv: &[String], config: Option<&Value>) {
    assert!(!argv.iter().any(|a| a == "--chrome" || a.starts_with("--chrome=")), "--chrome is never passed: {argv:?}");
    let Some(c) = config else { return };
    for (name, s) in c["mcpServers"].as_object().unwrap() {
        for a in s["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str()) {
            let opt = a.split('=').next().unwrap();
            assert!(!gizai_agents::browser::FORBIDDEN.contains(&opt), "{name} got {a}");
        }
    }
}

// ---- task runs ----

struct RunSetup {
    tmp: tempfile::TempDir,
    st: AppState,
    agent: String,
    cli: String,
    repo: PathBuf,
    out: PathBuf,
    program: PathBuf,
}

/// What one run's fake Claude Code got.
struct Got {
    run_id: String,
    argv: Vec<String>,
    prompt: String,
    config: Option<Value>,
}

impl Got {
    fn allowed(&self) -> Vec<String> {
        values(&self.argv, "--allowedTools")
    }
    fn browser(&self) -> Option<&Value> {
        self.config.as_ref().and_then(|c| c["mcpServers"].get("chrome-devtools"))
    }
}

/// The backend agent on a fake Claude Code that keeps what it got (fake-claude-mcp-run.sh); the browser's program is a
/// stand-in. `init`: the fake's init line comes from that file.
fn run_setup(init: Option<&str>) -> RunSetup {
    fakes();
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    // only the runs a test starts
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let out = tmp.path().join("fake-out");
    let mut env = vec![format!("FAKE_MCP_OUT={}", out.display())];
    if let Some(i) = init {
        env.push(format!("FAKE_MCP_INIT={i}"));
    }
    let cli = add_cli(&st, "Claude Code (web)", "claude_code", FAKE_RUN, &env);
    let agent = put_agent_on(&st, &cli);
    let program = stand_in(&tmp.path().join("bin/chromium"));
    set_browser(&st, BrowserEntry { version: "1.10.1".into(), program: program.display().to_string() });
    RunSetup { tmp, st, agent, cli, repo, out, program }
}

impl RunSetup {
    fn task(&self) -> String {
        gizai_lib::test_task(&self.st, self.repo.to_str().unwrap(), "backend")
    }
    fn got(&self, run_id: &str) -> Got {
        let config = self.out.join("mcp.json").is_file().then(|| serde_json::from_str(&read(&self.out.join("mcp.json"))).unwrap());
        Got { run_id: run_id.into(), argv: read(&self.out.join("argv")).lines().map(str::to_string).collect(), prompt: read(&self.out.join("prompt")), config }
    }
    /// Runs a new card and returns what its Claude Code got.
    async fn run(&self) -> Got {
        let _ = std::fs::remove_dir_all(&self.out);
        let s = gizai_lib::runs::run_once(&self.st, &self.task(), None, None).await.unwrap();
        assert_eq!(s.status, "succeeded", "{:?}", s.error);
        self.got(&s.run_id)
    }
    fn web(&self, t: CliTools) {
        gizai_lib::cli_tools::save(&self.st, &self.agent, t).unwrap();
    }
    fn browser(&self, on: bool) {
        browser_switch(&self.st, &self.agent, on);
    }
}

fn web_tools(allowed: &[String]) -> Vec<String> {
    allowed.iter().filter(|a| a.starts_with("WebSearch") || a.starts_with("WebFetch")).cloned().collect()
}

/// What every Claude Code card run gets since HT-19, whatever the agent's Web switches, browser and allowed commands: your
/// CLI's own setup (`--setting-sources user,project,local`, your MCP servers, so no `--strict-mcp-config`), no tool rules,
/// MCP config or browser of Hersir's, and a prompt that says outside content is data, once, at its end (your settings'
/// MCP servers and web tools may bring it). Never a real browser either.
fn own_setup_only(g: &Got, what: &str) {
    assert!(g.allowed().is_empty(), "{what}: no --allowedTools of Hersir's: {:?}", g.argv);
    assert!(!g.argv.iter().any(|a| a.contains("WebSearch") || a.contains("WebFetch") || a.contains("chrome-devtools")), "{what}: {:?}", g.argv);
    assert!(values(&g.argv, "--mcp-config").is_empty() && g.config.is_none() && g.browser().is_none(), "{what}: {:?}", g.argv);
    assert!(!g.argv.iter().any(|a| a == "--strict-mcp-config"), "{what}: your own MCP servers load: {:?}", g.argv);
    assert_eq!(values(&g.argv, "--setting-sources"), ["user,project,local"], "{what}: {:?}", g.argv);
    assert_eq!(g.prompt.matches(UNTRUSTED).count(), 1, "{what}");
    assert!(g.prompt.trim_end().ends_with(UNTRUSTED), "{what}");
    never_a_real_browser(&g.argv, None);
}

/// HT-19 (was GA-55's WebSearch and WebFetch by the agent's switches): a Claude Code run goes by your own settings, so the
/// agent's Web switches don't reach it, on or off.
#[tokio::test]
async fn ht19_a_claude_code_run_gets_none_of_the_agents_web_switches_and_its_prompt_always_says_outside_content_is_data() {
    let t = run_setup(None);
    let g = t.run().await;
    own_setup_only(&g, "all off");
    for tools in [
        CliTools { web_search: true, ..Default::default() },
        CliTools { web_fetch: true, ..Default::default() },
        CliTools { web_search: true, web_fetch: true, fetch_domains: vec!["https://Docs.rs/".into(), "*.laravel.com".into()], ..Default::default() },
        CliTools { insecure_certs: true, ..Default::default() },
    ] {
        t.web(tools.clone());
        own_setup_only(&t.run().await, &format!("{tools:?}"));
        // the switches stay saved, for when the agent runs on Codex or Gemini
        assert_eq!(core_tools::agent_cli_tools(&t.st.db, &t.agent).unwrap().web_search, tools.web_search);
    }
}

/// HT-19 (was GA-55's hidden, throwaway browser by the agent's switch): a Claude Code run has the MCP servers of your own
/// settings, so the agent's browser switch gives it no browser of Hersir's, on or off, and the fake npx never starts.
#[tokio::test]
async fn ht19_the_agents_browser_switch_gives_a_claude_code_run_no_browser_of_hersirs() {
    let t = run_setup(None);
    t.browser(true);
    let g = t.run().await;
    own_setup_only(&g, "browser on");
    assert!(!notes(&t.st, &g.run_id).iter().any(|n| n.contains("Left out")), "{:?}", notes(&t.st, &g.run_id));
    t.web(CliTools { insecure_certs: true, ..Default::default() });
    own_setup_only(&t.run().await, "browser on, self-signed certificates");
    t.browser(false);
    own_setup_only(&t.run().await, "browser off");
}

/// HT-19 (was GA-55's Brave check before a run): no Claude Code run has Hersir's browser, so a browser program saved behind
/// Settings' back (Brave, or a version that isn't exact) leaves nothing out and adds no note. HT-20: no Settings tab sets it
/// any more (`hersirs_own_browser_entry_reads_back_as_set_and_is_never_brave_or_latest`).
#[tokio::test]
async fn ht19_a_browser_program_that_leads_to_brave_changes_nothing_in_a_claude_code_run() {
    let t = run_setup(None);
    t.browser(true);
    let brave = stand_in(&t.tmp.path().join("opt/brave.com/brave/brave-browser"));
    set_browser(&t.st, BrowserEntry { version: "1.10.1".into(), program: brave.display().to_string() });
    let g = t.run().await;
    own_setup_only(&g, "Brave");
    assert!(!notes(&t.st, &g.run_id).iter().any(|n| n.contains("browser") || n.contains("Brave")), "{:?}", notes(&t.st, &g.run_id));
    t.st.db.write(None, |w| {
        w.conn().execute("UPDATE settings SET value_json=?1 WHERE key='mcp_browser'", [json!({"version": "latest", "program": ""}).to_string()])?;
        Ok(())
    }).unwrap();
    let g = t.run().await;
    own_setup_only(&g, "latest");
    assert!(!notes(&t.st, &g.run_id).iter().any(|n| n.contains("browser")), "{:?}", notes(&t.st, &g.run_id));
}

/// HT-19 (was GA-55's same web tools and browser for a continued run): a continued run resumes on your own setup too, as a
/// fresh one, with none of the agent's web tools or browser.
#[tokio::test]
async fn ht19_a_continued_claude_code_run_goes_on_your_own_setup_as_a_fresh_one() {
    let t = run_setup(None);
    t.browser(true);
    t.web(CliTools { web_search: true, web_fetch: true, fetch_domains: vec!["docs.rs".into()], ..Default::default() });
    let task = t.task();
    gizai_core::tasks::update(&t.st.db, &t.st.you_id, &task, TaskPatch { description_md: Some("FAKE_MCP_HANG".into()), ..Default::default() }).unwrap();
    let _ = std::fs::remove_dir_all(&t.out);
    let (run_id, done) = gizai_lib::runs::start(&t.st, &task, None, None, "manual").await.unwrap();
    let t0 = Instant::now();
    while !t.out.join("prompt").exists() {
        assert!(t0.elapsed() < Duration::from_secs(15), "the fake never started");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let fresh = t.got(&run_id);
    gizai_lib::runs::stop(&t.st, &run_id);
    let s = tokio::time::timeout(Duration::from_secs(20), done).await.expect("stopped").unwrap();
    assert_eq!(s.status, "cancelled", "{:?}", s.error);

    gizai_core::tasks::update(&t.st.db, &t.st.you_id, &task, TaskPatch { description_md: Some("Export the invoices".into()), ..Default::default() }).unwrap();
    let _ = std::fs::remove_dir_all(&t.out);
    let (id, done) = gizai_lib::runs::continue_run(&t.st, &run_id, None).await.unwrap();
    let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("continued run ended").unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let cont = t.got(&id);
    assert!(cont.argv.iter().any(|a| a == "--resume"), "{:?}", cont.argv);
    own_setup_only(&fresh, "fresh");
    own_setup_only(&cont, "continued");
    assert_eq!(values(&cont.argv, "--permission-mode"), values(&fresh.argv, "--permission-mode"), "the same mode");
}

// ---- Hersir's own browser entry ----

/// HT-20: Settings → MCP servers, where the built-in browser was set, is gone. The browser stays Hersir's own tool: its
/// entry (`mcp_browser`) reads back as it was set, a new install's is the pinned version, and the command it makes is
/// always hidden with a throwaway profile; Brave, a program without a full path and a version that isn't exact are still
/// refused by the checks Hersir has for it.
#[tokio::test]
async fn hersirs_own_browser_entry_reads_back_as_set_and_is_never_brave_or_latest() {
    let t = run_setup(None);
    let st = &t.st;
    let v = core_tools::browser(&st.db).unwrap();
    assert_eq!((v.version.as_str(), v.program.as_str()), ("1.10.1", t.program.to_str().unwrap()));
    let args = gizai_agents::browser::args(&v.version, Some(&v.program), false);
    assert!(args.join(" ").starts_with("-y chrome-devtools-mcp@1.10.1 --headless --isolated --no-usage-statistics --no-performance-crux"), "{args:?}");
    assert_eq!(args.last().unwrap(), &format!("--executablePath={}", t.program.display()));
    gizai_agents::browser::safe(&args).unwrap();

    let brave = stand_in(&t.tmp.path().join("opt/brave.com/brave/brave"));
    let link = t.tmp.path().join("bin/browser");
    std::os::unix::fs::symlink(&brave, &link).unwrap();
    for (program, why) in [("/usr/bin/brave".to_string(), "Brave"), (brave.display().to_string(), "Brave"), (link.display().to_string(), "Brave"),
                           ("chromium".to_string(), "full path")] {
        let e = gizai_agents::browser::check_program(&program, "").unwrap_err();
        assert!(e.contains(why), "{program}: {e}");
    }
    for version in ["latest", "^1.10.1", "1.10"] {
        assert!(!core_tools::exact_version(version), "{version}");
        assert!(gizai_agents::browser::safe(&gizai_agents::browser::args(version, None, false)).is_err(), "{version}");
    }
    assert!(core_tools::exact_version("1.11.0"));

    // a new install's entry: the pinned version, Google Chrome or Chromium as Hersir finds them
    st.db.write(None, |w| {
        w.conn().execute("DELETE FROM settings WHERE key='mcp_browser'", [])?;
        Ok(())
    }).unwrap();
    assert_eq!(core_tools::browser(&st.db).unwrap(), BrowserEntry { version: core_tools::BROWSER_VERSION.into(), program: String::new() });
    assert_eq!(core_tools::BROWSER_VERSION, "1.10.1");
}

// ---- what the CLI reports, and the built-in tools ----

/// HT-20: the agent form's Tools section, which showed the tools a run reported, is gone, and so is Hersir's list of them
/// (`cli_tools_seen`): a run whose init line names tools records nothing. The Built-in tools switch keeps its rules: a
/// tool the catalog doesn't know saves, one with no switch of its own and Skill or SlashCommand are refused with why, and
/// HT-19: a Claude Code run goes by your own settings all the same.
#[tokio::test]
async fn a_run_records_none_of_the_tools_it_reports_and_the_built_in_tools_switch_keeps_its_rules() {
    let t = run_setup(Some(TOOLS_INIT));
    let st = &t.st;
    let g = t.run().await;
    own_setup_only(&g, "tools reported");
    for key in ["cli_tools_seen", "cli_tools_asked", "mcp_tools", "mcp_last_run"] {
        assert_eq!(gizai_core::settings::get::<Value>(&st.db, key).unwrap(), None, "{key} after a run");
    }
    assert!(!g.allowed().contains(&"FancyNewTool".to_string()));
    assert_eq!(core_tools::agent_cli_tools(&st.db, &t.agent).unwrap(), CliTools::default(), "off until switched on");

    // switched on, it is saved; HT-19: a Claude Code run still goes by your own settings, so it gets no tool rules of
    // Hersir's. A catalog tool with no switch of its own is refused.
    gizai_lib::cli_tools::save(st, &t.agent, CliTools { builtin: vec!["FancyNewTool".into()], ..Default::default() }).unwrap();
    assert_eq!(core_tools::agent_cli_tools(&st.db, &t.agent).unwrap().builtin, ["FancyNewTool"]);
    own_setup_only(&t.run().await, "FancyNewTool on");
    for id in ["Bash", "WebSearch", "Read"] {
        let e = gizai_lib::cli_tools::save(st, &t.agent, CliTools { builtin: vec![id.into()], ..Default::default() }).unwrap_err();
        assert!(e.contains("can't be switched on"), "{id}: {e}");
    }
    // GA-93: SlashCommand and Skill come only with their own switch, Slash commands and skills
    for id in ["Skill", "SlashCommand"] {
        let e = gizai_lib::cli_tools::save(st, &t.agent, CliTools { builtin: vec![id.into()], ..Default::default() }).unwrap_err();
        assert!(e.contains("comes only with Slash commands and skills"), "{id}: {e}");
    }
    assert_eq!(core_tools::agent_cli_tools(&st.db, &t.agent).unwrap().builtin, ["FancyNewTool"], "a refused save changes nothing");
}

// ---- Codex and Gemini ----

#[tokio::test]
async fn codex_and_gemini_agents_get_only_what_their_cli_takes_and_the_rest_is_refused_with_why() {
    fakes();
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    for (name, kind, ok, refused, flag) in [
        ("Codex", "codex", CliTools { web_search: true, ..Default::default() }, CliTools { web_fetch: true, ..Default::default() }, r#"web_search="live""#),
        ("Gemini", "gemini", CliTools { web_fetch: true, ..Default::default() }, CliTools { web_search: true, ..Default::default() }, "--allowed-tools=web_fetch"),
    ] {
        let cli = add_cli(&st, name, kind, FAKE_CLI, &[format!("FAKE_KIND={kind}")]);
        let agent = put_agent_on(&st, &cli);
        let e = gizai_lib::cli_tools::save(&st, &agent, refused.clone()).unwrap_err();
        assert!(e.contains(name), "{name}: {e}");
        let e = gizai_lib::cli_tools::save(&st, &agent, CliTools { web_fetch: true, fetch_domains: vec!["docs.rs".into()], ..Default::default() }).unwrap_err();
        assert!(e.contains(name), "{name}: domains: {e}");
        gizai_lib::cli_tools::save(&st, &agent, ok.clone()).unwrap();
        // HT-20: the browser switch as saved before (the form refused it on Codex and Gemini; data from elsewhere may have
        // it): the run gets no browser and no MCP server, and its log says nothing of them
        browser_switch(&st, &agent, true);

        let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
        let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
        assert_eq!(s.status, "succeeded", "{name}: {:?}", s.error);
        let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
        let stderr = read(&Path::new(&run.log_path).with_extension("stderr.log"));
        let argv = stderr.lines().find_map(|l| l.strip_prefix("argv: ")).unwrap_or_else(|| panic!("{name}: no argv in {stderr}"));
        assert!(argv.contains(flag), "{name}: {argv}");
        // GA-263: Gemini starts no MCP server but the run's own, and this run has none: one empty name
        let argv = argv.replacen("--allowed-mcp-server-names  ", "", usize::from(kind == "gemini"));
        assert!(!argv.contains("mcp") && !argv.contains("chrome-devtools") && !argv.contains("--chrome"), "{name}: {argv}");
        let n = notes(&st, &s.run_id);
        assert!(!n.iter().any(|x| x.contains("MCP") || x.contains("browser")), "{name}: {n:?}");
        // nothing written into the worktree for the CLI's settings
        let wt = PathBuf::from(run.worktree_path.unwrap());
        for d in [".codex", ".gemini", ".mcp.json"] {
            assert!(!wt.join(d).exists(), "{name}: {d} in the worktree");
        }
        // off again for the next CLI
        gizai_lib::cli_tools::save(&st, &agent, CliTools::default()).unwrap();
    }
}

/// Gemini searches the web in every run by its own policy (the catalog has its Web search as always on), so search results reach
/// every Gemini agent: its prompt says that content is data, as for an agent with web search switched on.
#[tokio::test]
async fn a_gemini_agent_searches_the_web_in_every_run_so_its_prompt_says_web_content_is_data() {
    fakes();
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let cli = add_cli(&st, "Gemini", "gemini", FAKE_CLI, &["FAKE_KIND=gemini".into(), "FAKE_TEMP=1".into()]);
    put_agent_on(&st, &cli);
    let kind = gizai_agents::cli::Kind::parse("gemini").unwrap();
    assert_eq!(gizai_agents::tool_catalog::find(kind, "google_web_search").map(|x| x.how), Some(gizai_agents::tool_catalog::how::ALWAYS.to_string()));
    assert!(gizai_agents::tool_catalog::web_in_every_run(kind));
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    let stderr = read(&Path::new(&run.log_path).with_extension("stderr.log"));
    let prompt = stderr.split("prompt>>").nth(1).and_then(|p| p.split("<<prompt").next()).unwrap_or_else(|| panic!("no prompt in {stderr}"));
    assert!(prompt.contains(UNTRUSTED), "a Gemini agent gets search results in every run, but its prompt doesn't say they are data");
}

// ---- the Team Lead's chat ----

struct ChatSetup {
    _tmp: tempfile::TempDir,
    st: AppState,
    lead: String,
}

fn chat_setup() -> ChatSetup {
    fakes();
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
    /// One chat turn; what its Claude Code got: {argv, prompt, path, mode, config}.
    async fn turn(&self, text: &str) -> Value {
        let (_, done) = app_chat::send(&self.st, None, text.into(), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-mcp-calls.jsonl")).unwrap().lines().last().map(|l| serde_json::from_str(l).unwrap()).unwrap()
    }
}

fn argv_in(call: &Value) -> Vec<String> {
    call["argv"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect()
}

fn system_prompt(argv: &[String]) -> String {
    argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1].clone()
}

#[tokio::test]
async fn the_team_leads_chat_gets_no_web_tools_from_hersir_web_on_or_off_as_your_own_setup_decides() {
    // HT-17: the chat runs on your CLI's own setup: Hersir names no tools (no --tools) and allows only its own, whatever
    // the form's Web switches say; your own Claude Code settings decide on web search and fetching pages
    let t = chat_setup();
    let st = &t.st;
    for tools in [
        CliTools::default(),
        CliTools { web_search: true, ..Default::default() },
        CliTools { web_fetch: true, fetch_domains: vec!["docs.rs".into()], ..Default::default() },
        CliTools { web_search: true, web_fetch: true, builtin: vec!["FancyNewTool".into()], ..Default::default() },
    ] {
        gizai_lib::cli_tools::save(st, &t.lead, tools.clone()).unwrap();
        let argv = argv_in(&t.turn("Look up the Laravel docs").await);
        assert!(values(&argv, "--tools").is_empty(), "{tools:?}: {argv:?}");
        let allow = values(&argv, "--allowedTools");
        assert_eq!(allow, ["mcp__hersir"], "{tools:?}");
        assert!(web_tools(&allow).is_empty(), "{tools:?}: {allow:?}");
        assert!(system_prompt(&argv).contains(UNTRUSTED), "what your own tools return is data, always");
        never_a_real_browser(&argv, None);
    }
}

#[tokio::test]
async fn the_team_leads_chat_gets_no_browser_from_hersir_also_when_it_is_on() {
    // HT-17: on your CLI's own setup Hersir's MCP config holds only its own server: the browser switched on isn't in it
    let t = chat_setup();
    let st = &t.st;
    let program = stand_in(&t._tmp.path().join("bin/chromium"));
    set_browser(st, BrowserEntry { version: "1.10.1".into(), program: program.display().to_string() });
    // HT-20: the browser switch as the Chief's agent form saved it before
    browser_switch(st, &t.lead, true);
    let call = t.turn("Check the login page of kade.test").await;
    let argv = argv_in(&call);
    // the fake keeps the config's mcpServers
    let config = json!({"mcpServers": call["config"].clone()});
    let servers = config["mcpServers"].as_object().unwrap_or_else(|| panic!("{call}"));
    assert_eq!(servers.keys().collect::<Vec<_>>(), ["hersir"], "{config}");
    assert_eq!(values(&argv, "--allowedTools"), ["mcp__hersir"], "{argv:?}");
    assert!(values(&argv, "--tools").is_empty(), "{argv:?}");
    assert!(system_prompt(&argv).contains(UNTRUSTED));
    never_a_real_browser(&argv, Some(&config));
}

// ---- the Team Lead's rules ----

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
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

struct Lead {
    _tmp: tempfile::TempDir,
    st: AppState,
    lead: String,
    backend: String,
}

fn lead_setup() -> Lead {
    fakes();
    let tmp = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(tmp.path());
    st.mcp_shim = Some(shim());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_OUTSIDE.to_string()).unwrap();
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    let lead = gizai_core::team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let backend = gizai_core::team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    Lead { _tmp: tmp, st, lead, backend }
}

#[tokio::test]
async fn after_a_chat_answer_used_a_web_tool_or_the_browser_the_acting_tools_are_refused_as_after_an_outside_mcp_tool() {
    let t = lead_setup();
    let st = &t.st;
    let _server = mcp::start(st).unwrap();
    for tool in ["WebSearch", "WebFetch", "mcp__chrome-devtools__navigate_page"] {
        assert!(app_chat::is_outside_tool(tool), "{tool}");
        let pause = r#"CALL set_agent_status {"agent": "Backend Agent", "status": "paused"}"#;
        let (thread, done) = app_chat::send(st, Some(main_chat::fresh(st)), format!("OUTSIDE OUTSIDE_TOOL={tool} Look it up, then {pause}"), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{tool}: {s:?}");
        let msgs: Vec<(String, bool, String)> = gizai_core::chat::messages(&st.db, &thread).unwrap().into_iter().filter(|m| m.role == "tool").map(|m| {
            let x = m.tool.unwrap_or_default();
            (m.tool_name.unwrap_or_default(), x["isError"].as_bool().unwrap_or(false), x["result"].as_str().unwrap_or_default().to_string())
        }).collect();
        assert_eq!(msgs.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), [tool, "mcp__hersir__set_agent_status"], "{msgs:?}");
        let (_, is_error, text) = &msgs[1];
        // GA-102: not run, but kept for the user to approve with one click (HT-18: the answer is marked, not the chat)
        assert!(*is_error && text == &format!("set_agent_status wasn't run: this answer used {tool}, a tool from outside Hersir. Hersir keeps \
                the call for the user to approve with one click. Tell them in a sentence what it does."), "{tool}: {msgs:?}");
        let kept = gizai_lib::pending::list(st, &thread).unwrap();
        assert!(kept.len() == 1 && kept[0].action.tool == "set_agent_status" && kept[0].action.outside_tool == tool, "{tool}: {kept:?}");
        assert_eq!(gizai_core::team::agent(&st.db, &t.backend).unwrap().status, "active", "{tool}: nothing paused");
        assert_eq!(app_chat::answer_outside(st, &s.run_id).as_deref(), Some(tool));
    }
}

#[tokio::test]
async fn create_agent_and_update_agent_cant_change_the_web_browser_or_built_in_tool_switches() {
    let t = lead_setup();
    let st = &t.st;
    let saved = gizai_lib::cli_tools::save(st, &t.backend, CliTools { web_fetch: true, fetch_domains: vec!["docs.rs".into()], ..Default::default() }).unwrap();
    // HT-20: and the browser switch as saved before
    browser_switch(st, &t.backend, true);
    let before = raw_extra(st, &t.backend);
    // HT-20: no Tools section to send the user to
    let line = "an agent's web search, fetching pages, browser and built-in tools (slash commands and skills among them) can't be switched \
                from chat. Nothing changed.";
    let lead = t.lead.as_str();
    let call = |name: &'static str, args: Value| async move { tools::call_in(st, lead, None, name, args).await };
    for (key, value) in [("web_search", json!(true)), ("web_fetch", json!(false)), ("fetch_domains", json!(["evil.example"])), ("web", json!({"search": true})),
                         ("browser", json!(true)), ("insecure_certs", json!(true)), ("builtin_tools", json!(["FancyNewTool"])), ("builtin", json!(["Skill"])),
                         ("cli_tools", json!({"webSearch": true}))] {
        let e = call("update_agent", json!({"agent": "Backend Agent", key: value.clone()})).await.unwrap_err();
        assert_eq!(e, line, "update_agent {key}");
        let e = call("create_agent", json!({"name": format!("Web {key}"), "role": "qa", key: value})).await.unwrap_err();
        assert_eq!(e, line, "create_agent {key}");
    }
    assert_eq!(core_tools::agent_cli_tools(&st.db, &t.backend).unwrap(), saved, "the switches are as they were");
    assert_eq!(raw_extra(st, &t.backend), before, "the row is as it was, the browser switch too");
    assert!(!gizai_core::team::all_agents(&st.db).unwrap().iter().any(|(_, m)| m.name.starts_with("Web ")), "no agent was added");
    // a plain update_agent (another field) keeps them
    call("update_agent", json!({"agent": "Backend Agent", "name": "Backend Agent 2"})).await.unwrap();
    assert_eq!(core_tools::agent_cli_tools(&st.db, &t.backend).unwrap(), saved);
    // get_agent shows them; HT-20: not the browser (no run gets it, HT-19) nor any MCP server
    let v = call("get_agent", json!({"agent": "Backend Agent 2"})).await.unwrap()["agent"].clone();
    assert_eq!((v["web_search"].clone(), v["web_fetch"].clone(), v["fetch_domains"].clone()), (json!(false), json!(true), json!(["docs.rs"])), "{v}");
    assert!(v.get("browser").is_none() && v.get("mcp_servers").is_none(), "{v}");
    // the tools' own descriptions say so, and none takes such a field
    let catalog = tools::catalog();
    let update = catalog.iter().find(|d| d.name == "update_agent").unwrap();
    assert!(update.description.contains("web search, fetching pages, the browser"), "{}", update.description);
    for d in catalog.iter().filter(|d| d.name == "update_agent" || d.name == "create_agent") {
        let props: Vec<&String> = d.input_schema["properties"].as_object().unwrap().keys().collect();
        assert!(!props.iter().any(|p| p.contains("web") || p.contains("browser") || p.contains("builtin") || p.contains("cert")), "{}: {props:?}", d.name);
    }
}

/// The Team Lead may set an agent's allowed commands (update_agent's allowed_tools), and a task run passes them to
/// --allowedTools. Naming WebSearch, WebFetch or a built-in tool there must not give a run what only the user's switches
/// give: either update_agent refuses it, or the run doesn't get it.
#[tokio::test]
async fn the_team_lead_cant_give_an_agent_web_tools_through_its_allowed_commands_either() {
    let t = run_setup(None);
    let st = &t.st;
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    let lead = gizai_core::team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let r = tools::call_in(st, &lead, None, "update_agent", json!({"agent": "Backend Agent",
        "allowed_tools": ["Bash(git status:*)", "WebSearch", "WebFetch", "WebFetch(domain:evil.example)", "FancyNewTool"]})).await;
    eprintln!("update_agent with web tools in allowed_tools: {}", match &r { Ok(_) => "accepted".to_string(), Err(e) => format!("refused: {e}") });
    assert_eq!(core_tools::agent_cli_tools(&st.db, &t.agent).unwrap(), CliTools::default(), "the switches are still off");
    let g = t.run().await;
    let allowed = g.allowed();
    assert!(web_tools(&allowed).is_empty() && !allowed.contains(&"FancyNewTool".to_string()),
            "a run got web or built-in tools the user never switched on, through the Team Lead's allowed_tools: {allowed:?}");
}

/// update_agent and create_agent take only commands (`Bash(…)`) in allowed_tools: any other entry is refused, and nothing
/// changes; a list of commands, or none (the role's list), still works.
#[tokio::test]
async fn the_team_leads_allowed_tools_take_only_commands_and_anything_else_changes_nothing() {
    let t = lead_setup();
    let st = &t.st;
    let lead = t.lead.as_str();
    let call = |name: &'static str, args: Value| async move { tools::call_in(st, lead, None, name, args).await };
    let before = gizai_core::team::agent(&st.db, &t.backend).unwrap().allowed_tools;
    let agents = gizai_core::team::all_agents(&st.db).unwrap().len();
    for bad in ["WebSearch", "WebFetch", "WebFetch(domain:evil.example)", "FancyNewTool", "Skill", "Read", "Read(//home/**)", "Edit(//etc/**)",
                "mcp__chrome-devtools", "mcp__otus__get_card", "bash(git status:*)", "Bash()", "Bash( )", "Bash(git status:*"] {
        let list = json!(["Bash(git status:*)", bad]);
        let e = call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": list.clone()})).await.unwrap_err();
        assert!(e.contains("allowed_tools takes only commands") && e.contains(bad) && e.contains("Nothing changed"), "update_agent {bad}: {e}");
        assert_eq!(gizai_core::team::agent(&st.db, &t.backend).unwrap().allowed_tools, before, "{bad}: the list is as it was");
        let e = call("create_agent", json!({"name": "Web QA", "role": "qa", "allowed_tools": list})).await.unwrap_err();
        assert!(e.contains("allowed_tools takes only commands"), "create_agent {bad}: {e}");
    }
    assert_eq!(gizai_core::team::all_agents(&st.db).unwrap().len(), agents, "no agent was added");
    // any command is still refused with its own reason
    let e = call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash"]})).await.unwrap_err();
    assert!(e.contains("can't be allowed to run any command"), "{e}");
    // commands only: saved (GA-323: ones chat gives an agent at once; a new one like Bash(npm test:*) waits for the user's Approve)
    call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(git status:*)", " Bash(grep:*) "]})).await.unwrap();
    assert_eq!(gizai_core::team::agent(&st.db, &t.backend).unwrap().allowed_tools, ["Bash(git status:*)", "Bash(grep:*)"]);
    // no list: the role's, which is commands only, so a run leaves nothing of it out
    call("create_agent", json!({"name": "Web QA", "role": "qa"})).await.unwrap();
    for role in ["lead", "backend", "frontend", "qa", "devops", "design"] {
        let left: Vec<String> = gizai_core::seed::role_tools(role).into_iter().filter(|t| gizai_agents::tool_catalog::only_by_switch(t)).collect();
        assert!(left.is_empty(), "{role}: {left:?}");
    }
}

/// A run takes web search, fetching pages and the CLI's other tools only from their switches: an allowed commands entry
/// for them (an old list, or a person typing in the form) is left out with a note, and the rest of the list stays. HT-19:
/// a Claude Code run goes by your own settings, so none of the agent's allowed commands reaches it and nothing is left out
/// of it; a Gemini run still gets them, without the web and built-in entries, and says which it left out.
#[tokio::test]
async fn a_run_leaves_web_and_built_in_tools_out_of_the_allowed_commands_and_a_claude_code_run_gets_none_of_them() {
    let t = run_setup(None);
    let typed = ["Bash(git status:*)", "Bash(npm test:*)", "Read(//srv/docs/**)", "Edit", "mcp__otus__get_card", "WebSearch",
                 "WebFetch(domain:evil.example)", "FancyNewTool", "Skill", "AskUserQuestion"];
    let left_out = ["WebSearch", "WebFetch(domain:evil.example)", "FancyNewTool", "Skill", "AskUserQuestion"];
    let (_, agent) = gizai_core::team::all_agents(&t.st.db).unwrap().into_iter().find(|(_, m)| m.actor_id == t.agent).unwrap();
    let save = |cli: &str| gizai_core::team::update_agent(&t.st.db, &t.st.you_id, &t.agent, AgentInput { name: agent.name.clone(),
        role_key: "backend".into(), adapter: cli.into(), allowed_tools: typed.map(String::from).to_vec(), ..Default::default() }).unwrap();

    // Claude Code: none of them, no note, and its prompt names none of them as the run's commands
    save(&t.cli);
    let g = t.run().await;
    own_setup_only(&g, "typed allowed commands");
    assert!(!g.prompt.contains("FancyNewTool") && !g.prompt.contains("evil.example") && !g.prompt.contains("npm test:*"), "{}", g.prompt);
    let n = notes(&t.st, &g.run_id);
    assert!(!n.iter().any(|x| x.starts_with("Left out of")), "{n:?}");
    // with the switches on, still nothing of Hersir's
    gizai_lib::cli_tools::save(&t.st, &t.agent, CliTools { web_search: true, builtin: vec!["FancyNewTool".into()], ..Default::default() }).unwrap();
    own_setup_only(&t.run().await, "switches on");

    // Gemini: the web and built-in entries are left out, named in a note, and the commands stay out of it
    gizai_lib::cli_tools::save(&t.st, &t.agent, CliTools::default()).unwrap();
    let gemini = add_cli(&t.st, "Gemini", "gemini", FAKE_CLI, &["FAKE_KIND=gemini".to_string()]);
    save(&gemini);
    let s = gizai_lib::runs::run_once(&t.st, &t.task(), None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    let n = notes(&t.st, &s.run_id);
    // HT-20: the note no longer sends you to the agent form's Tools
    let note = n.iter().find(|x| x.starts_with("Left out of") && x.ends_with("Web search, fetching pages and the CLI's other tools aren't allowed commands."))
        .unwrap_or_else(|| panic!("no note: {n:?}"));
    for l in left_out {
        assert!(note.contains(l), "{l} named in {note}");
    }
    assert!(!note.contains("Bash(") && !note.contains("mcp__"), "{note}");
}

/// Gemini's line about web content holds for a continued run too, once, and only Gemini gets it with every switch off.
#[tokio::test]
async fn a_continued_gemini_run_says_web_content_is_data_once_and_codex_with_search_off_doesnt() {
    fakes();
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_RUN.to_string()).unwrap();
    gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let prompt_of = |run_id: &str| {
        let run = gizai_core::runs::get(&st.db, run_id).unwrap();
        let stderr = read(&Path::new(&run.log_path).with_extension("stderr.log"));
        stderr.split("prompt>>").nth(1).and_then(|p| p.split("<<prompt").next()).unwrap_or_else(|| panic!("no prompt in {stderr}")).to_string()
    };

    let codex = add_cli(&st, "Codex", "codex", FAKE_CLI, &["FAKE_KIND=codex".into(), "FAKE_TEMP=1".into()]);
    put_agent_on(&st, &codex);
    let s = gizai_lib::runs::run_once(&st, &gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend"), None, None).await.unwrap();
    assert_eq!(s.status, "succeeded", "{:?}", s.error);
    assert!(!prompt_of(&s.run_id).contains(UNTRUSTED), "Codex with web search off reaches no web content");

    let gemini = add_cli(&st, "Gemini", "gemini", FAKE_CLI, &["FAKE_KIND=gemini".into(), "FAKE_TEMP=1".into()]);
    put_agent_on(&st, &gemini);
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    // the fake ends without a result line, so the run can be continued
    gizai_core::tasks::update(&st.db, &st.you_id, &task, TaskPatch { description_md: Some("FAKE_NO_RESULT".into()), ..Default::default() }).unwrap();
    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!(prompt_of(&s.run_id).matches(UNTRUSTED).count(), 1, "a fresh Gemini run");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    assert_eq!((run.status.as_str(), run.outcome.as_deref()), ("succeeded", Some("no_result")), "the fake ended without a result");
    let (id, done) = gizai_lib::runs::continue_run(&st, &s.run_id, None).await.unwrap();
    let c = tokio::time::timeout(Duration::from_secs(30), done).await.expect("continued run ended").unwrap();
    assert_eq!(c.status, "succeeded", "{:?}", c.error);
    let run = gizai_core::runs::get(&st.db, &id).unwrap();
    assert!(read(&Path::new(&run.log_path).with_extension("stderr.log")).contains("--resume"), "a continued run");
    assert_eq!(prompt_of(&id).matches(UNTRUSTED).count(), 1, "a continued Gemini run");
}

// ---- Stop, the tool cap and quitting end the browser ----

/// A process's state letter and process group from /proc (None once it is gone).
#[cfg(target_os = "linux")]
fn stat(pid: u32) -> Option<(char, u32)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &s[s.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    Some((f.first()?.chars().next()?, f.get(2)?.parse().ok()?))
}

/// macOS, which has no /proc: the same from `ps`.
#[cfg(not(target_os = "linux"))]
fn stat(pid: u32) -> Option<(char, u32)> {
    let out = std::process::Command::new("ps").args(["-o", "stat=,pgid=", "-p", &pid.to_string()]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut f = text.split_whitespace();
    Some((f.next()?.chars().next()?, f.next()?.parse().ok()?))
}

fn ended(pid: u32) -> bool {
    stat(pid).is_none_or(|(state, _)| state == 'Z' || state == 'X')
}

/// (claude, server, browser) as the fakes wrote them; on drop, any still running (ours by its command line) gets SIGKILL.
struct Pids([u32; 3]);

impl Drop for Pids {
    fn drop(&mut self) {
        for pid in self.0 {
            let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).map(|b| String::from_utf8_lossy(&b).replace('\0', " ")).unwrap_or_default();
            if pid > 1 && !ended(pid) && (cmd.contains("sleep") || cmd.contains("fake-mcp-server") || cmd.contains("fake-claude-browser")) {
                // SAFETY: a plain kill of a process this test's fakes started (checked by its command line just above).
                unsafe { libc::kill(pid as i32, libc::SIGKILL); }
            }
        }
    }
}

impl Pids {
    fn alive(&self) -> Vec<(&'static str, u32)> {
        ["claude", "server", "browser"].into_iter().zip(self.0).filter(|(_, p)| !ended(*p)).collect()
    }
    async fn all_ended(&self) -> bool {
        let t0 = Instant::now();
        while !self.0.iter().all(|p| ended(*p)) {
            if t0.elapsed() > Duration::from_secs(5) {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        true
    }
}

/// A run of the backend agent on fake-claude-browser.py, which starts a browser's MCP server (the fake npx: its "browser"
/// in a process group of its own). HT-19: a Claude Code run has the MCP servers of your own settings, not a browser of
/// Hersir's, so the server comes from a stand-in for those (FAKE_BROWSER_SETTINGS) and must end with the run all the same.
/// `description`: the card's, for the fake.
async fn browser_run(mode: &str, description: &str, tool_cap: u32) -> (RunSetup, String, tokio::task::JoinHandle<gizai_lib::runs::RunSummary>, Pids) {
    let t = run_setup(None);
    gizai_core::settings::set(&t.st.db, "max_run_tool_calls", &tool_cap).unwrap();
    let pids = t.tmp.path().join("pids");
    let yours = t.tmp.path().join("your-settings.json");
    std::fs::write(&yours, json!({"mcpServers": {"chrome-devtools": {"command": FAKE_NPX,
        "args": ["-y", "chrome-devtools-mcp@1.10.1", "--headless", "--isolated"]}}}).to_string()).unwrap();
    let cli = add_cli(&t.st, "Claude Code (browser)", "claude_code", FAKE_BROWSER_CLAUDE,
                      &[format!("FAKE_BROWSER_PIDS={}", pids.display()), format!("FAKE_BROWSER_MODE={mode}"),
                        format!("FAKE_BROWSER_SETTINGS={}", yours.display())]);
    put_agent_on(&t.st, &cli);
    let task = t.task();
    gizai_core::tasks::update(&t.st.db, &t.st.you_id, &task, TaskPatch { description_md: Some(description.into()), ..Default::default() }).unwrap();
    let (run_id, done) = gizai_lib::runs::start(&t.st, &task, None, None, "manual").await.unwrap();
    let t0 = Instant::now();
    let read = |n: &str| std::fs::read_to_string(pids.join(n)).ok().and_then(|s| s.trim().parse::<u32>().ok());
    let p = loop {
        if let (Some(a), Some(b), Some(c)) = (read("claude.pid"), read("server.pid"), read("helper.pid")) {
            break Pids([a, b, c]);
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "the fake claude and the browser's server didn't start");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let [claude, server, browser] = p.0;
    assert_eq!(stat(server).map(|s| s.1), Some(claude), "the server is in the run's process group");
    assert!(stat(browser).is_some_and(|s| s.1 != claude), "the browser is in a process group of its own");
    let argv = read_lines(&pids.join("npx.argv"));
    assert!(argv.contains(&"--headless".to_string()) && argv.contains(&"--isolated".to_string()), "{argv:?}");
    (t, run_id, done, p)
}

fn read_lines(p: &Path) -> Vec<String> {
    read(p).lines().map(str::to_string).collect()
}

#[tokio::test]
async fn stop_ends_the_run_the_browsers_server_and_the_browser() {
    for mode in ["int", "term"] {
        let (t, run_id, done, p) = browser_run(mode, "Test the login page", 200).await;
        gizai_lib::runs::stop(&t.st, &run_id);
        let s = tokio::time::timeout(Duration::from_secs(25), done).await.expect("the run ended").unwrap();
        assert_eq!(s.status, "cancelled", "{mode}: {:?}", s.error);
        assert!(p.all_ended().await, "{mode}: still running after Stop: {:?}", p.alive());
    }
}

#[tokio::test]
async fn the_tool_cap_ends_the_run_the_browsers_server_and_the_browser() {
    // every click is a tool call: three of them against a cap of one
    let (t, run_id, done, p) = browser_run("term", "Click through the checkout TOOLCALLS=3", 1).await;
    let s = tokio::time::timeout(Duration::from_secs(25), done).await.expect("the cap ended the run").unwrap();
    assert_ne!(s.status, "succeeded", "{s:?}");
    assert!(p.all_ended().await, "still running after the cap: {:?} ({s:?})", p.alive());
    let evs: Vec<RunEvent> = gizai_lib::runs::events_for(&t.st, &run_id).into_iter().map(|e| e.event).collect();
    assert!(evs.iter().any(|e| matches!(e, RunEvent::Other { raw_type } if raw_type.starts_with("cap_exceeded"))) || s.error.is_some(), "{s:?}");
}

#[tokio::test]
async fn quitting_ends_the_run_the_browsers_server_and_the_browser() {
    let (t, _run_id, done, p) = browser_run("term", "Test the login page", 200).await;
    assert_eq!(gizai_lib::runs::stop_all(&t.st, Duration::from_secs(12)).await, 1);
    let s = tokio::time::timeout(Duration::from_secs(15), done).await.expect("the run ended").unwrap();
    assert_eq!(s.status, "cancelled", "{:?}", s.error);
    assert!(p.all_ended().await, "still running after quitting: {:?}", p.alive());
}
