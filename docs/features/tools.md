# Tools per agent

What an agent may run, and the folders it may use besides its worktree, are up to your CLI's own settings: Hersir has no tool rules of its own (HT-21). Its tools and MCP servers are your CLI's own: Hersir keeps no list of them, and the agent form has no Tools section (HT-20). An agent on Claude Code runs on your CLI's own setup.

## Claude Code runs on your own setup

A card's run on Claude Code loads your own Claude Code settings and the project's (`--setting-sources user,project,local`). Your MCP servers, hooks, skills, slash commands and allowed tools come with them. Hersir adds no tool rules of its own: only the rules that keep an agent's read folders read only.

- **The permission mode.** The run gets the first `permissions.defaultMode` it finds: in the linked folder's `.claude/settings.local.json`, then its `.claude/settings.json`, then the same two in each folder above it up to your home folder, then your user settings (`~/.claude/settings.json`). With none set, it gets `acceptEdits`, so a file edit never asks.
- **The project's local settings.** A new card's worktree gets the linked folder's `.claude/settings.local.json`, like its `vendor/` and `node_modules/`. Hersir adds `/.claude/settings.local.json` to the repository's `.git/info/exclude`, so the file is in none of the card's commits.
- **What your settings don't allow asks.** The question waits in the chat under Waiting for you, with the agent, the card and the command: **Allow** lets the run go on, **Always allow** also asks no more for what Claude Code suggests, and **Deny** makes the agent go on without it. With no answer by the run's time limit, the run ends with `needs_decision` and the question in its summary, and the card goes on hold.
- **QA needs `gh pr view` and `gh pr list` allowed in your CLI, or it asks.** For example, in `~/.claude/settings.json`: `"permissions": {"allow": ["Bash(gh pr view:*)", "Bash(gh pr list:*)"]}`.
- Claude Code's own memory stays off: what agents need to know goes in the repository's AGENTS.md.

Codex and Gemini runs get no tool rules of Hersir's either: [What Hersir still sets for a run](#what-hersir-still-sets-for-a-run) lists what they get.

## What Hersir still sets for a run

Hersir has no permission mode, allowed commands or tools of its own for an agent. The agent form asks for none, new agents get none, and the Chief's create_agent and update_agent refuse them: "Hersir has no tool rules of its own. Set them in your CLI." What an agent may run is up to your CLI's own settings.

Hersir still sets a few things for a run, each for a reason:

- **Claude Code**
  - Your settings and the project's (`--setting-sources user,project,local`), so the run has your rules, MCP servers, hooks and skills.
  - The permission mode you set for the project, else `acceptEdits`, so a file edit never asks.
  - What your settings don't allow asks you in the chat (`--permission-prompt-tool stdio`): a run in the background has no terminal to ask in.
  - `--add-dir` for the agent's folders and the run's temp folder, and deny rules for `Edit` and `Write` in each read folder, so that folder stays read only.
  - Claude Code's own memory off: what agents need to know goes in the repository's AGENTS.md.
- **Codex**, as a Codex run can't ask anyone:
  - `approval_policy="never"`, so nothing waits for an answer nobody gives.
  - The `workspace-write` sandbox with the network on. It writes the worktree, the agent's read and change folders, the temp folder and what a commit writes in the repository's git folder, never its config or hooks.
  - Web search as the agent's Web switch was saved before HT-20: on (`live`) or off.
- **Gemini**, as a Gemini run can't ask either:
  - The `auto_edit` approval mode: it edits files and runs what your Gemini settings allow.
  - No extensions, no MCP servers and no `.env` of the worktree, so a repository's own files start no program ([A repository's own settings](#a-repositorys-own-settings)).
  - Fetching pages as the agent's Web switch was saved before HT-20.
  - `--include-directories` for the agent's read and change folders and the temp folder.
- **Every CLI**: the run's temp folder as `TMPDIR`, `TMP` and `TEMP` ([A temp folder per card](#a-temp-folder-per-card)), the git settings of its own push, and "How this run works" at the end of the prompt.

**What was saved before HT-21.** An agent's permission mode and allowed commands stay in the database, unread. So a Codex agent set to `read-only` or `danger-full-access` now runs in `workspace-write`, and a Gemini agent set to `yolo`, `plan` or `default` in `auto_edit`. A team template's permission modes and allowed commands are left out when you import it, with a note: "Hersir has no tool rules of its own: the template's permission modes and allowed commands are left out. Set them in your CLI."

## MCP servers

Add the MCP servers you want to your CLI, the way it adds them, for example with `claude mcp add`. A Claude Code run loads them with your settings, and Claude Code starts them and signs in to them itself. When one didn't connect, the run's output says so, with where to see why: in a terminal, run `claude` and type `/mcp`.

Hersir keeps no list of MCP servers and no secrets for them (HT-20). Its only server is its own, `hersir`, which the Chief and the Coordinators reach its tools through ([docs/agent-tools.md](../agent-tools.md#mcp-servers)).

**The servers Hersir had.** Before HT-20 Settings had an MCP servers tab with a list of its own. The first start after the update deletes that list and the servers' secrets in your keychain, once, and when there were servers your chat with the Chief gets one note with their names: "Hersir no longer keeps a list of MCP servers. It had: otus, figma. Add the ones you still want to your CLI, for example with claude mcp add."

## The web

A Claude Code run uses web search and fetching pages as your Claude Code settings allow them. Codex and Gemini agents keep the Web switches they had saved before HT-20:

- Codex gets its own web search.
- Gemini fetches pages; its web search is on by its own policy.

## The browser and screenshots

Hersir's hidden browser (Chrome DevTools MCP, always headless with a throwaway profile, never Brave) and the screenshots before Review are Hersir's own tools. A Claude Code run has the MCP servers of your own settings, not the agent's, so it has no hidden browser of Hersir's and takes no screenshots before Review. A Gemini run starts no MCP server at all, not even one from your own Gemini settings.

## Built-in tools

A Claude Code run has the built-in tools, slash commands, skills and hooks of your own settings ([Claude Code runs on your own setup](#claude-code-runs-on-your-own-setup)).

- The Chief's chat has yours anyway, as it runs on your own Claude Code setup ([Your own Claude Code setup](chief.md#your-own-claude-code-setup)).
- Codex and Gemini agents keep the built-in tools they had saved before HT-20, as far as their CLI takes them.

## Commands that run code

`npm`, `npx`, `node`, `php`, `composer`, `cargo`, `pytest` and `./vendor/bin/*` run code: the project's scripts, tests and builds. When your CLI's settings allow such a command, that code can read and change anything your user can, Hersir's data, other runs' settings and your keys (like `~/.ssh`) included. Claude Code only checks the command line, not what the command then does.

Allow such commands only for repositories you trust. A sandbox for runs comes later.

## Folders

Agents have no folders of Hersir's own any more (HT-49): an agent gets extra folders from your CLI's own settings. Hersir still gives a run what it gives itself: the card's worktree, the run's temp folder and a Coordinator's copy of its project's code. Folders saved before are no longer used, and the Chief's create_agent and update_agent refuse `folders` with "Hersir's agents have no folders any more."

## The rules of a run

A Claude Code run asks you in the chat for what your settings don't allow, and waits for your answer ([Claude Code runs on your own setup](#claude-code-runs-on-your-own-setup)). Codex and Gemini runs are headless: nobody is there to approve anything while one runs, so a command or tool call that needs approval is refused.

### A temp folder per card

Each card's runs get a short temp folder outside its worktree, Hersir's data folder and any git repository: `/var/tmp/hersir-<uid>/<card>-<hash>`, like `/var/tmp/hersir-1000/DSO-30-1a2b3c4d` (on Windows `%TEMP%\hersir\<card>-<hash>`). Before every run Hersir makes it, empty, and sets `TMPDIR`, `TMP` and `TEMP` to it for every CLI. So `mktemp`, PHP's `sys_get_temp_dir()`, Node's `os.tmpdir()`, Python's `tempfile` and the agents' browser write there.

- It is short: on Linux and macOS at most 50 characters for any card name, so a Unix socket in it fits. Chromium makes its socket at `$TMPDIR/org.chromium.Chromium.XXXXXX/SingletonSocket`, and a socket path must be shorter than 108 bytes (104 on macOS): in the worktree, the agents' browser couldn't start.
- The hash comes from the worktree's path, so worktrees with the same name in different data folders get different folders.
- It is in `/var/tmp`, on disk: `/tmp` is in memory on many systems (Arch, Fedora), and files there would count toward the runs' memory limit.
- Claude Code gets it with `--add-dir`, Codex as a writable root and Gemini with `--include-directories`, so the agent may read and change it.
- Hersir makes `/var/tmp/hersir-<uid>` with mode 0700. One that is already there is used only when it is a real folder (not a link), yours and closed to others. Otherwise, or when the folder can't be made, the run uses the worktree's `.gizai-tmp/` instead, and its log says why.
- The folder is emptied when the run ends, also after Stop or a limit, and removed with the card's worktree. Links in it are removed, never followed.
- An older Hersir used `/var/tmp/gizai-<uid>` (on Windows `%TEMP%\gizai`). What a card's runs left there is emptied when its next run ends and removed with its worktree, the same way; new runs never use it.

The worktree's own `.gizai-tmp/` stays for the screenshots and the preview:

- Hersir adds `/.gizai-tmp/` once to the repository's `.git/info/exclude`, which your checkout and every worktree share. So the folder never shows in `git status`, and `.gitignore` is left alone.
- It is emptied when the run ends, also after Stop or a limit, and goes with the worktree.

### How this run works

Every task prompt, new or continued, ends with "How this run works": what the agent may run, the temp folder's path, and that Hersir pushes the branch when the run ends.

Each CLI hears what holds for it. Claude Code hears that your settings and the project's decide what it may run, and that what they don't allow asks you in Hersir's chat, where the run waits for the answer. Codex hears that nobody can approve anything and that its sandbox blocks what it doesn't allow. Gemini hears that nobody can approve anything, and that its CLI's own settings decide which commands it may run.

### Waiting in a run

Ending its message ends an agent's run, and nothing wakes it up later. So "How this run works" also says how to wait for something outside the run, like a CI run, a release or deploy workflow or a pull request's checks.

- Check it in the foreground about once a minute: one check, then `sleep 45`, in one command, and again.
- When it won't be done before the run's limit, end with the result line and say what is left.
- `sleep` is named only for an agent that may run it.

Checked against Claude Code 2.1.289: a command that starts with a sleep of more than 20 seconds is blocked, and most shell loops are refused. A command that runs more than 2 minutes (or its own timeout, at most 10) is moved to the background, and a background command is stopped when the message ends.

### Refused in this run

Claude Code reports every tool call it refused, with the reason. Hersir saves them on the run:

- the Run panel lists them under "Refused in this run";
- Show output marks each one where it happened;
- the Chief's `get_task` and `get_agent` return them for each run.

Codex and Gemini don't report refusals, so their runs list none.

## A repository's own settings

A repository's own files and git settings never start a program that your CLI's settings or its sandbox don't allow.

- **Hersir's own git runs no hooks.** When Hersir commits (Commit… on your card), stashes, fetches, pushes or makes and removes a worktree, git runs none of the repository's hooks and no `core.fsmonitor` program. Hersir changes no setting in the repository: your own `git commit` there still runs its hooks.
- **Codex writes only what a commit writes.** Besides the worktree, its folders and the temp folder, a Codex run may write `objects`, `refs`, `logs` and its own `worktrees/<name>` in the repository's git folder. Never the git folder's `config`, `hooks` or `info`, or another worktree's folder. Its agent can still `git add`, `git commit`, `git push` and `git fetch`.
- **No Gemini run in a worktree with a `.gemini` folder.** Gemini would load the settings in it, which can start MCP servers, hooks and other programs. The card goes on hold, blocked, with what to do: remove the folder from the branch, or run the card on Claude Code or Codex.
- **Gemini gets no extensions and no MCP server but its own.** Not even one from your own Gemini settings.

[docs/agent-tools.md](../agent-tools.md#a-repositorys-own-settings) has the details.

## Safety

Once an answer of the Chief's or a Coordinator's used an outside tool (an MCP server, the web, the browser), for the rest of that answer its calls that start runs, change agents or columns, save to memory, merge, comment, change a card's text or a project's repository, folder, branch or goal wait for your Approve under Waiting for you, each with a preview. The next answer starts clean. See [Approve with one click](chief.md#approve-with-one-click).

The sources have no choice of their own any more ([Sources you trust](chief.md#sources-you-trust)). The Chief's form has one switch for it, under Agent: **After the Chief uses a tool from outside Hersir:**, with **Ask for my OK** (the default) or **Auto**: with Auto nothing waits for your OK after such a tool, in any answer. See [Auto](chief.md#auto).

## Read more

- [docs/agent-tools.md](../agent-tools.md): MCP servers, the web, the browser, built-in tools and every safety rule, in full.
- [Bring your own CLI](cli.md): what each coding CLI gets.
- [docs/PLATFORMS.md](../PLATFORMS.md): how the browser and the agents' folders differ on Linux, macOS and Windows.
