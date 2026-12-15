//! The `claude` command line for one headless agent run or chat turn.
use std::path::PathBuf;

/// Claude Code's own switch for its memory (its auto memory, `projects/<project folder>/memory/` in the account's folder):
/// set to 1, Claude Code neither reads nor writes that folder, whatever its settings say (read in Claude Code 2.1.273 to
/// 2.1.289).
pub const AUTO_MEMORY_OFF: &str = "CLAUDE_CODE_DISABLE_AUTO_MEMORY";

/// HT-19: the settings a card's run loads (`ClaudeArgs::own_setup`): yours, the project's shared ones and its local ones.
pub const OWN_SETTING_SOURCES: &str = "user,project,local";

#[derive(Debug, Clone, Default)]
pub struct ClaudeArgs {
    pub bin: PathBuf,
    pub prompt: String,
    pub session_id: String,
    /// One of acceptEdits, auto, bypassPermissions, manual, dontAsk, plan (Claude Code 2.1).
    pub permission_mode: String,
    pub allowed_tools: Vec<String>,
    pub append_system_prompt: Option<String>,
    pub model: Option<String>,
    /// Claude Code stops the run once it has spent this much (print mode only).
    pub max_budget_usd: Option<f64>,
    /// Continue `session_id` (`--resume`) instead of starting it (`--session-id`).
    pub resume: bool,
    /// An MCP config file for this run: the only MCP servers it gets (`--strict-mcp-config`), except on your CLI's own
    /// setup (`cli_setup` or `own_setup`), where they come beside your own.
    pub mcp_config: Option<PathBuf>,
    /// Stream text as it is written (`--include-partial-messages`), for chat.
    pub partial_messages: bool,
    /// `--restricted`: ignore user, project and local settings files (so no plugins or hooks), no command tools.
    pub restricted: bool,
    /// The built-in tools available at all (`--tools`); None = Claude Code's default set.
    pub tools: Option<Vec<String>>,
    /// Refuse anything that would ask for permission (`--permission-prompts none`).
    pub permission_prompts_none: bool,
    /// More directories the file tools may read (`--add-dir`).
    pub add_dirs: Vec<String>,
    /// Tools or rules to refuse (`--disallowedTools`), like `Edit(//home/me/shared/**)`.
    pub disallowed_tools: Vec<String>,
    /// Don't save the session (`--no-session-persistence`); such a session can't be resumed.
    pub no_session_persistence: bool,
    /// Run no hooks at all (`--settings {"disableAllHooks":true}`): not the user's, not a plugin's, not a repo's.
    pub disable_hooks: bool,
    /// No skills or slash commands (`--disable-slash-commands`), so plugin skills can't steer a headless run. Only a task
    /// run of an agent with Slash commands and skills on goes without it (`TaskRun::slash_commands`); chat never does.
    pub disable_skills: bool,
    /// Claude Code's own memory off (`CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`): an agent keeps its notes in Gizai's memory
    /// only, not in a second one that only this account sees (GA-85).
    pub disable_auto_memory: bool,
    /// How hard the model thinks (`--effort`: low, medium, high, xhigh, max); None = Claude Code's default.
    pub effort: Option<String>,
    /// Set on top of Gizai's environment: CLAUDE_CONFIG_DIR for a second Claude Code account.
    pub env: Vec<(String, String)>,
    /// HT-15: an account that is the command you type: Claude Code starts through your shell (`process::Exec::typed`).
    pub typed: Option<crate::typed::Typed>,
    /// HT-16: Claude Code asks before a tool its rules don't allow (`--permission-prompt-tool stdio`), and the run waits
    /// for the answer: each question is a `PermissionAsk` among the run's events, answered with `process::Answers::answer`.
    /// The prompt then goes in on stdin as one stream-json user message (`--input-format stream-json`, `user_message`),
    /// and stdin stays open for the answers until the result line (`process::Exec::answers`). Off: the command line and
    /// stdin are as before.
    pub permission_prompt: bool,
    /// HT-19: a card's run on your CLI's own setup. It loads your user settings and the project's own
    /// (`--setting-sources user,project,local`), with the MCP servers, hooks, skills and slash commands they bring, so
    /// without `--strict-mcp-config`. Off: only your user settings (`--setting-sources user`) and only the MCP servers
    /// of `mcp_config` (`--strict-mcp-config`). `restricted` and `cli_setup` win over it.
    pub own_setup: bool,
    /// HT-17: a turn of the Chief's or a Coordinator's on your CLI's own setup: Claude Code starts as when you type
    /// `claude`, with your settings, MCP servers, hooks, skills and permission mode, so without `--permission-mode`,
    /// `--setting-sources` and `--strict-mcp-config`; `mcp_config` only adds its servers to yours. Off: as before.
    /// `restricted` wins over it.
    pub cli_setup: bool,
    /// HT-63: Claude Code echoes each user line it reads on stdin back on stdout once it has taken it (`--replay-user-messages`,
    /// a `user` line with `isReplay` true and the line's `uuid`), so a message written during an answer (`process::Answers::say`)
    /// is known to be taken in. Only with `permission_prompt` (stream-json in and out).
    pub replay_user_messages: bool,
}

/// HT-16: the prompt as Claude Code's stream-json input takes it: one line,
/// `{"type":"user","message":{"role":"user","content":[{"type":"text","text":…}]}}`, ended by a line break.
pub fn user_message(prompt: &str) -> String {
    let text = serde_json::to_string(prompt).unwrap_or_else(|_| "\"\"".into());
    format!(r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"text","text":{text}}}]}}}}"#) + "\n"
}

/// HT-63: a message written on stdin during an answer (`process::Answers::say`): `user_message` with the line's `uuid` (the
/// Hersir message's id, a UUID), which Claude Code's echo of it carries back (`replay_user_messages`).
pub fn user_line(uuid: &str, text: &str) -> String {
    let line = serde_json::json!({"type": "user", "uuid": uuid, "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
    format!("{line}\n")
}

impl ClaudeArgs {
    /// The program to start: the arguments below, the environment, and the prompt on stdin. The memory switch comes after
    /// the account's own lines, so none of them turns Claude Code's memory back on. GA-266: it keeps Claude Code's own
    /// keys of Gizai's environment, and its MCP config goes once its init line is in.
    pub fn exec(&self) -> crate::process::Exec {
        let mut env = self.env.clone();
        if self.disable_auto_memory {
            env.push((AUTO_MEMORY_OFF.into(), "1".into()));
        }
        let stdin = if self.permission_prompt { user_message(&self.prompt) } else { self.prompt.clone() };
        crate::process::Exec {
            bin: self.bin.clone(), args: self.argv(), env, stdin, slice: None,
            kind: Some(crate::cli::Kind::ClaudeCode), mcp_config: self.mcp_config.clone(), answers: self.permission_prompt,
            typed: self.typed.clone(),
        }
    }

    /// Arguments after the binary. The prompt is not among them: it goes in on stdin (`claude -p` reads it
    /// there), because Linux caps one argument at 128 KiB and a task with a long description would not start.
    /// HT-16: with `permission_prompt`, `--input-format stream-json --permission-prompt-tool stdio` follow `--verbose`; HT-63:
    /// `--replay-user-messages` after `--include-partial-messages`, with `replay_user_messages`.
    /// Other runs load only user settings (no project hooks or MCP servers from the repo) and only the MCP servers of
    /// their own config; restricted runs load no settings files at all. HT-19: a card's run (`own_setup`) loads user,
    /// project and local settings, and the MCP servers they name, with the permission mode it is given. HT-17: a turn on
    /// your CLI's own setup (`cli_setup`) passes no permission mode, no setting sources and no `--strict-mcp-config`, so
    /// Claude Code goes by its own settings.
    pub fn argv(&self) -> Vec<String> {
        let mut a: Vec<String> = ["-p", "--output-format", "stream-json", "--verbose"].iter().map(|s| s.to_string()).collect();
        if self.permission_prompt {
            a.extend(["--input-format", "stream-json", "--permission-prompt-tool", "stdio"].map(String::from));
        }
        if self.partial_messages {
            a.push("--include-partial-messages".into());
        }
        if self.permission_prompt && self.replay_user_messages {
            a.push("--replay-user-messages".into());
        }
        a.extend([if self.resume { "--resume" } else { "--session-id" }.into(), self.session_id.clone()]);
        let own = self.cli_setup && !self.restricted;
        if !own {
            a.extend(["--permission-mode".into(), self.permission_mode.clone()]);
        }
        if self.restricted {
            a.push("--restricted".into());
        } else if !own {
            a.extend(["--setting-sources".into(), if self.own_setup { OWN_SETTING_SOURCES } else { "user" }.into()]);
        }
        if !own && (self.restricted || !self.own_setup) {
            a.push("--strict-mcp-config".into());
        }
        if let Some(p) = &self.mcp_config {
            a.extend(["--mcp-config".into(), p.display().to_string()]);
        }
        if let Some(t) = &self.tools {
            a.extend(["--tools".into(), t.join(",")]);
        }
        if self.permission_prompts_none {
            a.extend(["--permission-prompts".into(), "none".into()]);
        }
        if self.no_session_persistence {
            a.push("--no-session-persistence".into());
        }
        if self.disable_hooks {
            a.extend(["--settings".into(), r#"{"disableAllHooks":true}"#.into()]);
        }
        if self.disable_skills {
            a.push("--disable-slash-commands".into());
        }
        if let Some(m) = &self.model {
            a.extend(["--model".into(), m.clone()]);
        }
        if let Some(e) = &self.effort {
            a.extend(["--effort".into(), e.clone()]);
        }
        if let Some(b) = self.max_budget_usd {
            a.extend(["--max-budget-usd".into(), format!("{b:.2}")]);
        }
        if let Some(s) = &self.append_system_prompt {
            a.extend(["--append-system-prompt".into(), s.clone()]);
        }
        // Variadic options last, each followed only by its own values.
        if !self.add_dirs.is_empty() {
            a.push("--add-dir".into());
            a.extend(self.add_dirs.iter().cloned());
        }
        a.extend(tools_flag("--allowedTools", &self.allowed_tools));
        a.extend(tools_flag("--disallowedTools", &self.disallowed_tools));
        a
    }
}

/// GA-318 (CWE-88): `--allowedTools` or `--disallowedTools` (`flag`) with its rules as one argument,
/// `<flag>=<rule>,<rule>,…`, so that no rule can become an option of Claude Code's: as separate arguments after the
/// variadic flag, a rule that starts with `-` (a tool called `--dangerously-skip-permissions`, say) would be read as one.
/// Claude Code takes this form (read in Claude Code 2.1.325's bundle: its option parser reads `--flag=value`, its own code
/// builds `--allowedTools=<rules joined by ,>`, and it splits every value of both flags at commas and spaces outside
/// parentheses), so the rules come through as they did as separate values. A rule that doesn't start with a letter isn't
/// a tool's rule and is left out (none of Gizai's does: tool names, allowed commands and MCP servers are checked on save,
/// and runs leave out a name saved before that); none left: no flag.
pub(crate) fn tools_flag(flag: &str, rules: &[String]) -> Option<String> {
    let rules: Vec<&str> = rules.iter().map(|r| r.trim()).filter(|r| r.starts_with(|c: char| c.is_ascii_alphabetic())).collect();
    (!rules.is_empty()).then(|| format!("{flag}={}", rules.join(",")))
}
