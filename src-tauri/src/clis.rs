//! Settings → Coding CLIs: the programs agents run on (Claude Code, Codex, others, more accounts of one), whether
//! each is found, finding the ones installed, and what a run of an agent starts (`spec`, `launch`). HT-15: an account
//! that is the command you type (`Cli::shell`) starts through your own shell (`gizai_agents::typed`), and is tried once
//! with `--version` before it is saved (`save`); Settings shows what that try found (`CliStatus::version`, `problem`).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gizai_agents::cli::{CliSpec, Kind};
use gizai_agents::kinds;
use gizai_agents::wire::Abilities;
use gizai_agents::typed::Typed;
use gizai_core::clis::{self as core_clis, Cli};
use serde::Serialize;

use crate::AppState;

/// A CLI and the program that would run (None: not found, with the reason).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    #[serde(flatten)]
    pub cli: Cli,
    /// As Settings shows it: `~/…` (on Windows `~\…`) in your home folder.
    pub path: Option<String>,
    /// Why it can't run: not found, or (HT-102) a Codex too old for the chat (`gizai_agents::kinds::codex::old_line`), or
    /// (HT-107) what its sign-in check said when it couldn't tell whether you are signed in (`gizai_agents::kinds::SignIn::said`:
    /// Antigravity's `agy login --status` on Linux without a keyring).
    pub problem: Option<String>,
    /// HT-15: what the CLI printed for `--version` when an account that is the command you type was tried (`try_typed`);
    /// None for one that didn't start (then `problem` says what the shell said). HT-104: for a program, the version its answer
    /// to ACP's `initialize` gives, for a kind that reads it so (`program_version`: Grok Build; HT-102: Codex, from its app
    /// server's); else None.
    pub version: Option<String>,
    /// What runs on it: the chat with the Chief (its Runs on, else the Chief's own CLI) ...
    pub chief: bool,
    /// ... and the other agents, by name.
    pub agents: Vec<String>,
    /// HT-100: what its kind can do as Hersir drives it (`gizai_agents::wire::Abilities`); a kind Hersir doesn't know, nothing.
    pub can: Abilities,
    /// HT-100: whether you are signed in to it: "yes", "no", or "unknown" (it has no way to tell, or wasn't asked yet).
    /// HT-103: Hersir asks the kinds that have a command for it (`kinds::Row::login_check`: OpenCode; HT-105: Muse Code's ACP
    /// mode, whose `session/new` says to log in without an account login, also with only `META_API_KEY` set), `login`.
    pub login: &'static str,
    /// HT-100: what to type in a terminal to sign in, like `codex login` (`kinds::Row::login_hint`); None for a kind without one.
    pub login_hint: Option<&'static str>,
}

/// HT-100: why `cli` can't run the chat with the Chief and the Coordinators, as its kind's abilities say
/// (`gizai_agents::wire::Abilities::chat`), in `gizai_core::clis::chat_problem`'s words; None: it can.
pub fn chat_problem(cli: &Cli) -> Option<String> {
    (!kinds::can(&cli.kind).chat).then(|| core_clis::NO_CHAT.to_string())
}

/// HT-100: a CLI's status with what its kind can do and how you sign in to it. HT-103: `login`, whether you are signed in
/// ("unknown" for one with a `problem`).
fn with_kind(cli: Cli, path: Option<String>, problem: Option<String>, version: Option<String>, chief: bool, agents: Vec<String>,
             login: &'static str) -> CliStatus {
    let row = kinds::of_key(&cli.kind);
    let login = if problem.is_some() { "unknown" } else { login };
    CliStatus { path, problem, version, chief, agents, can: kinds::can(&cli.kind), login, login_hint: row.and_then(|r| r.login_hint), cli }
}

/// HT-103: how long whether you are signed in to a CLI is kept (`login`): "yes" for `LOGIN_YES`, "unknown" for
/// `LOGIN_UNKNOWN` (a check that didn't answer may have taken `kinds::LOGIN_LIMIT`). HT-106: "no" isn't kept: you may be
/// signing in in a terminal just then, and Check again (list_clis) asks the CLI again.
const LOGIN_YES: Duration = Duration::from_secs(10 * 60);
const LOGIN_UNKNOWN: Duration = Duration::from_secs(30);

/// HT-103: the answers of the last while, by the CLI's id, kind, command, shell and lines.
static LOGINS: Mutex<Option<HashMap<String, (Instant, kinds::SignIn)>>> = Mutex::new(None);

/// HT-103: whether `cli`'s kind has a command that says whether you are signed in (`kinds::Row::login_check`: OpenCode's
/// `opencode auth list --format json --standalone`).
fn checks_login(cli: &Cli) -> bool {
    Kind::parse(cli.kind.trim()).is_some_and(|k| kinds::row(k).login_check.is_some())
}

/// HT-103: whether you are signed in to `cli`: "yes", "no" or "unknown", by its kind's command (`kinds::sign_in`), started
/// as a run on it starts (`launch`), in your home folder. "unknown" for a kind without such a command, a CLI that isn't found,
/// and a command that didn't answer. HT-107: with what the command said when it couldn't tell (`kinds::SignIn::said`), for the
/// CLI's row. A "yes" or "unknown" of the last while (`LOGIN_YES`, `LOGIN_UNKNOWN`) counts; a "no" is asked again. Blocks for
/// as long as the command takes (at most `kinds::LOGIN_LIMIT`): call it off the async threads.
fn login(st: &AppState, cli: &Cli) -> (&'static str, Option<String>) {
    let word = |got: &kinds::SignIn| (match got.signed_in {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    }, got.said.clone());
    if !checks_login(cli) {
        return ("unknown", None);
    }
    let key = format!("{}\n{}\n{}\n{}\n{}", cli.id, cli.kind.trim(), cli.command.trim(), cli.shell, cli.env.join("\n"));
    let kept = |got: &kinds::SignIn| match got.signed_in {
        Some(true) => LOGIN_YES,
        Some(false) => Duration::ZERO,
        None => LOGIN_UNKNOWN,
    };
    if let Some((at, got)) = LOGINS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().get(&key)
        && at.elapsed() < kept(got) {
        return word(got);
    }
    let got = launch(st, cli, None).ok().map(|l| {
        let home = PathBuf::from(home());
        let cwd = if home.is_dir() { home } else { std::env::temp_dir() };
        kinds::sign_in(&l.spec, l.typed.as_ref(), &cwd)
    }).unwrap_or_default();
    let answer = word(&got);
    LOGINS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(key, (Instant::now(), got));
    answer
}

fn home() -> String {
    core_clis::home()
}

/// The program a command names: a path (`~` expanded) that is executable, or a name found in `path`. On Windows a path
/// has `\` or `/` in it, and a name or path without its extension is tried with PATHEXT's: `codex` is found as npm's
/// `codex.cmd` or as `codex.exe`.
pub fn resolve_program(command: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    let c = core_clis::expand_home(command.trim(), &home());
    if c.is_empty() {
        return None;
    }
    if cfg!(windows) {
        return gizai_agents::os::find_in(&c, path);
    }
    if c.contains('/') {
        let p = PathBuf::from(&c);
        return crate::runs::executable(&p).then_some(p);
    }
    std::env::split_paths(path).map(|d| d.join(&c)).find(|p| crate::runs::executable(p))
}

/// `cli`'s row. `signed_in`: whether you are signed in to it, as `list_in` asked it (`login`) beside the others.
fn status(st: &AppState, cli: Cli, path: &std::ffi::OsStr, on: &RunsOn, signed_in: (&'static str, Option<String>)) -> CliStatus {
    let (chief, agents) = on.of(&cli.id);
    if cli.shell {
        let (version, problem) = match try_typed(&cli, path, false) {
            Ok(v) => (Some(v).filter(|v| !v.is_empty()), git_bash_problem(&cli, path)),
            Err(said) => (None, Some(format!("`{}` didn't start: {said}", cli.command.trim()))),
        };
        // HT-107: a sign-in check that couldn't tell says what the CLI said
        let (login, said) = signed_in;
        return with_kind(cli, None, problem.or(said), version, chief, agents, login);
    }
    let found = if cli.id == core_clis::CLAUDE_CODE {
        crate::runs::claude_bin(st, None).ok()
    } else {
        resolve_program(&cli.command, path)
    };
    let problem = match &found {
        Some(_) => git_bash_problem(&cli, path),
        None if cli.command.trim().is_empty() => Some(format!("{} not found: set its program", cli.name)),
        None => Some(format!("{} not found", cli.command.trim())),
    };
    let read = found.as_deref().and_then(|bin| program_version(&cli, bin, path));
    // HT-102: a Codex too old for the chat says so in its row, and is greyed out in the chat's pills (`chat::clis`)
    let problem = problem.or_else(|| read.as_ref().filter(|r| r.too_old).map(|r| kinds::codex::old_line(r.version.as_deref())));
    let version = read.and_then(|r| r.version);
    let (login, said) = if found.is_some() { signed_in } else { ("unknown", None) };
    // HT-107: a sign-in check that couldn't tell (Antigravity's without a keyring) says what the CLI said
    let problem = problem.or(said);
    with_kind(cli, found.map(|p| shown(&p, &home())), problem, version, chief, agents, login)
}

/// HT-104: whether Hersir reads the version of `cli`, a program, from the CLI itself (`kinds::Row::version`).
fn reads_version(cli: &Cli) -> bool {
    !cli.shell && cli.id != core_clis::CLAUDE_CODE && Kind::parse(&cli.kind).is_some_and(|k| kinds::row(k).version.is_some())
}

/// HT-104: the versions read from CLIs (`program_version`), by kind, program (with its size and time, so an update is read
/// again) and environment lines.
static VERSIONS: Mutex<Option<HashMap<String, (Instant, Result<Read, String>)>>> = Mutex::new(None);

/// HT-104: what Hersir read of a program from the CLI itself (`program_version`): its version, and HT-102 whether it is too old
/// to run the chat (a Codex whose app server doesn't speak its version 2 protocol, `kinds::codex::Probe::v2`).
#[derive(Debug, Clone, Default)]
struct Read {
    version: Option<String>,
    too_old: bool,
}

/// HT-104: the version of `cli`, a program found at `bin`, for a kind that reads it from the CLI itself (`kinds::Row::version`:
/// Grok Build, from its answer to ACP's `initialize`, `gizai_agents::kinds::acp::version`; HT-102: Codex, from its app server's
/// answer to `initialize`, and whether that app server is too old for the chat, `gizai_agents::kinds::codex::probe`). It starts as a run starts it (its
/// lines, your login shell's PATH `path` and Hersir's switches for its kind, as `launch` makes them), in the system's temp
/// folder, and gets nothing but `initialize`. A read of the program as it is now counts for as long as Hersir runs; one that
/// failed, for `TRIED_FAILED`. None: its kind reads none, or it didn't answer (a run on it says why). Blocks for up to
/// `kinds::acp::VERSION_LIMIT`: call it off the async threads.
fn program_version(cli: &Cli, bin: &Path, path: &std::ffi::OsStr) -> Option<Read> {
    if !reads_version(cli) {
        return None;
    }
    let kind = Kind::parse(&cli.kind)?;
    let start = kinds::row(kind).version?;
    let stamp = std::fs::metadata(bin).map(|m| format!("{} {:?}", m.len(), m.modified().ok())).unwrap_or_default();
    let key = format!("{}\n{}\n{stamp}\n{}", cli.kind, bin.display(), cli.env.join("\n"));
    if let Some((at, got)) = VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().get(&key)
        && (got.is_ok() || at.elapsed() < TRIED_FAILED) {
        return got.clone().ok();
    }
    let mut env = core_clis::env_pairs(cli, &home());
    if !env.iter().any(|(k, _)| k == "PATH") {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    let spec = CliSpec { kind, bin: bin.to_path_buf(), env: kind_env(kind, cli, env), args: cli.args.clone() };
    let got = match kind {
        Kind::Codex => kinds::codex::probe(&start(&spec), &std::env::temp_dir(), kinds::codex::PROBE_LIMIT)
            .map(|p| Read { version: p.version, too_old: !p.v2 }),
        _ => kinds::acp::version(&start(&spec), &std::env::temp_dir(), kinds::acp::VERSION_LIMIT).map(|version| Read { version, too_old: false }),
    };
    if let Err(e) = &got {
        eprintln!("hersir: {}'s version isn't known: {e}", cli.name.trim());
    }
    VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(key, (Instant::now(), got.clone()));
    got.ok()
}

/// What runs on each CLI: the chat with the Chief and the other agents (`CliStatus::chief`, `agents`).
#[derive(Default)]
struct RunsOn {
    chief: Option<String>,
    agents: Vec<(String, String)>,
}

impl RunsOn {
    fn read(st: &AppState) -> RunsOn {
        // HT-22: the Chief on its line (`runs_on::effective`)
        let lead = gizai_core::team::chat_agent(&st.db).ok().flatten().and_then(|a| gizai_core::runs_on::effective(&st.db, a).ok());
        let chief = lead.as_ref().and_then(|a| {
            let thread = gizai_core::chat::main_thread_id(&st.db).ok().flatten().and_then(|id| gizai_core::chat::get_thread(&st.db, &id).ok());
            match thread {
                Some(t) => gizai_core::chat::runs_on(&st.db, &t, a.adapter.as_deref()).ok(),
                None => core_clis::get(&st.db, a.adapter.as_deref().unwrap_or_default()).ok(),
            }.map(|c| c.id)
        });
        let lead_id = lead.map(|a| a.actor_id);
        let agents = core_clis::agents_on(&st.db).unwrap_or_default().into_iter()
            .filter(|(_, id, _)| Some(id) != lead_id.as_ref()).map(|(cli, _, name)| (cli, name)).collect();
        RunsOn { chief, agents }
    }

    fn of(&self, cli: &str) -> (bool, Vec<String>) {
        (self.chief.as_deref() == Some(cli), self.agents.iter().filter(|(c, _)| c == cli).map(|(_, n)| n.clone()).collect())
    }
}

/// How long a try's result is kept: one that started for `TRIED_OK`, one that didn't for `TRIED_FAILED` (you may be fixing
/// your startup file just then). Saving an account tries it again in any case.
const TRIED_OK: Duration = Duration::from_secs(10 * 60);
const TRIED_FAILED: Duration = Duration::from_secs(30);

/// The tries of the last while, by the shell, command and environment they ran with.
static TRIED: Mutex<Option<HashMap<String, (Instant, Result<String, String>)>>> = Mutex::new(None);

/// An account that is the command you type, with the shell it runs in (`typed::shell_for`, with `path`); None for one that
/// is a program.
pub fn typed(cli: &Cli, path: &std::ffi::OsStr) -> Option<Typed> {
    cli.shell.then(|| {
        let (shell, shell_args) = gizai_agents::typed::shell_for(path);
        Typed { shell, shell_args, command: cli.command.trim().to_string() }
    })
}

/// What an account that is the command you type gets on top of Hersir's environment: its own lines, then your login
/// shell's PATH (`path`) when they set none, as a CLI other than Claude Code gets (`spec`).
fn typed_env(cli: &Cli, path: &std::ffi::OsStr) -> Vec<(String, String)> {
    let mut env = core_clis::env_pairs(cli, &home());
    if !env.iter().any(|(k, _)| k == "PATH") {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    env
}

/// Tries an account that is the command you type once with `--version` (`Typed::try_once`), in your home folder: Ok with
/// what it printed, else Err with what the shell said. A try of the last while (`TRIED_OK`, `TRIED_FAILED`) counts, unless
/// `fresh`. Blocks for as long as the shell and the CLI take: call it off the async threads.
pub fn try_typed(cli: &Cli, path: &std::ffi::OsStr, fresh: bool) -> Result<String, String> {
    let Some(t) = typed(cli, path) else { return Ok(String::new()) };
    let env = typed_env(cli, path);
    let key = format!("{}\n{}\n{}\n{}", t.shell.display(), t.command, cli.kind, cli.env.join("\n"));
    if !fresh && let Some((at, got)) = TRIED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().get(&key)
        && at.elapsed() < if got.is_ok() { TRIED_OK } else { TRIED_FAILED } {
        return got.clone();
    }
    let home = PathBuf::from(home());
    let cwd = if home.is_dir() { home } else { std::env::temp_dir() };
    let got = t.try_once(&env, Kind::parse(&cli.kind), &cwd);
    TRIED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(key, (Instant::now(), got.clone()));
    got
}

/// `p` with your home folder as `~`, as the app shows paths elsewhere (`gizai_core::folders::Places::show`).
fn shown(p: &Path, home: &str) -> String {
    match p.strip_prefix(home) {
        Ok(rest) if !home.is_empty() && !rest.as_os_str().is_empty() => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        _ => p.display().to_string(),
    }
}

/// Windows: Claude Code runs its Bash tool in Git for Windows' bash and doesn't start without it, so a Claude Code CLI
/// whose bash isn't there says why: its own CLAUDE_CODE_GIT_BASH_PATH line, else Gizai's, the bash next to git, or
/// Git's usual places (`gizai_agents::os::git_bash`). The agent form shows it as a warning and the chat doesn't offer
/// that CLI. None on Linux and macOS.
fn git_bash_problem(cli: &Cli, path: &std::ffi::OsStr) -> Option<String> {
    if !cfg!(windows) || cli.kind != "claude_code" {
        return None;
    }
    let own = core_clis::env_pairs(cli, &home()).into_iter().find(|(k, _)| k.eq_ignore_ascii_case("CLAUDE_CODE_GIT_BASH_PATH"));
    match own {
        Some((_, bash)) if !Path::new(&bash).is_file() =>
            Some(format!("CLAUDE_CODE_GIT_BASH_PATH is {bash}, which isn't there: point it to Git Bash's bash.exe")),
        Some(_) => None,
        None => gizai_agents::os::git_bash(path).is_none()
            .then(|| "Claude Code needs Git for Windows (Git Bash): install it from git-scm.com, or set CLAUDE_CODE_GIT_BASH_PATH".to_string()),
    }
}

/// Every CLI, Claude Code first, with the program each would run.
pub fn list(st: &AppState) -> Result<Vec<CliStatus>, String> {
    list_in(st, &crate::runs::command_path())
}

/// `list` with the programs looked up in `path`. The accounts that are the command you type and weren't tried in the last
/// while are tried side by side first, (HT-103) the CLIs whose kind says whether you are signed in are asked beside them
/// (`login`, once per list: HT-106, its answer goes to the CLI's row as it is), and (HT-104) the programs whose version
/// Hersir reads from the CLI itself are read.
fn list_in(st: &AppState, path: &std::ffi::OsStr) -> Result<Vec<CliStatus>, String> {
    let all = core_clis::list(&st.db).map_err(|e| e.to_string())?;
    let signed_in: Vec<(&'static str, Option<String>)> = std::thread::scope(|s| {
        for c in all.iter().filter(|c| c.shell) {
            s.spawn(move || { let _ = try_typed(c, path, false); });
        }
        let asked: Vec<_> = all.iter().map(|c| checks_login(c).then(|| s.spawn(move || login(st, c)))).collect();
        // one read per program and lines: two accounts that start it alike share it
        let mut seen = std::collections::HashSet::new();
        for c in all.iter().filter(|c| reads_version(c) && seen.insert((c.kind.clone(), c.command.trim().to_string(), c.env.clone()))) {
            s.spawn(move || { let _ = resolve_program(&c.command, path).map(|bin| program_version(c, &bin, path)); });
        }
        asked.into_iter().map(|h| h.and_then(|h| h.join().ok()).unwrap_or(("unknown", None))).collect()
    });
    let on = RunsOn::read(st);
    Ok(all.into_iter().zip(signed_in).map(|(c, l)| status(st, c, path, &on, l)).collect())
}

/// Saves the CLIs added in Settings; returns the full list as `list` does, with your login shell's PATH read again, so
/// a CLI installed a moment ago is found.
///
/// HT-15: an account that is the command you type and is new, or has another command, kind or environment lines than
/// before, is tried first (`try_typed`, side by side): one that doesn't start is refused with what the shell said, and
/// nothing is saved.
pub fn save(st: &AppState, clis: Vec<Cli>) -> Result<Vec<CliStatus>, String> {
    let old = core_clis::list(&st.db).map_err(|e| e.to_string())?;
    let changed: Vec<&Cli> = clis.iter().filter(|c| c.shell).filter(|c| {
        !old.iter().any(|o| !c.id.trim().is_empty() && o.id == c.id.trim() && o.shell && o.command.trim() == c.command.trim()
                           && o.kind == c.kind.trim() && o.env == c.env)
    }).collect();
    if !changed.is_empty() {
        // the command and the name as they would be saved; an empty one is refused there with its own words
        core_clis::check(&clis).map_err(|e| e.to_string())?;
        let path = crate::runs::fresh_command_path();
        let tried: Vec<(&Cli, Result<String, String>)> = std::thread::scope(|s| {
            let all: Vec<_> = changed.iter().map(|c| (*c, s.spawn(|| try_typed(c, &path, true)))).collect();
            all.into_iter().map(|(c, h)| (c, h.join().unwrap_or_else(|_| Err("the try stopped".into())))).collect()
        });
        if let Some((c, Err(said))) = tried.into_iter().find(|(_, r)| r.is_err()) {
            return Err(format!("{}: `{}` didn't start, so it isn't saved. {said}", c.name.trim(), c.command.trim()));
        }
    }
    core_clis::save(&st.db, clis).map_err(|e| e.to_string())?;
    st.runs.forget_models();
    list_in(st, &crate::runs::fresh_command_path())
}

/// Coding CLIs Gizai knows how to start, by program name: kind, name and (Other) arguments. HT-103: OpenCode is a kind of its
/// own (`opencode acp`); an OpenCode saved as Other before stays one, and runs as it did. HT-104: Grok Build. HT-107:
/// Antigravity (`agy`), Google's CLI, where Gemini CLI was before HT-99. HT-105: Muse Code (`muse`), Meta's CLI.
const KNOWN: [(&str, &str, &str, &str); 7] = [
    ("codex", "codex", "Codex", ""),
    ("agy", "antigravity", "Antigravity", ""),
    ("grok", "grok", "Grok Build", ""),
    ("muse", "muse", "Muse Code", ""),
    ("opencode", "opencode", "OpenCode", ""),
    ("cursor-agent", "other", "Cursor Agent", "-p --force --output-format text --model {model} {prompt}"),
    ("crush", "other", "Crush", "run --quiet"),
];

/// The known CLIs installed here (your login shell's PATH, read again so one installed a moment ago is found) that
/// aren't in the list yet, ready to add.
pub fn find(st: &AppState) -> Result<Vec<Cli>, String> {
    let have = core_clis::list(&st.db).map_err(|e| e.to_string())?;
    Ok(find_in(&have, &crate::runs::fresh_command_path()))
}

/// The known CLIs found in `path` that aren't in `have` yet.
fn find_in(have: &[Cli], path: &std::ffi::OsStr) -> Vec<Cli> {
    let listed = |program: &str| have.iter().any(|c| {
        let cmd = core_clis::expand_home(c.command.trim(), &home());
        // Windows: `codex` is codex.cmd or codex.exe there, in any case
        let named = if cfg!(windows) {
            Path::new(&cmd).file_stem().is_some_and(|n| n.eq_ignore_ascii_case(program))
        } else {
            Path::new(&cmd).file_name().is_some_and(|n| n == program)
        };
        named && c.env.is_empty()
    });
    KNOWN.iter()
        .filter(|(program, _, name, _)| !listed(program) && !have.iter().any(|c| c.name.eq_ignore_ascii_case(name)))
        .filter_map(|(program, kind, name, args)| {
            let found = resolve_program(program, path)?;
            Some(Cli { id: String::new(), name: name.to_string(), kind: kind.to_string(), command: found.display().to_string(),
                       env: vec![], args: args.to_string(), shell: false, claude_setup: false })
        })
        .collect()
}

/// A new install's first start (`gizai_core::seed::ensure_seed_with_agents`): Codex, ready to add, when Claude Code isn't
/// installed but Codex is (your login shell's PATH read now, as `find` looks). None when Claude Code is found, or Codex
/// isn't.
pub fn codex_at_first_start() -> Option<Cli> {
    if crate::runs::find_claude().is_some() {
        return None;
    }
    find_in(&[], &crate::runs::fresh_command_path()).into_iter().find(|c| c.kind == "codex")
}

/// What a run on `cli` starts: its kind, program, environment and arguments. `bin_override` replaces the program (tests).
/// A CLI other than Claude Code also gets your login shell's PATH, since many are Node programs that need `node` on it.
/// For an account that is the command you type, `bin` is your shell, and what starts is `launch`'s `typed`.
pub fn spec(st: &AppState, cli: &Cli, bin_override: Option<String>) -> Result<CliSpec, String> {
    Ok(launch(st, cli, bin_override)?.spec)
}

/// What a run on `cli` starts (`spec`), and for an account that is the command you type, that command with the shell it
/// runs in, to set as the run's `Exec::typed` (`ClaudeArgs::typed`). With `bin_override` (tests) the program starts
/// directly, as before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub spec: CliSpec,
    pub typed: Option<Typed>,
}

pub fn launch(st: &AppState, cli: &Cli, bin_override: Option<String>) -> Result<Launch, String> {
    let kind = Kind::parse(&cli.kind).ok_or_else(|| format!("{} is of an unknown kind {}", cli.name, cli.kind))?;
    if cli.shell && bin_override.is_none() {
        let path = crate::runs::command_path();
        let typed = typed(cli, &path).ok_or("not an account that is the command you type")?;
        let env = kind_env(kind, cli, typed_env(cli, &path));
        return Ok(Launch { spec: CliSpec { kind, bin: typed.shell.clone(), env, args: cli.args.clone() }, typed: Some(typed) });
    }
    let mut env = core_clis::env_pairs(cli, &home());
    let bin = if cli.id == core_clis::CLAUDE_CODE {
        crate::runs::claude_bin(st, bin_override)?
    } else {
        let path = crate::runs::command_path();
        let bin = match bin_override {
            Some(b) => Some(PathBuf::from(b)).filter(|p| crate::runs::executable(p)),
            None => resolve_program(&cli.command, &path),
        };
        if kind != Kind::ClaudeCode && !env.iter().any(|(k, _)| k == "PATH") {
            env.push(("PATH".into(), path.to_string_lossy().into_owned()));
        }
        bin.ok_or_else(|| format!("{} not found ({}): set its program in Settings → Coding CLIs", cli.name, cli.command))?
    };
    Ok(Launch { spec: CliSpec { kind, bin, env: kind_env(kind, cli, env), args: cli.args.clone() }, typed: None })
}

/// HT-104: a run's environment `env` (the entry's lines and PATH) with what Hersir sets for its kind: on Grok Build its memory
/// off and, unless the entry's switch is on, your Claude Code setup off, each for that run only and where your lines don't set
/// it (`gizai_agents::kinds::grok::run_env`).
fn kind_env(kind: Kind, cli: &Cli, env: Vec<(String, String)>) -> Vec<(String, String)> {
    match kind {
        Kind::Grok => kinds::grok::run_env(&env, cli.claude_setup),
        _ => env,
    }
}

/// The CLI an agent runs on (its `adapter`; none = Claude Code).
pub fn of_agent(st: &AppState, adapter: Option<&str>) -> Result<Cli, String> {
    core_clis::get(&st.db, adapter.unwrap_or_default()).map_err(|e| e.to_string())
}
