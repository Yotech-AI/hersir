//! The coding CLIs agents run on (Settings → Coding CLIs): Claude Code, and the ones you add, such as Codex or any other
//! program, and more accounts of one. An account added since HT-15 is the command you type to start it
//! (`claude2`: an alias, a function or a script), run through your own shell (`shell`); one added before keeps its
//! program and its environment lines (CLAUDE_CONFIG_DIR, CODEX_HOME) and runs as it did. An agent's `adapter` is the
//! id of its CLI.
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::{Error, Result, ids, settings};

/// The built-in Claude Code, whose program is the `claude_bin` setting. Agents made before CLIs could be picked run on it.
pub const CLAUDE_CODE: &str = "claude_code";
/// The kinds of CLI Gizai knows how to start and read. HT-101: `acp` is an Other that speaks ACP, the Agent Client Protocol,
/// with the arguments that start that mode (`gizai_agents::kinds::acp`). HT-103: `opencode` is OpenCode (`opencode acp`,
/// `gizai_agents::kinds::opencode`). HT-104: `grok` is Grok Build (`grok agent stdio`, `gizai_agents::kinds::grok`). HT-107:
/// `antigravity` is Antigravity, Google's CLI (`agy acp`, `gizai_agents::kinds::antigravity`). HT-105: `muse` is Muse Code, Meta's
/// CLI (`muse acp`, `gizai_agents::kinds::muse`).
pub const KINDS: [&str; 8] = ["claude_code", "codex", "other", "acp", "opencode", "grok", "antigravity", "muse"];
/// HT-99: the arguments an entry saved as `gemini` (a kind Hersir no longer has) runs with as Other, when it has none of
/// its own (`as_read`). Without a model, `-m {model}` is left out (`gizai_agents::cli::other_args`).
pub const GEMINI_AS_OTHER: &str = "-p {prompt} --output-format text -m {model}";
/// HT-102: the effort levels a Codex line may have saved, lowest first. The choices offered are the picked model's own, as
/// Codex's app server lists them (`gizai_agents::kinds::codex::probe`); these are every level its models take (low to max,
/// and for most ultra), and `minimal`, which an agent may have saved before and which runs as `low`
/// (`gizai_agents::kinds::codex::effort`).
pub const CODEX_EFFORT_WORDS: [&str; 7] = ["minimal", "low", "medium", "high", "xhigh", "max", "ultra"];
const KEY: &str = "clis";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cli {
    /// "claude_code" for the built-in Claude Code; empty for a new one (saving gives it an id).
    pub id: String,
    pub name: String,
    /// claude_code | codex | other | acp (HT-101: an Other that speaks ACP) | opencode (HT-103: OpenCode) | grok (HT-104: Grok Build)
    /// | antigravity (HT-107: Antigravity) | muse (HT-105: Muse Code)
    pub kind: String,
    /// The program: a path, or a name found in your login shell's PATH. For the built-in Claude Code, empty = found when needed.
    /// With `shell`: the command you type, as you type it (`claude2`, `~/bin/claude-work`), one line.
    pub command: String,
    /// NAME=value, e.g. CLAUDE_CONFIG_DIR=~/.claude-2; `~` and `$HOME` are expanded when it runs.
    pub env: Vec<String>,
    /// Other only: its arguments. `{prompt}` is the prompt (without it, the prompt goes in on stdin), `{model}` the agent's model.
    /// HT-101: an Other that speaks ACP (`acp`): the arguments that start that mode, like `acp`, `--acp` or `agent stdio`.
    pub args: String,
    /// HT-15: `command` is what you type, started through your own shell, so an alias, a function or a script works
    /// (`gizai_agents::typed`). Settings tries it once before it saves it. False: `command` is a program, started
    /// directly, as before HT-15.
    pub shell: bool,
    /// HT-104, Grok Build only: its runs load your Claude Code setup (its skills, rules, MCP servers and hooks, which Grok Build
    /// reads unless they are off), as Grok Build does when you start it yourself. Off by default: Hersir's runs on it start
    /// without them (`gizai_agents::kinds::grok::run_env`). Saved as false for any other kind, and left out of the setting
    /// while false.
    #[serde(skip_serializing_if = "is_false")]
    pub claude_setup: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// The built-in Claude Code.
pub fn builtin(db: &Db) -> Cli {
    Cli { command: settings::get::<String>(db, "claude_bin").ok().flatten().unwrap_or_default(), ..claude_code() }
}

/// The built-in Claude Code without its program (the `claude_bin` setting).
pub(crate) fn claude_code() -> Cli {
    Cli { id: CLAUDE_CODE.into(), name: "Claude Code".into(), kind: "claude_code".into(), ..Default::default() }
}

/// HT-99: a CLI as Hersir reads it from the `clis` setting, a team template or a list to save. One saved as `gemini`
/// reads as Other, with its id, name, command, environment lines and `shell` kept, and without arguments of its own
/// `GEMINI_AS_OTHER`: its agents, lines and card picks keep their CLI, and its cards run on as plain text. Nothing is
/// written: the setting keeps it until the list is saved again.
pub fn as_read(c: Cli) -> Cli {
    if c.kind.trim() != "gemini" {
        return c;
    }
    let args = if c.args.trim().is_empty() { GEMINI_AS_OTHER.to_string() } else { c.args };
    Cli { kind: "other".into(), args, ..c }
}

/// A CLI kind as Hersir reads it (`as_read`): `gemini` is `other`.
pub fn kind_as_read(kind: &str) -> String {
    if kind.trim() == "gemini" { "other".into() } else { kind.to_string() }
}

/// The CLIs added in Settings, as saved, each as Hersir reads it (`as_read`).
fn added(saved: Option<Vec<Cli>>) -> Vec<Cli> {
    saved.unwrap_or_default().into_iter().map(as_read).collect()
}

/// Claude Code first, then the CLIs added in Settings.
pub fn list(db: &Db) -> Result<Vec<Cli>> {
    let mut out = vec![builtin(db)];
    out.extend(added(settings::get::<Vec<Cli>>(db, KEY)?));
    Ok(out)
}

/// `list` on a connection that is open already (inside a write), the built-in Claude Code without its program.
pub(crate) fn list_in(c: &rusqlite::Connection) -> Result<Vec<Cli>> {
    let mut out = vec![claude_code()];
    out.extend(added(settings::get_in::<Vec<Cli>>(c, KEY)?));
    Ok(out)
}

/// The kind of the CLI with this id (empty: the built-in Claude Code), on a connection that is open already (inside a
/// write); None when there is no such CLI.
pub(crate) fn kind_in(c: &rusqlite::Connection, id: &str) -> Result<Option<String>> {
    let id = if id.trim().is_empty() { CLAUDE_CODE } else { id.trim() };
    if id == CLAUDE_CODE {
        return Ok(Some("claude_code".into()));
    }
    Ok(added(settings::get_in::<Vec<Cli>>(c, KEY)?).into_iter().find(|x| x.id == id).map(|x| x.kind))
}

/// The CLI with this id; empty means the built-in Claude Code.
pub fn get(db: &Db, id: &str) -> Result<Cli> {
    let id = if id.trim().is_empty() { CLAUDE_CODE } else { id.trim() };
    list(db)?.into_iter().find(|c| c.id == id)
        .ok_or_else(|| Error::Invalid(format!("there is no coding CLI with id {id}: Settings → Coding CLIs lists them")))
}

fn valid_env_name(n: &str) -> bool {
    let mut cs = n.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn clean(c: Cli) -> Result<Cli> {
    let name = c.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(Error::Invalid("give the CLI a name of at most 60 characters, like Codex or Claude Code (2nd account)".into()));
    }
    let kind = c.kind.trim().to_string();
    if !KINDS.contains(&kind.as_str()) {
        return Err(Error::Invalid(format!("a CLI is Claude Code, Codex or Other, not {kind}")));
    }
    let command = c.command.trim().to_string();
    if c.shell {
        if let Some(why) = typed_command_problem(&command) {
            return Err(Error::Invalid(format!("{name}: {why}")));
        }
    } else if command.is_empty() {
        return Err(Error::Invalid(format!("give {name} its program, like codex or /usr/local/bin/codex")));
    }
    let mut env = vec![];
    for line in c.env.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        match line.split_once('=') {
            Some((k, _)) if valid_env_name(k.trim()) => env.push(line.to_string()),
            _ => return Err(Error::Invalid(format!("{name}'s environment takes NAME=value lines, not {line}"))),
        }
    }
    let args = if kind == "other" || kind == "acp" { c.args.trim().to_string() } else { String::new() };
    let claude_setup = kind == "grok" && c.claude_setup;
    let id = if c.id.trim().is_empty() { ids::new_id() } else { c.id.trim().to_string() };
    Ok(Cli { id, name, kind, command, env, args, shell: c.shell, claude_setup })
}

/// The longest command you type that an account takes.
pub const MAX_TYPED: usize = 500;

/// Why a command you type can't be an account's: empty, more than one line, or longer than `MAX_TYPED` (the same rule as
/// `gizai_agents::typed::command_problem`; gizai-core doesn't depend on gizai-agents).
pub fn typed_command_problem(command: &str) -> Option<String> {
    if command.is_empty() {
        return Some("give the command you type to start it, like claude2".into());
    }
    if command.contains(['\n', '\r', '\0']) {
        return Some("the command you type is one line".into());
    }
    (command.chars().count() > MAX_TYPED).then(|| format!("the command you type is at most {MAX_TYPED} characters"))
}

/// What runs on each CLI (Settings → Coding CLIs): (the CLI's id, an agent's actor id and name) for every agent, an agent
/// without its own CLI on the built-in Claude Code, by name. HT-22: an agent on Default counts on its default line's CLI
/// (`runs_on::agent_line`, outside a card).
pub fn agents_on(db: &Db) -> Result<Vec<(String, String, String)>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT g.adapter, a.id, a.name FROM agent_configs g JOIN actors a ON a.id = g.actor_id WHERE a.deleted_at IS NULL ORDER BY a.name")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<(Option<String>, String, String)>>>()?;
        let mut out = vec![];
        for (cli, id, name) in rows {
            let line = crate::runs_on::agent_id_line_in(c, &id)?.map(|l| l.cli);
            out.push((line.or(cli).filter(|c| !c.trim().is_empty()).unwrap_or_else(|| CLAUDE_CODE.into()), id, name));
        }
        Ok(out)
    })
}

/// Saves the CLIs added in Settings (the built-in Claude Code is left out: its program is a setting of its own). New ones
/// get an id. Refuses two CLIs with one name, and a list without a CLI that agents still run on. Returns the full list.
pub fn save(db: &Db, clis: Vec<Cli>) -> Result<Vec<Cli>> {
    let out = clean_all(clis)?;
    let old = list(db)?;
    // HT-22: an agent on Default runs on a line of Settings → Defaults, which is asked below
    let agents: Vec<(String, String)> = db.read(|c| {
        let mut st = c.prepare("SELECT g.adapter, a.name FROM agent_configs g JOIN actors a ON a.id = g.actor_id
                                 WHERE a.deleted_at IS NULL AND COALESCE(g.runs_on_default, 0) = 0 ORDER BY a.name")?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })?;
    // HT-22: nor one that a line of Settings → Defaults or a project's own line runs on
    let lines = crate::runs_on::users_of_clis(db)?;
    for gone in old.iter().filter(|o| o.id != CLAUDE_CODE && !out.iter().any(|c| c.id == o.id)) {
        let names: Vec<&str> = agents.iter().filter(|(a, _)| *a == gone.id).map(|(_, n)| n.as_str()).collect();
        if !names.is_empty() {
            return Err(Error::Invalid(format!("{} runs on {}: give it another CLI first (its settings → Runs on)", names.join(", "), gone.name)));
        }
        let users: Vec<&str> = lines.iter().filter(|(c, _)| *c == gone.id).map(|(_, who)| who.as_str()).collect();
        if !users.is_empty() {
            return Err(Error::Invalid(format!("Settings → Defaults has {} on {}: pick another account there first", users.join(", "), gone.name)));
        }
    }
    settings::set(db, KEY, &out)?;
    list(db)
}

/// Saves the CLIs added in Settings inside a write that is open already, as `save` does, but without asking which agents
/// run on the ones that go: a new install's first start (`seed::ensure_seed_with_agents`), which has no agents yet.
/// Returns the saved CLIs (without the built-in Claude Code).
pub(crate) fn save_in(w: &crate::db::Writer, clis: Vec<Cli>) -> Result<Vec<Cli>> {
    let out = clean_all(clis)?;
    settings::set_in(w, KEY, &out)?;
    Ok(out)
}

/// Whether `save` would take these CLIs as they are (names, kinds, commands, environment lines), without saving them or
/// asking which agents run on the ones that go.
pub fn check(clis: &[Cli]) -> Result<()> {
    clean_all(clis.to_vec()).map(|_| ())
}

/// The CLIs added in Settings, cleaned, the built-in Claude Code left out; two with one name are refused.
fn clean_all(clis: Vec<Cli>) -> Result<Vec<Cli>> {
    let mut out: Vec<Cli> = vec![];
    for c in clis.into_iter().filter(|c| c.id != CLAUDE_CODE) {
        let c = clean(as_read(c))?;
        if c.name.eq_ignore_ascii_case("Claude Code") || out.iter().any(|o| o.name.eq_ignore_ascii_case(&c.name)) {
            return Err(Error::Invalid(format!("there is already a CLI called {}: give each its own name", c.name)));
        }
        if out.iter().any(|o| o.id == c.id) {
            return Err(Error::Invalid(format!("two CLIs have the id {}", c.id)));
        }
        out.push(c);
    }
    Ok(out)
}

/// HT-100: the kinds that can run the chat, as their abilities say (`gizai_agents::wire::Abilities::chat`, in the table of
/// `gizai_agents::kinds`). gizai-core doesn't depend on gizai-agents, so it keeps this list of its own: a kind that comes to
/// run the chat goes in both. HT-101: an Other that speaks ACP (`acp`). HT-103: OpenCode (`opencode`). HT-104: Grok Build (`grok`).
/// HT-102: Codex (`codex`), on its own app server. HT-107: Antigravity (`antigravity`). HT-105: Muse Code (`muse`).
pub const CHAT_KINDS: [&str; 7] = ["claude_code", "codex", "acp", "opencode", "grok", "antigravity", "muse"];

/// Why a kind can't run the chat (`chat_problem`): the kinds that can are Claude Code and, since HT-101, an Other that speaks ACP
/// (`CHAT_KINDS`); these words name only the first until the screens say what each CLI can do. The screens match these words
/// (`src/lib/projectPicks.ts`, `agentClis`).
pub const NO_CHAT: &str = "the chat runs on Claude Code only";

/// HT-100: whether a CLI of this kind (`Cli::kind`) can run the chat with the Chief and the Coordinators (`CHAT_KINDS`).
pub fn chats(kind: &str) -> bool {
    CHAT_KINDS.contains(&kind.trim())
}

/// Why a CLI can't run the Chief's chat, or None when it can. HT-100: from its kind's abilities (`chats`): the chat needs a
/// CLI that streams its answer, takes Hersir's MCP server for one run and resumes a session, which Claude Code does (the
/// built-in one and other accounts of it), and HT-101: an Other that speaks ACP.
pub fn chat_problem(cli: &Cli) -> Option<String> {
    (!chats(&cli.kind)).then(|| NO_CHAT.to_string())
}

/// The effort levels an agent on this kind of CLI may have; none for Other. HT-102: for Codex, every level one of its models
/// takes (`CODEX_EFFORT_WORDS`): which ones a model takes, Codex itself says.
pub fn efforts(kind: &str) -> &'static [&'static str] {
    match kind {
        "claude_code" => &crate::team::EFFORTS,
        "codex" => &CODEX_EFFORT_WORDS,
        _ => &[],
    }
}

/// Your home folder, as `~` and `$HOME` in the CLIs' settings mean it: $HOME on Linux and macOS (empty when it isn't
/// set), your profile folder (%USERPROFILE%) on Windows.
pub fn home() -> String {
    if cfg!(windows) {
        return std::env::home_dir().map(|h| h.display().to_string()).unwrap_or_default();
    }
    std::env::var("HOME").unwrap_or_default()
}

/// `~` and `~/…` at the start (on Windows `~\…` too), and `$HOME` or `${HOME}` anywhere, as `home`.
pub fn expand_home(s: &str, home: &str) -> String {
    let s = s.replace("${HOME}", home).replace("$HOME", home);
    if s == "~" {
        home.to_string()
    } else if let Some(rest) = s.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if let Some(rest) = s.strip_prefix("~\\").filter(|_| cfg!(windows)) {
        format!("{home}\\{rest}")
    } else {
        s
    }
}

/// A CLI's environment lines as (name, value), with the home folder expanded in each value.
pub fn env_pairs(cli: &Cli, home: &str) -> Vec<(String, String)> {
    cli.env.iter().filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), expand_home(v.trim().trim_matches('"').trim_matches('\''), home)))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}
