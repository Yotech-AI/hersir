//! HT-100: Codex's own part (`kinds::Row`): `codex exec --json`, for card runs only, read as plain JSON lines (`cli::Codex`).
//! As it is today it can't run the chat or ask (approval "never", HT-21), writes a message at a time, and reports your plan's
//! limits in its session log after a run (`gizai_core::limits`). Its own app server (`codex app-server`) comes with its card.
use crate::cli::{CliSpec, Kind, TaskRun};
use crate::kinds::{Models, Row};
use crate::process::Exec;
use crate::wire::Abilities;

pub const ROW: Row = Row {
    kind: Kind::Codex,
    key: "codex",
    can: Abilities {
        chat: false, asks: false, always_allow: false, text_as_written: false, says: false, context: false, limits: true, cost: false,
        models: false,
    },
    task,
    chat: None,
    keeps: KEEPS,
    login_hint: Some("codex login"),
    // `codex login status` says it, but Hersir doesn't ask it yet
    login_check: None,
    models: Models::None,
    hersir_tool,
    version: None,
};

/// The variables with a secret's name that Codex reads to sign in, as its own code has them (Codex 0.163.0).
pub const KEEPS: &[&str] = &["OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN"];

/// A card's run: `codex_args`, the prompt on stdin.
pub fn task(cli: &CliSpec, run: &TaskRun) -> Exec {
    Exec { bin: cli.bin.clone(), args: codex_args(run), env: cli.env.clone(), stdin: run.prompt.clone(), kind: Some(cli.kind), ..Exec::default() }
}

/// Hersir's tool in a call Codex's output names `<server>.<tool>` (`cli::Codex`): `hersir.<tool>`.
pub fn hersir_tool(name: &str) -> Option<&str> {
    name.strip_prefix(crate::mcp_run::HERSIR).and_then(|t| t.strip_prefix('.')).filter(|t| !t.is_empty() && !t.contains('.'))
}

/// A TOML string for `codex -c key=value`.
fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `codex exec --json … -` (a new session) or `codex exec resume --json … <session> -`; the prompt comes on stdin.
/// HT-21: the three things Hersir still sets for a Codex run, as a Codex run can't ask anyone: approval_policy "never",
/// web search as the agent's Web switch was saved, and the sandbox. The sandbox is set with `-c`, which both forms take:
/// always "workspace-write", which may write the worktree and what a commit writes in the repository's git folder
/// (`TaskRun::writable_dirs`; not its config or hooks, GA-263) and use the network (for fetches and pushes). An agent's
/// read-only or danger-full-access saved before HT-21 is no longer read.
fn codex_args(run: &TaskRun) -> Vec<String> {
    let mut a: Vec<String> = vec!["exec".into()];
    if run.resume {
        a.push("resume".into());
    }
    a.push("--json".into());
    if let Some(m) = &run.model {
        a.extend(["-m".into(), m.clone()]);
    }
    if let Some(e) = &run.effort {
        a.extend(["-c".into(), format!("model_reasoning_effort={}", toml_str(e))]);
    }
    a.extend(["-c".into(), r#"approval_policy="never""#.into()]);
    // Web search only when the agent has it on: Codex 0.154 takes "live", "indexed", "cached" or "disabled".
    a.extend(["-c".into(), if run.web.search { r#"web_search="live""# } else { r#"web_search="disabled""# }.into()]);
    a.extend(["-c".into(), r#"sandbox_mode="workspace-write""#.into()]);
    a.extend(["-c".into(), "sandbox_workspace_write.network_access=true".into()]);
    // What a commit writes in the repository's git folder (`objects`, `refs`, `logs`, the worktree's own `worktrees/<name>`),
    // the agent's read and change folders and the run's temp folder. Never the git folder itself: an agent could put a hook
    // or a program setting in its config or hooks, which your own git in your checkout would run, outside any sandbox. Codex
    // 0.163.0 keeps `worktrees/<name>` read-only under a writable git folder (it protects the folder the worktree's .git
    // points at), but not when it is a writable root itself.
    let roots: Vec<String> = run.writable_dirs.iter().chain(run.folders.iter().filter(|f| f.change).map(|f| &f.path))
        .chain(&run.temp_dir).map(|d| toml_str(d)).collect();
    if !roots.is_empty() {
        a.extend(["-c".into(), format!("sandbox_workspace_write.writable_roots=[{}]", roots.join(","))]);
    }
    // The git settings of the agent's own push, also in the policy's `set`: a policy that leaves out names with KEY in
    // them (ignore_default_excludes = false) would keep GIT_CONFIG_COUNT without GIT_CONFIG_KEY_0, and then every git
    // command fails.
    for (name, value) in crate::connection::git_env(&run.git_config) {
        a.extend(["-c".into(), format!("shell_environment_policy.set.{name}={}", toml_str(&value))]);
    }
    if run.resume {
        a.push(run.session_id.clone());
    }
    a.push("-".into());
    a
}
