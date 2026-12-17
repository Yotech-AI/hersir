//! HT-19 QA: a card's run on Claude Code goes on your CLI's own setup.
//! - Its whole command line, word for word (the same check as HT-17's for the chat, for a run): `--setting-sources
//!   user,project,local` and the permission mode found, no `--strict-mcp-config`, no run MCP config, no allowed tools of
//!   Hersir's, no MCP tools refused, hooks and slash commands on; it keeps the read folders' deny rules, `--add-dir`, model,
//!   effort, the budget cap, the session flags, TMPDIR, the `GIT_CONFIG_*` push settings and auto memory off. HT-108: Codex goes
//!   through its app server, with none of Claude Code's flags.
//! - The permission mode (`claude_settings::permission_mode`): the linked folder's `.claude/settings.local.json`, then its
//!   `.claude/settings.json`, then the same two in each folder above it up to home (not home itself), then your user
//!   settings; none: acceptEdits.
//! - The worktree gets the linked folder's `.claude/settings.local.json` (`worktree::copy_claude_local`), kept out of git.
//!
//! Every folder here is a fresh temp folder: home, the user settings folder and the linked folder are scratch ones, so no
//! test reads or writes your real `~/.claude*`.
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_agents::claude::user_message;
use gizai_agents::claude_settings::{self, FoundMode, LOCAL_SETTINGS, NO_MODE};
use gizai_agents::cli::{self, CliSpec, Kind, RunFolder, TaskRun, WebTools};
use gizai_agents::worktree;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// A run with every option of Hersir's own rules set, so a flag that comes back shows.
fn full_run(mode: &str) -> TaskRun {
    TaskRun {
        prompt: "Do the card \"HT-19\"\nnow".into(), session_id: "S-19".into(), resume: false,
        model: Some("opus".into()), effort: Some("high".into()), permission_mode: mode.into(),
        max_budget_usd: Some(4.0),
        writable_dirs: vec!["/repo/.git".into()],
        folders: vec![RunFolder { path: "/srv/shared".into(), change: false }, RunFolder { path: "/srv/out".into(), change: true }],
        temp_dir: Some("/var/tmp/hersir-1000/HT-19-abcd".into()),
        git_config: vec![("http.https://github.com/.extraheader".into(), "AUTHORIZATION: basic x".into())],
        mcp_config: Some("/data/runs/r19.mcp.json".into()),
        disallowed_tools: s(&["mcp__otus__delete_card"]),
        web: WebTools { search: true, fetch: true, fetch_domains: s(&["docs.rs"]) },
        slash_commands: true,
        ..Default::default()
    }
}

fn claude_cli() -> CliSpec {
    CliSpec { kind: Kind::ClaudeCode, bin: "/bin/claude".into(), env: vec![("CLAUDE_CONFIG_DIR".into(), "/home/u/.claude-2".into())],
              args: String::new() }
}

#[test]
fn a_claude_code_runs_whole_command_line_word_for_word() {
    let e = cli::task_exec(&claude_cli(), &full_run("auto"));
    assert_eq!(e.bin, PathBuf::from("/bin/claude"));
    assert_eq!(e.args, s(&[
        "-p", "--output-format", "stream-json", "--verbose", "--input-format", "stream-json", "--permission-prompt-tool", "stdio",
        "--session-id", "S-19", "--permission-mode", "auto", "--setting-sources", "user,project,local",
        "--model", "opus", "--effort", "high", "--max-budget-usd", "4.00",
        "--add-dir", "/srv/shared", "/srv/out", "/var/tmp/hersir-1000/HT-19-abcd",
        "--disallowedTools=Edit(//srv/shared/**),Write(//srv/shared/**)",
    ]));
    // what is gone: Hersir's own tool rules, MCP config, hooks and slash commands switches
    let all = e.args.join(" ");
    for gone in ["--strict-mcp-config", "--mcp-config", "r19.mcp.json", "--allowedTools", "mcp__otus", "WebSearch", "WebFetch", "Skill",
                 "disableAllHooks", "--settings", "--disable-slash-commands", "--tools", "--restricted"] {
        assert!(!all.contains(gone), "{gone} in {all}");
    }
    assert_eq!(e.mcp_config, None, "no run MCP config to clean up");
    // the environment: the account's lines, auto memory off, the temp folder, then the push settings
    assert_eq!(e.env, vec![
        ("CLAUDE_CONFIG_DIR".to_string(), "/home/u/.claude-2".to_string()),
        ("CLAUDE_CODE_DISABLE_AUTO_MEMORY".to_string(), "1".to_string()),
        ("TMPDIR".to_string(), "/var/tmp/hersir-1000/HT-19-abcd".to_string()),
        ("TMP".to_string(), "/var/tmp/hersir-1000/HT-19-abcd".to_string()),
        ("TEMP".to_string(), "/var/tmp/hersir-1000/HT-19-abcd".to_string()),
        ("GIT_CONFIG_COUNT".to_string(), "1".to_string()),
        ("GIT_CONFIG_KEY_0".to_string(), "http.https://github.com/.extraheader".to_string()),
        ("GIT_CONFIG_VALUE_0".to_string(), "AUTHORIZATION: basic x".to_string()),
    ]);
    // the prompt as one stream-json user message, and stdin open for the answers
    assert_eq!(e.stdin, user_message("Do the card \"HT-19\"\nnow"));
    assert!(e.answers);
}

#[test]
fn a_continued_run_resumes_and_without_a_mode_found_gets_accept_edits() {
    let e = cli::task_exec(&claude_cli(), &TaskRun { resume: true, ..full_run("") });
    let a = &e.args;
    assert!(a.windows(2).any(|w| w == ["--resume", "S-19"]) && !a.contains(&"--session-id".to_string()), "{a:?}");
    assert!(a.windows(2).any(|w| w == ["--permission-mode", NO_MODE]), "{a:?}");
    assert_eq!(NO_MODE, "acceptEdits");
    assert!(a.windows(2).any(|w| w == ["--setting-sources", "user,project,local"]), "{a:?}");
    // each mode it is given goes on as it is
    for mode in ["auto", "plan", "default", "bypassPermissions", "acceptEdits"] {
        let a = cli::task_exec(&claude_cli(), &full_run(mode)).args;
        assert!(a.windows(2).any(|w| w == ["--permission-mode", mode]), "{mode}: {a:?}");
    }
}

#[test]
fn codex_runs_get_none_of_claude_codes_flags_and_ask_on_its_app_server() {
    // HT-108: Codex's app server, without one -c; the prompt and its settings go through the wire
    let codex = CliSpec { kind: Kind::Codex, bin: "/bin/codex".into(), env: vec![], args: String::new() };
    let r = full_run("auto");
    let e = cli::task_exec(&codex, &r);
    assert_eq!(e.args, ["app-server"]);
    assert_eq!(e.stdin, "", "the prompt goes in through the wire");
    let q = crate::cli_test::codex_requests(&r);
    let start = crate::cli_test::params(&q, "thread/start");
    assert_eq!(start["approvalPolicy"], "on-request", "what its sandbox doesn't allow asks in the chat: {start}");
    assert_eq!(start["sandbox"], "workspace-write", "{start}");
    assert_eq!(start["config"]["web_search"], "live", "{start}");
    assert_eq!(crate::cli_test::params(&q, "turn/start")["input"][0]["text"], "Do the card \"HT-19\"\nnow", "Codex reads the plain prompt");
    let all = serde_json::to_string(&q).unwrap();
    for gone in ["--setting-sources", "--permission-mode", "--permission-prompt-tool", "user,project,local", "\"auto\"", "mcp_servers",
                 "r19.mcp.json", "delete_card"] {
        assert!(!all.contains(gone), "{gone} in {all}");
    }
}

/// HT-19 meets HT-17 (#432): a card's run (`own_setup`) keeps its permission mode and loads user, project and local
/// settings; a turn of the Chief's or a Coordinator's (`cli_setup`) passes no mode and no setting sources, and wins when
/// both are on; neither drops `--strict-mcp-config` under `--restricted`, and with neither the command line is as before.
#[test]
fn own_setup_and_the_chiefs_cli_setup_each_give_their_own_command_line_and_restricted_wins_over_both() {
    use gizai_agents::claude::ClaudeArgs;
    let base = ClaudeArgs { bin: "/bin/claude".into(), session_id: "S".into(), permission_mode: "auto".into(),
                            mcp_config: Some("/data/m.json".into()), ..Default::default() };
    let flags = |a: &ClaudeArgs| {
        let v = a.argv();
        let after = |f: &str| v.iter().position(|x| x == f).map(|i| v[i + 1].clone());
        (after("--permission-mode"), after("--setting-sources"), v.contains(&"--strict-mcp-config".to_string()),
         v.contains(&"--restricted".to_string()), after("--mcp-config"))
    };
    let mode = Some("auto".to_string());
    let config = Some("/data/m.json".to_string());
    // neither: as before
    assert_eq!(flags(&base), (mode.clone(), Some("user".into()), true, false, config.clone()));
    // a card's run: its mode, your own and the project's settings, your MCP servers beside the config
    let run = ClaudeArgs { own_setup: true, ..base.clone() };
    assert_eq!(flags(&run), (mode.clone(), Some("user,project,local".into()), false, false, config.clone()));
    // a turn of the Chief's or a Coordinator's: no mode and no setting sources, so Claude Code goes by your own
    let chief = ClaudeArgs { cli_setup: true, ..base.clone() };
    assert_eq!(flags(&chief), (None, None, false, false, config.clone()));
    // both on: the Chief's own setup wins
    assert_eq!(flags(&ClaudeArgs { own_setup: true, ..chief.clone() }), (None, None, false, false, config.clone()));
    // restricted wins over each and both: no settings files, only the config's servers
    for (own_setup, cli_setup) in [(true, false), (false, true), (true, true)] {
        let r = ClaudeArgs { restricted: true, own_setup, cli_setup, ..base.clone() };
        assert_eq!(flags(&r), (mode.clone(), None, true, true, config.clone()), "own_setup {own_setup}, cli_setup {cli_setup}");
    }
}

// ---- the permission mode you set ----

/// A scratch layout: `<tmp>/home` is home, `<tmp>/user` your user settings folder, and the linked folder is
/// `<tmp>/home/code/client/site`, with `code` and `client` folders above it.
struct Layout {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
    site: PathBuf,
}

fn layout() -> Layout {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let user = tmp.path().join("user");
    let site = home.join("code").join("client").join("site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    Layout { _tmp: tmp, home, user, site }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn mode_file(dir: &Path, name: &str, mode: &str) -> PathBuf {
    let f = dir.join(".claude").join(name);
    write(&f, &format!(r#"{{"permissions": {{"allow": ["Bash(ls:*)"], "defaultMode": "{mode}"}}, "model": "opus"}}"#));
    f
}

fn found(l: &Layout) -> Option<FoundMode> {
    claude_settings::permission_mode(&l.site, &l.home, &l.user)
}

#[test]
fn auto_in_a_parent_folders_settings_json_gives_auto() {
    let l = layout();
    let client = l.site.parent().unwrap();
    let f = mode_file(client, "settings.json", "auto");
    assert_eq!(found(&l), Some(FoundMode { mode: "auto".into(), file: f }));
    // two folders up too
    let l = layout();
    let code = l.site.parent().unwrap().parent().unwrap();
    let f = mode_file(code, "settings.json", "auto");
    assert_eq!(found(&l), Some(FoundMode { mode: "auto".into(), file: f }));
}

#[test]
fn the_linked_folders_own_settings_local_json_wins_over_a_parents_and_the_users() {
    let l = layout();
    let client = l.site.parent().unwrap();
    mode_file(client, "settings.local.json", "auto");
    mode_file(client, "settings.json", "bypassPermissions");
    write(&l.user.join("settings.json"), r#"{"permissions": {"defaultMode": "plan"}}"#);
    let own = mode_file(&l.site, "settings.local.json", "acceptEdits");
    mode_file(&l.site, "settings.json", "default");
    assert_eq!(found(&l), Some(FoundMode { mode: "acceptEdits".into(), file: own }));
}

#[test]
fn in_each_folder_local_comes_first_and_the_nearest_folder_wins() {
    let l = layout();
    let client = l.site.parent().unwrap();
    // the linked folder's settings.json beats a parent's settings.local.json
    let near = mode_file(&l.site, "settings.json", "plan");
    mode_file(client, "settings.local.json", "auto");
    assert_eq!(found(&l), Some(FoundMode { mode: "plan".into(), file: near }));
    // in one folder: settings.local.json before settings.json
    let l = layout();
    let client = l.site.parent().unwrap();
    let local = mode_file(client, "settings.local.json", "auto");
    mode_file(client, "settings.json", "plan");
    assert_eq!(found(&l), Some(FoundMode { mode: "auto".into(), file: local }));
}

#[test]
fn the_users_settings_come_last_and_none_anywhere_is_none() {
    let l = layout();
    assert_eq!(found(&l), None, "no mode set anywhere: the run gets {NO_MODE}");
    // settings without a mode set none
    write(&l.site.join(".claude/settings.json"), r#"{"permissions": {"allow": ["Bash(ls:*)"]}}"#);
    write(&l.site.join(LOCAL_SETTINGS), r#"{"model": "opus"}"#);
    assert_eq!(found(&l), None);
    let user = l.user.join("settings.json");
    write(&user, r#"{"permissions": {"defaultMode": "auto"}}"#);
    assert_eq!(found(&l), Some(FoundMode { mode: "auto".into(), file: user }));
}

#[test]
fn home_itself_and_folders_above_it_are_not_read_as_a_project() {
    let l = layout();
    // home/.claude/settings.json is ~/.claude's: only read as the user settings, when that is the user folder
    mode_file(&l.home, "settings.json", "bypassPermissions");
    mode_file(&l.home, "settings.local.json", "bypassPermissions");
    mode_file(l.home.parent().unwrap(), "settings.json", "bypassPermissions");
    assert_eq!(found(&l), None, "a second account's user folder is {:?}", l.user);
    assert_eq!(claude_settings::permission_mode(&l.site, &l.home, &l.home.join(".claude")).map(|f| f.mode).as_deref(),
               Some("bypassPermissions"), "with ~/.claude as the user folder it is the user settings");
    // a home written with a slash at the end, or through `..`, is the same folder
    let odd_home = l.home.join("code").join("..");
    assert_eq!(claude_settings::permission_mode(&l.site, &odd_home, &l.user), None);
}

#[test]
fn a_file_that_isnt_json_or_a_mode_that_isnt_one_word_is_skipped() {
    let l = layout();
    let client = l.site.parent().unwrap();
    write(&l.site.join(LOCAL_SETTINGS), "{ not json");
    write(&l.site.join(".claude/settings.json"), r#"{"permissions": {"defaultMode": "--dangerously-skip-permissions"}}"#);
    write(&client.join(LOCAL_SETTINGS), r#"{"permissions": {"defaultMode": "auto edits"}}"#);
    write(&client.join(".claude/settings.json"), r#"{"permissions": {"defaultMode": 3}}"#);
    let code = client.parent().unwrap();
    write(&code.join(".claude/settings.json"), "\u{feff}{\"permissions\": {\"defaultMode\": \" plan \"}}");
    assert_eq!(found(&l).map(|f| f.mode).as_deref(), Some("plan"), "a BOM and spaces around the mode are fine");
    for bad in ["", "a-b", "plan;rm", "x".repeat(41).as_str(), "ünïcode"] {
        let f = l.user.join("bad.json");
        write(&f, &serde_json::json!({"permissions": {"defaultMode": bad}}).to_string());
        assert_eq!(claude_settings::mode_in(&f), None, "{bad:?}");
    }
}

#[test]
fn the_user_settings_folder_is_the_accounts_own_else_hersirs_else_home_dot_claude() {
    let home = Path::new("/home/u");
    let env = vec![("CLAUDE_CONFIG_DIR".to_string(), "/home/u/.claude-2".to_string())];
    assert_eq!(claude_settings::user_dir(&env, home), PathBuf::from("/home/u/.claude-2"));
    // without the account's own line: Hersir's own CLAUDE_CONFIG_DIR (in this test run a scratch one), else ~/.claude
    let want = std::env::var("CLAUDE_CONFIG_DIR").ok().filter(|d| !d.trim().is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    assert_eq!(claude_settings::user_dir(&[], home), want);
}

// ---- the linked folder's local settings in a card's worktree ----

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t")
        .output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A linked folder (a repository with one commit) and a card's worktree of it.
fn repo_and_worktree() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("site");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    write(&main.join("README.md"), "site\n");
    git(&main, &["add", "README.md"]);
    git(&main, &["commit", "-q", "-m", "first"]);
    let wt = tmp.path().join("wt");
    git(&main, &["worktree", "add", "-q", "-b", "card", wt.to_str().unwrap()]);
    (tmp, main, wt)
}

const LOCAL: &str = r#"{"permissions": {"allow": ["Bash(gh pr view:*)"], "defaultMode": "auto"}}"#;

#[test]
fn a_new_worktree_gets_the_linked_folders_local_settings_and_no_commit_takes_them() {
    let (_tmp, main, wt) = repo_and_worktree();
    write(&main.join(LOCAL_SETTINGS), LOCAL);
    assert!(worktree::copy_claude_local(&main, &wt).unwrap());
    assert_eq!(std::fs::read_to_string(wt.join(LOCAL_SETTINGS)).unwrap(), LOCAL);
    // git doesn't see it, so `git add -A` and a commit leave it out
    assert_eq!(git(&wt, &["status", "--porcelain", "--untracked-files=all"]), "");
    write(&wt.join("src.txt"), "work\n");
    git(&wt, &["add", "-A"]);
    git(&wt, &["commit", "-q", "-m", "the card's work"]);
    let files = git(&wt, &["log", "--format=", "--name-only", "main..card"]);
    assert_eq!(files, "src.txt", "the card's commits hold only its work");
    assert!(!git(&wt, &["ls-files"]).contains("settings.local.json"));
    // the line is in the repository's info/exclude, once, however often a run starts
    worktree::exclude_claude_local(&wt).unwrap();
    worktree::exclude_claude_local(&wt).unwrap();
    let common = PathBuf::from(git(&wt, &["rev-parse", "--path-format=absolute", "--git-common-dir"]));
    let exclude = std::fs::read_to_string(common.join("info/exclude")).unwrap();
    assert_eq!(exclude.lines().filter(|l| l.trim() == worktree::CLAUDE_LOCAL_EXCLUDE).count(), 1, "{exclude}");
    assert_eq!(worktree::CLAUDE_LOCAL_EXCLUDE, "/.claude/settings.local.json");
    // the linked folder's own copy stays out of its git status too, and is unchanged
    assert_eq!(git(&main, &["status", "--porcelain", "--untracked-files=all"]), "");
    assert_eq!(std::fs::read_to_string(main.join(LOCAL_SETTINGS)).unwrap(), LOCAL);
}

#[test]
fn it_never_copies_over_a_file_the_worktree_has_nor_through_a_link_nor_without_one_to_copy() {
    let (_tmp, main, wt) = repo_and_worktree();
    // nothing to copy
    assert!(!worktree::copy_claude_local(&main, &wt).unwrap());
    assert!(!wt.join(".claude").exists());
    // the worktree has its own already: kept
    write(&main.join(LOCAL_SETTINGS), LOCAL);
    write(&wt.join(LOCAL_SETTINGS), "{}");
    assert!(!worktree::copy_claude_local(&main, &wt).unwrap());
    assert_eq!(std::fs::read_to_string(wt.join(LOCAL_SETTINGS)).unwrap(), "{}");
    // a folder by that name in the linked folder isn't a file to copy
    let (_tmp2, main2, wt2) = repo_and_worktree();
    std::fs::create_dir_all(main2.join(LOCAL_SETTINGS)).unwrap();
    assert!(!worktree::copy_claude_local(&main2, &wt2).unwrap());
}

#[cfg(unix)]
#[test]
fn a_dot_claude_link_in_the_worktree_is_never_written_through() {
    let (tmp, main, wt) = repo_and_worktree();
    write(&main.join(LOCAL_SETTINGS), LOCAL);
    let elsewhere = tmp.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, wt.join(".claude")).unwrap();
    assert!(!worktree::copy_claude_local(&main, &wt).unwrap());
    assert!(!elsewhere.join("settings.local.json").exists(), "nothing written through the link");
}

// ---- a finished run's log reads as the live run (fix round 2, b0a99b0b) ----

/// An init line naming hersir (connected), otus (failed), docs (needs-auth) and wiki (connected).
const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"S","model":"m","tools":["Read"],"mcp_servers":[{"name":"hersir","status":"connected"},{"name":"otus","status":"failed"},{"name":"docs","status":"needs-auth"},{"name":"wiki","status":"connected"}]}"#;

fn notes_of(evs: &[gizai_agents::stream::RunEvent]) -> Vec<String> {
    evs.iter().filter_map(|e| match e { gizai_agents::stream::RunEvent::Note { text } => Some(text.clone()), _ => None }).collect()
}

fn servers_of(evs: &[gizai_agents::stream::RunEvent]) -> Option<usize> {
    evs.iter().find_map(|e| match e { gizai_agents::stream::RunEvent::McpServers { servers } => Some(servers.len()), _ => None })
}

#[test]
fn the_own_setup_line_is_one_of_hersirs_own_and_shows_nothing_itself() {
    let line = cli::own_setup_line();
    let v: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v, serde_json::json!({"type": "gizai_mcp", "own_setup": true}));
    assert!(!line.contains('\n'));
    // alone in a log it makes no event: the Run panel doesn't show it
    assert!(cli::parse_log(&format!("{line}\n")).is_empty(), "{:?}", cli::parse_log(&line));
}

#[test]
fn a_log_with_or_without_the_own_setup_line_gives_the_own_setup_notes_as_the_live_run_does() {
    // HT-20: every MCP server in a Claude Code run but Hersir's own is one of your CLI's settings, so the notes no longer
    // depend on the own_setup line: a log with it, one from before HT-19 without it, and one with the servers Claude Code
    // signed in to (a `gizai_mcp` line from before HT-20) all read alike, and alike to a live run's parser.
    let note = "Left out of Backend Agent's folders: /srv/gone";
    let own_notes = |n: &str, s: &str| gizai_agents::mcp_run::own_not_connected(n, s).unwrap();
    let want = vec![own_notes("otus", "failed"), own_notes("docs", "needs-auth")];
    assert_eq!(want[0], "otus: failed to connect, so this run goes without it. In a terminal, run claude and type /mcp to see why.");
    assert!(want[1].starts_with("docs: Claude Code isn't signed in to it") && want[1].contains("type /mcp, pick docs and Authenticate"), "{}", want[1]);
    let before_ht20 = r#"{"type":"gizai_mcp","claude_code_signs_in":["docs"]}"#;
    for (case, log) in [
        ("as runs.rs writes it: Hersir's notes, then the own_setup line, then Claude Code's stream",
         format!("{}\n{}\n{INIT}\n", cli::note_line(note), cli::own_setup_line())),
        ("a log from before HT-19, without the line", format!("{}\n{INIT}\n", cli::note_line(note))),
        ("a log that named the servers Claude Code signs in to", format!("{}\n{before_ht20}\n{INIT}\n", cli::note_line(note))),
    ] {
        let evs = cli::parse_log(&log);
        let said = notes_of(&evs);
        assert_eq!(said[0], note, "{case}: Hersir's note first: {said:?}");
        assert_eq!(said[1..].to_vec(), want, "{case}");
        assert!(!said.iter().any(|n| n.starts_with("wiki") || n.starts_with("hersir") || n.contains("Settings → MCP servers")), "{case}: {said:?}");
        assert_eq!(servers_of(&evs), Some(3), "{case}: hersir isn't listed: {evs:?}");
    }
    // the same as a live run's parser
    let mut p = cli::Parser::new(Kind::ClaudeCode);
    let live: Vec<_> = INIT.lines().flat_map(|l| p.line(l)).collect();
    assert_eq!(notes_of(&live), want);
    // a gizai_mcp line alone makes no event either
    assert!(cli::parse_log(&format!("{before_ht20}\n")).is_empty());
}

#[test]
fn a_codex_or_other_log_ignores_an_own_setup_line_and_keeps_its_header() {
    for kind in [Kind::Codex, Kind::Other] {
        let header = cli::log_header(kind);
        let log = format!("{header}\n{}\n{}\n", cli::note_line("a note"), cli::own_setup_line());
        let said = notes_of(&cli::parse_log(&log));
        assert_eq!(said, ["a note"], "{kind:?}");
    }
}
