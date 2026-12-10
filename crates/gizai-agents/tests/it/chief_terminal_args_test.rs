//! GA-407 QA: the Chief's command line in a terminal (`chief_terminal::ChiefCli`, contract C2), for Claude Code and for
//! Codex: interactive (no `-p`, no stream output, no `exec`), Hersir's MCP server through the shim, the Chief's system
//! prompt, its read folders, and the session (new with an id Hersir picks, then resumed).
//!
//! Full tools, no bypass (Jefsev, 7 Dec 2026): no flag that skips the CLI's own permission prompts (`BYPASS`), no
//! `--strict-mcp-config`, no `--allowedTools`, no `--setting-sources`, no `disableAllHooks`, no `--disable-slash-commands`
//! and no permission mode from Hersir; `--disallowedTools` only for the read-only folders. Codex: none of its approval and
//! sandbox settings, and the folders aren't writable roots.
//!
//! GA-408: Claude Code also gets one `--settings` of Hersir's, with only its `PreToolUse` hook (`hersir-mcp --hook`), its
//! status line (`hersir-mcp --status-line`) and `disableAgentView` (GA-439: the session can't move out of Hersir's terminal):
//! no permission, no allow rule, nothing that turns hooks off. Codex gets none. GA-439: one deny rule per read-only folder,
//! `Edit(//<folder>/**)`, and no `Write(…)`.
//! And what Hersir reads of what the CLI used: Claude Code's transcript (`TranscriptTokens`), Codex's session log
//! (`codex_tokens`).
//!
//! Also the session logs Hersir reads to continue the last session: Claude Code's (`claude_session_saved`) and Codex's
//! (`codex_session_since`: only an interactive session in the Chief's folder, never a `codex exec` run's there).
use std::path::{Path, PathBuf};

use gizai_agents::chief_terminal::{self as ct, ChiefCli, Session};
use gizai_agents::cli::{Kind, RunFolder};

const SYSTEM: &str = "You are Team Lead.\n\n## In the terminal\n\nJeffrey talks with you in a terminal (hersir chief): \"Chief in the terminal\"\\ok";

fn read_only(p: &str) -> RunFolder {
    RunFolder { path: p.into(), change: false }
}

fn changes(p: &str) -> RunFolder {
    RunFolder { path: p.into(), change: true }
}

fn claude(session: Session, folders: Vec<RunFolder>) -> ChiefCli {
    ChiefCli {
        kind: Kind::ClaudeCode, session, model: Some("opus".into()), effort: Some("high".into()), system_prompt: SYSTEM.into(),
        mcp_config: Some(PathBuf::from("/data/chat/run-1.mcp.json")), settings: Some(settings()), shim: None, folders,
    }
}

/// Hersir's `--settings` for the Chief's Claude Code (GA-408), as `chief_terminal::open` makes it.
fn settings() -> String {
    ct::claude_settings(Path::new("/opt/hersir/hersir-mcp"), Path::new("/data/chat/run-1.mcp.json"))
}

fn codex(session: Session, folders: Vec<RunFolder>) -> ChiefCli {
    ChiefCli {
        kind: Kind::Codex, session, model: Some("gpt-5-codex".into()), effort: Some("high".into()), system_prompt: SYSTEM.into(),
        mcp_config: None, settings: None, shim: Some(PathBuf::from("/opt/hersir/hersir-mcp")), folders,
    }
}

/// Every flag or setting that would narrow the CLI's own tools or settings, or set its permissions from Hersir. Matched
/// against each argument and each `-c key=value`'s key. GA-408: `--settings` is checked apart (`assert_hersirs_settings_only`).
const NARROWING: [&str; 14] = ["--strict-mcp-config", "--allowedTools", "--allowed-tools", "--setting-sources", "--restricted",
    "--tools", "--disable-slash-commands", "--permission-mode", "disableAllHooks", "--print", "--output-format", "--input-format",
    "--include-partial-messages", "--json"];

/// GA-408: Hersir's `--settings` holds only its `PreToolUse` hook for every tool and its status line, both Hersir's shim, and
/// `disableAgentView` (GA-439): no `permissions`, no allow rule, no `disableAllHooks`, no other key.
fn assert_hersirs_settings_only(json: &str) {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("--settings isn't JSON ({e}): {json}"));
    let mut keys: Vec<&String> = v.as_object().expect("an object").keys().collect();
    keys.sort();
    assert_eq!(keys, ["disableAgentView", "hooks", "statusLine"], "{json}");
    assert_eq!(v["disableAgentView"], serde_json::json!(true), "GA-439: {json}");
    assert_eq!(v["hooks"].as_object().unwrap().keys().collect::<Vec<_>>(), ["PreToolUse"], "{json}");
    let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(pre.len(), 1, "{json}");
    assert_eq!(pre[0]["matcher"], "*", "every tool: {json}");
    let hooks = pre[0]["hooks"].as_array().unwrap();
    assert_eq!(hooks.len(), 1, "{json}");
    assert_eq!(hooks[0]["type"], "command");
    let hook = hooks[0]["command"].as_str().unwrap().to_string() + " " + &hooks[0]["args"].to_string();
    assert!(hook.contains("hersir-mcp") && hook.contains("--hook"), "{json}");
    assert_eq!(v["statusLine"]["type"], "command");
    let line = v["statusLine"]["command"].as_str().unwrap();
    assert!(line.contains("hersir-mcp") && line.contains("--status-line"), "{json}");
    for word in ["permissions", "allow", "deny", "disableAllHooks", "defaultMode", "bypass", "enableAllProjectMcpServers", "env"] {
        assert!(!json.contains(word), "{word} in Hersir's --settings: {json}");
    }
}

/// What a test asserts for every command line: no bypass anywhere (also inside a value), nothing that narrows the tools.
fn assert_full_tools_no_bypass(args: &[String]) {
    if let Some(s) = after(args, "--settings") {
        assert_hersirs_settings_only(s);
    }
    assert!(args.iter().filter(|a| *a == "--settings" || a.starts_with("--settings=")).count() <= 1, "{args:?}");
    for a in args {
        for b in ct::BYPASS {
            assert!(!a.contains(b), "a flag that skips the CLI's permission prompts ({b}) in {a:?}: {args:?}");
        }
        for n in NARROWING {
            assert!(!(a == n || a.starts_with(&format!("{n}="))), "{n} narrows the CLI's own tools or settings: {args:?}");
        }
        assert!(a != "-p" && a != "exec", "interactive, not a run: {args:?}");
    }
    // the BYPASS list holds the flags the card names
    for named in ["--dangerously-skip-permissions", "bypassPermissions", "--dangerously-bypass-approvals-and-sandbox", "--yolo", "danger-full-access"] {
        assert!(ct::BYPASS.contains(&named), "{named}");
    }
}

/// The value after `flag`.
fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// Codex: the `-c` settings, key → value.
fn codex_settings(args: &[String]) -> Vec<(String, String)> {
    args.iter().enumerate().filter(|(_, a)| *a == "-c").filter_map(|(i, _)| args.get(i + 1))
        .map(|kv| { let (k, v) = kv.split_once('=').expect("key=value"); (k.to_string(), v.to_string()) }).collect()
}

#[test]
fn claude_code_starts_a_new_session_with_hersirs_mcp_config_the_chiefs_prompt_and_its_read_folders_and_no_bypass() {
    let args = claude(Session::New(Some("0198-new".into())), vec![read_only("/data/code/kade"), changes("/home/j/notes")]).args();
    assert_full_tools_no_bypass(&args);
    let settings = settings();
    assert_eq!(args, [
        "--session-id", "0198-new", "--mcp-config", "/data/chat/run-1.mcp.json", "--settings", settings.as_str(), "--model", "opus", "--effort", "high",
        "--append-system-prompt", SYSTEM, "--add-dir", "/data/code/kade", "/home/j/notes",
        "--disallowedTools=Edit(//data/code/kade/**)",
    ].map(String::from), "only the read-only copy gets a deny rule; the folder it may change none");
    assert!(!args.iter().any(|a| a == "--resume"), "{args:?}");
}

#[test]
fn claude_code_resumes_the_kept_session_and_has_no_disallowed_tools_without_read_only_folders() {
    let args = claude(Session::Resume("0198-kept".into()), vec![changes("/home/j/notes")]).args();
    assert_full_tools_no_bypass(&args);
    assert_eq!(after(&args, "--resume"), Some("0198-kept"));
    assert!(!args.iter().any(|a| a == "--session-id"), "{args:?}");
    assert!(!args.iter().any(|a| a.starts_with("--disallowedTools")), "--disallowedTools only for read-only folders: {args:?}");
    // no folders at all: no --add-dir either
    let bare = claude(Session::New(Some("x".into())), vec![]).args();
    assert!(!bare.iter().any(|a| a == "--add-dir" || a.starts_with("--disallowedTools")), "{bare:?}");
    assert_eq!(after(&bare, "--append-system-prompt"), Some(SYSTEM));
}

#[test]
fn claude_code_without_a_model_effort_or_config_leaves_those_flags_out() {
    let cli = ChiefCli { model: None, effort: None, mcp_config: None, settings: None, system_prompt: String::new(), ..claude(Session::New(None), vec![]) };
    assert_eq!(cli.args(), Vec::<String>::new());
}

#[test]
fn codex_starts_interactive_with_the_shim_its_env_vars_and_the_chiefs_instructions_and_no_bypass() {
    let args = codex(Session::New(None), vec![read_only("/data/code/kade"), changes("/home/j/notes")]).args();
    assert_full_tools_no_bypass(&args);
    assert_ne!(args.first().map(String::as_str), Some("resume"), "{args:?}");
    let settings = codex_settings(&args);
    let keys: Vec<&str> = settings.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["model_reasoning_effort", "mcp_servers.hersir.command", "mcp_servers.hersir.env_vars", "developer_instructions"], "{args:?}");
    for (k, _) in &settings {
        assert!(!["approval_policy", "sandbox_mode", "sandbox_workspace_write.writable_roots"].contains(&k.as_str()), "{k}: Codex's own settings apply");
    }
    let value = |key: &str| settings.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap();
    assert_eq!(value("mcp_servers.hersir.command"), "\"/opt/hersir/hersir-mcp\"");
    assert_eq!(value("mcp_servers.hersir.env_vars"), "[\"HERSIR_SOCKET\",\"HERSIR_TOKEN\"]", "the key comes from Codex's environment");
    // the prompt as a TOML basic string: one line, and it reads back as it was
    let sys = value("developer_instructions");
    assert!(!sys.contains('\n'), "{sys}");
    assert_eq!(serde_json::from_str::<String>(&sys).unwrap(), SYSTEM);
    assert_eq!(after(&args, "-m"), Some("gpt-5-codex"));
    // its folders aren't writable roots, nor added any other way
    for flag in ["--add-dir", "-a", "--ask-for-approval", "-s", "--sandbox", "--full-auto", "-C", "--cd"] {
        assert!(!args.iter().any(|a| a == flag), "{flag}: {args:?}");
    }
    assert!(!args.iter().any(|a| a.contains("/data/code/kade") || a.contains("/home/j/notes")), "{args:?}");
}

#[test]
fn codex_resumes_its_session_with_codex_resume_id() {
    let args = codex(Session::Resume("019a-codex".into()), vec![]).args();
    assert_full_tools_no_bypass(&args);
    assert_eq!(&args[..2], ["resume", "019a-codex"]);
    // Codex picks a new session's id itself: Session::New(Some) still starts a new one
    let new = codex(Session::New(Some("ignored".into())), vec![]).args();
    assert!(!new.iter().any(|a| a == "resume" || a == "ignored"), "{new:?}");
}

#[test]
fn only_claude_code_and_codex_can_run_the_chief_in_a_terminal() {
    assert!(ct::can_run(Kind::ClaudeCode) && ct::can_run(Kind::Codex));
    assert!(!ct::can_run(Kind::Gemini) && !ct::can_run(Kind::Other));
    let gemini = ChiefCli { kind: Kind::Gemini, ..claude(Session::New(None), vec![]) };
    assert_eq!(gemini.args(), Vec::<String>::new());
    assert_eq!(ct::SERVER, "hersir");
    assert_eq!(ct::SHIM_VARS, ["HERSIR_SOCKET", "HERSIR_TOKEN"]);
}

#[test]
fn toml_string_escapes_quotes_backslashes_and_every_control_character() {
    let s = "a \"quote\", a \\ backslash,\ta tab,\nnew line, \r, \u{1b}[0m, DEL \u{7f}, café ✓";
    let t = ct::toml_string(s);
    assert!(t.starts_with('"') && t.ends_with('"'), "{t}");
    assert!(!t.chars().any(|c| c.is_control()), "a control character as it is in {t:?}");
    assert!(t.contains("\\u007F"), "{t}");
    assert_eq!(serde_json::from_str::<String>(&t).unwrap(), s, "TOML's basic string escapes are JSON's");
    assert_eq!(ct::toml_string(""), "\"\"");
}

#[cfg(unix)]
#[test]
fn program_is_the_cli_itself_with_no_arguments_before_its_own() {
    let (p, pre) = ct::program(Path::new("/usr/bin/claude"));
    assert_eq!((p, pre), (PathBuf::from("/usr/bin/claude"), vec![]));
}

// ---- the sessions Hersir continues ----

#[test]
fn claude_session_saved_finds_the_sessions_file_in_any_project_folder_and_only_a_plain_id() {
    let dir = tempfile::tempdir().unwrap();
    let account = dir.path();
    assert!(!ct::claude_session_saved(account, "0198-a"), "no projects folder yet");
    let project = account.join("projects").join("-data-lead");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("0198-a.jsonl"), "{}\n").unwrap();
    assert!(ct::claude_session_saved(account, "0198-a"));
    assert!(!ct::claude_session_saved(account, "0198-b"), "a session nobody wrote in isn't saved");
    for bad in ["", "../projects/-data-lead/0198-a", "0198 a", "0198/a"] {
        assert!(!ct::claude_session_saved(account, bad), "{bad:?}");
    }
}

/// Writes a Codex session log for `id` in `day` (sessions/<y>/<m>/<d>) whose first line is `meta`.
fn codex_log(home: &Path, day: &str, id: &str, meta: serde_json::Value) -> PathBuf {
    let dir = home.join("sessions").join(day);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("rollout-2026-12-07T10-00-00-{id}.jsonl"));
    std::fs::write(&path, format!("{meta}\n{{\"type\":\"event_msg\"}}\n")).unwrap();
    path
}

fn meta(id: &str, cwd: &Path, source: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd.display().to_string(), "source": source, "instructions": "…"}})
}

fn now_ms() -> i64 {
    i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()).unwrap()
}

#[test]
fn codex_session_since_reads_only_an_interactive_session_in_the_chiefs_folder_written_since_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("codex-home");
    let lead = dir.path().join("data").join("lead");
    let other = dir.path().join("elsewhere");
    std::fs::create_dir_all(&lead).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let since = now_ms() - 1_000;
    assert_eq!(ct::codex_session_since(&home, &lead, since), None, "no sessions folder");

    // codex exec's run in the same folder (a chat turn, a board check), another folder's session, a sub-agent's
    codex_log(&home, "2026/12/07", "019a-exec", meta("019a-exec", &lead, "exec".into()));
    codex_log(&home, "2026/12/07", "019a-other", meta("019a-other", &other, "cli".into()));
    codex_log(&home, "2026/12/07", "019a-sub", meta("019a-sub", &lead, serde_json::json!({"subagent": "review"})));
    assert_eq!(ct::codex_session_since(&home, &lead, since), None);

    // the terminal's own interactive session
    codex_log(&home, "2026/12/07", "019a-cli", meta("019a-cli", &lead, "cli".into()));
    assert_eq!(ct::codex_session_since(&home, &lead, since).as_deref(), Some("019a-cli"));
    // ... not when it was written before the terminal started
    assert_eq!(ct::codex_session_since(&home, &lead, now_ms() + 60_000), None);
    // a log of a Codex that writes no source yet, id and cwd at the top of the line, counts as interactive
    let old = dir.path().join("old-home");
    codex_log(&old, "2026/12/06", "019a-old", serde_json::json!({"id": "019a-old", "cwd": lead.display().to_string()}));
    assert_eq!(ct::codex_session_since(&old, &lead, since).as_deref(), Some("019a-old"));
    // an id that isn't plain is never read
    let odd = dir.path().join("odd-home");
    codex_log(&odd, "2026/12/07", "x", meta("../../x", &lead, "cli".into()));
    assert_eq!(ct::codex_session_since(&odd, &lead, since), None);
}

#[test]
fn codex_session_since_takes_the_one_written_last() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("codex-home");
    let lead = dir.path().join("lead");
    std::fs::create_dir_all(&lead).unwrap();
    let since = now_ms() - 1_000;
    let first = codex_log(&home, "2026/12/07", "019a-first", meta("019a-first", &lead, "cli".into()));
    codex_log(&home, "2026/12/07", "019a-second", meta("019a-second", &lead, "cli".into()));
    // the first one is written to after the second
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().append(true).open(&first).unwrap().set_modified(later).unwrap();
    assert_eq!(ct::codex_session_since(&home, &lead, since).as_deref(), Some("019a-first"));
}

// ---- GA-408: Hersir's hook and status line, and what the CLI used ----

#[test]
fn codex_gets_no_settings_and_no_hook() {
    for session in [Session::New(None), Session::Resume("019a".into())] {
        let args = codex(session, vec![]).args();
        assert!(!args.iter().any(|a| a.contains("--settings") || a.contains("--hook") || a.contains("--status-line") || a.contains("hooks")), "{args:?}");
    }
    // a Codex ChiefCli that somehow got settings still doesn't pass Claude Code's flag
    let odd = ChiefCli { settings: Some(settings()), ..codex(Session::New(None), vec![]) };
    assert!(!odd.args().iter().any(|a| a == "--settings"), "{:?}", odd.args());
}

#[test]
fn claude_code_resumed_keeps_hersirs_settings() {
    let args = claude(Session::Resume("0198-kept".into()), vec![]).args();
    assert_full_tools_no_bypass(&args);
    assert_eq!(after(&args, "--settings"), Some(settings().as_str()));
}

#[cfg(unix)]
#[test]
fn hersirs_settings_hold_only_its_hook_for_every_tool_its_status_line_each_told_the_sessions_config_and_no_agent_view() {
    let json = settings();
    assert_hersirs_settings_only(&json);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v, serde_json::json!({
        "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{"type": "command",
            "command": "'/opt/hersir/hersir-mcp' --hook '/data/chat/run-1.mcp.json'", "timeout": ct::HOOK_TIMEOUT_S}]}]},
        "statusLine": {"type": "command", "command": "'/opt/hersir/hersir-mcp' --status-line '/data/chat/run-1.mcp.json'"},
        "disableAgentView": true,
    }));
    assert_eq!((ct::HOOK_FLAG, ct::STATUS_LINE_FLAG), ("--hook", "--status-line"));
    // Claude Code stops a hook that hangs after its timeout; the hook answers within 2 seconds by itself
    assert!(ct::HOOK_TIMEOUT_S >= 2 && ct::HOOK_TIMEOUT_S <= 10, "{}", ct::HOOK_TIMEOUT_S);
    assert!(!json.contains('\n'), "one argument: {json}");
}

/// Windows' version of the settings: the hook's program and arguments apart, the paths with forward slashes, the status line's
/// in double quotes when they have a space, and (GA-439) `disableAgentView` too.
#[cfg(windows)]
#[test]
fn hersirs_settings_on_windows_hold_only_its_hook_its_status_line_and_no_agent_view() {
    let json = ct::claude_settings(Path::new(r"C:\Program Files\Hersir\hersir-mcp.exe"), Path::new(r"C:\Users\me\hersir\chat\run-1.mcp.json"));
    assert_hersirs_settings_only(&json);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v, serde_json::json!({
        "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": "C:/Program Files/Hersir/hersir-mcp.exe",
            "args": ["--hook", "C:/Users/me/hersir/chat/run-1.mcp.json"], "timeout": ct::HOOK_TIMEOUT_S}]}]},
        "statusLine": {"type": "command",
                       "command": "\"C:/Program Files/Hersir/hersir-mcp.exe\" --status-line C:/Users/me/hersir/chat/run-1.mcp.json"},
        "disableAgentView": true,
    }));
}

/// Claude Code runs the hook's command with sh: paths with spaces, quotes and `$` reach the shim as they are.
#[cfg(unix)]
#[test]
fn the_paths_in_the_commands_reach_the_shim_as_they_are_through_sh() {
    let dir = tempfile::tempdir().unwrap();
    let shim = dir.path().join("Hersir's app $HOME `x`").join("hersir-mcp");
    let config = dir.path().join("my data; rm -rf ~").join("run 1.mcp.json");
    std::fs::create_dir_all(shim.parent().unwrap()).unwrap();
    // a stand-in for the shim that prints its arguments, one per line
    std::fs::write(&shim, "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let v: serde_json::Value = serde_json::from_str(&ct::claude_settings(&shim, &config)).unwrap();
    for (command, flag) in [(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap(), "--hook"),
                            (v["statusLine"]["command"].as_str().unwrap(), "--status-line")] {
        let out = std::process::Command::new("sh").arg("-c").arg(command).output().unwrap();
        assert!(out.status.success(), "{command}: {out:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("{flag}\n{}\n", config.display()), "{command}");
    }
    assert_eq!(ct::shell_quote("it's"), "'it'\\''s'");
    assert_eq!(ct::shell_quote(""), "''");
}

fn assistant(id: &str, input: i64, cache_create: i64, cache_read: i64, output: i64) -> String {
    serde_json::json!({"type": "assistant", "message": {"id": id, "role": "assistant", "usage": {"input_tokens": input,
        "cache_creation_input_tokens": cache_create, "cache_read_input_tokens": cache_read, "output_tokens": output}}}).to_string() + "\n"
}

fn append(p: &Path, text: &str) {
    use std::io::Write;
    std::fs::File::options().create(true).append(true).open(p).unwrap().write_all(text.as_bytes()).unwrap();
}

#[test]
fn claude_session_file_finds_the_transcript_in_any_project_folder_and_only_for_a_plain_id() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(ct::claude_session_file(dir.path(), "0198-a"), None);
    let project = dir.path().join("projects").join("-data-lead");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("0198-a.jsonl"), "{}\n").unwrap();
    assert_eq!(ct::claude_session_file(dir.path(), "0198-a"), Some(project.join("0198-a.jsonl")));
    assert_eq!(ct::claude_session_file(dir.path(), "0198-b"), None);
    for bad in ["", "../projects/-data-lead/0198-a", "0198/a"] {
        assert_eq!(ct::claude_session_file(dir.path(), bad), None, "{bad:?}");
    }
}

#[test]
fn transcript_tokens_count_each_answer_once_with_the_cache_and_only_whole_lines() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("s.jsonl");
    let mut t = ct::TranscriptTokens::default();
    t.read(&p);
    assert_eq!(t.totals(), (0, 0), "no transcript yet");

    // one answer written as three lines (a block each), each with the answer's usage as it grew; a user line between
    append(&p, "{\"type\":\"user\",\"message\":{\"content\":\"hi\"}}\n");
    append(&p, &assistant("msg_1", 10, 100, 1000, 5));
    append(&p, &assistant("msg_1", 10, 100, 1000, 40));
    append(&p, &assistant("msg_1", 10, 100, 1000, 40));
    t.read(&p);
    assert_eq!(t.totals(), (1110, 40), "once per message: input with the cache's, the largest output");

    // a line still being written isn't counted until it is whole
    let next = assistant("msg_2", 3, 0, 1110, 7);
    let (head, tail) = next.split_at(next.len() / 2);
    append(&p, head);
    t.read(&p);
    assert_eq!(t.totals(), (1110, 40));
    append(&p, tail);
    t.read(&p);
    assert_eq!(t.totals(), (1110 + 1113, 47));
    // lines it can't read, without usage, or not the assistant's count nothing
    append(&p, "not json\n{\"type\":\"assistant\",\"message\":{\"id\":\"msg_3\"}}\n{\"type\":\"system\",\"usage\":{\"input_tokens\":9}}\n");
    t.read(&p);
    assert_eq!(t.totals(), (2223, 47));
    // read again with nothing new: the same
    t.read(&p);
    assert_eq!(t.totals(), (2223, 47));
    assert_eq!(t.offset, std::fs::metadata(&p).unwrap().len());
}

#[test]
fn transcript_tokens_of_a_continued_session_count_from_where_it_stood_and_anew_when_it_shrank() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("s.jsonl");
    append(&p, &assistant("msg_old", 500, 0, 0, 50));
    let at = std::fs::metadata(&p).unwrap().len();
    let mut t = ct::TranscriptTokens::from(at);
    t.read(&p);
    assert_eq!(t.totals(), (0, 0), "what the session had before isn't counted again");
    append(&p, &assistant("msg_new", 20, 0, 500, 9));
    t.read(&p);
    assert_eq!(t.totals(), (520, 9));
    // the file started anew (shorter than where it stood): counted from its start
    std::fs::write(&p, assistant("msg_x", 1, 0, 0, 1)).unwrap();
    t.read(&p);
    assert_eq!(t.totals(), (1, 1));
}

#[test]
fn codex_tokens_are_its_newest_token_counts_totals() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("rollout.jsonl");
    assert_eq!(ct::codex_tokens(&p), None, "no log");
    std::fs::write(&p, "{\"type\":\"session_meta\",\"payload\":{\"id\":\"019a\"}}\n").unwrap();
    assert_eq!(ct::codex_tokens(&p), None, "no token_count yet");
    let count = |input: i64, cached: i64, output: i64| serde_json::json!({"type": "event_msg", "payload": {"type": "token_count", "info": {
        "total_token_usage": {"input_tokens": input, "cached_input_tokens": cached, "output_tokens": output, "total_tokens": input + output},
        "last_token_usage": {"input_tokens": 1, "output_tokens": 1}}}}).to_string() + "\n";
    append(&p, &count(1000, 800, 50));
    append(&p, "{\"type\":\"response_item\",\"payload\":{\"type\":\"message\"}}\n");
    append(&p, &count(2500, 2000, 120));
    assert_eq!(ct::codex_tokens(&p), Some((2500, 120)), "the newest, input with the cached ones");
    // a token_count without info (Codex writes those) doesn't hide the one before it
    append(&p, "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":null}}\n");
    assert_eq!(ct::codex_tokens(&p), Some((2500, 120)));
}

// ---- GA-428 QA: the copies' folder once (`chief_terminal::folders`) ----

/// `chief_terminal::folders` with the code root `/data/code`, written as it is on disk.
fn chief_folders(copies: bool, own: Vec<RunFolder>) -> Vec<RunFolder> {
    ct::folders(Path::new("/data/code"), Some(Path::new("/data/code")), copies, own)
}

#[test]
fn ga428_with_copies_the_code_root_comes_first_once_read_only_then_the_own_folders_each_as_set() {
    let list = chief_folders(true, vec![read_only("/home/j/shared"), changes("/home/j/notes")]);
    assert_eq!(list, [read_only("/data/code"), read_only("/home/j/shared"), changes("/home/j/notes")]);
    // only the root: no copy of its own, however many copies there are
    assert_eq!(chief_folders(true, vec![]), [read_only("/data/code")]);
}

#[test]
fn ga428_without_copies_there_is_no_code_root_and_without_own_folders_nothing() {
    assert_eq!(chief_folders(false, vec![changes("/home/j/notes"), read_only("/home/j/shared")]),
               [changes("/home/j/notes"), read_only("/home/j/shared")], "the own folders in their order, as set");
    assert_eq!(chief_folders(false, vec![]), Vec::<RunFolder>::new());
}

#[test]
fn ga428_an_own_folder_that_is_the_code_root_or_inside_it_gets_no_entry_of_its_own_so_the_copies_stay_read_only() {
    let own = vec![changes("/data/code"), changes("/data/code/"), changes("/data/code/KADE"), read_only("/data/code/ROTA/src"),
                   changes("/home/j/notes")];
    assert_eq!(chief_folders(true, own.clone()), [read_only("/data/code"), changes("/home/j/notes")]);
    // with no copies the code root isn't added, and none of them comes in on its own either
    assert_eq!(chief_folders(false, own), [changes("/home/j/notes")]);
}

#[test]
fn ga428_folders_are_compared_as_paths_folder_by_folder_not_as_strings() {
    // /data/codex and /data/code-old start with the string "/data/code" but aren't inside it
    let list = chief_folders(true, vec![changes("/data/codex"), read_only("/data/code-old"), changes("/data")]);
    assert_eq!(list, [read_only("/data/code"), changes("/data/codex"), read_only("/data/code-old"), changes("/data")]);
}

#[test]
fn ga428_the_code_root_is_compared_as_written_and_as_it_is_on_disk() {
    // the data folder through a link: the own folders come as they are on disk, so one inside the real code root is left out
    let own = vec![changes("/real/data/code/KADE"), changes("/link/data/code/ROTA"), changes("/real/data/codex"), read_only("/home/j/shared")];
    let list = ct::folders(Path::new("/link/data/code"), Some(Path::new("/real/data/code")), true, own.clone());
    assert_eq!(list, [read_only("/link/data/code"), changes("/real/data/codex"), read_only("/home/j/shared")]);
    // the code root not on disk (None): only as written
    let list = ct::folders(Path::new("/link/data/code"), None, false, own);
    assert_eq!(list, [changes("/real/data/code/KADE"), changes("/real/data/codex"), read_only("/home/j/shared")]);
}

#[test]
fn ga428_an_own_folder_already_in_the_list_is_not_added_again() {
    let list = chief_folders(true, vec![read_only("/home/j/shared"), changes("/home/j/shared"), read_only("/home/j/shared/")]);
    assert_eq!(list, [read_only("/data/code"), read_only("/home/j/shared")], "the first one, as it is set");
}

#[test]
fn ga428_claude_code_gets_the_code_root_once_with_its_edit_rule_and_no_rule_for_a_single_copy() {
    let folders = chief_folders(true, vec![read_only("/home/j/shared"), changes("/home/j/notes")]);
    let args = claude(Session::New(Some("0198-new".into())), folders).args();
    assert_full_tools_no_bypass(&args);
    let at = args.iter().position(|a| a == "--add-dir").expect("--add-dir");
    assert_eq!(args.iter().filter(|a| *a == "--add-dir").count(), 1, "{args:?}");
    assert_eq!(&args[at + 1..at + 4], ["/data/code", "/home/j/shared", "/home/j/notes"]);
    assert_eq!(args[at + 4..], ["--disallowedTools=Edit(//data/code/**),Edit(//home/j/shared/**)"]);
    let copies: Vec<&String> = args.iter().filter(|a| a.contains("/data/code/") && !a.starts_with("--disallowedTools=")).collect();
    assert!(copies.is_empty(), "no copy of its own: {copies:?}");
    // an own folder set to read and change only: the code root's rule alone
    let args = claude(Session::New(None), chief_folders(true, vec![changes("/home/j/notes")])).args();
    assert_eq!(args.last().unwrap(), "--disallowedTools=Edit(//data/code/**)");
}

#[test]
fn ga428_codex_still_gets_no_folders() {
    let args = codex(Session::New(None), chief_folders(true, vec![read_only("/home/j/shared"), changes("/home/j/notes")])).args();
    assert_full_tools_no_bypass(&args);
    assert!(!args.iter().any(|a| a == "--add-dir" || a.contains("/data/code") || a.contains("/home/j/")), "{args:?}");
}
