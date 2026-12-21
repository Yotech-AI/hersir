//! The prompt for one agent run: the role's instructions, then the task.

#[derive(Debug, Clone, Default)]
pub struct TaskContext {
    pub identifier: String,
    pub title: String,
    pub description_md: String,
    pub acceptance_md: String,
    /// (author, body), oldest first.
    pub recent_comments: Vec<(String, String)>,
    pub role: String,
    /// Issues from the last failed QA run, to fix first.
    pub qa_issues: Vec<String>,
    /// Where Gizai will stop the run; told to the agent so it saves its work in time.
    pub limits: Option<RunLimits>,
    /// The project's main branch fetched for this run (from GitHub, Bitbucket or another git URL: see `build_from`), when
    /// it has a link.
    pub base: Option<BaseInfo>,
    /// The project's goal (Markdown), read with every task.
    pub project_goal_md: String,
    /// The cards this card builds on (GA-228), by number: listed after its description, one line each, so the agent
    /// knows their code is on main.
    pub builds_on: Vec<BuiltOn>,
}

/// A card the card builds on (GA-228), for its line in the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltOn {
    /// Like GA-226.
    pub identifier: String,
    pub title: String,
    /// In a Deploy or Done column: its code is on main.
    pub merged: bool,
    /// Its column's name, said when it isn't merged.
    pub column: String,
}

impl BuiltOn {
    /// "Builds on GA-226: Team templates (backend), merged."
    pub fn line(&self) -> String {
        let title = self.title.trim().trim_end_matches('.');
        if self.merged {
            format!("Builds on {}: {title}, merged.", self.identifier)
        } else {
            format!("Builds on {}: {title}, in {}, not merged yet.", self.identifier, self.column)
        }
    }
}

#[derive(Debug, Clone)]
pub struct BaseInfo {
    /// The ref the card's branch starts from, like "acme-labs/main".
    pub from: String,
    /// Commits it has that the card's branch doesn't (0 for a new branch).
    pub behind: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct RunLimits {
    pub minutes: u64,
    pub tool_calls: u32,
}

const MAX_COMMENT_CHARS: usize = 2000;

/// "1. Pin overlaps" / "2) x" / "3.Bad" → the text without its list marker; "404 on /login" and
/// "3.5 s slow" keep their numbers.
fn strip_list_marker(s: &str) -> &str {
    let t = s.trim();
    let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 { return t; }
    let rest = &t[digits..];
    match rest.chars().next() {
        Some('.') | Some(')') if !rest[1..].starts_with(|c: char| c.is_ascii_digit()) => rest[1..].trim_start(),
        _ => t,
    }
}


/// The prompt for a run of a project on GitHub (`build_from` names where its main branch came from).
pub fn build(task: &TaskContext, role_instructions: &str) -> String {
    build_from(task, role_instructions, "GitHub")
}

/// The prompt for a run, its main branch (`TaskContext::base`) just fetched from `fetched_from`: "GitHub", "Bitbucket",
/// or "the project's repository" for another git URL.
pub fn build_from(task: &TaskContext, role_instructions: &str, fetched_from: &str) -> String {
    let mut p = String::new();
    p.push_str(role_instructions.trim_end());
    p.push_str(&format!("\n\n# Task {}: {}\n\n", task.identifier, task.title));
    if !task.project_goal_md.trim().is_empty() {
        p.push_str(&format!("## Project goal\n\n{}\n\n", task.project_goal_md.trim()));
    }
    p.push_str("## Description\n\n");
    p.push_str(if task.description_md.trim().is_empty() { "No description was written; work from the title." } else { task.description_md.trim() });
    // GA-228: the cards it builds on, so the agent knows their code is on main.
    if !task.builds_on.is_empty() {
        p.push_str("\n\n");
        p.push_str(&task.builds_on.iter().map(BuiltOn::line).collect::<Vec<_>>().join("\n"));
    }
    p.push_str("\n\n## Acceptance criteria\n\n");
    p.push_str(if task.acceptance_md.trim().is_empty() { "No acceptance criteria were written; use the description." } else { task.acceptance_md.trim() });
    if !task.qa_issues.is_empty() {
        p.push_str("\n\n## QA found these issues last time; fix them first\n\n");
        for (i, issue) in task.qa_issues.iter().enumerate() {
            // QA often numbers its own issues; don't number them twice
            p.push_str(&format!("{}. {}\n", i + 1, strip_list_marker(issue)));
        }
    }
    if !task.recent_comments.is_empty() {
        p.push_str("\n\n## Recent comments (oldest first)\n\n");
        for (author, body) in &task.recent_comments {
            let body: String = body.trim().chars().take(MAX_COMMENT_CHARS).collect();
            p.push_str(&format!("{author}: {body}\n\n"));
        }
    }
    if let Some(b) = &task.base {
        p.push_str(&format!("\n\n## Your branch\n\nThe main branch is {}, just fetched from {fetched_from}.", b.from));
        if b.behind > 0 {
            p.push_str(&format!(" It has {} commits your branch doesn't have yet. Merge {} into your branch before you finish, and resolve \
any conflicts.", b.behind, b.from));
        }
        p.push('\n');
    }
    if let Some(l) = task.limits {
        p.push_str(&limits_section(l));
    }
    p.trim_end().to_string() + "\n"
}

/// `prompt` (a new run's, from `build_from`) with the Memory section (GA-19) after the task: the notes from Gizai's Memory
/// that `gizai_core::memory::prompt_block` chose for this run, starting `## Memory`. A section of its own, apart from
/// "How this run works" (`with_rules`), and plain text, so every CLI gets it the same. Unchanged when `memory` is empty.
pub fn with_memory(prompt: &str, memory: &str) -> String {
    if memory.trim().is_empty() {
        return prompt.to_string();
    }
    format!("{}\n\n{}\n", prompt.trim_end(), memory.trim())
}

/// The Screenshots section (GA-182) of a run that gets it: the agent's browser and its Take screenshots of what it built
/// are on, the card's Screenshots before Review switch (else its project's Screenshots) is on, and the project has a
/// Preview command. Without all four the prompt has no such section and the run starts as before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screenshots {
    /// QA's version: only what the builder's screenshots don't show.
    pub qa: bool,
    /// Where the preview serves the card's branch (`http://127.0.0.1:47130`), or why it didn't start: then the agent takes
    /// none.
    pub preview: Result<String, PreviewDown>,
    /// The preview's output: `<worktree>/.gizai-tmp/preview/preview.log`.
    pub log: String,
    /// Where the screenshots go: `<worktree>/.gizai-tmp/screenshots`.
    pub folder: String,
    /// The project's sizes: (name, width, height).
    pub sizes: Vec<(String, u32, u32)>,
    /// Both themes: each changed screen in the first theme, and the card's main screen in the other one too.
    pub both_themes: bool,
    /// Whole page: the full length of each page.
    pub full_page: bool,
    /// Screenshots per run.
    pub per_run: u32,
}

/// Why a run's preview didn't start, for its Screenshots section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewDown {
    /// "It didn't answer on port 47130 in 120 s".
    pub why: String,
    /// The last lines of its log; "" when it wrote nothing.
    pub tail: String,
}

/// The Docs section of a builder's run in a project whose Docs page keeps a changelog: the line to add to its result.
pub const CHANGELOG_SECTION: &str = "## Docs\n\n\
This project keeps a changelog on its Docs page in Hersir. When the card's work is done, add a `changelog` to your \
HERSIR_RESULT line: one line for the people who use the project, in plain words (what changed for them, not how), and its \
kind as Keep a Changelog names it: Added, Changed, Deprecated, Removed, Fixed or Security. For example:\n\n\
`\"changelog\": {\"type\": \"Added\", \"text\": \"Invoices export as CSV from the invoice list.\"}`\n\n\
It shows on the Docs page once the card is merged.\n";

/// `prompt` with the Docs section (`CHANGELOG_SECTION`) after the task, before "How this run works"; unchanged when
/// `on` is false.
pub fn with_changelog(prompt: &str, on: bool) -> String {
    if on { format!("{}\n\n{}", prompt.trim_end(), CHANGELOG_SECTION) } else { prompt.to_string() }
}

/// `prompt` with the Screenshots section (`screenshots_section`) after the task, before "How this run works"
/// (`with_rules`); unchanged without one.
pub fn with_screenshots(prompt: &str, shots: Option<&Screenshots>) -> String {
    match shots {
        Some(s) => format!("{}\n\n{}\n", prompt.trim_end(), screenshots_section(s).trim()),
        None => prompt.to_string(),
    }
}

/// "Desktop 1280 x 800 and Mobile 390 x 844".
fn sizes_text(sizes: &[(String, u32, u32)]) -> String {
    let each: Vec<String> = sizes.iter().map(|(n, w, h)| format!("{n} {w} x {h}")).collect();
    match each.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// The Screenshots section, word for word as docs/research/screenshots.md §5.4 gives it, with the project's values filled
/// in: the preview's address, the sizes, the themes, whole page or not, and the limit. QA's version starts with what it
/// adds (its failures and at most four criteria) instead of the builder's first line, and leaves out the builder's
/// screens to shoot. When the preview didn't start, the section says why (its log's last lines) and to take none.
pub fn screenshots_section(s: &Screenshots) -> String {
    let mut p = String::from("## Screenshots\n\n");
    let url = match &s.preview {
        Ok(url) => url,
        Err(down) => {
            let why = down.why.trim().trim_end_matches('.');
            let mut chars = why.chars();
            let why = match (chars.next(), chars.next()) {
                (Some(first), Some(second)) if first.is_uppercase() && second.is_lowercase() => first.to_lowercase().chain(why.chars().skip(1)).collect(),
                _ => why.to_string(),
            };
            p.push_str(&format!("The project's preview didn't start, so take no screenshots in this run: {why}."));
            if !down.tail.trim().is_empty() {
                p.push_str(&format!(" The last lines of its output ({}):\n\n````\n{}\n````", s.log, down.tail.trim_end()));
            }
            return p + "\n";
        }
    };
    if s.qa {
        p.push_str("Add only what the builder's screenshots don't show: each failure you found, and at most four acceptance criteria you \
checked, each captioned with the criterion.\n");
    } else {
        p.push_str("When your change shows on a screen, take screenshots of it after your last commit and before your result line: the card \
shows them in Review, before the pull request.\n");
    }
    let lines = [
        format!("The card's branch is served at {}/ (Hersir started the project's preview; its output is in {}). Use only this address: \
never a .test site, a live site or a real account.", url.trim_end_matches('/'), s.log),
        format!("Shoot with the browser's take_screenshot, always with filePath, as {}/<nn>-<what>.png, numbered in the order to look at \
them{}; each at {} (resize_page or emulate's viewport).", s.folder,
                if s.qa { "" } else { ": the screens you changed, in the states the card names, and their empty and error states when you touched them" },
                sizes_text(&s.sizes)),
        if s.both_themes {
            "Take each screen in the app's first theme, and the card's main screen in the other theme (light or dark) too.".to_string()
        } else {
            "Take them in one theme: the one the page opens in.".to_string()
        },
        if s.full_page {
            "Take whole pages: take_screenshot with fullPage.".to_string()
        } else {
            "Take one window's height, not whole pages.".to_string()
        },
        format!("At most {}. Write a caption for each in {}/captions.json, like {{\"01-board-desktop.png\": \"The board with three cards\"}}.",
                s.per_run, s.folder),
        "Don't open your pictures unless you must: each one in your conversation costs tokens on every later turn. Check what a page \
says with take_snapshot.".to_string(),
        "Never commit them or attach them to the pull request: Hersir keeps them on the card.".to_string(),
    ];
    for l in lines {
        p.push_str(&format!("- {l}\n"));
    }
    p
}

fn limits_section(l: RunLimits) -> String {
    format!("\n\n## Limits of this run\n\nHersir stops this run after {} tool calls or {} minutes, whichever comes first. \
Commit your work on this branch as you go. If the task won't fit, stop before the limit: commit what you have and end with \
your HERSIR_RESULT line, saying in the summary what is done and what is left.\n", l.tool_calls, l.minutes)
}

/// A note for a continued run (GA-31): what a person wrote next to Continue, or the Chief's `note` on
/// `continue_agent_run`, like "use the existing CSV writer". Gizai also saves it on the card as a comment.
#[derive(Debug, Clone)]
pub struct Note {
    /// Who wrote it, by name.
    pub from: String,
    pub text: String,
}

/// The note as the prompt quotes it, then a blank line; empty without one.
fn note_part(note: Option<&Note>) -> String {
    match note.map(|n| (n.from.trim(), n.text.trim())).filter(|(_, t)| !t.is_empty()) {
        Some((from, text)) => format!("{} wrote a note for this run:\n\n{}\n\n", if from.is_empty() { "Someone" } else { from }, quote(text)),
        None => String::new(),
    }
}

fn quote(text: &str) -> String {
    text.trim().lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")
}

/// The message that resumes a session Gizai (or a person) stopped: the task and instructions are already in it.
/// Continue after an answer: the last run ended asking for a decision, and `answer` is what was written on the card since
/// (its comments, oldest first).
pub fn answered_prompt(answer: &str, limits: Option<RunLimits>) -> String {
    answered_prompt_with(answer, None, limits)
}

/// `answered_prompt` with the note of the person or the Chief who continued it, if any (`Note`). The note may be the
/// whole answer (`answer` empty): "Done, continue" on commands the agent asked the user to run is one.
pub fn answered_prompt_with(answer: &str, note: Option<&Note>, limits: Option<RunLimits>) -> String {
    let since = if answer.trim().is_empty() { String::new() } else { format!("It was answered on the card since:\n\n{}\n\n", quote(answer)) };
    let mut p = format!("Your last run on this task ended asking for a decision. {since}{}Continue where you left off, with this answer. First \
check `git status` and `git diff`. Then finish the task, commit, and end with your HERSIR_RESULT line.", note_part(note));
    if let Some(l) = limits {
        p.push_str(&limits_section(l));
    }
    p.trim_end().to_string() + "\n"
}

pub fn continue_prompt(reason: &str, limits: Option<RunLimits>) -> String {
    continue_prompt_with(reason, None, limits)
}

/// `continue_prompt` with the note of the person or the Chief who pressed Continue, if any (`Note`), right after why the
/// last run stopped.
pub fn continue_prompt_with(reason: &str, note: Option<&Note>, limits: Option<RunLimits>) -> String {
    let mut p = format!("Your last run on this task was stopped: {}.\n\n{}Continue where you left off. First check `git status` and \
`git diff`: edits that were cut off may not have been saved. Then finish the task, commit, and end with your HERSIR_RESULT line.",
        reason.trim().trim_end_matches('.'), note_part(note));
    if let Some(l) = limits {
        p.push_str(&limits_section(l));
    }
    p.trim_end().to_string() + "\n"
}

/// Gizai's nudge (GA-54): the message that continues, once and by itself, a run that ended normally without its
/// HERSIR_RESULT line, in the same session. Often the agent ended its message to wait for something outside the run.
pub fn nudge_prompt(limits: Option<RunLimits>) -> String {
    let mut p = String::from("Your run ended without your HERSIR_RESULT line, and nothing wakes you up later. If you were waiting for \
something, check it in the foreground now and finish the task. End with your HERSIR_RESULT line.");
    if let Some(l) = limits {
        p.push_str(&limits_section(l));
    }
    p.trim_end().to_string() + "\n"
}

/// How a headless task run works, told at the end of every task prompt, new and continued (`with_rules`): the worktree's
/// AGENTS.md and its size when it has one (HT-88), nobody can approve anything, the commands the agent may run, its CLI's shell rules, the run's temp folder, how to wait, that
/// Gizai pushes the branch when the run ends (`PUSHED_BY_GIZAI`), and how to ask the user to run a command it may not
/// run (`RUN_FOR_ME`).
/// Only what holds for its CLI and permission mode goes in. Claude Code's shell rules were checked against Claude Code
/// 2.1.289 in acceptEdits mode with Gizai's task-run flags (GA-48): `$(…)`, backticks, variables, a heredoc with an
/// unquoted delimiter, and reading or writing outside the working folders (an allowed `ls /tmp`, a redirect to `/tmp`,
/// the Write tool on `/tmp`) were refused; pipes, `2>&1`, `&&`, `;`, a quoted heredoc and a redirect to a file in the
/// worktree ran.
#[derive(Debug, Clone)]
pub struct RunRules {
    pub kind: crate::cli::Kind,
    /// Claude Code: the permission mode of your settings for the project (HT-19), empty is acceptEdits. HT-21: empty for
    /// every other CLI, whose run Hersir starts in its usual mode (Codex's workspace-write).
    pub mode: String,
    /// The agent's folders besides the worktree that this run gets (absolute paths).
    pub folders: Vec<String>,
    /// The run's temp folder, short and outside the worktree (`worktree::prepare_run_temp`), or `<worktree>/.gizai-tmp`
    /// when that one can't be used; None when Gizai couldn't make either.
    pub temp_dir: Option<String>,
    /// HT-88: how many characters of its own text the AGENTS.md at the root of the run's worktree has (`agents_md::read`);
    /// None when it has none. With one, the section starts with `agents_md::run_line`, on every CLI.
    pub agents_md: Option<usize>,
}

/// `prompt` (a new run's, a continued run's or an answered one's) with "How this run works" at its end.
pub fn with_rules(prompt: &str, rules: &RunRules) -> String {
    format!("{}\n{}", prompt.trim_end(), rules_section(rules)).trim_end().to_string() + "\n"
}

/// Where throwaway files go, after `make` (how to make a file, when the CLI's file tool may write in this mode).
fn temp_line(temp_dir: Option<&str>, make: Option<&str>, literal_path: bool) -> String {
    let make = make.map(|m| format!("{m} ")).unwrap_or_default();
    match temp_dir {
        Some(d) => format!("{make}Throwaway files go only in `{d}` (TMPDIR, TMP and TEMP point there{}), never in `/tmp` or anywhere else, \
and are never committed. Hersir empties that folder when the run ends.",
                           if literal_path { "; in a command, write this path, not `$TMPDIR`" } else { "" }),
        None => format!("{make}Throwaway files never go in `/tmp` or anywhere else outside the worktree, and are never committed."),
    }
}

/// HT-168: the rule for a run's scratch, in every card run's "How this run works": temporary output, test logs, JSON
/// reports and screenshots go in the run's temp folder (`temp_dir`, TMPDIR), never in the worktree, unless the prompt
/// names a place there (the Screenshots section's folder, `RUN_FOR_ME`'s `.gizai-tmp-` file): an untracked file the
/// agent leaves in the worktree keeps it when Hersir cleans up (`worktree::work_files`). Without a temp folder they go in
/// `.gizai-tmp`, which matches `worktree::SCRATCH` even when git doesn't ignore it.
pub fn scratch_line(temp_dir: Option<&str>) -> String {
    let place = match temp_dir {
        // the path first: in acceptEdits a command with `$TMPDIR` in it is refused (`temp_line`)
        Some(d) => format!("go in `{d}`, the run's temp folder ($TMPDIR), never in the worktree"),
        None => "go in `.gizai-tmp` at the worktree's top, never elsewhere in the worktree".to_string(),
    };
    format!("Temporary output, test logs, JSON reports and screenshots {place} unless this prompt names a place there for them: \
a file left in the worktree keeps it from being cleaned up when the card is done.")
}

/// Whether the agent may run `sleep`, so the waiting rule may name it: its CLI runs commands without a list (Codex, its
/// sandbox decides) or its mode lets every command run (Claude Code's bypassPermissions in your settings). HT-21: Hersir
/// has no allowed commands of its own, so for the rest it doesn't know: a Claude Code run goes by your CLI's settings, and
/// an Other CLI by its own.
fn may_sleep(r: &RunRules) -> bool {
    use crate::cli::Kind;
    match r.kind {
        Kind::ClaudeCode => r.mode.trim() == "bypassPermissions",
        Kind::Codex => true,
        Kind::Other | Kind::OpenCode | Kind::Acp | Kind::Grok | Kind::Antigravity | Kind::Muse => false,
    }
}

/// How to wait for something outside the run (GA-54), for every CLI. Claude Code 2.1.289 was checked in a headless run
/// with Gizai's task-run flags, acceptEdits and the default list plus `Bash(sleep:*)`:
/// - A command that starts with a sleep longer than 20 seconds is blocked before it runs ("Blocked: sleep 45 followed
///   by: git status --short. To wait for a condition, use Monitor with an until-loop … To wait for a command you
///   started, use run_in_background: true. Do not chain shorter sleeps to work around this block."), and so is a lone
///   `sleep 30`. `sleep 20 && pwd` ran, `sleep 25 && pwd` was blocked. A sleep after the first command runs:
///   `git status --short && sleep 40 && git status --short` took its 40 seconds.
/// - A foreground command gets 2 minutes: `pwd && sleep 150 && pwd` was moved to the background after 120 s ("Command
///   did not complete within its 120s timeout and was moved to the background"). The Bash tool's `timeout` allows up
///   to 10 minutes and keeps it in the foreground (`pwd && sleep 130 && pwd` with timeout 200000 ran to its end).
/// - A command started with run_in_background is killed when the agent ends its message: the run ended at once (8 s,
///   the command needed 20), the stream says `task_updated` killed, and what the command was to write never appeared.
///   Gizai ends the run's process group after that anyway (`process::spawn_exec`), for every CLI.
/// - A Monitor is the exception: `claude -p` stays alive while one watches, wakes the agent at each event and when its
///   command ends (each wake-up is a turn with its own result line; Gizai reads the last), and a Monitor expires after
///   5 minutes. The rule doesn't offer it: one foreground check after another keeps the run one turn, with the
///   result line in its last message.
/// - Loops are a gamble: `until git status --short; do sleep 2; done` and `until test -f ci-done.txt; do sleep 30; done`
///   ran in the foreground, but `for i in {1..20}; …` ("A brace pattern in this command can't be checked before it
///   runs"), `while true; do test -f ci-done.txt && break; sleep 30; done` ("requires approval: break") and an `until`
///   with a pipe in its check were refused. So the rule asks for one check and then the sleep in one command, no loop.
/// - A Haiku run told to wait for a file a fake CI wrote after 100 s, with an earlier wording of this rule (without "no
///   loop"), tried the two refused loops, then waited with the `until` loop. With this wording it tried a subshell
///   (`… || ( sleep 30 && … )`, refused: "shell operators that require approval"), then waited with one check per
///   command (`test -f ci-done.txt && cat ci-done.txt || sleep 30`, four times). Both ended with their result line.
///
/// Codex and Other CLIs were not checked; they hear the same rule without Claude Code's limits, and `sleep` only
/// when they may run it (`may_sleep`).
pub fn rules_section(r: &RunRules) -> String {
    use crate::cli::Kind;
    let mode = r.mode.trim();
    let temp = r.temp_dir.as_deref();
    // HT-88: the repository's AGENTS.md first, with its size, whether the CLI loads it itself or not
    let mut lines: Vec<String> = r.agents_md.map(crate::agents_md::run_line).into_iter().collect();
    match r.kind {
        // HT-19: a Claude Code run goes on your CLI's own setup (`cli::task_exec`): your settings and the project's decide
        // what it may run, and what they don't allow asks you in Hersir's chat, where the run waits for your answer.
        Kind::ClaudeCode => {
            let mode = if mode.is_empty() { crate::claude_settings::NO_MODE } else { mode };
            lines.push(CLAUDE_ASKS.into());
            let writes = matches!(mode, "acceptEdits" | "auto" | "bypassPermissions");
            lines.push(temp_line(temp, writes.then_some("Make files with the Write tool."), mode == "acceptEdits"));
        }
        // HT-108: a Codex run is on its app server, in its workspace-write sandbox: what the sandbox or the user's Codex rules
        // don't allow asks in Hersir's chat (`approvalPolicy: "on-request"`), and the question waits there as Claude Code's does
        Kind::Codex => {
            lines.push(CLAUDE_ASKS.into());
            lines.push(temp_line(temp, None, false));
        }
        Kind::Other => {
            lines.push("Nobody can approve anything during this run.".into());
            lines.push(temp_line(temp, None, false));
        }
        // HT-103: OpenCode asks through ACP's wire as well, but by default only what the user's OpenCode permissions say to
        // ask, and it has no sandbox (`kinds::opencode`)
        Kind::OpenCode => {
            lines.push(CLAUDE_ASKS.into());
            lines.push(temp_line(temp, None, false));
            lines.push(OPENCODE_ALLOWS.into());
        }
        // HT-101: a CLI on ACP's wire asks through it (`session/request_permission`), and the question waits in Hersir's chat
        // as Claude Code's does
        Kind::Acp => {
            lines.push(CLAUDE_ASKS.into());
            lines.push(temp_line(temp, None, false));
        }
        // HT-104: Grok Build asks through ACP's wire as well, by its own rules: its settings in ~/.grok and the project's
        // .grok, and the permission rules of Claude Code's settings files, which it always reads. Your Claude Code skills,
        // rules, MCP servers and hooks are off in its runs unless its entry's switch is on (`kinds::grok::run_env`).
        Kind::Grok => {
            lines.push(CLAUDE_ASKS.into());
            lines.push(temp_line(temp, None, false));
            lines.push(GROK_SETUP.into());
        }
        // HT-107: Antigravity asks through ACP's wire as well, by its own permission rules in ~/.gemini. Its settings and your
        // login are there too, which no run of Hersir's writes (`kinds::antigravity`).
        Kind::Antigravity => {
            lines.push(CLAUDE_ASKS.into());
            lines.push(temp_line(temp, None, false));
            lines.push(ANTIGRAVITY_SETUP.into());
        }
        // HT-105: Muse Code asks through ACP's wire as well, by its own permission profile in ~/.config/muse (Allow once, Allow
        // for the session, Abort). Its settings and your login are there too, which no run of Hersir's writes (`kinds::muse`).
        Kind::Muse => {
            lines.push(CLAUDE_ASKS.into());
            lines.push(temp_line(temp, None, false));
            lines.push(MUSE_SETUP.into());
        }
    }
    lines.push(scratch_line(temp));
    lines.extend(waiting_lines(r));
    lines.push(PUSHED_BY_GIZAI.into());
    lines.push("When something is refused, don't try other spellings of it: go on without it, and name the exact command in your summary \
under what you could not check.".into());
    lines.push(RUN_FOR_ME.into());
    let mut s = String::from("\n## How this run works\n\n");
    for l in lines {
        s.push_str(&format!("- {l}\n"));
    }
    s
}

/// HT-111: a run on a card of a feature batch, for its lines in "How this run works" (`with_batch`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchRun {
    /// The batch's name.
    pub name: String,
    /// Its feature branch, like hersir/batch-website-redesign.
    pub branch: String,
    /// Its cards' identifiers, in order.
    pub cards: Vec<String>,
    /// The batch's QA card, which tests the whole batch; else one of its cards, built without a QA round of its own.
    pub qa: bool,
    /// The feature branch as just fetched, as "Your branch" names it (like origin/hersir/batch-website-redesign).
    pub from: String,
    /// The project's main branch as just fetched (like origin/main), which QA merges in.
    pub main: String,
}

/// "HT-1", "HT-1 and HT-2", "HT-1, HT-2 and HT-3".
fn and_list(items: &[String]) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// HT-111: the lines of "How this run works" for a run on a card of a batch. A builder runs the tests of the part it changed
/// and the build before it pushes, and says so in its result: no QA round tests its card on its own. QA merges the feature
/// branch and main, tests everything the batch touched against every card's criteria, and names the card each issue comes
/// from.
pub fn batch_lines(b: &BatchRun) -> Vec<String> {
    let (name, branch, from) = (&b.name, &b.branch, &b.from);
    let cards = and_list(&b.cards);
    if b.qa {
        let first = b.cards.first().cloned().unwrap_or_else(|| "HT-1".into());
        return vec![
            format!("This card tests the batch {name}: {cards}, each merged into its feature branch `{branch}` without a QA round of its own. \
Your worktree is on `{branch}`."),
            format!("First merge `{from}` (the feature branch as just fetched) and then `{main}` (the project's main branch as just fetched) \
into it, and resolve any conflicts: Hersir pushes `{branch}` when the run ends. Then run the tests of everything the batch touched and \
the build, and check every card's acceptance criteria.", main = b.main),
            format!("When it passes, end with qa_pass: Hersir opens one pull request from `{branch}` into main. When something fails, end with \
qa_fail and start each issue with the card it comes from, like \"{first}: …\": Hersir sends those cards back to their builders, and \
this card waits until they are merged into `{branch}` again."),
        ];
    }
    vec![
        format!("This card is in the batch {name} ({cards}): its branch starts from the batch's feature branch `{branch}` (`{from}` under \
Your branch), not from main, and no QA run tests it on its own. When you end with ready_for_testing, Hersir merges your pull request \
into `{branch}` and the batch's next card starts from there; QA tests the whole batch once its last card is merged."),
        "So before you end with ready_for_testing, run the tests of the part you changed and the build yourself, whatever your \
instructions say about tests, and fix what fails. Say in your summary which tests and which build you ran and how they ended.".into(),
        format!("If your branch is behind `{from}`, merge it in first: the batch's cards merged before yours are there."),
    ]
}

/// HT-111: `prompt` (with "How this run works" at its end, `with_rules`) with the batch's lines (`batch_lines`) at the end of that
/// section; unchanged for a card in no batch.
pub fn with_batch(prompt: &str, batch: Option<&BatchRun>) -> String {
    let Some(b) = batch else { return prompt.to_string() };
    let mut out = prompt.trim_end().to_string();
    if !out.contains("\n## How this run works\n") {
        out.push_str("\n\n## How this run works\n");
    }
    out.push('\n');
    for l in batch_lines(b) {
        out.push_str(&format!("- {l}\n"));
    }
    out
}

/// HT-19: what a Claude Code run may do, in "How this run works": its CLI's own settings decide, and a question goes to the
/// user in Hersir's chat (`cli::task_exec`, `ClaudeArgs::permission_prompt`), where the run waits for the answer.
/// HT-104: what a run on Grok Build has of your setup (`kinds::grok`).
pub const GROK_SETUP: &str = "This run is on Grok Build: its memory across sessions is off, and Claude Code's skills, MCP servers and \
hooks are loaded only when its entry in Settings → Coding CLIs says so.";

/// HT-107: what a run on Antigravity has of your setup (`kinds::antigravity`): its own settings, rules and MCP servers, kept
/// in ~/.gemini with your login, which a run doesn't write.
pub const ANTIGRAVITY_SETUP: &str = "This run is on Antigravity, with its own settings, rules and MCP servers: never write in ~/.gemini, \
where Antigravity keeps them and the user's login.";

/// HT-105: what a run on Muse Code has of your setup (`kinds::muse`): its own settings, rules and MCP servers, kept in
/// ~/.config/muse (`$XDG_CONFIG_HOME/muse`) with your login, which a run doesn't write.
pub const MUSE_SETUP: &str = "This run is on Muse Code, with its own settings, rules and MCP servers: never write in ~/.config/muse, \
where Muse Code keeps them and the user's login.";

pub const CLAUDE_ASKS: &str = "Your CLI's own settings and this project's decide what you may run. Something they don't allow asks \
the user in Hersir's chat, and the run waits for the answer: if it is no, go on without it.";

/// HT-103: what a run on OpenCode may do (`kinds::opencode::SETTINGS_LINE`): every tool runs without a question unless the
/// user's OpenCode permissions say ask or deny, and nothing is sandboxed.
pub const OPENCODE_ALLOWS: &str = "This run is on OpenCode: a tool runs without asking unless the user's OpenCode permissions say ask \
or deny, and nothing runs in a sandbox, so keep to this worktree and your temp folder.";

/// Gizai pushes the card's branch itself when a run ends (GA-56), so a CLI that refuses the agent's `git push` no longer
/// holds a card up: told to every CLI in every mode. Agents keep `git push` in their list.
pub const PUSHED_BY_GIZAI: &str = "When the run ends, Hersir itself pushes this branch's commits (not uncommitted changes) to the project's \
remote, when it has one. So a refused `git push` of this branch is no reason for `needs_decision`: mention it in your summary and end \
with the outcome your work deserves.";

/// "Run this for me" (GA-31): how an agent asks the user to run what it may not run itself, through `run_for_me` on a
/// `needs_decision` result line (`outcome::Outcome`). The card waits in the Inbox with each command and a copy button,
/// and the user's Done, continue resumes this session. Told to every CLI in every mode, so it never says "commands"
/// (another CLI's section names none) or "sleep" (named only for an agent that may run it).
/// GA-236: the Inbox shows no folder, so a command starts with its own. And Gizai empties `.gizai-tmp` and the run's temp
/// folder when a run starts, Done, continue's too (`worktree::prepare_temp`, `prepare_run_temp`), and when it ends, so
/// output the agent must read afterwards goes elsewhere in the worktree: HT-168, in a file named `.gizai-tmp-…`, which
/// matches `worktree::SCRATCH`, so it doesn't keep the worktree when Hersir cleans up. HT-57: written for bash, which the window wraps
/// them in (`bash -c`) for a user whose shell is fish or another that isn't bash, zsh or sh.
pub const RUN_FOR_ME: &str = "If the task can't be finished without a command you may not run (sudo, an install, one that is refused; \
not a push of this branch), don't look for a way around it: finish what you can, then end with `needs_decision` and put each such \
command, exactly as it is to be typed, in `run_for_me` on your result line, like `\"run_for_me\":[\"sudo pacman -S libayatana-appindicator\"]`. \
The user pastes each one into a terminal that can be in any folder, so one that uses a relative path or a project's files starts with a \
`cd` to the full path of its folder. Write each one for bash: Hersir wraps it in `bash -c` when the user's shell is another \
one, such as fish. Hersir empties `.gizai-tmp` and your temp folder when a run starts and when it ends, so output you \
need to read afterwards goes to a file at your worktree's top whose name starts with `.gizai-tmp-`, named by its full path and \
never committed: Hersir deletes such a file with the worktree. \
The user runs them and continues this run, so you can check that they worked.";

/// The waiting rule (see `rules_section`): ending the message ends the run, how to wait in the foreground, and what to do
/// when it won't be done in time. `sleep` is named only when the agent may run it.
fn waiting_lines(r: &RunRules) -> Vec<String> {
    let claude = r.kind == crate::cli::Kind::ClaudeCode;
    let sleep = may_sleep(r);
    let what = "To wait for something outside this run (a CI run, a release or deploy workflow, a pull request's checks)";
    let wait = if sleep {
        format!("{what}, check it in the foreground about once a minute, within this run's limits: one check and then the sleep in one \
command, like `<check>; sleep 45`, and again until it is done.")
    } else {
        format!("{what}, check it again in the foreground until it is done, within this run's limits.")
    };
    let mut lines = vec![
        format!("Ending your message ends the run: nothing wakes you up later, and {} is stopped.",
                if claude { "a command still running in the background (run_in_background)" } else { "anything still running in the background" }),
        wait,
    ];
    if claude {
        lines.push(format!("Don't write a loop (`for`, `while`, `until`): most are refused. {}A command that runs longer than 2 minutes, \
or than the timeout you give it (at most 10 minutes), is moved to the background.",
                           if sleep { "A command that starts with a sleep longer than 20 seconds is blocked. " } else { "" }));
    }
    lines.push("If it won't be done before the limit, don't wait for it: end with your HERSIR_RESULT line, and say in your summary what to \
check and what is left.".into());
    lines
}
