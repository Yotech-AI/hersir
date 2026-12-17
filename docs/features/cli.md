# Bring your own CLI

Each agent runs on the coding CLI you pick, like Claude Code or Codex, on your own machine with your own logins and accounts.

## Pick a CLI per agent

- **Claude Code, Codex**, or any other coding CLI, whose output Hersir reads as text.
- **OpenCode**, found on this computer with Connect, which runs the chat, board checks and cards ([OpenCode](#opencode)).
- **Another account** of one: the command you type to start it, such as `claude2` ([Another account](#another-account)).
- **Settings → Coding CLIs** shows a group per CLI with its accounts, and the CLIs found on this computer, with Connect. Each agent picks its CLI under Runs on, in its form, or Default ([Defaults](#defaults)).
- **Signed in or not:** an account's row has a dot with its words, signed in or not signed in, when its CLI can tell. Not signed in says what to type in a terminal, and **Check again** asks the CLI again. Hersir never signs you in.
- **What a CLI can't do:** its group says so, a line each, like "Grok Build doesn't report your plan's limits to Hersir."

With only Codex installed, Hersir adds it under Settings → Coding CLIs and runs every agent on it, the Chief too ([Codex](#codex)).

## Defaults

**Settings → Defaults** says what the Chief and the agents start on: an account, a model and an effort, a line per row. They use your coding CLI's own settings, MCP servers and logins; Hersir only picks these three.

- **The Chief:** answers you and hands out the work. Its line is on any account that can run the chat.
- **Coordinators:** each project's Coordinator, which plans the project's cards and runs its board. On any account that can run the chat too. The **Coordinators** row of the panel under the chat's text box, **Chief · …**, sets it as well ([The chat](chief.md#the-chat)).
- **Agents:** the agents that work the cards on the board.
- **Per project:** a project can have its own line. Default follows the agents' line.

An agent's Runs on, Model and Effort have the choice **Default**, which new agents start with. On Default the Chief follows the Chief's line, a Coordinator the Coordinators' line, and any other agent its card's project's line, else the agents' line. Picking an account, model or effort of its own takes it off Default.

A card's run uses, in this order: the card's own pick, the agent's own line, the project's, the agents' default. After a usage limit, **Answer on** another account moves the Chief's line to that account.

The upgrade to this keeps every agent on what it ran on: the lines start as the Chief's and as most agents' were, and only an agent on the same line as its row goes on Default.

For a project where nothing runs, the Projects panel beside the chat shows its own line, else the agents' default. The status bar's chips show only a project's name, time and cards: a chip's tooltip names the account, model and effort it runs on.

## Another account

Under a CLI's accounts, **Add another Claude account** asks two things: a name, such as Claude Work, and the **command you type** in a terminal to start Claude Code on that account, such as `claude-work`.

- The command can be an alias, a function or a script. Hersir runs it through your own shell, so your shell's startup file sets it up as it does in a terminal.
- Hersir tries it once before saving, with `--version`. A command that doesn't start isn't saved: Settings shows what the shell said.
- Each account shows its command and what runs on it: the Chief, and the agents on it.
- An account set up before, with lines like `CLAUDE_CONFIG_DIR=~/.claude-2`, runs as it did. Settings shows its lines, read only.

Which shell runs it:

- **Linux:** your login shell (`$SHELL`), as an interactive shell, as a terminal starts it.
- **macOS:** the same, as a login shell too, as Terminal starts it.
- **Windows:** PowerShell 7, else Windows PowerShell, with your profile.
- With fish or another shell that isn't like sh, bash runs it: an alias that lives only there isn't found, a script on your PATH is.

## On your own machine

- Everything runs on your computer, with your own git repositories and your own logins.
- Agents run on the coding CLIs you installed, with your own logins and accounts.
- Hersir needs no account of its own.
- Your data stays in one folder on your computer, and Hersir sends nothing about you: see [Your data](../install.md#your-data) and [No telemetry](../install.md#no-telemetry).

Hersir never sells Claude usage: agents keep running on your own Claude Code login or API key. On Windows, Hersir runs the CLIs installed on Windows itself, never inside WSL ([Install](../install.md#windows)).

## Your keys stay yours

- Your Hersir Cloud and Bitbucket logins stay in your system's keychain, in one item that Hersir reads once per start: macOS asks for your keychain password once at most. Say no, and Hersir asks no more until you press Try again in Settings → Hersir Cloud or Bitbucket.
- Hersir never stores a GitHub token or password: pushes go over SSH with your keys, or over HTTPS with gh's login.
- Agents have no folders of Hersir's own: a run gets its card's worktree, its temp folder and a Coordinator's copy of its project's code, and any other folder only from your CLI's own settings ([Folders](tools.md#folders)).
- **A run gets no other program's keys.** Hersir's environment may hold keys for other programs. A run gets none of the variables named `*_API_KEY`, `*_TOKEN`, `*SECRET*`, `*PASSWORD*` or `AWS_*`, except the ones its own CLI signs in with and the ones its lines in Settings → Coding CLIs set:
  - Claude Code: `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, `CLAUDE_CODE_OAUTH_REFRESH_TOKEN`, `CLAUDE_TRUSTED_DEVICE_TOKEN`, `ANTHROPIC_FOUNDRY_API_KEY`, `ANTHROPIC_AWS_API_KEY` and `AWS_BEARER_TOKEN_BEDROCK`, and every `AWS_` one when `CLAUDE_CODE_USE_BEDROCK` is on (Amazon Bedrock).
  - Codex: `OPENAI_API_KEY`, `CODEX_API_KEY` and `CODEX_ACCESS_TOKEN`.
  - OpenCode: `OPENCODE_API_KEY`. A provider's key it reads from your environment goes in its lines too.
  - Grok Build: `XAI_API_KEY`.
  - Antigravity: `GEMINI_API_KEY`.
  - Muse Code: none. It signs in with your Meta account only, so `META_API_KEY` stays out of its runs.
  - Another CLI: none. Give it its key in its lines in Settings → Coding CLIs.

  A run that needs another key (a private package registry's token, a Codex model provider's `env_key`) gets it the same way: add the line to its CLI in Settings → Coding CLIs. An account that is the command you type also gets what your shell's startup file sets for it.
- **A run's MCP config is gone once its CLI has read it.** The file Hersir writes for a chat answer holds only Hersir's own server and that answer's token. It is deleted as soon as Claude Code's first line says its servers started, and in any case when the run ends or fails to start. Your other MCP servers are your CLI's own: Hersir keeps no list of them.
- **A chat answer's token works only for that answer.** Hersir's tools for the Chief take a turn's token only from that turn's own Claude Code and what it started: another run that reads the token is refused ([PLATFORMS.md](../PLATFORMS.md) says how each system checks it).

## The Chief's CLI

The Chief's chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP. The Chief's row in the panel under the chat's text box, **Chief · …** on the right, picks the Chief's account, model and effort, and saves them as the Chief's line here: see [The chat](chief.md#the-chat). An account that can't is greyed out there with its reason, like "not signed in".

## What each CLI gets

- **Claude Code** gets the most: the Chief's chat, the MCP servers of your own setup, and slash commands and skills.
- **Codex** runs the chat, board checks and cards ([Codex](#codex)). It has its own web search, and what its sandbox doesn't allow asks you in the chat.
- **Grok Build** runs the chat, board checks and cards. It reads your Claude Code skills, rules, MCP servers and hooks by itself: in Hersir's runs they are off, unless the switch on its account in Settings → Coding CLIs loads them. Its own memory is always off there. It reads the permission rules in Claude Code's settings files in any case.
- **Antigravity** (`agy`) runs the chat, board checks and cards. Its questions have Allow and Deny. Type `agy login` in a terminal to sign in: it keeps the login in your system's keyring, and when it can't reach one, its row in Settings → Coding CLIs says what `agy` said. Its own memory stays as your Antigravity settings have it: it has no switch for one run. Hersir never writes in `~/.gemini`.
- **Muse Code** (`muse`) runs the chat, board checks and cards. Its questions have Allow, Always allow and Deny. It takes your Meta account, not an API key: type `muse` in a terminal and sign in with your browser (`/login` in it asks again). Until you do, its row in Settings → Coding CLIs says you aren't signed in. Its own memory stays as your Muse Code settings have it: it has no switch for one run. Hersir never writes in `~/.config/muse`. Hersir's part for it is built from Meta's docs.
- **Other CLIs** have two forms. One that reads plain text runs cards only. One that speaks ACP runs the chat, board checks and cards, started with its arguments, like `acp`.

Which tools each CLI can use: [Tools per agent](tools.md).

## OpenCode

Hersir starts OpenCode as `opencode acp`, which runs the chat, board checks and cards.

- **It asks little.** OpenCode allows everything unless your OpenCode permissions say ask or deny, and it has no sandbox. A question it asks comes to the chat as Claude Code's do.
- **Your own OpenCode is left alone.** Every OpenCode command Hersir starts runs with a private server of its own (`--standalone`), never the background service your own OpenCode windows use.
- **Signing in:** Settings → Coding CLIs says when you aren't signed in to any provider: type `opencode auth login` in a terminal. Until then OpenCode answers on its own free models. An answer OpenCode refuses for a missing login says the same.
- **Hersir's instructions** for the Chief and the Coordinators reach OpenCode as an instructions file of their own, on top of yours.
- **Model:** type it as `provider/model`, as `opencode models` lists them. The effort is OpenCode's own for that model.
- OpenCode has no memory of its own across sessions, so there is nothing for Hersir to switch off.
- An OpenCode you added as an Other CLI before stays one, and runs as it did.

## AGENTS.md

A repository's `AGENTS.md` has its rules for every coding agent: how to set up, run, test and build, its conventions and its gotchas. It may have 10,000 characters of the project's own text; a Laravel Boost block doesn't count.

- **A card's run:** when its worktree has an `AGENTS.md`, How this run works says how long it is, asks the agent to read it first, and to add what the next agent needs to know in its pull request. Codex reads the file itself, and Claude Code through CLAUDE.md's `@AGENTS.md`.
- **A Coordinator:** gets its project's `AGENTS.md` from its copy of the code, at the start of a session and again when the file changed, and in each board check and look at an agent's question. When the file is over its limit, the Coordinator plans a card that makes it shorter.

## Usage

Usage (in the Settings window: Usage at the bottom of the sidebar) shows the agents' input tokens (cache included), output tokens and API cost for today, 7 days, 30 days or this month. It shows them in total with a bar per day, per agent and per project, with the Chief's chat on its own line.

- The Projects list shows each project's API cost this month.
- API cost is what the tokens would cost at API prices, not a bill.
- A CLI that reports no cost (Codex, other CLIs) shows its tokens and an unknown cost.

## Subscription limits

Usage → Subscription, the tab the page opens on, has a block per coding CLI in Settings, so two accounts of one CLI show apart.

- A Claude Code account shows its weekly and Fable limits; a Codex account its plan's two windows (usually 5 hours and a week).
- Each shows how much is used, when it resets and when the number was read, amber from 80% and red when reached.
- Any other CLI says it doesn't report your plan's limits to Hersir.

The numbers are the newest the CLI itself reported in a run or chat turn: Claude Code in its stream, Codex on its app server, and a run that hit a limit. Hersir never reads their logins or asks Anthropic or OpenAI.

## Codex

The Chief and the Coordinators can answer on Codex, and agents can run cards on it. Hersir starts it as `codex app-server` for each answer, a board check, the heartbeat and a card's run, with no `-c` of its own. What it sets for a card's run is in [Tools per agent](tools.md).

- **It asks in the chat.** What Codex's sandbox or rules don't allow comes to the chat as a question with Allow, Always allow and Deny. Always allow counts for the rest of that session. A board check nobody watches gets Deny at once. Hersir's own tools never ask.
- **A card's run** asks under Waiting for you and waits for your answer: Deny lets it go on without. A stopped run continues its thread when it runs again.
- **A message during an answer** goes into it, as with Claude Code.
- **Model and effort:** the panel under the chat's text box lists Codex's own models, and each model's own efforts. An agent with the effort minimal saved runs on low, and its run's log says so.
- **Limits:** a chat answer or a card's run on Codex reports your plan's two windows itself, so Usage → Subscription shows them as it goes.
- **Signing in:** Settings → Coding CLIs says when you aren't signed in: type `codex login` in a terminal. An answer that fails for it says the same.
- **An old Codex** whose app server can't run the chat says so in its row, and is greyed out in the chat's panel until you update it.
- Hersir's MCP server goes in for that answer only, never in Codex's own settings.

## Read more

- [Install](../install.md): what each system needs, your data, no telemetry and updates.
- [Tools per agent](tools.md): what each agent may use, per CLI.
- [docs/PLATFORMS.md](../PLATFORMS.md#reaching-the-coding-clis): how Hersir finds the coding CLIs on Linux, macOS and Windows.
- [docs/PAID-FEATURES.md](../PAID-FEATURES.md): what Hersir will sell, and why it never sells Claude usage.
