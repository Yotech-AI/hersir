# Tools per agent

Each agent gets the commands its role allows, the folders you give it, and the tools you switch on for it. An agent on Claude Code runs on your CLI's own setup instead.

## Claude Code runs on your own setup

A card's run on Claude Code loads your own Claude Code settings and the project's (`--setting-sources user,project,local`). Your MCP servers, hooks, skills, slash commands and allowed tools come with them. Hersir adds no tool rules of its own: only the rules that keep an agent's read folders read only.

- **The permission mode.** The run gets the first `permissions.defaultMode` it finds: in the linked folder's `.claude/settings.local.json`, then its `.claude/settings.json`, then the same two in each folder above it up to your home folder, then your user settings (`~/.claude/settings.json`). With none set, it gets `acceptEdits`, so a file edit never asks.
- **The project's local settings.** A new card's worktree gets the linked folder's `.claude/settings.local.json`, like its `vendor/` and `node_modules/`. Hersir adds `/.claude/settings.local.json` to the repository's `.git/info/exclude`, so the file is in none of the card's commits.
- **What your settings don't allow asks.** The question waits in the chat under Waiting for you, with the agent, the card and the command: **Allow** lets the run go on, **Always allow** also asks no more for what Claude Code suggests, and **Deny** makes the agent go on without it. With no answer by the run's time limit, the run ends with `needs_decision` and the question in its summary, and the card goes on hold.
- **QA needs `gh pr view` and `gh pr list` allowed in your CLI, or it asks.** For example, in `~/.claude/settings.json`: `"permissions": {"allow": ["Bash(gh pr view:*)", "Bash(gh pr list:*)"]}`.
- Claude Code's own memory stays off: agents keep their notes in Hersir's Memory.

The agent form's allowed commands and Tools (MCP servers, Web, the browser, built-in tools, slash commands) no longer reach a Claude Code run. Codex and Gemini runs are as before, as the sections below say.

## Off until you switch it on

The agent form → Tools has MCP servers, web search, fetching pages, a hidden browser for testing web pages, and the CLI's own built-in tools. Everything is off until you switch it on per agent, with a switch per server and per tool.

Hersir builds no tools of its own: each one is the CLI's own or comes from an MCP server. A web or built-in tool named in an agent's allowed commands is left out of its runs.

## MCP servers

Agents can use outside services through MCP servers, like Otus OS. Settings → MCP servers holds one list for all agents.

- Add a server by hand (a command, or an address), or **Import from Claude Code**, which reads the servers your Claude Code accounts already have: read only, with the values going into the keychain.
- **List tools** shows what each tool does, its parameters and its risk, before you switch anything on.
- A tool whose name isn't a plain tool name (letters, digits, `_` and `-`, at most 64 characters, not starting with `mcp__`) is never allowed: it shows as "left out: its name isn't a plain tool name".
- A server that asks for it gets **Sign in**: Hersir signs in as a device of its own, in your default browser.
- Environment values, headers and sign-in tokens stay in the OS keychain, never in Hersir's database.

## The web

**Web** has two switches: search the web, and fetch pages (any, or only the domains you list).

- Claude Code gets `WebSearch` and `WebFetch`.
- Codex gets its own web search.
- Gemini fetches pages; its web search is on by its own policy.

## A hidden browser

**Browser** is a hidden Chrome for testing web pages, through Chrome DevTools MCP, the built-in entry at the top of Settings → MCP servers.

- It always runs headless with a throwaway profile: never on your screen, never your own browser, profile or logins.
- It needs Node 20.19 or newer with npx, and Google Chrome or Chromium (never Brave). The form says what is missing.
- Hersir installs none of it: `npx` fetches the pinned server, and the server starts the browser.

A Claude Code run has the MCP servers of your own settings, not the agent's, so it has no hidden browser of Hersir's and takes no screenshots before Review. Codex and Gemini agents show MCP servers and the browser disabled, with why. A Gemini run starts no MCP server at all, not even one from your own Gemini settings.

## Built-in tools

**Built-in tools** lists what the agent's CLI offers: Hersir's catalog merged with what the CLI itself reports. For Claude Code that is its list from the agent's last run, or **Ask Claude Code again**, which starts it without a login. Each tool says what it allows and how risky it is; a few, like Read and Grep, are always on.

**Slash commands and skills**, in Built-in tools, no longer changes a run: a Claude Code run has your slash commands, skills and hooks from your own settings ([Claude Code runs on your own setup](#claude-code-runs-on-your-own-setup)).

- The Chief's chat has yours anyway, as it runs on your own Claude Code setup ([Your own Claude Code setup](chief.md#your-own-claude-code-setup)). Codex and Gemini agents show the switch disabled, with why.

## Allowed commands

A new agent starts with its role's allowed commands. They reach Gemini runs; a Claude Code run goes by your own settings, and Codex by its sandbox.

- Hersir's default list has the usual git, package manager and test commands, the read-only helpers agents use in pipes (`head`, `tail`, `wc`, `sort`, `uniq`, `cut`, `diff`, `grep`, `jq`, `pwd`, `which` and `tree`), and `sleep`, to wait between checks. The Chief gets that list.
- Builders (Backend, Frontend, Design and your own roles) also get `git push`, `git pull`, `git fetch`, a few read-only git commands, `node`, `echo` and `printf`.
- QA gets the builders' list plus `gh pr list` and `gh pr view`. Hersir opens the pull request itself when QA passes a card ([The pull request after QA](testing.md#the-pull-request-after-qa)), so QA needs no `gh pr create` or `gh pr edit`. An agent you made before keeps its own list.
- DevOps gets a list of its own for releases.

An agent without a list runs with Hersir's default list. An agent with its own list needs `Bash(sleep:*)` added to it to wait between checks.

Each entry is one rule: a tool name, optionally with one `( … )` after it, like `Bash(npm test:*)`. Claude Code reads rules separated by spaces or commas, so `Bash(ls:*) Bash(*)` on one line would be two rules, the second any command. Saving refuses such an entry: "`<entry>` isn't one rule: write each command as its own entry, like Bash(npm test:*)." One saved before Hersir checked this is left out of runs (the run log says so), and the agent form shows it with that sentence.

The Chief can't give an agent a shell, an interpreter or a program by its path, like `Bash(bash:*)`, `Bash(sh -c:*)`, `Bash(python3:*)`, `Bash(env:*)`, `Bash(sudo:*)` or `Bash(/bin/sh:*)`, unless the agent has that entry already or its role's list has it. Only you add one, in the agent form.

### Commands that run code

`npm`, `npx`, `node`, `php`, `composer`, `cargo`, `pytest` and `./vendor/bin/*` are on the lists, and they run code: the project's scripts, tests and builds. That code can read and change anything your user can, Hersir's data, other runs' settings and your keys (like `~/.ssh`) included. Claude Code only checks the command line, not what the command then does.

Give such commands only to agents on repositories you trust. A sandbox for runs comes later.

## Folders

Besides its worktree, an agent can have folders of its own, each set to read or to read and change (agent form → Permissions). They limit the agent's file tools, not the commands it runs. `/`, your home folder, Hersir's data and folders with keys are refused.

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

Each CLI hears what holds for it. Claude Code hears that your settings and the project's decide what it may run, and that what they don't allow asks you in Hersir's chat, where the run waits for the answer. Codex hears that nobody can approve anything and that its sandbox blocks what it doesn't allow. Gemini hears that nobody can approve anything, and its allowed commands.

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

A repository's own files and git settings never start a program outside an agent's allowed commands or its sandbox.

- **Hersir's own git runs no hooks.** When Hersir commits (Commit… on your card), stashes, fetches, pushes or makes and removes a worktree, git runs none of the repository's hooks and no `core.fsmonitor` program. Hersir changes no setting in the repository: your own `git commit` there still runs its hooks.
- **Codex writes only what a commit writes.** Besides the worktree, its folders and the temp folder, a Codex run may write `objects`, `refs`, `logs` and its own `worktrees/<name>` in the repository's git folder. Never the git folder's `config`, `hooks` or `info`, or another worktree's folder. Its agent can still `git add`, `git commit`, `git push` and `git fetch`.
- **No Gemini run in a worktree with a `.gemini` folder.** Gemini would load the settings in it, which can start MCP servers, hooks and other programs. The card goes on hold, blocked, with what to do: remove the folder from the branch, or run the card on Claude Code or Codex.
- **Gemini gets no extensions and no MCP server but its own.** Not even one from your own Gemini settings.

[docs/agent-tools.md](../agent-tools.md#a-repositorys-own-settings) has the details.

## Safety

Once a chat used an outside tool (an MCP server, the web, the browser), for the rest of that chat the Chief's calls that start runs, change agents or columns, save to memory, merge, comment, change a card's text or a project's repository, folder, branch or goal wait under its answer for your Approve, each with a preview. See [Approve with one click](chief.md#approve-with-one-click).

In the Chief's form, each MCP server, the browser and Web have **After the Chief uses it:** with **Ask for my OK** (the default) or **Allow**. A source on Allow doesn't mark the chat, so what the Chief does after using it runs without your OK. See [Sources you trust](chief.md#sources-you-trust).

One switch above them, **After the Chief uses a tool from outside Hersir:**, has **Ask for my OK** (the default) or **Auto**: with Auto nothing waits for your OK after such a tool, in any chat, and the choices per source say **Auto is on**. See [Auto](chief.md#auto).

## Read more

- [docs/agent-tools.md](../agent-tools.md): MCP servers, signing in, the web, the browser, built-in tools and every safety rule, in full.
- [Bring your own CLI](cli.md): what each coding CLI gets.
- [docs/PLATFORMS.md](../PLATFORMS.md): how the browser and the agents' folders differ on Linux, macOS and Windows.
